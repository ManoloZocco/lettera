//! The keyboard that clicks. Each key has its own recording, one for the press and one for the
//! release, and no two strikes are alike.

use std::collections::{BTreeSet, HashMap};

use lettera_config::Json;

use crate::keys::name_of;
use crate::{Reader, Sound};

/// The `manifest.json` of a pack: the file of each key, and those for the keys without one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Manifest {
    press: Files,
    release: Files,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Files {
    keys: Vec<(String, String)>,
    others: Vec<String>,
}

impl Manifest {
    /// Reads it. What is not a file name is left out.
    pub fn from_json(json: &Json) -> Self {
        let text = |value: &Json| value.as_str().map(|text| text.into_owned());
        let files = |keys: &str, others: &str| Files {
            keys: match json.get(keys) {
                Some(Json::Object(keys)) => {
                    keys.iter().filter_map(|(key, file)| Some((key.lossy().into_owned(), text(file)?))).collect()
                }
                _ => Vec::new(),
            },
            others: match json.get(others) {
                Some(Json::Array(files)) => files.iter().filter_map(text).collect(),
                _ => Vec::new(),
            },
        };
        Self { press: files("keys", "default"), release: files("keysUp", "defaultUp") }
    }

    /// The files to decode, each one once, although some keys share theirs.
    pub fn files(&self) -> BTreeSet<&str> {
        [&self.press, &self.release]
            .into_iter()
            .flat_map(|files| files.keys.iter().map(|(_, file)| file).chain(&files.others))
            .map(String::as_str)
            .collect()
    }
}

/// The recordings of a keyboard.
#[derive(Debug, Clone, Default)]
pub struct Pack {
    press: Clicks,
    release: Clicks,
}

#[derive(Debug, Clone, Default)]
struct Clicks {
    keys: HashMap<String, Sound>,
    others: Vec<Sound>,
}

impl Clicks {
    fn new(files: &Files, sounds: &HashMap<String, Sound>) -> Self {
        let keys = files.keys.iter().filter_map(|(key, file)| Some((key.clone(), sounds.get(file)?.clone())));
        let mut others: Vec<Sound> = files.others.iter().filter_map(|file| sounds.get(file).cloned()).collect();
        if others.is_empty() {
            others.extend(files.keys.iter().find_map(|(_, file)| sounds.get(file)).cloned());
        }
        Self { keys: keys.collect(), others }
    }

    /// The recording of a key. If it has none, one of the others, whose place comes back too.
    fn of(&self, code: Option<&str>, last: Option<usize>, random: Random) -> Option<(&Sound, Option<usize>)> {
        if let Some(sound) = code.and_then(name_of).and_then(|name| self.keys.get(&name)) {
            return Some((sound, None));
        }
        let at = pick(self.others.len(), last, random)?;
        Some((&self.others[at], Some(at)))
    }
}

impl Pack {
    /// The pack of a manifest, with its decoded files. A file that is missing leaves its key without
    /// a sound of its own.
    pub fn new(manifest: &Manifest, sounds: &HashMap<String, Sound>) -> Self {
        Self { press: Clicks::new(&manifest.press, sounds), release: Clicks::new(&manifest.release, sounds) }
    }
}

/// Gives numbers from 0 to 1, 1 excluded.
pub type Random<'a> = &'a mut dyn FnMut() -> f64;

/// One of `count` recordings, never the last one again: a repetition is what gives a recorded sound
/// away.
fn pick(count: usize, last: Option<usize>, random: Random) -> Option<usize> {
    let mut among = |count: usize| ((random() * count as f64) as usize).min(count - 1);
    match last.filter(|last| *last < count) {
        _ if count <= 1 => (count == 1).then_some(0),
        None => Some(among(count)),
        Some(last) => {
            let at = among(count - 1);
            Some(if at >= last { at + 1 } else { at })
        }
    }
}

/// The largest change of the pitch, in hundredths of a semitone. A key keeps its note.
const PITCH_CENTS: f64 = 8.0;
/// The difference between the lightest strike and the usual one, in decibels.
const LEVEL_DB: f64 = 3.0;
/// Where the lightest strike loses its brightness; the hardest keeps it all.
const SOFT_CUTOFF: f64 = 4500.0;
const OPEN_CUTOFF: f64 = 20000.0;

