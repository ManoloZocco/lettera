//! The ambient mixer: a loop for each channel that is on, and the volume of all. Nothing starts or
//! ends at once, so nothing clicks.

use lettera_config::ambient::{Channel, Mix, Variant};

use crate::{Reader, Sound};

/// In seconds.
const FADE_IN: f64 = 1.5;
const FADE_OUT: f64 = 0.4;
/// How fast a volume gets to its new place: soon, but without the crackle of a dragged slider.
const VOLUME_TIME: f64 = 0.05;

/// How long a recording that nobody plays is kept, in milliseconds: to switch it on again is
/// immediate, and the memory does not grow with every sound that somebody tries.
const KEEP: f64 = 120_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Off,
    /// The recording is on its way.
    Loading,
    Playing,
    Failed,
}

/// A volume that glides.
#[derive(Debug, Clone, Copy)]
struct Volume {
    now: f64,
    target: f64,
}

impl Volume {
    fn next(&mut self, share: f64) -> f64 {
        self.now += (self.target - self.now) * share;
        self.now
    }
}

/// One turn of a recording, which comes in or goes out.
#[derive(Debug, Clone)]
struct Voice {
    variant: Variant,
    reader: Reader,
    level: f64,
    /// How much the level changes in a second; below zero it goes out.
    slope: f64,
}

#[derive(Debug, Clone)]
struct Line {
    /// What it has to play, although it may not have it yet.
    wanted: Option<Variant>,
    failed: bool,
    volume: Volume,
    voices: Vec<Voice>,
}

impl Line {
    /// What it plays, and is not on its way out.
    fn playing(&self) -> Option<Variant> {
        self.voices.iter().find(|voice| voice.slope > 0.0).map(|voice| voice.variant)
    }

    fn fade_out(&mut self, seconds: f64) {
        for voice in self.voices.iter_mut().filter(|voice| voice.slope > 0.0) {
            voice.slope = -1.0 / seconds;
        }
    }

    fn play(&mut self, variant: Variant, sound: &Sound, rate: f64) {
        self.fade_out(FADE_IN);
        let reader = Reader::new(sound.clone(), rate, 1.0, true);
        self.voices.push(Voice { variant, reader, level: 0.0, slope: 1.0 / FADE_IN });
    }
}

#[derive(Debug, Clone)]
struct Loaded {
    variant: Variant,
    sound: Sound,
    unused_since: Option<f64>,
}

/// The mixer.
#[derive(Debug, Clone)]
pub struct Ambient {
    rate: f64,
    /// `None` until something plays.
    volume: Option<Volume>,
    lines: [Line; 7],
    loaded: Vec<Loaded>,
    loading: Vec<Variant>,
}

impl Ambient {
    pub fn new(rate: u32) -> Self {
        let line = Line { wanted: None, failed: false, volume: Volume { now: 0.0, target: 0.0 }, voices: Vec::new() };
        Self {
            rate: rate.into(),
            volume: None,
            lines: std::array::from_fn(|_| line.clone()),
            loaded: Vec::new(),
            loading: Vec::new(),
        }
    }

    /// Goes towards a mix. Gives back what is needed for it and has to be loaded: each one then
    /// comes with [`Ambient::loaded`]. A channel at volume zero goes on, without a sound.
    pub fn apply(&mut self, mix: &Mix, playing: bool, volume: f64) -> Vec<Variant> {
        match &mut self.volume {
            Some(now) => now.target = volume,
            None if playing => self.volume = Some(Volume { now: volume, target: volume }),
            None => {}
        }
        let mut needed = Vec::new();
        for (channel, line) in Channel::ALL.into_iter().zip(&mut self.lines) {
            let state = mix[channel];
            line.volume.target = state.volume;
            if line.voices.is_empty() {
                line.volume.now = state.volume;
            }
            let wanted = (playing && state.on).then_some(state.variant);
            if wanted == line.wanted {
                continue;
            }
            line.wanted = wanted;
            line.failed = false;
            let Some(variant) = wanted else {
                line.fade_out(FADE_OUT);
                continue;
            };
            if line.playing() == wanted {
                continue;
            }
            // Until the new one comes, the old one goes on.
            if let Some(ready) = self.loaded.iter().find(|loaded| loaded.variant == variant) {
                line.play(variant, &ready.sound, self.rate);
            } else if !self.loading.contains(&variant) {
                self.loading.push(variant);
                needed.push(variant);
            }
        }
        needed
    }

