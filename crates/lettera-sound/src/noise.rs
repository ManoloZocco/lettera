//! The noises of the mixer, made here as loops without a seam.

use lettera_config::ambient::Variant;

use crate::Sound;

/// Long enough that nobody hears the noise repeat itself.
const LOOP_SECONDS: usize = 20;

/// The seconds in which the end of the loop becomes its beginning.
const SEAM_SECONDS: f64 = 0.25;

/// A loop of noise, with one channel; `None` for a recording. `random` gives numbers from 0 to 1, 1
/// excluded.
pub fn noise(variant: Variant, rate: u32, random: &mut dyn FnMut() -> f64) -> Option<Sound> {
    noise_of(variant, rate, rate as usize * LOOP_SECONDS, random)
}

fn noise_of(variant: Variant, rate: u32, frames: usize, random: &mut dyn FnMut() -> f64) -> Option<Sound> {
    let mut white = || random() * 2.0 - 1.0;
    // With these scales each one plays at -23 LUFS, as the recordings do: brown noise does not drown
    // the rain.
    match variant {
        Variant::WhiteNoise => seamless(rate, frames, 0.085, white),
        Variant::PinkNoise => {
            // The economic filter of Paul Kellet.
            let mut b = [0.0; 3];
            seamless(rate, frames, 0.042, || {
                let white = white();
                b[0] = 0.99765 * b[0] + white * 0.099_046;
                b[1] = 0.963 * b[1] + white * 0.296_516_4;
                b[2] = 0.57 * b[2] + white * 1.052_691_3;
                b[0] + b[1] + b[2] + white * 0.1848
            })
        }
        Variant::BrownNoise => {
            let mut b = 0.0;
            seamless(rate, frames, 1.48, || {
                b = (b + 0.02 * white()) / 1.02;
                b
            })
        }
        _ => None,
    }
}

/// The noise goes on after the end, and fades there into the beginning: so the first sample is the
/// one that comes after the last. The two parts have nothing in common, and their powers add up, not
/// their levels.
fn seamless(rate: u32, frames: usize, scale: f64, mut next: impl FnMut() -> f64) -> Option<Sound> {
    let mut samples: Vec<f64> = (0..frames).map(|_| next()).collect();
    let seam = ((f64::from(rate) * SEAM_SECONDS) as usize).min(frames / 4);
    for (i, sample) in samples.iter_mut().take(seam).enumerate() {
        let share = i as f64 / seam as f64;
        *sample = *sample * share.sqrt() + next() * (1.0 - share).sqrt();
    }
    Sound::new(rate, 1, samples.into_iter().map(|sample| (sample * scale) as f32).collect::<Vec<_>>())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn dice(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state = (state * 1_103_515_245 + 12345) % (1 << 31);
            state as f64 / f64::from(1u32 << 31)
        }
    }

    #[test]
    fn noises_have_a_moderate_level() {
        for variant in [Variant::WhiteNoise, Variant::PinkNoise, Variant::BrownNoise] {
            let sound = noise_of(variant, 48000, 96000, &mut dice(7)).unwrap();
            let level = (sound.samples.iter().map(|x| x * x).sum::<f32>() / 96000.0).sqrt();
            assert!((0.01..0.2).contains(&level), "{variant:?}: {level}");
            assert!(sound.samples.iter().all(|x| x.abs() < 1.0), "{variant:?}");
        }
        assert!(noise(Variant::CafeTokyo, 48000, &mut dice(7)).is_none());
        assert_eq!(noise(Variant::WhiteNoise, 8000, &mut dice(7)).unwrap().frames(), 160_000);
    }

    #[test]
    fn a_loop_has_no_jump_anywhere() {
        // One step of brown noise is small, and a jump would be heard at every turn.
        for seed in 1..20 {
            let sound = noise_of(Variant::BrownNoise, 48000, 48000, &mut dice(seed)).unwrap();
            let samples = &sound.samples;
            let around = samples.iter().zip(samples.iter().cycle().skip(1));
            let largest = around.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(largest < 0.06, "{seed}: {largest}");
        }
    }
}