/// How a key is struck. A harder strike is louder and brighter at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    /// From 0, the lightest, to 1.
    intensity: f64,
    speed: f64,
    gain: f64,
    cutoff: f64,
}

/// A key that was struck, and when, in milliseconds.
#[derive(Debug, Clone, PartialEq)]
struct Strike {
    code: Option<String>,
    at: f64,
    /// Which of the recordings for the other keys it played.
    other: Option<usize>,
}

impl Touch {
    /// Mostly chance; the rest is rhythm. Who runs types lighter, who comes back from a pause
    /// harder; the second of two equal letters is softer, and the large keys are struck more firmly.
    fn new(code: Option<&str>, now: f64, last: Option<&Strike>, random: Random) -> Self {
        let pause = last.map_or(f64::INFINITY, |last| now - last.at);
        let mut intensity = 0.35 + random() * 0.5;
        if pause < 110.0 {
            intensity -= 0.12;
        } else if pause > 700.0 {
            intensity += 0.1;
        }
        if code.is_some() && last.is_some_and(|last| last.code.as_deref() == code) && pause < 250.0 {
            intensity -= 0.08;
        }
        if matches!(code, Some("Space" | "Enter" | "NumpadEnter" | "Backspace" | "Tab")) {
            intensity += 0.12;
        }
        let intensity = intensity.clamp(0.0, 1.0);
        let cents = (random() * 2.0 - 1.0) * PITCH_CENTS;
        // At 0.7, which is about the average, a pack plays at its own level.
        let db = (LEVEL_DB * (intensity - 0.7)).clamp(-LEVEL_DB, LEVEL_DB);
        Self {
            intensity,
            speed: (cents / 1200.0).exp2(),
            gain: 10f64.powf(db / 20.0),
            cutoff: SOFT_CUTOFF * (OPEN_CUTOFF / SOFT_CUTOFF).powf(intensity),
        }
    }
}

/// A filter that takes the highest part of the sound away, without a peak before it.
#[derive(Debug, Clone)]
struct LowPass {
    b0: f64,
    a1: f64,
    a2: f64,
    /// The last two samples that came in and went out, of each side.
    past: [[f64; 4]; 2],
}

impl LowPass {
    /// `None` when it would take nothing away.
    fn new(cutoff: f64, rate: f64) -> Option<Self> {
        if cutoff >= OPEN_CUTOFF - 1.0 || cutoff >= rate / 2.0 {
            return None;
        }
        // The one of Web Audio, where the resonance is in decibels.
        let (sin, cos) = (std::f64::consts::TAU * cutoff / rate).sin_cos();
        let alpha = sin / (2.0 * 10f64.powf(0.5 / 20.0));
        let a0 = 1.0 + alpha;
        let past = [[0.0; 4]; 2];
        Some(Self { b0: (1.0 - cos) / 2.0 / a0, a1: -2.0 * cos / a0, a2: (1.0 - alpha) / a0, past })
    }

    fn pass(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let Self { b0, a1, a2, past } = self;
        let mut side = 0;
        frame.map(|sample| {
            let [x1, x2, y1, y2] = &mut past[side];
            side += 1;
            let x = f64::from(sample);
            let y = *b0 * (x + 2.0 * *x1 + *x2) - *a1 * *y1 - *a2 * *y2;
            (*x2, *x1, *y2, *y1) = (*x1, x, *y1, y);
            y as f32
        })
    }
}

#[derive(Debug, Clone)]
struct Click {
    reader: Reader,
    filter: Option<LowPass>,
    gain: f32,
    /// The frames of silence before it.
    wait: usize,
}

/// How long a key stays down when nobody presses it, in seconds.
const HOLD: f64 = 0.09;

/// The clicks of the keyboard.
#[derive(Debug, Clone)]
pub struct Typing {
    rate: f64,
    volume: f32,
    pack: Option<Pack>,
    last: Option<Strike>,
    /// The keys whose press was heard, for their release.
    held: HashMap<String, Touch>,
    clicks: Vec<Click>,
}

impl Typing {
    pub fn new(rate: u32) -> Self {
        Self { rate: rate.into(), volume: 0.5, pack: None, last: None, held: HashMap::new(), clicks: Vec::new() }
    }

