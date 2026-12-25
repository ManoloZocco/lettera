//! The cases of `src/lib/config-location.test.ts`.

#![allow(clippy::unwrap_used)]

use lettera_config::json::{parse, Json};
use lettera_config::location::*;
use lettera_config::Object;

const APP: &str = "/home/m/.config/lettera";
const VAULT: &str = "/home/m/Scrittura";

fn object(text: &str) -> Object {
    match parse(text).unwrap() {
        Json::Object(o) => o,
        other => panic!("not an object: {other:?}"),
    }
}

#[test]
fn keeps_the_app_folder_when_that_is_the_choice() {
    assert_eq!(effective(ConfigLocation::App, VAULT), ConfigLocation::App);
}

#[test]
fn uses_the_vault_when_there_is_one() {
    assert_eq!(effective(ConfigLocation::Vault, VAULT), ConfigLocation::Vault);
}

#[test]
fn falls_back_to_the_app_folder_when_the_vault_mode_has_no_vault() {
    assert_eq!(effective(ConfigLocation::Vault, ""), ConfigLocation::App);
}

#[test]
fn points_at_letteras_own_folder_in_app_mode() {
    assert_eq!(config_dir(ConfigLocation::App, APP, VAULT), APP);
}

#[test]
fn points_inside_the_vault_in_vault_mode() {
    assert_eq!(config_dir(ConfigLocation::Vault, APP, VAULT), "/home/m/Scrittura/.lettera");
}

#[test]
fn drops_a_trailing_separator_on_the_vault() {
    assert_eq!(config_dir(ConfigLocation::Vault, APP, "/home/m/Scrittura/"), "/home/m/Scrittura/.lettera");
}

#[test]
fn follows_windows_separators() {
    let dir = config_dir(ConfigLocation::Vault, "C:\\Users\\m\\AppData\\lettera", "C:\\Users\\m\\Vault");
    assert_eq!(dir, "C:\\Users\\m\\Vault\\.lettera");
}

#[test]
fn stays_in_the_app_folder_when_the_vault_mode_has_no_vault() {
    assert_eq!(config_dir(ConfigLocation::Vault, APP, ""), APP);
}

#[test]
fn gives_app_config_a_namespace_of_its_own() {
    assert_eq!(sync_key(ConfigLocation::App, ConfigFile::Settings), ".lettera-config/settings.json");
}

#[test]
fn gives_vault_config_an_ordinary_vault_path() {
    assert_eq!(sync_key(ConfigLocation::Vault, ConfigFile::Snippets), ".lettera/snippets.json");
}

#[test]
fn reads_back_both_sedi() {
    assert_eq!(parse_key(".lettera-config/settings.json"), Some((ConfigFile::Settings, ConfigLocation::App)));
    assert_eq!(parse_key(".lettera/keybindings.json"), Some((ConfigFile::Keybindings, ConfigLocation::Vault)));
}

#[test]
fn ignores_anything_that_is_not_one_of_the_configuration_files() {
    assert_eq!(parse_key("capitoli/uno.md"), None);
    assert_eq!(parse_key(".lettera/history/uno.md/1.md"), None);
    assert_eq!(parse_key(".lettera-config/segreti.json"), None);
}

#[test]
fn moves_every_configuration_file_to_the_new_home() {
    let plan = migration_plan(ConfigLocation::App, ConfigLocation::Vault, APP, VAULT);
    assert_eq!(plan.len(), 5);
    assert_eq!(plan[0].file, ConfigFile::Settings);
    assert_eq!(plan[0].source, "/home/m/.config/lettera/settings.json");
    assert_eq!(plan[0].destination, "/home/m/Scrittura/.lettera/settings.json");
    assert_eq!(plan[4].destination, "/home/m/Scrittura/.lettera/writing-stats.json");
}

#[test]
fn moves_them_back_the_other_way_too() {
    let plan = migration_plan(ConfigLocation::Vault, ConfigLocation::App, APP, VAULT);
    assert_eq!(plan[0].source, "/home/m/Scrittura/.lettera/settings.json");
    assert_eq!(plan[0].destination, "/home/m/.config/lettera/settings.json");
}

#[test]
fn has_nothing_to_do_when_both_sedi_are_the_same_folder() {
    assert!(migration_plan(ConfigLocation::App, ConfigLocation::Vault, APP, "").is_empty());
    assert!(migration_plan(ConfigLocation::App, ConfigLocation::App, APP, VAULT).is_empty());
}

#[test]
fn drops_what_describes_this_machine_and_keeps_the_rest() {
    let incoming = object(
        r#"{"theme":"dark","vaultFolder":"/altro/dispositivo/Scrittura","configLocation":"vault",
            "syncFolder":"/Dropbox/lettera","syncFolderMigrated":true,"syncPromptDismissed":true}"#,
    );
    assert_eq!(strip_machine_local(&incoming), object(r#"{"theme":"dark"}"#));
}

#[test]
fn leaves_the_original_untouched() {
    let incoming = object(r#"{"theme":"dark","vaultFolder":"/altrove"}"#);
    strip_machine_local(&incoming);
    assert_eq!(incoming.get("vaultFolder"), Some(&Json::string("/altrove")));
}

#[test]
fn the_paths_of_a_machine_do_not_travel() {
    let settings = object(r#"{"theme":"dark","vaultFolder":"/v","backupFolder":"","recentFiles":[],"pinnedFiles":[]}"#);
    assert_eq!(lettera_config::location::shared_settings(&settings), object(r#"{"theme":"dark"}"#));
}
