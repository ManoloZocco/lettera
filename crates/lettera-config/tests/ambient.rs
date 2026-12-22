//! The cases of `src/lib/ambient-mix.test.ts`.

#![allow(clippy::unwrap_used)]

use lettera_config::ambient::*;
use lettera_config::json::{parse, Json};
use lettera_config::Text;

fn channel_of(id: &str) -> Option<Channel> {
    Variant::from_id(id).map(Variant::channel)
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id-{n}")
    }
}

fn state(on: bool, volume: f64, variant: Variant) -> ChannelState {
    ChannelState { on, volume, variant }
}

fn channels(list: &[(Channel, f64, Variant)]) -> SavedChannels {
    let mut out = SavedChannels::default();
    for &(c, volume, variant) in list {
        out.set(c, Some(SavedChannel { volume, variant }));
    }
    out
}

fn saved(name: &str, list: &[(Channel, f64, Variant)], id: &str) -> SavedMix {
    SavedMix { id: Text::Utf8(id.into()), name: Text::Utf8(name.into()), channels: channels(list) }
}

fn normalized(text: &str) -> Mix {
    normalize_mix(Some(&parse(text).unwrap()))
}

fn saved_from(text: &str) -> Vec<SavedMix> {
    normalize_saved(Some(&parse(text).unwrap()), &mut ids())
}

#[test]
fn maps_every_variant_to_its_channel() {
    assert_eq!(channel_of("rain-courtyard"), Some(Channel::Rain));
    assert_eq!(channel_of("brownnoise"), Some(Channel::Noise));
    assert_eq!(channel_of("cafe-tokyo"), Some(Channel::Cafe));
    assert_eq!(channel_of("nope"), None);
}

#[test]
fn has_every_channel_off_at_half_volume_on_its_first_variant() {
    let mix = Mix::default();
    assert_eq!(mix[Channel::Rain], state(false, 0.5, Variant::RainCountryside));
    assert_eq!(mix[Channel::Noise], state(false, 0.5, Variant::WhiteNoise));
}

#[test]
fn returns_the_default_for_anything_that_is_not_an_object() {
    assert_eq!(normalize_mix(Some(&Json::Null)), Mix::default());
    assert_eq!(normalize_mix(Some(&Json::string("rain"))), Mix::default());
}

#[test]
fn repairs_values_written_by_hand_or_by_another_version() {
    let mix = normalized(
        r#"{"rain":{"on":true,"volume":"0.8","variant":"rain-courtyard"},
            "storm":{"on":"yes","volume":3,"variant":"cafe-tokyo"},
            "fireplace":{"on":true,"volume":-1},"stream":{"volume":null},
            "thunderdome":{"on":true,"volume":1,"variant":"x"}}"#,
    );
    assert_eq!(mix[Channel::Rain], state(true, 0.8, Variant::RainCourtyard));
    assert_eq!(mix[Channel::Storm], state(false, 1.0, Variant::StormBalcony));
    assert_eq!(mix[Channel::Fireplace], state(true, 0.0, Variant::FireplaceRoom));
    assert_eq!(mix[Channel::Stream], state(false, 0.5, Variant::StreamGentle));
    assert_eq!(mix.to_json().get("thunderdome"), None);
    assert_eq!(mix[Channel::Waves], Mix::default()[Channel::Waves]);
}