    /// Chooses the keyboard; `None` is silence.
    pub fn set_pack(&mut self, pack: Option<Pack>) {
        self.pack = pack;
        self.last = None;
        self.held.clear();
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
    }

    /// Goes on with another sound card.
    pub fn set_rate(&mut self, rate: u32) {
        self.rate = rate.into();
        self.clicks.clear();
    }

    /// A key goes down. `now` is in milliseconds.
    pub fn press(&mut self, code: &str, now: f64, random: Random) {
        if let Some(touch) = self.strike(Some(code), now, random) {
            self.held.insert(code.into(), touch);
        }
    }

    /// A key comes up: once, only if its press was heard, and just as strong.
    pub fn release(&mut self, code: &str, random: Random) {
        if let Some(touch) = self.held.remove(code) {
            self.play_release(Some(code), touch, 0, random);
        }
    }

    /// A strike without a keyboard, for the previews: the press, and its release a moment later.
    pub fn tap(&mut self, code: Option<&str>, now: f64, random: Random) {
        if let Some(touch) = self.strike(code, now, random) {
            self.play_release(code, touch, (HOLD * self.rate) as usize, random);
        }
    }

    fn strike(&mut self, code: Option<&str>, now: f64, random: Random) -> Option<Touch> {
        let last = self.last.as_ref();
        let (sound, other) = self.pack.as_ref()?.press.of(code, last.and_then(|last| last.other), random)?;
        let touch = Touch::new(code, now, last, random);
        let click = self.click(sound, touch, 0);
        self.clicks.push(click);
        self.last = Some(Strike { code: code.map(Into::into), at: now, other });
        Some(touch)
    }

    fn play_release(&mut self, code: Option<&str>, touch: Touch, wait: usize, random: Random) {
        let sound = self.pack.as_ref().and_then(|pack| pack.release.of(code, None, random));
        if let Some(click) = sound.map(|(sound, _)| self.click(sound, touch, wait)) {
            self.clicks.push(click);
        }
    }

    fn click(&self, sound: &Sound, touch: Touch, wait: usize) -> Click {
        Click {
            reader: Reader::new(sound.clone(), self.rate, touch.speed, false),
            filter: LowPass::new(touch.cutoff, self.rate),
            gain: self.volume * touch.gain as f32,
            wait,
        }
    }

    /// If there is nothing to hear, and the sound card can rest.
    pub fn is_silent(&self) -> bool {
        self.clicks.is_empty()
    }

    /// Adds the clicks to a piece of sound, left and right.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        self.clicks.retain_mut(|click| {
            let silence = click.wait.min(out.len());
            click.wait -= silence;
            for to in &mut out[silence..] {
                let Some(mut frame) = click.reader.next() else { return false };
                if let Some(filter) = &mut click.filter {
                    frame = filter.pass(frame);
                }
                to[0] += frame[0] * click.gain;
                to[1] += frame[1] * click.gain;
            }
            true
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::noise::tests::dice;

    fn always(value: f64) -> impl FnMut() -> f64 {
        move || value
    }

    #[test]
    fn a_recording_is_never_played_twice_in_a_row() {
        assert_eq!(pick(0, None, &mut always(0.5)), None);
        assert_eq!(pick(1, None, &mut always(0.99)), Some(0));
        assert_eq!(pick(1, Some(0), &mut always(0.99)), Some(0));
        for last in 0..6 {
            let picked: BTreeSet<_> =
                (0..1000).filter_map(|r| pick(6, Some(last), &mut always(f64::from(r) / 1000.0))).collect();
            let others: BTreeSet<_> = (0..6).filter(|at| *at != last).collect();
            assert_eq!(picked, others);
        }
    }

    fn touch(code: &str, last: Option<(&str, f64)>, dice: f64) -> Touch {
        let last = last.map(|(code, ago)| Strike { code: Some(code.into()), at: 10_000.0 - ago, other: None });
        Touch::new(Some(code), 10_000.0, last.as_ref(), &mut always(dice))
    }

