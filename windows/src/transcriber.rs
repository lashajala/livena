//! Turns sound into text on its own thread. Text is shown live while someone speaks; when a sentence or the sound ends,
//! that part is recognized again with the more accurate full pass, which replaces the live text.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;
use std::thread::JoinHandle;
use tinyasr::{Event, Files, Models, Session, Transcription, Word};

pub const RATE: usize = 16_000;
const SILENCE_LEVEL: f32 = 40.0 / 32768.0; // about -58 dB
const END_SILENCE: usize = RATE * 2;
const MAX_PART: usize = RATE * 60; // longer speech without a pause continues as a new part

pub fn load(speech: &[u8], detector: &[u8]) -> Result<Arc<Models>, String> {
    let mut models = Models::load(Files { asr: speech, vad: detector })?;
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get()) / 2; // two threads share a core
    models.set_threads(cores.clamp(1, 4));
    Ok(Arc::new(models))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// May still change; replaces the previous `Live`.
    Live(String),
    /// Final, and replaces the previous `Live`. `after_pause`: it was silent for a while before this.
    Final { text: String, after_pause: bool },
    /// There was sound but no words in it.
    NoSpeech,
    /// The `clear` with this number took effect.
    Cleared(u32),
    /// The last one, after `close`.
    Closed,
}

enum Input {
    Sound(Vec<f32>),
    Clear(u32),
    Close,
}

/// Dropping it is the same as `close`.
pub struct Transcriber {
    input: Sender<Input>,
    worker: Option<JoinHandle<()>>,
}

impl Transcriber {
    pub fn new(models: Arc<Models>, heard: impl FnMut(Heard) + Send + 'static) -> Transcriber {
        let (input, sound) = channel();
        let worker = std::thread::Builder::new()
            .name("transcriber".into())
            .spawn(move || run(&models, sound, heard))
            .expect("a thread");
        Transcriber { input, worker: Some(worker) }
    }

    /// 16 kHz mono. Never blocks.
    pub fn push(&self, sound: Vec<f32>) {
        let _ = self.input.send(Input::Sound(sound));
    }

    /// Forgets the open part; sound after this starts a new one.
    pub fn clear(&self, number: u32) {
        let _ = self.input.send(Input::Clear(number));
    }

    /// Finishes the open part, then ends. `Heard::Closed` tells when.
    pub fn close(&self) {
        let _ = self.input.send(Input::Close);
    }

    pub fn join(mut self) {
        self.close();
        let _ = self.worker.take().expect("joined once").join();
    }
}

struct Part<'m> {
    session: Session<'m>,
    sound: Vec<f32>,
    committed: String,
    silence: usize,
    sentence_over: bool,
}

fn run(models: &Models, input: Receiver<Input>, mut heard: impl FnMut(Heard)) {
    let mut part: Option<Part> = None;
    let mut before: Vec<f32> = Vec::new(); // the quiet block just before the sound, so its start is not clipped
    let mut quiet = END_SILENCE; // how long it has been silent between parts
    while let Ok(got) = input.recv() {
        let sound = match got {
            Input::Sound(s) => s,
            Input::Clear(number) => {
                part = None;
                before.clear();
                quiet = END_SILENCE;
                heard(Heard::Cleared(number));
                continue;
            }
            Input::Close => break,
        };
        let loud = sound.iter().any(|x| x.abs() > SILENCE_LEVEL);
        if part.is_none() {
            if !loud {
                quiet = quiet.saturating_add(sound.len());
                before = sound;
                continue;
            }
            let session = Session::new(models, "ka", Default::default()).expect("the model has Georgian");
            let mut p = Part { session, sound: Vec::new(), committed: String::new(), silence: 0, sentence_over: false };
            p.feed(&std::mem::take(&mut before), &mut heard);
            part = Some(p);
        }
        let p = part.as_mut().expect("just made");
        p.silence = if loud { 0 } else { p.silence + sound.len() };
        p.feed(&sound, &mut heard);
        if p.sentence_over || p.silence >= END_SILENCE || p.sound.len() >= MAX_PART {
            let silence = p.silence;
            // A part without words does not interrupt what was said before it.
            let words = part.take().expect("open").end(models, quiet >= END_SILENCE, &mut heard);
            quiet = if words { silence } else { quiet.max(silence) };
        }
    }
    if let Some(p) = part {
        p.end(models, quiet >= END_SILENCE, &mut heard);
    }
    heard(Heard::Closed);
}

impl Part<'_> {
    fn feed(&mut self, sound: &[f32], heard: &mut impl FnMut(Heard)) {
        self.sound.extend_from_slice(sound);
        for event in self.session.push(sound) {
            match event {
                Event::Commit(words) => {
                    append(&mut self.committed, &words);
                    if !self.committed.is_empty() {
                        heard(Heard::Live(self.committed.clone()));
                    }
                    // Committed in a pause, not in the middle of long speech where a new start could cut a word.
                    if let Some(last) = words.last() {
                        self.sentence_over = self.sound.len() as f32 / RATE as f32 - last.end > 0.5;
                    }
                }
                Event::Partial { open, tail } => {
                    let mut text = self.committed.clone();
                    append(&mut text, &open);
                    append(&mut text, &tail);
                    if !text.is_empty() {
                        heard(Heard::Live(text));
                    }
                }
                Event::Replace(_) | Event::Eou { .. } => {}
            }
        }
    }

    /// Whether there were words.
    fn end(self, models: &Models, after_pause: bool, heard: &mut impl FnMut(Heard)) -> bool {
        let mut full = Transcription::new(models, "ka", 0).expect("the model has Georgian");
        full.push(&self.sound);
        full.finish();
        let mut text = String::new();
        for words in full {
            append(&mut text, &words);
        }
        if text.is_empty() {
            text = self.committed;
        }
        let words = !text.is_empty();
        heard(if words { Heard::Final { text, after_pause } } else { Heard::NoSpeech });
        words
    }
}

fn append(to: &mut String, words: &[Word]) {
    for w in words {
        if !to.is_empty() && !w.join {
            to.push(' ');
        }
        to.extend(w.text.chars().map(plain));
    }
}

/// The engine starts sentences with a Georgian capital letter (Mtavruli), which normal Georgian text does not use.
fn plain(c: char) -> char {
    match c {
        '\u{1C90}'..='\u{1CBF}' => char::from_u32(c as u32 - 0xBC0).unwrap_or(c),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn georgian_has_no_capitals() {
        let word = |text: &str| Word { text: text.into(), start: 0.0, end: 0.0, join: false };
        let mut text = String::new();
        append(&mut text, &[word("\u{1C92}ამარჯობა."), word("\u{1CB0}ო,"), word("Livena")]);
        assert_eq!(text, "გამარჯობა. ჰო, Livena");
    }
}
