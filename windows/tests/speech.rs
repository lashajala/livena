//! Real engine, real speech (English: the Georgian model also writes English words). Needs `get-model.sh`.

use livena::transcriber::{Heard, RATE, Transcriber, load};
use std::sync::{Arc, OnceLock, mpsc::channel};
use std::time::Duration;
use tinyasr::Models;

fn models() -> Arc<Models> {
    static MODELS: OnceLock<Arc<Models>> = OnceLock::new();
    let read = |name: &str| std::fs::read(format!("{}/models/{name}", env!("CARGO_MANIFEST_DIR"))).expect("run get-model.sh first");
    MODELS.get_or_init(|| load(&read("ka-hy.tzf"), &read("silero_vad.onnx")).unwrap()).clone()
}

fn speech() -> Vec<f32> {
    let pcm = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/test/resources/jfk.pcm")).unwrap();
    pcm.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

fn silence(seconds: usize) -> Vec<f32> {
    vec![0.0; RATE * seconds]
}

/// `None` is a clear.
fn run(sound: Vec<Option<Vec<f32>>>) -> Vec<Heard> {
    run_at(sound, Duration::ZERO)
}

/// `wait` between tenths of a second of sound.
fn run_at(sound: Vec<Option<Vec<f32>>>, wait: Duration) -> Vec<Heard> {
    let (to, log) = channel();
    let t = Transcriber::new(models(), move |h| to.send(h).unwrap());
    for s in sound {
        match s {
            Some(s) => s.chunks(1600).for_each(|c| {
                t.push(c.to_vec());
                std::thread::sleep(wait);
            }),
            None => t.clear(7),
        }
    }
    t.join();
    let mut log: Vec<Heard> = log.iter().collect();
    assert_eq!(log.pop(), Some(Heard::Closed));
    log
}

fn finals(log: &[Heard]) -> Vec<(&str, bool)> {
    log.iter().filter_map(|h| if let Heard::Final { text, after_pause } = h { Some((text.as_str(), *after_pause)) } else { None }).collect()
}

#[test]
fn a_damaged_model_is_refused() {
    let read = |name: &str| std::fs::read(format!("{}/models/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let speech = read("ka-hy.tzf");
    assert!(load(&speech[..speech.len() / 2], &read("silero_vad.onnx")).is_err());
}

#[test]
fn text_comes_live_and_then_final() {
    // As fast as in life: the engine leaves out live text when it falls behind.
    let log = run_at(vec![Some(silence(1)), Some(speech()), Some(silence(3))], Duration::from_millis(100));
    let live = log.iter().filter(|h| matches!(h, Heard::Live(_))).count();
    assert!(live > 10, "{live} live texts");
    let all: String = finals(&log).iter().map(|f| f.0).collect::<Vec<_>>().join(" ");
    println!("{all}");
    assert!(all.contains("what you can do for your country"), "{all}");
}

#[test]
fn only_a_real_pause_starts_a_new_paragraph() {
    let log = run(vec![Some(speech()), Some(silence(4)), Some(speech())]);
    let f = finals(&log);
    println!("{f:?}");
    assert!(f[0].1);
    assert_eq!(f.iter().filter(|x| x.1).count(), 2, "{f:?}");
}

#[test]
fn clear_forgets_what_was_said() {
    let s = speech();
    let log = run(vec![Some(s[..48000].to_vec()), None, Some(s[120000..].to_vec()), Some(silence(3))]);
    let at = log.iter().position(|h| *h == Heard::Cleared(7)).unwrap();
    assert!(!finals(&log[at..]).is_empty() && finals(&log[..at]).is_empty(), "{log:?}");
}

#[test]
fn a_beep_gives_no_text() {
    let beep: Vec<f32> = (0..RATE / 2).map(|i| (i as f32 * 0.35).sin() * 0.3).collect();
    let log = run(vec![Some(beep), Some(silence(3))]);
    assert!(finals(&log).is_empty(), "{log:?}");
}
