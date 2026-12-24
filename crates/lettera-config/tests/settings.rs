//! The cases of `src/stores/{ambient-sound-migration,typing-sound-migration}.test.ts`, those of
//! `importSettings` in `app-store.test.ts`, those of `settings.rs`, and what this crate does differently.

#![allow(clippy::unwrap_used)]

use lettera_config::ambient::{Channel, ChannelState, Mix, Variant};
use lettera_config::json::{parse, Json};
use lettera_config::location::ConfigLocation;
use lettera_config::migrate::migrate;
use lettera_config::settings::{FontFamily, Rejected, Settings, Spacing, ThemeMode, TypingSound};
use lettera_config::{Object, Text};

fn object(text: &str) -> Object {
    match parse(text).unwrap() {
        Json::Object(o) => o,
        other => panic!("not an object: {other:?}"),
    }
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id-{n}")
    }
}

/// What the app does with a file: lay it over the settings.
fn load(settings: &mut Settings, text: &str) -> Vec<Rejected> {
    settings.apply(&object(text), &mut ids())
}

fn loaded(text: &str) -> Settings {
    let mut settings = Settings::default();
    assert_eq!(load(&mut settings, text), []);
    settings
}

fn kept(field: &str) -> Rejected {
    Rejected { field: field.into(), kept: true }
}