    #[test]
    fn the_rhythm_is_in_the_touch() {
        let intensity = |code, last, ago| touch(code, Some((last, ago)), 0.5).intensity;
        assert!(intensity("KeyA", "KeyB", 80.0) < intensity("KeyA", "KeyB", 2000.0));
        assert!(intensity("KeyL", "KeyL", 200.0) < intensity("KeyL", "KeyA", 200.0));
        for large in ["Space", "Enter", "Backspace"] {
            assert!(intensity(large, "KeyA", 300.0) > intensity("KeyB", "KeyA", 300.0), "{large}");
        }
        let (soft, hard) = (touch("KeyA", Some(("KeyB", 50.0)), 0.0), touch("KeyA", Some(("KeyB", 4000.0)), 0.999));
        assert!(hard.intensity > soft.intensity && hard.gain > soft.gain && hard.cutoff > soft.cutoff);
    }

    #[test]
    fn a_touch_has_limits() {
        for dice in [0.0, 0.25, 0.5, 0.75, 0.999] {
            for last in [None, Some(("Space", 1.0)), Some(("KeyB", 9000.0))] {
                let touch = touch("Space", last, dice);
                assert!((0.0..=1.0).contains(&touch.intensity));
                assert!((1200.0 * touch.speed.log2()).abs() <= PITCH_CENTS + 1e-9);
                assert!((20.0 * touch.gain.log10()).abs() <= LEVEL_DB + 1e-9);
                assert!((SOFT_CUTOFF - 1e-6..=OPEN_CUTOFF + 1e-6).contains(&touch.cutoff));
            }
        }
    }

    #[test]
    fn the_filter_takes_the_highest_part_away() {
        let level = |frequency: f64| {
            let mut filter = LowPass::new(4500.0, 48000.0).unwrap();
            let wave = (0..4800).map(|i| (std::f64::consts::TAU * frequency * f64::from(i) / 48000.0).sin() as f32);
            let passed: Vec<f32> = wave.map(|sample| filter.pass([sample, 0.0])[0]).collect();
            passed[2400..].iter().copied().fold(0.0, f32::max)
        };
        assert!(level(200.0) > 0.95 && level(15000.0) < 0.1, "{} {}", level(200.0), level(15000.0));
        assert!(LowPass::new(OPEN_CUTOFF, 48000.0).is_none() && LowPass::new(9000.0, 16000.0).is_none());
    }

