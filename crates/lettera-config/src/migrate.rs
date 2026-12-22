//! The versions of the settings files. A file without `version` is version 0: what today's app writes,
//! which migrates field by field at every load. Those migrations are the step from 0 to 1.

use crate::ambient::migrate_legacy;
use crate::{plain, Json, Object};

/// The version this crate reads and writes.
pub const VERSION: u64 = 1;

pub const VERSION_KEY: &str = "version";

/// One step per version: the first brings 0 to 1.
const STEPS: [fn(Object) -> Object; VERSION as usize] = [to_1];

/// The version of an object; missing or not an integer ≥ 0 is 0.
pub fn version_of(object: &Object) -> u64 {
    match object.get(VERSION_KEY) {
        // Too big a number saturates, and is still newer.
        Some(Json::Number(n)) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => *n as u64,
        _ => 0,
    }
}

/// Brings an object to [`VERSION`]; the second value is the version it had. One already there, or written by
/// a newer Lettera, stays as it is.
pub fn migrate(object: Object) -> (Object, u64) {
    let from = version_of(&object);
    if from >= VERSION {
        return (object, from);
    }
    let mut migrated = STEPS.iter().skip(from as usize).fold(object, |o, step| step(o));
    migrated.set(VERSION_KEY, Json::Number(VERSION as f64));
    (migrated, from)
}

/// `migrateTypingSound`: the synthesized sounds and the Topre pack no longer exist.
fn typing_sound(object: &mut Object) {
    let new = match object.get("typingSound") {
        None => return,
        sound => match plain(sound) {
            Some("none" | "cherrymx" | "cherry-mx-brown") => return,
            Some("topre") => "cherry-mx-brown",
            _ => "cherrymx",
        },
    };
    object.set("typingSound", Json::string(new));
}

/// The migrations of `loadSettings`: typing sound, the single ambient sound of before the mixer, and
/// the flag of the retired onboarding tour.
fn to_1(mut object: Object) -> Object {
    typing_sound(&mut object);
    let legacy = object.get("ambientSound").cloned();
    object.remove(|k| k == "ambientSound" || k == "onboardingSeen");
    if let (Some(legacy), None) = (&legacy, object.get("ambientMix")) {
        let (mix, playing) = migrate_legacy(Some(legacy));
        object.set("ambientMix", mix.to_json());
        // A file that says whether it was playing keeps its own word.
        if object.get("ambientPlaying").is_none() {
            object.set("ambientPlaying", Json::Bool(playing));
        }
    }
    object
}
