use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use lettera_disk::atomic_write;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme_mode: String,
    pub skip_start_screen: bool,
    pub recent_files: Vec<RecentFile>,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default = "default_editor_zoom")]
    pub editor_zoom: f32,
    #[serde(default = "default_spellcheck")]
    pub spellcheck: bool,

    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_line_height")]
    pub line_height: String,
    #[serde(default = "default_editor_width")]
    pub editor_width: String,
    #[serde(default = "default_paragraph_indent")]
    pub paragraph_indent: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_smart_typography")]
    pub smart_typography: bool,
    #[serde(default = "default_auto_close_brackets")]
    pub auto_close_brackets: bool,
    #[serde(default = "default_daily_word_goal")]
    pub daily_word_goal: u32,
    #[serde(default = "default_auto_save_interval")]
    pub auto_save_interval: u32,
    #[serde(default = "default_restore_session")]
    pub restore_session: bool,
    #[serde(default = "default_backup_folder")]
    pub backup_folder: String,
    #[serde(default = "default_backup_interval")]
    pub backup_interval: u32,
    #[serde(default = "default_sync_folder")]
    pub sync_folder: String,
    /// The vault folder, empty when there is none.
    ///
    /// This file is the machine-local one, and it has to carry the vault path
    /// even when the rest of the configuration lives inside the vault: without
    /// it, finding the settings would mean already knowing where they are.
    #[serde(default = "default_vault_folder")]
    pub vault_folder: String,
    /// Where the configuration lives: "app" or "vault". Machine-local.
    #[serde(default = "default_config_location")]
    pub config_location: String,
    /// `true` once the start screen's suggestion to pick a vault is dismissed. Machine-local, so this file is
    /// the only one that can carry it.
    #[serde(default)]
    pub sync_prompt_dismissed: bool,
    #[serde(default = "default_language")]
    pub language: String,

    #[serde(default = "default_update_channel")]
    pub update_channel: String,

    #[serde(default = "default_last_seen_version")]
    pub last_seen_version: Option<String>,

    /// `true` once the user has finished or skipped the Welcome window.
    ///
    /// Deliberately has no legacy migration: settings files written before
    /// the Welcome window existed simply lack the key, so it defaults to
    /// `false` and the window opens once on the first launch after the
    /// upgrade — for new and existing installs alike. Its predecessor
    /// `onboardingSeen` (the old tour) is left behind on purpose; serde
    /// ignores it on read and drops it on the next save.
    #[serde(default = "default_welcome_seen")]
    pub welcome_seen: bool,

    // Export defaults
    #[serde(default = "default_export_pdf_margins")]
    pub export_pdf_margins: String,
    #[serde(default = "default_export_pdf_font_size_pt")]
    pub export_pdf_font_size_pt: u32,
    #[serde(default = "default_export_pdf_line_spacing")]
    pub export_pdf_line_spacing: String,
    #[serde(default = "default_export_docx_style")]
    pub export_docx_style: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub name: String,
    pub path: String,
    pub folder_path: String,
    pub last_opened: String,
}

fn default_font_size() -> u32 { 18 }
fn default_editor_zoom() -> f32 { 1.0 }
fn default_spellcheck() -> bool { true }
fn default_font_family() -> String { "Literata".to_string() }
fn default_line_height() -> String { "normal".to_string() }
fn default_editor_width() -> String { "normal".to_string() }
fn default_paragraph_indent() -> String { "none".to_string() }
fn default_accent_color() -> String { "blue".to_string() }
fn default_smart_typography() -> bool { true }
fn default_auto_close_brackets() -> bool { false }
fn default_daily_word_goal() -> u32 { 0 }
fn default_auto_save_interval() -> u32 { 2000 }
fn default_restore_session() -> bool { true }
fn default_backup_folder() -> String { String::new() }
fn default_backup_interval() -> u32 { 300000 }
fn default_sync_folder() -> String { String::new() }
fn default_vault_folder() -> String { String::new() }
fn default_config_location() -> String { "app".to_string() }
fn default_language() -> String { "it".to_string() }
fn default_update_channel() -> String { "stable".to_string() }
fn default_last_seen_version() -> Option<String> { None }
fn default_welcome_seen() -> bool { false }

