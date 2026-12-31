//! Brings sound to the 16 kHz that the transcriber needs. Windows does this by itself; a Mac gives sound as the device has it.

use crate::transcriber::RATE;
use std::f64::consts::PI;

/// How many zero crossings of the filter lie on each side of a sample.
const REACH: f64 = 16.0;

pub struct Resampler {
    /// Samples of the device for one of ours.
    step: f64,
    /// What is kept of what frequencies there are, so that high ones do not come back as noise.
    cut: f64,
    kept: Vec<f32>,
    /// Where the next sample is, counted in `kept`.
    at: f64,
}

impl Resampler {
    pub fn new(rate: f64) -> Resampler {
        let step = rate / RATE as f64;
        let cut = (1.0 / step).min(1.0) * 0.92;
        // As if it had been silent before.
        let before = (REACH / cut).ceil() as usize;
        Resampler { step, cut, kept: vec![0.0; before], at: before as f64 }
    }

    /// Everything that can be given by now. A few milliseconds stay back until more comes.
    pub fn push(&mut self, sound: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return sound.to_vec();
        }
        self.kept.extend_from_slice(sound);
        let reach = REACH / self.cut;
        let mut out = Vec::with_capacity((sound.len() as f64 / self.step) as usize + 1);
        while self.at + reach < self.kept.len() as f64 {
            let from = (self.at - reach).ceil().max(0.0) as usize;
            let to = (self.at + reach).floor() as usize;
            let (mut sum, mut weight) = (0.0, 0.0);
            for i in from..=to {
                let x = i as f64 - self.at;
                let w = sinc(x * self.cut) * (0.5 + 0.5 * (PI * x / reach).cos());
                sum += self.kept[i] as f64 * w;
                weight += w;
            }
            out.push((sum / weight) as f32);
            self.at += self.step;
        }
        let old = ((self.at - reach).floor().max(0.0) as usize).min(self.kept.len());
        self.kept.drain(..old);
        self.at -= old as f64;
        out
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, hz: f64, seconds: f64) -> Vec<f32> {
        (0..(rate * seconds) as usize).map(|i| (2.0 * PI * hz * i as f64 / rate).sin() as f32).collect()
    }

    /// In blocks of 512, as a device gives them.
    fn run(rate: f64, sound: &[f32]) -> Vec<f32> {
        let mut r = Resampler::new(rate);
        sound.chunks(512).flat_map(|c| r.push(c)).collect()
    }

    fn loud(s: &[f32]) -> f64 {
        (s.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
    }

    #[test]
    fn a_tone_stays_the_same_tone() {
        for rate in [8000.0, 24000.0, 44100.0, 48000.0, 96000.0] {
            let out = run(rate, &tone(rate, 1000.0, 1.0));
            assert!((out.len() as i64 - RATE as i64).abs() < 100, "{rate}: {}", out.len());
            let want = tone(RATE as f64, 1000.0, 1.0);
            let worst = out.iter().zip(&want).skip(200).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 0.01, "{rate}: {worst}");
        }
    }

    #[test]
    fn what_is_too_high_is_left_out() {
        for hz in [9000.0, 12000.0, 15000.0] {
            let out = run(48000.0, &tone(48000.0, hz, 1.0));
            assert!(loud(&out[200..]) < 0.01, "{hz}: {}", loud(&out[200..]));
        }
    }

    #[test]
    fn sound_at_the_right_rate_is_left_alone() {
        let s = tone(16000.0, 440.0, 0.1);
        assert_eq!(run(16000.0, &s), s);
    }
}
