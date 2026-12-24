//! The files of the sounds: the clicks of the keyboards, that come with the app, and the recordings
//! of the mixer, that are downloaded the first time. Here they are checked and decoded; who reads
//! and downloads them is outside.

use std::io::Cursor;
use std::sync::LazyLock;

use lettera_config::ambient::Variant;
use lettera_config::{json, Json};
use lewton::inside_ogg::OggStreamReader;
use lewton::samples::InterleavedSamples;
use sha2::{Digest, Sha256};

use crate::Sound;

/// Where the recordings are.
const DOWNLOADS: &str = "https://github.com/ManoloZocco/Lettera/releases/download";

/// Written by `scripts/ambient/build.py`, which makes the recordings too.
const CATALOG: &str = include_str!("../../../src-tauri/ambient-catalog.json");

/// A recording that can be downloaded: only what is in the catalog, and only if it is just that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pub variant: Variant,
    pub file: String,
    pub url: String,
    /// In bytes.
    pub size: u64,
    sha256: String,
    frames: usize,
}

static RECORDINGS: LazyLock<Vec<Recording>> = LazyLock::new(|| read_catalog(CATALOG).unwrap_or_default());

fn read_catalog(text: &str) -> Option<Vec<Recording>> {
    let json = json::parse(text).ok()?;
    let text = |json: &Json, key: &str| Some(json.get(key)?.as_str()?.into_owned());
    let number = |json: &Json, key: &str| match json.get(key) {
        Some(Json::Number(number)) => Some(*number as u64),
        _ => None,
    };
    let release = text(&json, "release")?;
    let Some(Json::Array(sounds)) = json.get("sounds") else { return None };
    let one = |sound: &Json| {
        let file = text(sound, "file")?;
        Some(Recording {
            variant: Variant::from_id(&text(sound, "id")?)?,
            url: format!("{DOWNLOADS}/{release}/{file}"),
            file,
            size: number(sound, "size")?,
            sha256: text(sound, "sha256")?,
            frames: usize::try_from(number(sound, "frames")?).ok()?,
        })
    };
    sounds.iter().map(one).collect()
}

impl Recording {
    pub fn all() -> &'static [Self] {
        &RECORDINGS
    }

    /// The recording of a sound; the noises have none.
    pub fn of(variant: Variant) -> Option<&'static Self> {
        Self::all().iter().find(|recording| recording.variant == variant)
    }

    /// If these are the bytes of the catalog.
    pub fn is(&self, bytes: &[u8]) -> bool {
        let digits = || self.sha256.as_bytes().chunks(2).map(|two| u8::from_str_radix(str::from_utf8(two).ok()?, 16).ok());
        bytes.len() as u64 == self.size && Sha256::digest(bytes).iter().map(|byte| Some(*byte)).eq(digits())
    }

    pub fn decode(&self, bytes: &[u8]) -> Option<Sound> {
        ogg(bytes, self.frames)
    }
}

/// Decodes Ogg Vorbis, cut to exactly `frames`: with one more or one less the loop would click.
pub fn ogg(bytes: &[u8], frames: usize) -> Option<Sound> {
    let mut reader = OggStreamReader::new(Cursor::new(bytes)).ok()?;
    let (channels, rate) = (reader.ident_hdr.audio_channels, reader.ident_hdr.audio_sample_rate);
    let wanted = frames.checked_mul(channels.into())?;
    let mut samples: Vec<f32> = Vec::new();
    while samples.len() < wanted {
        samples.extend(reader.read_dec_packet_generic::<InterleavedSamples<f32>>().ok()??.samples);
    }
    samples.truncate(wanted);
    Sound::new(rate, channels.into(), samples)
}

/// Decodes a WAV file of whole numbers or of floats.
pub fn wav(bytes: &[u8]) -> Option<Sound> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes)).ok()?;
    let spec = reader.spec();
    let samples: Result<Vec<f32>, _> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect(),
        hound::SampleFormat::Int => {
            let full = 2f32.powi(i32::from(spec.bits_per_sample) - 1);
            reader.samples::<i32>().map(|sample| Ok(sample? as f32 / full)).collect()
        }
    };
    Sound::new(spec.sample_rate, spec.channels, samples.ok()?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use lettera_config::ambient::Channel;

    use super::*;

    /// Half a second at 440 Hz, in stereo at 22.05 kHz, as loud as 1/8.
    const OGG: &[u8] = include_bytes!("../../../src-tauri/src/commands/testdata/ambient-test.ogg");

    #[test]
    fn every_recording_of_the_mixer_can_be_downloaded() {
        for variant in Channel::ALL.into_iter().flat_map(Channel::variants) {
            let recording = Recording::of(*variant);
            assert_eq!(recording.is_some(), variant.is_recorded(), "{variant:?}");
            let Some(recording) = recording else { continue };
            assert_eq!(recording.sha256.len(), 64);
            assert!(recording.size > 0 && recording.frames > 0);
            assert!(recording.file.ends_with(".ogg") && !recording.file.contains('/'));
            assert!(recording.url.starts_with("https://") && recording.url.ends_with(&recording.file));
        }
        assert_eq!(Recording::all().len(), 12);
    }

    #[test]
    fn only_the_bytes_of_the_catalog_are_a_recording() {
        let sha256 = "910c385932fc8aef43537f8512d43579a6bb13675c094d5127360e022ddac58c".to_owned();
        let recording = Recording { size: OGG.len() as u64, sha256, ..Recording::all()[0].clone() };
        assert!(recording.is(OGG));
        let mut other = OGG.to_vec();
        other[200] ^= 1;
        assert!(!recording.is(&other) && !recording.is(&OGG[1..]) && !recording.is(b""));
    }

    #[test]
    fn a_recording_has_exactly_its_frames() {
        let sound = ogg(OGG, 11025).unwrap();
        assert_eq!((sound.rate, sound.channels, sound.frames()), (22050, 2, 11025));
        let peak = sound.samples.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.08 && peak < 0.2, "{peak}");
        assert_eq!(ogg(OGG, 1_000_000), None);
        assert_eq!(ogg(b"no ogg", 10), None);
    }

    #[test]
    fn the_clicks_that_come_with_the_app_are_read() {
        let sound = wav(include_bytes!("../../../public/sounds/cherry-mx-black/1.wav")).unwrap();
        assert_eq!((sound.rate, sound.channels), (44100, 1));
        let peak = sound.samples.iter().fold(0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.01 && peak <= 1., "{peak}");
        assert_eq!(wav(b"RIFF"), None);
    }
}