fn default_export_pdf_margins() -> String { "normal".to_string() }
fn default_export_pdf_font_size_pt() -> u32 { 11 }
fn default_export_pdf_line_spacing() -> String { "onePointFive".to_string() }
fn default_export_docx_style() -> String { "classic".to_string() }

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_mode: "auto".to_string(),
            skip_start_screen: false,
            recent_files: Vec::new(),
            font_size: default_font_size(),
            editor_zoom: default_editor_zoom(),
            spellcheck: default_spellcheck(),

            font_family: default_font_family(),
            line_height: default_line_height(),
            editor_width: default_editor_width(),
            paragraph_indent: default_paragraph_indent(),
            accent_color: default_accent_color(),
            smart_typography: default_smart_typography(),
            auto_close_brackets: default_auto_close_brackets(),
            daily_word_goal: default_daily_word_goal(),
            auto_save_interval: default_auto_save_interval(),
            restore_session: default_restore_session(),
            backup_folder: default_backup_folder(),
            backup_interval: default_backup_interval(),
            sync_folder: default_sync_folder(),
            vault_folder: default_vault_folder(),
            config_location: default_config_location(),
            sync_prompt_dismissed: false,
            language: default_language(),
            update_channel: default_update_channel(),
            last_seen_version: default_last_seen_version(),
            welcome_seen: default_welcome_seen(),

            export_pdf_margins: default_export_pdf_margins(),
            export_pdf_font_size_pt: default_export_pdf_font_size_pt(),
            export_pdf_line_spacing: default_export_pdf_line_spacing(),
            export_docx_style: default_export_docx_style(),
        }
    }
}

/// Returns the app config directory, creating it if needed.
fn app_config_dir() -> PathBuf {
    let config_dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let app_dir = config_dir.join("lettera");
    if !app_dir.exists() {
        let _ = fs::create_dir_all(&app_dir);
    }
    app_dir
}

fn settings_path() -> PathBuf {
    app_config_dir().join("lettera-settings.json")
}

#[tauri::command]
pub fn load_settings() -> Result<AppSettings, String> {
    load_from(&settings_path())
}

fn load_from(path: &Path) -> Result<AppSettings, String> {
    if !path.exists() {
        let defaults = AppSettings::default();
        // Create the file with defaults
        let _ = save_to(path, &defaults);
        return Ok(defaults);
    }

    let content = fs::read(path).map_err(|e| format!("Failed to read settings: {}", e))?;
    match serde_json::from_slice(&content) {
        Ok(serde_json::Value::Object(fields)) => Ok(from_fields(fields)),
        _ => {
            // Never written over: it may be the only place that says where the vault is.
            log::warn!("Settings file corrupt, using defaults");
            set_aside(path);
            Ok(AppSettings::default())
        }
    }
}

/// The settings with every field that can be read. One with an unexpected value takes its default and leaves the
/// others alone: losing them all would also lose the vault path.
fn from_fields(fields: serde_json::Map<String, serde_json::Value>) -> AppSettings {
    let mut settings = AppSettings::default();
    for (name, value) in fields {
        let Ok(mut candidate) = serde_json::to_value(&settings) else { continue };
        candidate[&name] = value;
        match serde_json::from_value(candidate) {
            Ok(read) => settings = read,
            Err(e) => log::warn!("Settings field {} ignored: {}", name, e),
        }
    }
    settings
}

