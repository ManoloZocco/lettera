//! The sounds of Lettera: the keys that click while one writes, and the ambient mixer. It is the
//! port of `src/lib/{audio,audio-mapping,ambient-engine}.ts`, with the same figures; there Web Audio
//! makes the samples, here this crate does.
//!
//! No I/O: files come as bytes, and the samples go to whoever has the sound card. The clock
//! and the dice come from outside too.

pub mod ambient;
pub mod files;
pub mod keys;
pub mod noise;
pub mod strikes;
pub mod typing;

use std::sync::Arc;

/// A decoded recording. Cheap to clone.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    rate: u32,
    channels: usize,
    /// One sample of each channel after the other.
    samples: Arc<[f32]>,
}

impl Sound {
    /// `None` if the samples do not fill whole frames, or there are none.
    pub fn new(rate: u32, channels: u16, samples: impl Into<Arc<[f32]>>) -> Option<Self> {
        let (samples, channels) = (samples.into(), usize::from(channels));
        let whole = rate > 0 && channels > 0 && !samples.is_empty() && samples.len().is_multiple_of(channels);
        whole.then_some(Self { rate, channels, samples })
    }

    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    /// A frame for the left and the right. A recording with one channel goes to both.
    fn frame(&self, at: usize) -> [f32; 2] {
        let start = at * self.channels;
        [self.samples[start], self.samples[start + usize::from(self.channels > 1)]]
    }
}

/// Where the reading of a recording is, at a speed of its own.
#[derive(Debug, Clone)]
struct Reader {
    sound: Sound,
    at: f64,
    step: f64,
    looping: bool,
}

impl Reader {
    fn new(sound: Sound, rate: f64, speed: f64, looping: bool) -> Self {
        let step = f64::from(sound.rate) / rate * speed;
        Self { sound, at: 0.0, step, looping }
    }

    /// The next frame; `None` at the end.
    fn next(&mut self) -> Option<[f32; 2]> {
        let frames = self.sound.frames();
        if self.at >= frames as f64 {
            if !self.looping {
                return None;
            }
            self.at %= frames as f64;
        }
        let here = self.at as usize;
        let share = (self.at - here as f64) as f32;
        let next = match here + 1 {
            next if next < frames => next,
            _ if self.looping => 0,
            _ => here,
        };
        let (a, b) = (self.sound.frame(here), self.sound.frame(next));
        self.at += self.step;
        Some([a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share])
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_frames_make_a_sound() {
        assert!(Sound::new(48000, 2, vec![0.5, -0.5, 0.25, -0.25]).is_some());
        assert!(Sound::new(48000, 2, vec![0.1, 0.2, 0.3]).is_none());
        assert!(Sound::new(0, 2, vec![0.1, 0.2]).is_none());
        assert!(Sound::new(48000, 0, vec![0.1, 0.2]).is_none());
        assert!(Sound::new(48000, 2, vec![]).is_none());
    }

    #[test]
    fn a_recording_is_read_at_the_rate_of_the_card() {
        let sound = Sound::new(24000, 1, vec![0.0, 1.0]).unwrap();
        let mut once = Reader::new(sound.clone(), 48000.0, 1.0, false);
        let read: Vec<f32> = std::iter::from_fn(|| once.next()).map(|frame| frame[0]).collect();
        assert_eq!(read, [0.0, 0.5, 1.0, 1.0]);
        // Around the end it goes towards the beginning.
        let mut looping = Reader::new(sound, 48000.0, 1.0, true);
        let read: Vec<f32> = std::iter::from_fn(|| looping.next()).take(6).map(|frame| frame[0]).collect();
        assert_eq!(read, [0.0, 0.5, 1.0, 0.5, 0.0, 0.5]);
        let stereo = Sound::new(48000, 2, vec![0.5, -0.5]).unwrap();
        assert_eq!(Reader::new(stereo, 48000.0, 1.0, false).next(), Some([0.5, -0.5]));
    }
}