#[test]
fn drops_mixes_with_no_name_or_no_valid_channel_and_caps_the_list() {
    let many: Vec<String> = (0..25)
        .map(|i| {
            let channels = r#"{"rain":{"volume":0.4,"variant":"rain-countryside"}}"#;
            format!(r#"{{"id":"m{i}","name":"Mix {i}","channels":{channels}}}"#)
        })
        .collect();
    let out = saved_from(&format!(
        r#"[{{"id":"a","name":"","channels":{{"rain":{{"volume":0.5,"variant":"rain-countryside"}}}}}},
            {{"id":"b","name":"Vuoto","channels":{{"rain":{{"volume":0.5,"variant":"waves-baltic"}}}}}},{}]"#,
        many.join(",")
    ));
    assert_eq!(out.len(), MAX_SAVED_MIXES);
    assert_eq!(out[0].name, Text::Utf8("Mix 0".into()));
    assert!(saved_from(r#""nope""#).is_empty());
}

#[test]
fn trims_long_names_and_gives_a_missing_id_one() {
    let out = saved_from(&format!(
        r#"[{{"name":"{}","channels":{{"noise":{{"volume":2,"variant":"pinknoise"}}}}}}]"#,
        "x".repeat(60)
    ));
    assert_eq!(out[0].name, Text::Utf8("x".repeat(MAX_MIX_NAME)));
    assert_eq!(out[0].id, Text::Utf8("id-1".into()));
    assert_eq!(out[0].channels, channels(&[(Channel::Noise, 1.0, Variant::PinkNoise)]));
}

#[test]
fn a_name_cut_in_the_middle_of_a_character_keeps_its_half() {
    let name = format!("{}🙂", "x".repeat(MAX_MIX_NAME - 1));
    let out = saved_from(&format!(
        r#"[{{"name":"{name}","channels":{{"noise":{{"variant":"pinknoise"}}}}}}]"#
    ));
    assert!(out[0].to_json().to_pretty().contains("x\\ud83d\""));
}

#[test]
fn turns_an_old_sound_into_its_channel_playing() {
    let cases = [
        ("rain", Channel::Rain, Variant::RainCountryside),
        ("forest", Channel::Stream, Variant::StreamForest),
        ("brownnoise", Channel::Noise, Variant::BrownNoise),
        ("cafe-tokyo", Channel::Cafe, Variant::CafeTokyo),
        ("waves-baltic", Channel::Waves, Variant::WavesBaltic),
    ];
    for (legacy, channel, variant) in cases {
        let (mix, playing) = migrate_legacy(Some(&Json::string(legacy)));
        assert!(playing);
        assert_eq!(mix[channel], state(true, 0.7, variant));
        assert_eq!(Channel::ALL.iter().filter(|c| mix[**c].on).count(), 1);
    }
}

#[test]
fn turns_no_sound_or_an_unknown_one_into_silence() {
    let values = [Some(Json::string("none")), Some(Json::string("boh")), None, Some(Json::Number(3.0))];
    for legacy in values {
        assert_eq!(migrate_legacy(legacy.as_ref()), (Mix::default(), false));
    }
}

fn base() -> Mix {
    let mut mix = Mix::default();
    mix[Channel::Rain] = state(true, 0.6, Variant::RainCourtyard);
    mix[Channel::Fireplace] = state(true, 0.3, Variant::FireplaceRoom);
    mix
}

fn evening() -> SavedMix {
    saved(
        "Sera",
        &[(Channel::Rain, 0.6, Variant::RainCourtyard), (Channel::Fireplace, 0.3, Variant::FireplaceRoom)],
        "Sera",
    )
}

#[test]
fn recognises_the_saved_mix_the_channels_match() {
    let list = [evening()];
    assert_eq!(find_active(&base(), &list), Some(&list[0]));
}

#[test]
fn tolerates_volume_rounding() {
    let mut mix = base();
    mix[Channel::Rain].volume = 0.604;
    let list = [evening()];
    assert_eq!(find_active(&mix, &list), Some(&list[0]));
}

#[test]
fn is_lost_as_soon_as_the_mix_is_touched() {
    let list = [evening()];
    let mut louder = base();
    louder[Channel::Rain].volume = 0.61;
    assert_eq!(find_active(&louder, &list), None);
    let mut more = base();
    more[Channel::Waves].on = true;
    assert_eq!(find_active(&more, &list), None);
    let mut other = base();
    other[Channel::Rain].variant = Variant::RainCountryside;
    assert_eq!(find_active(&other, &list), None);
}

#[test]
fn never_matches_an_empty_mix() {
    assert_eq!(find_active(&Mix::default(), &[saved("Niente", &[], "Niente")]), None);
}

#[test]
fn keeps_only_the_channels_that_are_on() {
    let mut mix = Mix::default();
    mix[Channel::Waves] = state(true, 0.2, Variant::WavesBaltic);
    assert_eq!(active_channels(&mix), channels(&[(Channel::Waves, 0.2, Variant::WavesBaltic)]));
}

#[test]
fn switches_on_the_mixs_channels_and_off_the_others_keeping_their_settings() {
    let mut mix = Mix::default();
    mix[Channel::Cafe] = state(true, 0.9, Variant::CafeTokyo);
    let out = apply_saved(&mix, &saved("Pioggia", &[(Channel::Rain, 0.4, Variant::RainCourtyard)], "p"));
    assert_eq!(out[Channel::Rain], state(true, 0.4, Variant::RainCourtyard));
    assert_eq!(out[Channel::Cafe], state(false, 0.9, Variant::CafeTokyo));
}

fn names() -> [SavedMix; 2] {
    [saved("Mix 1", &[], "1"), saved("Sera", &[], "2")]
}

#[test]
fn rejects_empty_too_long_and_duplicate_names() {
    let list = names();
    assert_eq!(validate_name("", &list, None), Some(NameError::Empty));
    assert_eq!(validate_name("   ", &list, None), Some(NameError::Empty));
    assert_eq!(validate_name(&"x".repeat(MAX_MIX_NAME + 1), &list, None), Some(NameError::TooLong));
    assert_eq!(validate_name(" sera ", &list, None), Some(NameError::Duplicate));
    assert_eq!(validate_name("Notte", &list, None), None);
}

#[test]
fn lets_a_mix_keep_its_own_name_when_renamed() {
    assert_eq!(validate_name("SERA", &names(), Some("2")), None);
    assert_eq!(validate_name("Sera", &names(), Some("1")), Some(NameError::Duplicate));
}

#[test]
fn suggests_the_first_free_numbered_name() {
    assert_eq!(next_name(&names(), "Mix"), "Mix 2");
    assert_eq!(next_name(&[], "Mix"), "Mix 1");
}

// The cases of `src/lib/ambient-sounds.test.ts` that are not about audio or labels.

#[test]
fn lists_exactly_the_recordings_the_catalog_can_download() {
    let catalog = parse(include_str!("../../../src-tauri/ambient-catalog.json")).unwrap();
    let Some(Json::Array(sounds)) = catalog.get("sounds") else { panic!("no sounds") };
    let mut listed: Vec<String> = sounds.iter().map(|s| s.get("id").unwrap().as_str().unwrap().into_owned()).collect();
    let mut recorded: Vec<String> = Channel::ALL
        .into_iter()
        .flat_map(Channel::variants)
        .filter(|v| v.is_recorded())
        .map(|v| v.id().to_owned())
        .collect();
    listed.sort();
    recorded.sort();
    assert_eq!(listed, recorded);
}

#[test]
fn puts_every_recording_and_noise_in_exactly_one_channel() {
    let all: Vec<Variant> = Channel::ALL.into_iter().flat_map(Channel::variants).copied().collect();
    assert_eq!(all.len(), 15);
    for variant in &all {
        assert_eq!(all.iter().filter(|v| *v == variant).count(), 1);
        assert_eq!(channel_of(variant.id()), Some(variant.channel()));
    }
}

#[test]
fn moves_the_retired_synthesized_sounds_to_the_nearest_recording() {
    assert_eq!(migrate_sound(Some(&Json::string("rain"))), Some(Variant::RainCountryside));
    assert_eq!(migrate_sound(Some(&Json::string("forest"))), Some(Variant::StreamForest));
}

#[test]
fn keeps_current_sounds() {
    for variant in Channel::ALL.into_iter().flat_map(Channel::variants) {
        assert_eq!(migrate_sound(Some(&Json::string(variant.id()))), Some(*variant));
    }
    assert_eq!(migrate_sound(Some(&Json::string("none"))), None);
}

#[test]
fn turns_anything_unknown_into_no_sound() {
    for value in [Some(Json::string("thunder")), Some(Json::Null), Some(Json::Number(3.0)), None] {
        assert_eq!(migrate_sound(value.as_ref()), None);
    }
}