/// Renames a file that cannot be read to the first free of `lettera-settings.broken.json`, `….broken_1.json`… (the
/// names of `lettera_config::file`); copies it if it cannot be renamed, since the next save writes over it.
fn set_aside(path: &Path) {
    let free = (0..100)
        .map(|n| match n {
            0 => path.with_extension("broken.json"),
            n => path.with_extension(format!("broken_{n}.json")),
        })
        .find(|name| !name.exists());
    if let Some(Err(e)) = free.map(|name| fs::rename(path, &name).or_else(|_| fs::copy(path, &name).map(|_| ()))) {
        log::warn!("Could not set the corrupt settings file aside: {}", e);
    }
}

#[tauri::command]
pub fn save_settings(settings: AppSettings) -> Result<(), String> {
    save_to(&settings_path(), &settings)
}

/// Replaces the file in one step: interrupted halfway, a plain write would leave it cut short.
fn save_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {}", e))?;
    // Where a link leads, or the rename would replace the link.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    atomic_write(&target, json.as_bytes()).map_err(|e| format!("Failed to write settings: {}", e))
}

#[tauri::command]
pub fn get_config_dir() -> Result<String, String> {
    app_config_dir().to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Config dir path is not valid UTF-8".to_string())
}

/// What the app in Rust looks for in this folder when it takes the place of this one.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForNextApp {
    SyncTicket,
    DeviceId,
}

/// Leaves on the disk what only the WebView has; without a value, takes it away.
#[tauri::command]
pub fn leave_for_next_app(name: ForNextApp, value: Option<String>) -> Result<(), String> {
    leave_in(&app_config_dir(), name, value.as_deref()).map_err(|e| e.to_string())
}