    /// Forgets that the sound of a channel could not come: the next [`Ambient::apply`] asks for it again.
    pub fn retry(&mut self, channel: Channel) {
        let line = &mut self.lines[channel as usize];
        if line.failed {
            line.wanted = None;
        }
    }

    /// A recording has come, or cannot come. If meanwhile nobody wants it any more, it waits.
    pub fn loaded(&mut self, variant: Variant, sound: Option<Sound>) {
        self.loading.retain(|loading| *loading != variant);
        let line = &mut self.lines[variant.channel() as usize];
        let wanted = line.wanted == Some(variant) && line.playing() != Some(variant);
        match sound {
            Some(sound) => {
                if wanted {
                    line.play(variant, &sound, self.rate);
                }
                self.loaded.retain(|loaded| loaded.variant != variant);
                self.loaded.push(Loaded { variant, sound, unused_since: None });
            }
            None if wanted => {
                line.failed = true;
                line.fade_out(FADE_OUT);
            }
            None => {}
        }
    }

    pub fn status(&self, channel: Channel) -> Status {
        let line = &self.lines[channel as usize];
        match line.wanted {
            None => Status::Off,
            Some(_) if line.failed => Status::Failed,
            wanted if line.playing() == wanted => Status::Playing,
            Some(_) => Status::Loading,
        }
    }

    /// If there is nothing to hear, and the sound card can rest.
    pub fn is_silent(&self) -> bool {
        self.lines.iter().all(|line| line.voices.is_empty())
    }

    /// Lets the recordings go that nobody has played for a while. `now` is in milliseconds.
    pub fn forget_unused(&mut self, now: f64) {
        let lines = &self.lines;
        self.loaded.retain_mut(|loaded| {
            let line = &lines[loaded.variant.channel() as usize];
            let used = line.wanted == Some(loaded.variant)
                || line.voices.iter().any(|voice| voice.variant == loaded.variant);
            loaded.unused_since = if used { None } else { loaded.unused_since.or(Some(now)) };
            loaded.unused_since.is_none_or(|since| now - since < KEEP)
        });
    }

    /// Goes on with another sound card, from where it was.
    pub fn set_rate(&mut self, rate: u32) {
        let old = std::mem::replace(&mut self.rate, rate.into());
        for voice in self.lines.iter_mut().flat_map(|line| &mut line.voices) {
            voice.reader.step *= old / self.rate;
        }
    }