#[test]
fn an_old_ambient_sound_becomes_a_playing_channel() {
    let cases = [
        ("rain", Channel::Rain, Variant::RainCountryside),
        ("forest", Channel::Stream, Variant::StreamForest),
        ("whitenoise", Channel::Noise, Variant::WhiteNoise),
        ("waves-baltic", Channel::Waves, Variant::WavesBaltic),
    ];
    for (legacy, channel, variant) in cases {
        let settings = loaded(&format!(r#"{{"ambientSound":"{legacy}"}}"#));
        assert_eq!(settings.ambient_mix[channel], ChannelState { on: true, volume: 0.7, variant });
        assert!(settings.ambient_playing);
        assert!(!settings.to_json().contains("ambientSound"));
    }
}

#[test]
fn no_old_sound_becomes_a_silent_paused_mix() {
    let settings = loaded(r#"{"ambientSound":"none"}"#);
    assert_eq!(settings.ambient_mix, Mix::default());
    assert!(!settings.ambient_playing);
}

#[test]
fn a_file_that_already_has_a_mix_is_left_alone_without_the_old_field() {
    let settings = loaded(
        r#"{"ambientMix":{"cafe":{"on":true,"volume":0.4,"variant":"cafe-tokyo"}},"ambientSound":"rain",
            "ambientPlaying":false}"#,
    );
    assert!(settings.ambient_mix[Channel::Cafe].on);
    assert!(!settings.ambient_mix[Channel::Rain].on);
    assert!(!settings.ambient_playing);
    assert!(!settings.to_json().contains("ambientSound"));
}

#[test]
fn a_damaged_mix_and_saved_mixes_are_normalized() {
    let mut settings = Settings::default();
    let rejected = load(
        &mut settings,
        r#"{"ambientMix":{"rain":{"on":true,"volume":9,"variant":"cafe-tokyo"}},
            "ambientMixes":[{"id":"x","name":"","channels":{}},
              {"id":"y","name":"Ok","channels":{"noise":{"volume":0.2,"variant":"pinknoise"}}}]}"#,
    );
    let rain = ChannelState { on: true, volume: 1.0, variant: Variant::RainCountryside };
    assert_eq!(settings.ambient_mix[Channel::Rain], rain);
    let names: Vec<&Text> = settings.ambient_mixes.iter().map(|m| &m.name).collect();
    assert_eq!(names, [&Text::Utf8("Ok".into())]);
    assert_eq!(rejected, [Rejected { field: "ambientMixes".into(), kept: false }]);
}

#[test]
fn removed_typing_sounds_are_replaced_by_a_recorded_pack() {
    for retired in ["typewriter", "mechanical", "click"] {
        let settings = loaded(&format!(r#"{{"typingSound":"{retired}"}}"#));
        assert_eq!(settings.typing_sound, TypingSound::CherryMx);
    }
}

#[test]
fn a_topre_user_gets_the_other_tactile_switch() {
    assert_eq!(loaded(r#"{"typingSound":"topre"}"#).typing_sound, TypingSound::CherryMxBrown);
}

#[test]
fn a_chosen_pack_and_silence_are_kept() {
    assert_eq!(loaded(r#"{"typingSound":"cherrymx"}"#).typing_sound, TypingSound::CherryMx);
    assert_eq!(loaded(r#"{"typingSound":"cherry-mx-brown"}"#).typing_sound, TypingSound::CherryMxBrown);
    assert_eq!(loaded(r#"{"typingSound":"none"}"#).typing_sound, TypingSound::None);
}

fn with_user_data() -> Settings {
    loaded(
        r#"{"syncFolder":"","syncFolderMigrated":true,"fontSize":16,"pinnedFiles":["/local/pinned.md"],
            "recentFiles":[{"name":"recent.md","path":"/local/recent.md","folderPath":"/local",
                            "lastOpened":"2026-08-02T00:00:00.000Z"}]}"#,
    )
}

#[test]
fn an_import_ignores_the_retired_cloud_folder() {
    let mut settings = with_user_data();
    settings.import(&object(r#"{"syncFolder":"/Dropbox/Lettera","fontSize":20}"#), &mut ids());
    assert_eq!(settings.sync_folder, "");
    assert!(settings.sync_folder_migrated);
    assert_eq!(settings.font_size, 20.0);
}

#[test]
fn an_import_keeps_the_migrated_flag_even_when_it_clears_it() {
    let mut settings = with_user_data();
    settings.import(&object(r#"{"syncFolder":"/Dropbox/Lettera","syncFolderMigrated":false}"#), &mut ids());
    assert!(settings.sync_folder_migrated);
}

#[test]
fn an_import_keeps_recent_and_pinned_files() {
    let mut settings = with_user_data();
    let before = settings.clone();
    settings.import(&object(r#"{"recentFiles":[{"path":"/imported/other.md"}],"pinnedFiles":[]}"#), &mut ids());
    assert_eq!(settings.recent_files, before.recent_files);
    assert_eq!(settings.pinned_files, ["/local/pinned.md"]);
}

#[test]
fn an_import_does_not_take_the_vault_of_another_computer() {
    let mut settings = loaded(r#"{"vaultFolder":"/qui","configLocation":"vault","syncPromptDismissed":true}"#);
    let other = r#"{"vaultFolder":"C:\\Altrove","configLocation":"app","syncPromptDismissed":false,"fontSize":21}"#;
    assert_eq!(settings.import(&object(other), &mut ids()), []);
    assert_eq!((settings.vault_folder.as_str(), settings.config_location), ("/qui", ConfigLocation::Vault));
    assert!(settings.sync_prompt_dismissed);
    assert_eq!(settings.font_size, 21.0);
}

#[test]
fn an_old_imported_file_is_migrated() {
    let mut settings = Settings::default();
    let rejected = settings.import(
        &object(r#"{"typingSound":"topre","ambientSound":"rain","themeSchedule":{"enabled":true}}"#),
        &mut ids(),
    );
    assert_eq!(rejected, []);
    assert_eq!(settings.typing_sound, TypingSound::CherryMxBrown);
    assert!(settings.ambient_mix[Channel::Rain].on);
    assert!(settings.theme_schedule.enabled);
    assert_eq!(settings.theme_schedule.dark_from, "20:00");
}

#[test]
fn reset_keeps_recent_and_pinned_files_and_the_vault() {
    let mut settings = with_user_data();
    let vault = r#"{"x":1,"vaultFolder":"/qui","configLocation":"vault","syncPromptDismissed":true}"#;
    settings.apply(&object(vault), &mut ids());
    let before = settings.clone();
    settings.reset();
    let expected = Settings {
        recent_files: before.recent_files,
        pinned_files: before.pinned_files,
        vault_folder: "/qui".to_string(),
        config_location: ConfigLocation::Vault,
        sync_folder_migrated: true,
        sync_prompt_dismissed: true,
        ..Settings::default()
    };
    assert_eq!(settings, expected);
}

#[test]
fn a_file_from_the_old_tour_still_opens_the_welcome_window_once() {
    let settings = loaded(r#"{"themeMode":"dark","recentFiles":[],"onboardingSeen":true}"#);
    assert!(!settings.welcome_seen);
    assert_eq!(settings.theme_mode, ThemeMode::Dark);
    assert!(!settings.to_json().contains("onboardingSeen"));
}

#[test]
fn the_vault_path_and_the_config_location_are_kept() {
    let settings = loaded(r#"{"vaultFolder":"/home/m/Scrittura","configLocation":"vault"}"#);
    assert_eq!(settings.vault_folder, "/home/m/Scrittura");
    assert_eq!(settings.config_location, ConfigLocation::Vault);
    assert!(settings.to_json().contains("\"vaultFolder\": \"/home/m/Scrittura\""));
}

#[test]
fn installed_fonts_and_a_missing_version_in_what_is_new() {
    let settings = loaded(r#"{"fontFamily":"os:Garamond Premier","lastSeenVersion":null}"#);
    assert_eq!(settings.font_family, FontFamily::Os("Garamond Premier".into()));
    assert!(settings.to_json().contains("\"fontFamily\": \"os:Garamond Premier\""));
}

#[test]
fn an_old_file_goes_from_0_to_1_once_and_a_second_reading_changes_nothing() {
    let files = [
        r#"{}"#,
        r#"{"ambientSound":"forest","typingSound":"click","onboardingSeen":true}"#,
        r#"{"version":"1","ambientSound":"rain","ambientPlaying":false}"#,
        r#"{"version":0,"ambientMixes":[{"name":"  Sera ","channels":{"rain":{"variant":"rain-courtyard"}}}]}"#,
    ];
    for file in files {
        let (migrated, from) = migrate(object(file));
        assert_eq!(from, 0, "{file}");
        let mut settings = Settings::default();
        settings.apply(&migrated, &mut ids());
        let written = settings.to_json();

        let again = object(&written);
        let (unchanged, from) = migrate(again.clone());
        assert_eq!((from, &unchanged), (1, &again), "{file}");
        let mut second = Settings::default();
        assert_eq!(second.apply(&unchanged, &mut ids()), [], "{file}");
        assert_eq!(second.to_json(), written, "{file}");
    }
}

#[test]
fn a_newer_version_is_not_migrated() {
    let newer = object(r#"{"version":2,"ambientSound":"rain"}"#);
    assert_eq!(migrate(newer.clone()), (newer, 2));
}

#[test]
fn the_shared_file_has_no_say_on_what_belongs_to_the_machine() {
    let machine = object(r#"{"vaultFolder":"/qui","configLocation":"vault","fontSize":20,"language":"en"}"#);
    let config = object(r#"{"vaultFolder":"/altrove","configLocation":"app","fontSize":22,"editorZoom":"x"}"#);
    let (settings, rejected) = Settings::load(Some(&machine), Some(&config), &mut ids());
    assert_eq!(settings.vault_folder, "/qui");
    assert_eq!(settings.config_location, ConfigLocation::Vault);
    assert_eq!((settings.font_size, settings.language.as_str()), (22.0, "en"));
    assert_eq!(rejected, [kept("editorZoom")]);
    assert_eq!(Settings::load(None, None, &mut ids()), (Settings::default(), vec![]));
}

#[test]
fn a_wrong_field_does_not_touch_the_others() {
    let mut settings = loaded(r#"{"vaultFolder":"/v","fontSize":20,"themeMode":"dark"}"#);
    let rejected = load(
        &mut settings,
        r#"{"fontSize":"22","themeMode":"rosa","spellcheck":false,"recentFiles":{},"editorZoom":1e400,
            "themeSchedule":{"enabled":"si","darkFrom":"21:00"},"ambientMixes":7,"ambientMix":[],
            "vaultFolder":"\ud800","pinnedFiles":["/a",3]}"#,
    );
    assert_eq!(settings.font_size, 20.0);
    assert_eq!(settings.theme_mode, ThemeMode::Dark);
    assert_eq!(settings.vault_folder, "/v");
    assert_eq!(settings.editor_zoom, 1.0);
    assert!(!settings.spellcheck);
    assert_eq!(settings.theme_schedule.dark_from, "21:00");
    assert_eq!(settings.pinned_files, ["/a"]);
    let expected = [
        kept("fontSize"),
        kept("themeMode"),
        kept("recentFiles"),
        kept("editorZoom"),
        kept("themeSchedule.enabled"),
        kept("ambientMixes"),
        kept("ambientMix"),
        kept("vaultFolder"),
        Rejected { field: "pinnedFiles".into(), kept: false },
    ];
    assert_eq!(rejected, expected);
}

#[test]
fn any_finite_number_is_taken() {
    let settings = loaded(r#"{"fontSize":-3.5,"recentFilesLimit":1e9}"#);
    assert_eq!((settings.font_size, settings.recent_files_limit), (-3.5, 1e9));
}

#[test]
fn unknown_keys_are_kept_at_every_level() {
    let text = r#"{"futuro":{"a":[1,{"b":"\udfff"}]},"themeSchedule":{"enabled":true,"nuovo":1},
                   "recentFiles":[{"path":"/a","colore":"blu"}]}"#;
    let mut settings = loaded(text);
    assert_eq!(load(&mut settings, r#"{"altro":2}"#), []);
    let written = object(&settings.to_json());
    assert_eq!(written.get("futuro"), object(text).get("futuro"));
    assert_eq!(written.get("altro"), Some(&Json::Number(2.0)));
    assert_eq!(written.get("themeSchedule").and_then(|s| s.get("nuovo")), Some(&Json::Number(1.0)));
    assert!(settings.to_json().contains("\"colore\": \"blu\""));
}

#[test]
fn the_written_file_has_every_field_and_the_version() {
    let written = object(&Settings::default().to_json());
    for field in Settings::FIELDS {
        assert!(written.get(field).is_some(), "{field}");
    }
    assert_eq!(written.get("version"), Some(&Json::Number(1.0)));
    assert_eq!(written.iter().count(), Settings::FIELDS.len() + 1);
}

#[test]
fn a_file_changes_only_what_it_has() {
    let mut settings = Settings::default();
    let spacing = |s: &Settings| [s.heading_spacing, s.paragraph_spacing, s.list_spacing, s.list_item_spacing];
    assert_eq!(spacing(&settings), [Spacing::Normal; 4]);
    assert!(settings.markdown_preview_scroll_sync && !settings.welcome_seen);

    settings.welcome_seen = true;
    load(&mut settings, r#"{"paragraphSpacing": "airy", "listItemSpacing": "compact"}"#);
    assert_eq!(spacing(&settings), [Spacing::Normal, Spacing::Airy, Spacing::Normal, Spacing::Compact]);
    // A file from before the field existed does not open the welcome window again.
    assert!(settings.markdown_preview_scroll_sync && settings.welcome_seen);
    load(&mut settings, r#"{"markdownPreviewScrollSync": false, "welcomeSeen": false}"#);
    assert!(!settings.markdown_preview_scroll_sync && !settings.welcome_seen);
}