    /// Two keys, a release for one of them and one for the others. Each file has its own level.
    const PACK: &str = r#"{"keys": {"a": "a.wav", "space": "space.wav"}, "default": ["other.wav"],
        "keysUp": {"a": "a-up.wav"}, "defaultUp": ["other-up.wav"]}"#;

    fn typing(manifest: &str) -> Typing {
        let manifest = Manifest::from_json(&lettera_config::json::parse(manifest).unwrap());
        let level = |file: &str| match file {
            "a.wav" => 0.1,
            "a-up.wav" => 0.2,
            "space.wav" => 0.3,
            "other.wav" => 0.4,
            _ => 0.5,
        };
        let sound = |file: &str| Sound::new(48000, 1, vec![level(file); 4800]).unwrap();
        let sounds = manifest.files().into_iter().map(|file| (file.to_owned(), sound(file))).collect();
        let mut typing = Typing::new(48000);
        typing.set_pack(Some(Pack::new(&manifest, &sounds)));
        typing
    }

    /// The levels of the recordings that play, whatever the touch.
    fn heard(typing: &Typing) -> Vec<f32> {
        typing.clicks.iter().map(|click| click.reader.sound.samples[0]).collect()
    }

    #[test]
    fn a_key_has_its_press_and_its_release() {
        let mut typing = typing(PACK);
        let mut dice = dice(3);
        typing.press("KeyA", 0.0, &mut dice);
        typing.release("KeyA", &mut dice);
        // It is up already.
        typing.release("KeyA", &mut dice);
        // It was never down.
        typing.release("KeyB", &mut dice);
        assert_eq!(heard(&typing), [0.1, 0.2]);
        assert_eq!(typing.clicks[0].gain, typing.clicks[1].gain);
        assert_eq!(typing.clicks[0].reader.step, typing.clicks[1].reader.step);
    }

    #[test]
    fn a_key_without_a_recording_borrows_one() {
        let mut dice = dice(3);
        let mut lent = typing(PACK);
        lent.press("Space", 0.0, &mut dice);
        lent.release("Space", &mut dice);
        lent.press("KeyZ", 300.0, &mut dice);
        assert_eq!(heard(&lent), [0.3, 0.5, 0.4]);

        // A pack without releases is silent there, and one without others gives a key that it has.
        let mut one = typing(r#"{"keys": {"a": "a.wav"}, "default": []}"#);
        one.press("KeyZ", 0.0, &mut dice);
        one.release("KeyZ", &mut dice);
        assert_eq!(heard(&one), [0.1]);

        let mut none = typing("{}");
        none.press("KeyA", 0.0, &mut dice);
        none.set_pack(None);
        none.press("KeyA", 0.0, &mut dice);
        assert!(heard(&none).is_empty());
    }

    #[test]
    fn a_tap_is_heard_twice() {
        let mut typing = typing(PACK);
        typing.tap(None, 0.0, &mut always(0.5));
        assert_eq!(heard(&typing), [0.4, 0.5]);
        // The release starts after 90 ms; the press lasts about 100.
        let mut out = vec![[0.0; 2]; 4320];
        typing.render(&mut out);
        assert!(out[4300][0] > 0.05 && out[4300][0] < 0.4);
        let mut out = vec![[0.0; 2]; 960];
        typing.render(&mut out);
        assert_eq!(heard(&typing), [0.5]);
        typing.render(&mut vec![[0.0; 2]; 48000]);
        assert!(heard(&typing).is_empty());
    }

    #[test]
    fn the_volume_counts_and_another_card_starts_clean() {
        let mut typing = typing(PACK);
        typing.set_volume(0.0);
        typing.press("KeyA", 0.0, &mut always(0.5));
        let mut out = vec![[0.0; 2]; 64];
        typing.render(&mut out);
        assert_eq!(out, vec![[0.0; 2]; 64]);
        typing.set_rate(44100);
        assert!(heard(&typing).is_empty());
        typing.press("KeyA", 0.0, &mut always(0.5));
        assert!((typing.clicks[0].reader.step - 48000.0 / 44100.0).abs() < 1e-6);
    }

    #[test]
    fn the_packs_of_the_app_have_a_recording_for_every_key() {
        let sounds = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/sounds");
        let letters = ('A'..='Z').map(|c| format!("Key{c}")).chain((0..10).map(|n| format!("Digit{n}")));
        let others = "Space Enter Backspace Tab Escape CapsLock Minus Equal BracketLeft BracketRight Semicolon Quote \
            Comma Period Slash Backslash IntlBackslash Backquote ShiftLeft ShiftRight AltLeft AltRight MetaLeft \
            ControlLeft ArrowLeft ArrowRight ArrowUp ArrowDown";
        let codes: Vec<String> = letters.chain(others.split_whitespace().map(Into::into)).collect();
        for pack in ["cherry-mx-black", "cherry-mx-brown"] {
            let folder = std::path::Path::new(sounds).join(pack);
            let text = std::fs::read_to_string(folder.join("manifest.json")).unwrap();
            let manifest = Manifest::from_json(&lettera_config::json::parse(&text).unwrap());
            for file in manifest.files() {
                assert!(folder.join(file).exists(), "{pack}/{file}");
            }
            let file = |files: &Files, key: &str| files.keys.iter().find(|(k, _)| k == key).map(|(_, file)| file.clone());
            for code in &codes {
                assert!(file(&manifest.press, &name_of(code).unwrap()).is_some(), "{pack} {code}");
            }
            for (key, up) in &manifest.release.keys {
                assert_eq!(*up, file(&manifest.press, key).unwrap().replace(".wav", "-up.wav"));
            }
            assert!(!manifest.press.others.is_empty() && !manifest.release.others.is_empty());
            // One recording of the brown keyboard has no release that can be heard.
            assert!(manifest.press.keys.len() - manifest.release.keys.len() <= 1);

            if pack == "cherry-mx-black" {
                // The files have the numbers of the keys of a PC.
                for (key, number) in [("1", 2), ("q", 16), ("a", 30), ("z", 44), ("\\", 43), ("intlBackslash", 43), ("space", 57)] {
                    assert_eq!(file(&manifest.press, key), Some(format!("{number}.wav")), "{key}");
                }
                let letters: BTreeSet<_> = ('a'..='z').map(|c| file(&manifest.press, &c.to_string())).collect();
                assert_eq!(letters.len(), 26);
            }
        }
    }
}
