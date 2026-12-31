//! Joins the sound of several devices into one stream, and fills in the silence that Windows leaves out: a device that
//! plays nothing gives no data at all, but the transcriber needs to hear that it is quiet.

use crate::transcriber::RATE;

/// Devices give data every 10 ms or so; a longer gap means that they are silent.
const GAP: f64 = 0.15;

pub struct Mixer {
    given: f64, // until when (s) sound was handed out
    last: f64,  // when a device last gave something
}

impl Mixer {
    pub fn new(now: f64) -> Mixer {
        Mixer { given: now, last: now }
    }

    /// What the devices gave since the last call, as one block (empty: wait for more).
    pub fn mix(&mut self, now: f64, devices: &[Vec<f32>]) -> Vec<f32> {
        let len = devices.iter().map(Vec::len).max().unwrap_or(0);
        if len > 0 {
            self.last = now;
            self.given = now;
            let mut out = vec![0.0; len];
            for d in devices {
                for (o, x) in out.iter_mut().zip(d) {
                    *o += x;
                }
            }
            return out;
        }
        if now - self.last < GAP {
            return Vec::new();
        }
        let missing = ((now - self.given).min(5.0) * RATE as f64) as usize; // after sleep: not hours of silence
        self.given = now;
        vec![0.0; missing]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_filled_in_with_its_real_length() {
        let mut m = Mixer::new(0.0);
        let mut total = 0;
        for i in 1..=100 {
            total += m.mix(i as f64 * 0.05, &[vec![]]).len();
        }
        assert!((total as f64 / RATE as f64 - 5.0).abs() < 0.11, "{total}");
    }

    #[test]
    fn a_short_gap_between_packets_is_not_silence() {
        let mut m = Mixer::new(0.0);
        assert_eq!(m.mix(0.05, &[vec![0.5; 800]]).len(), 800);
        assert!(m.mix(0.10, &[vec![]]).is_empty());
        assert_eq!(m.mix(0.15, &[vec![0.5; 1600]]).len(), 1600);
    }

    #[test]
    fn two_devices_are_added() {
        let mut m = Mixer::new(0.0);
        assert_eq!(m.mix(0.05, &[vec![0.5, 0.5], vec![0.25]]), [0.75, 0.5]);
    }
}