fn leave_in(folder: &Path, name: ForNextApp, value: Option<&str>) -> std::io::Result<()> {
    let path = folder.join(match name {
        ForNextApp::SyncTicket => "sync-ticket",
        ForNextApp::DeviceId => "device-id",
    });
    let Some(value) = value else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if fs::read(&path).is_ok_and(|old| old == value.as_bytes()) {
        return Ok(());
    }
    // Who has the ticket can enter the space: only the user can read it.
    let mut options = fs::File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, value.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_the_ticket_for_the_next_app_and_takes_it_away() {
        let folder = tempfile::tempdir().unwrap();
        let ticket = folder.path().join("sync-ticket");
        for value in ["uno", "due", "due"] {
            leave_in(folder.path(), ForNextApp::SyncTicket, Some(value)).unwrap();
            assert_eq!(fs::read_to_string(&ticket).unwrap(), value);
        }
        #[cfg(unix)]
        {
            let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&ticket).unwrap().permissions());
            assert_eq!(mode & 0o777, 0o600);
        }
        leave_in(folder.path(), ForNextApp::DeviceId, Some("qui")).unwrap();
        for _ in 0..2 {
            leave_in(folder.path(), ForNextApp::SyncTicket, None).unwrap();
            assert!(!ticket.exists() && folder.path().join("device-id").exists());
        }
    }

    #[test]
    fn deserializes_legacy_settings_without_welcome_fields() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": []
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.editor_zoom, 1.0);
        assert_eq!(settings.last_seen_version, None);
        assert!(!settings.welcome_seen);
    }

    #[test]
    fn upgrading_from_the_old_tour_still_opens_the_welcome_window_once() {
        // A settings file from a version that shipped the onboarding tour:
        // the user dismissed it, so `onboardingSeen` is true. That says
        // nothing about the Welcome window, which must still open once.
        let json = r#"{
            "themeMode": "dark",
            "skipStartScreen": false,
            "recentFiles": [],
            "onboardingSeen": true
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert!(!settings.welcome_seen);
        // Settings the user had already chosen survive the upgrade untouched.
        assert_eq!(settings.theme_mode, "dark");
    }

    #[test]
    fn keeps_the_welcome_window_closed_once_it_has_been_seen() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": [],
            "welcomeSeen": true
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert!(settings.welcome_seen);
    }

    /// The bootstrap file is where the vault path has to survive, or a vault
    /// holding the configuration could never be found again.
    #[test]
    fn keeps_the_vault_path_and_the_config_location() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": [],
            "vaultFolder": "/home/m/Scrittura",
            "configLocation": "vault"
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.vault_folder, "/home/m/Scrittura");
        assert_eq!(settings.config_location, "vault");

        let written = serde_json::to_string(&settings).unwrap();
        assert!(written.contains("\"vaultFolder\":\"/home/m/Scrittura\""));
        assert!(written.contains("\"configLocation\":\"vault\""));
    }

    #[test]
    fn defaults_to_no_vault_and_app_config() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": []
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.vault_folder, "");
        assert_eq!(settings.config_location, "app");
    }

    #[test]
    fn deserializes_settings_with_update_channel() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": [],
            "updateChannel": "dev"
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.update_channel, "dev");
    }

    #[test]
    fn deserializes_settings_default_update_channel() {
        let json = r#"{
            "themeMode": "auto",
            "skipStartScreen": false,
            "recentFiles": []
        }"#;

        let settings: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.update_channel, "stable");
    }

    #[test]
    fn serializes_welcome_fields() {
        let settings = AppSettings {
            welcome_seen: true,
            last_seen_version: Some("1.2.3".to_string()),
            ..AppSettings::default()
        };

        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"welcomeSeen\":true"));
        assert!(json.contains("\"lastSeenVersion\":\"1.2.3\""));
        // The retired key is not written back out.
        assert!(!json.contains("onboardingSeen"));
    }

    #[test]
    fn serializes_editor_zoom_field() {
        let settings = AppSettings {
            editor_zoom: 1.2,
            ..AppSettings::default()
        };

        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"editorZoom\":1.2"));
    }

    #[test]
    fn a_corrupt_file_is_set_aside_and_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lettera-settings.json");
        let cut = b"{\"themeMode\": \"dark\", \"vaultFolder\": \"/home/m/Scri".as_slice();
        for (content, aside) in [
            (cut, "lettera-settings.broken.json"),
            (b"[]".as_slice(), "lettera-settings.broken_1.json"),
            (b"\xff\xfe".as_slice(), "lettera-settings.broken_2.json"),
            (b"".as_slice(), "lettera-settings.broken_3.json"),
        ] {
            fs::write(&path, content).unwrap();
            assert_eq!(load_from(&path).unwrap().theme_mode, "auto");
            assert!(!path.exists());
            assert_eq!(fs::read(dir.path().join(aside)).unwrap(), content);
        }
        assert_eq!(fs::read(dir.path().join("lettera-settings.broken.json")).unwrap(), cut);
    }

    #[test]
    fn a_field_with_an_unexpected_value_does_not_take_the_others_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lettera-settings.json");
        let content = r#"{
            "fontSize": 17.5,
            "recentFiles": [{ "name": "a.md" }],
            "vaultFolder": "/home/m/Scrittura",
            "configLocation": "vault",
            "language": null,
            "unknown": 1
        }"#;
        fs::write(&path, content).unwrap();

        let settings = load_from(&path).unwrap();
        assert_eq!(settings.vault_folder, "/home/m/Scrittura");
        assert_eq!(settings.config_location, "vault");
        assert_eq!((settings.font_size, settings.language.as_str()), (18, "it"));
        assert!(settings.recent_files.is_empty());
        // Reading does not write.
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }

    #[test]
    fn a_missing_file_is_created_and_what_is_saved_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lettera-settings.json");
        assert_eq!(load_from(&path).unwrap().vault_folder, "");
        assert!(path.exists());

        let settings =
            AppSettings { vault_folder: "/v".to_string(), sync_prompt_dismissed: true, ..AppSettings::default() };
        save_to(&path, &settings).unwrap();
        let read = load_from(&path).unwrap();
        assert_eq!((read.vault_folder.as_str(), read.sync_prompt_dismissed), ("/v", true));
        assert!(fs::read_to_string(&path).unwrap().contains("\"syncPromptDismissed\": true"));
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