    /// Adds the mix to a piece of sound, left and right.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        let Some(volume) = &mut self.volume else { return };
        let share = 1.0 - (-1.0 / (VOLUME_TIME * self.rate)).exp();
        for to in out {
            let all = volume.next(share);
            for line in self.lines.iter_mut().filter(|line| !line.voices.is_empty()) {
                let level = all * line.volume.next(share);
                for voice in &mut line.voices {
                    voice.level = (voice.level + voice.slope / self.rate).clamp(0.0, 1.0);
                    if let Some(frame) = voice.reader.next() {
                        let level = (level * voice.level) as f32;
                        to[0] += frame[0] * level;
                        to[1] += frame[1] * level;
                    }
                }
            }
        }
        for line in &mut self.lines {
            line.voices.retain(|voice| voice.slope > 0.0 || voice.level > 0.0);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use lettera_config::ambient::ChannelState;

    const RATE: u32 = 1000;

    fn mix(on: &[(Variant, f64)]) -> Mix {
        let mut mix = Mix::default();
        for &(variant, volume) in on {
            mix[variant.channel()] = ChannelState { on: true, volume, variant };
        }
        mix
    }

    /// A recording that is always at its loudest, so that what is heard is the volume.
    fn constant() -> Option<Sound> {
        Sound::new(RATE, 1, vec![1.0; 100])
    }

    /// What is heard at the end of some milliseconds.
    fn after(ambient: &mut Ambient, ms: usize) -> f32 {
        let mut out = vec![[0.0; 2]; ms];
        ambient.render(&mut out);
        out[ms - 1][0]
    }

    #[track_caller]
    fn near(found: f32, expected: f32) {
        assert!((found - expected).abs() < 0.01, "{found}, not {expected}");
    }

    /// The mixer with these recordings on, all ready, after they came in.
    fn playing(on: &[(Variant, f64)]) -> Ambient {
        let mut ambient = Ambient::new(RATE);
        for variant in ambient.apply(&mix(on), true, 1.0) {
            ambient.loaded(variant, constant());
        }
        after(&mut ambient, 2000);
        ambient
    }

    #[test]
    fn a_channel_comes_in_slowly() {
        let mut ambient = Ambient::new(RATE);
        let on = mix(&[(Variant::RainCourtyard, 0.4)]);
        assert_eq!(ambient.apply(&on, true, 0.5), [Variant::RainCourtyard]);
        assert_eq!(ambient.status(Channel::Rain), Status::Loading);
        // Only once.
        assert!(ambient.apply(&on, true, 0.5).is_empty());
        ambient.loaded(Variant::RainCourtyard, constant());
        assert_eq!(ambient.status(Channel::Rain), Status::Playing);
        near(after(&mut ambient, 750), 0.1);
        near(after(&mut ambient, 750), 0.2);
        near(after(&mut ambient, 5000), 0.2);
    }

    #[test]
    fn a_channel_goes_out_quickly() {
        let mut ambient = playing(&[(Variant::RainCountryside, 1.0), (Variant::PinkNoise, 1.0)]);
        near(after(&mut ambient, 1), 2.0);
        // The pause stops them all, and the mix stays as it is.
        ambient.apply(&mix(&[(Variant::RainCountryside, 1.0), (Variant::PinkNoise, 1.0)]), false, 1.0);
        assert_eq!(ambient.status(Channel::Rain), Status::Off);
        near(after(&mut ambient, 200), 1.0);
        assert!(!ambient.is_silent());
        near(after(&mut ambient, 210), 0.0);
        assert!(ambient.is_silent());
    }

    #[test]
    fn a_new_take_crosses_the_old_one() {
        let mut ambient = playing(&[(Variant::RainCountryside, 1.0)]);
        let needed = ambient.apply(&mix(&[(Variant::RainCourtyard, 1.0)]), true, 1.0);
        assert_eq!(needed, [Variant::RainCourtyard]);
        assert_eq!(ambient.status(Channel::Rain), Status::Loading);
        near(after(&mut ambient, 3000), 1.0);
        ambient.loaded(Variant::RainCourtyard, constant());
        near(after(&mut ambient, 750), 1.0);
        assert_eq!(ambient.lines[0].voices.len(), 2);
        near(after(&mut ambient, 760), 1.0);
        assert_eq!(ambient.lines[0].voices.len(), 1);
        // Back, before the other has come: nothing has changed.
        ambient.apply(&mix(&[(Variant::RainCountryside, 1.0)]), true, 1.0);
        after(&mut ambient, 2000);
        ambient.loaded.clear();
        ambient.apply(&mix(&[(Variant::RainCourtyard, 1.0)]), true, 1.0);
        ambient.apply(&mix(&[(Variant::RainCountryside, 1.0)]), true, 1.0);
        ambient.loaded(Variant::RainCourtyard, constant());
        assert_eq!(ambient.status(Channel::Rain), Status::Playing);
        assert_eq!(ambient.lines[0].voices.len(), 1);
    }

    #[test]
    fn volumes_glide() {
        let mut ambient = playing(&[(Variant::BrownNoise, 0.5)]);
        ambient.apply(&mix(&[(Variant::BrownNoise, 0.2)]), true, 1.0);
        let soon = after(&mut ambient, 50);
        assert!(soon > 0.25 && soon < 0.4, "{soon}");
        near(after(&mut ambient, 500), 0.2);
        ambient.apply(&mix(&[(Variant::BrownNoise, 0.2)]), true, 0.5);
        near(after(&mut ambient, 500), 0.1);
        // At zero it goes on.
        ambient.apply(&mix(&[(Variant::BrownNoise, 0.0)]), true, 0.5);
        near(after(&mut ambient, 1000), 0.0);
        assert_eq!(ambient.status(Channel::Noise), Status::Playing);
    }

    #[test]
    fn a_recording_that_comes_late_is_not_played() {
        let mut ambient = Ambient::new(RATE);
        let on = mix(&[(Variant::StormDistant, 1.0)]);
        ambient.apply(&on, true, 1.0);
        ambient.apply(&mix(&[]), true, 1.0);
        ambient.loaded(Variant::StormDistant, constant());
        assert!(ambient.is_silent());
        // Off and on again while it comes: it is asked for once, and played once.
        let mut ambient = Ambient::new(RATE);
        assert_eq!(ambient.apply(&on, true, 1.0).len(), 1);
        ambient.apply(&mix(&[]), true, 1.0);
        assert!(ambient.apply(&on, true, 1.0).is_empty());
        ambient.loaded(Variant::StormDistant, constant());
        assert_eq!(ambient.lines[1].voices.len(), 1);
    }

    #[test]
    fn a_recording_that_cannot_come_leaves_the_others() {
        let mut ambient = Ambient::new(RATE);
        ambient.apply(&mix(&[(Variant::RainCountryside, 1.0), (Variant::WavesSteady, 1.0)]), true, 1.0);
        ambient.loaded(Variant::RainCountryside, None);
        ambient.loaded(Variant::WavesSteady, constant());
        assert_eq!(ambient.status(Channel::Rain), Status::Failed);
        assert_eq!(ambient.status(Channel::Waves), Status::Playing);
        near(after(&mut ambient, 2000), 1.0);
        // Switched off and on, it is asked for again.
        ambient.apply(&mix(&[]), true, 1.0);
        assert_eq!(ambient.apply(&mix(&[(Variant::RainCountryside, 1.0)]), true, 1.0), [Variant::RainCountryside]);
    }

    #[test]
    fn a_recording_is_kept_for_two_minutes() {
        let mut ambient = playing(&[(Variant::RainCountryside, 1.0)]);
        let on = mix(&[(Variant::RainCountryside, 1.0)]);
        ambient.forget_unused(1e9);
        for (waited, needed) in [(119_000.0, 0), (121_000.0, 1)] {
            ambient.apply(&mix(&[]), true, 1.0);
            after(&mut ambient, 1000);
            ambient.forget_unused(0.0);
            ambient.forget_unused(waited);
            assert_eq!(ambient.apply(&on, true, 1.0).len(), needed, "{waited}");
        }
    }

    #[test]
    fn another_card_goes_on_from_there() {
        let mut ambient = playing(&[(Variant::RainCountryside, 1.0)]);
        let at = ambient.lines[0].voices[0].reader.at;
        ambient.set_rate(RATE * 2);
        let voice = &ambient.lines[0].voices[0];
        assert_eq!((voice.reader.at, voice.reader.step), (at, 0.5));
        near(after(&mut ambient, 1), 1.0);
        assert_eq!(ambient.status(Channel::Rain), Status::Playing);
    }

    #[test]
    fn nothing_plays_before_the_first_sound() {
        let mut ambient = Ambient::new(RATE);
        assert!(ambient.apply(&mix(&[(Variant::RainCountryside, 1.0)]), false, 0.3).is_empty());
        assert!(ambient.volume.is_none() && ambient.is_silent());
        assert_eq!(after(&mut ambient, 10), 0.0);
    }
}
