//! Where the configuration lives, and how it moves when the user changes their mind: the port of
//! `src/lib/config-location.ts`.

use crate::{without, Object};

/// The vault's own folder, where vault-bound configuration lives.
pub const VAULT_CONFIG_DIR: &str = ".lettera";

/// Reserved key prefix for configuration that belongs to the app, not a vault.
const APP_CONFIG_KEY_PREFIX: &str = ".lettera-config";

/// Settings that describe this machine and must never arrive from elsewhere.
pub const MACHINE_LOCAL_KEYS: [&str; 5] =
    ["vaultFolder", "configLocation", "syncFolder", "syncFolderMigrated", "syncPromptDismissed"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ConfigLocation {
    #[default]
    App,
    Vault,
}

impl ConfigLocation {
    pub fn as_str(self) -> &'static str {
        match self {
            ConfigLocation::App => "app",
            ConfigLocation::Vault => "vault",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [ConfigLocation::App, ConfigLocation::Vault].into_iter().find(|l| l.as_str() == name)
    }
}

/// The configuration files the switch governs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFile {
    Settings,
    Keybindings,
    Snippets,
    CardPresets,
    WritingStats,
}

impl ConfigFile {
    /// In load order.
    pub const ALL: [ConfigFile; 5] =
        [ConfigFile::Settings, ConfigFile::Keybindings, ConfigFile::Snippets, ConfigFile::CardPresets, ConfigFile::WritingStats];

    pub fn name(self) -> &'static str {
        match self {
            ConfigFile::Settings => "settings.json",
            ConfigFile::Keybindings => "keybindings.json",
            ConfigFile::Snippets => "snippets.json",
            ConfigFile::CardPresets => "card-presets.json",
            ConfigFile::WritingStats => "writing-stats.json",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// A settings payload read from elsewhere, without the machine-local keys.
pub fn strip_machine_local(settings: &Object) -> Object {
    without(settings, |k| MACHINE_LOCAL_KEYS.contains(&k))
}

/// Paths of this machine that its own files do have, and that another device must neither get nor give: with them it
/// would lose where its backups go.
const NOT_SHARED: [&str; 3] = ["backupFolder", "recentFiles", "pinnedFiles"];

/// The settings that travel between the devices.
pub fn shared_settings(settings: &Object) -> Object {
    without(&strip_machine_local(settings), |k| NOT_SHARED.contains(&k))
}

/// The location in force: the vault mode without a vault falls back to the app folder.
pub fn effective(location: ConfigLocation, vault_folder: &str) -> ConfigLocation {
    if location == ConfigLocation::Vault && !vault_folder.is_empty() {
        ConfigLocation::Vault
    } else {
        ConfigLocation::App
    }
}

fn separator(path: &str) -> char {
    if path.contains('\\') {
        '\\'
    } else {
        '/'
    }
}

/// The directory the configuration files are read from and written to.
pub fn config_dir(location: ConfigLocation, app_config_dir: &str, vault_folder: &str) -> String {
    if effective(location, vault_folder) == ConfigLocation::App {
        return app_config_dir.to_owned();
    }
    let trimmed = match vault_folder.trim_end_matches(['/', '\\']) {
        "" => vault_folder,
        trimmed => trimmed,
    };
    format!("{trimmed}{}{VAULT_CONFIG_DIR}", separator(vault_folder))
}

/// The key a configuration file travels under.
pub fn sync_key(location: ConfigLocation, file: ConfigFile) -> String {
    let prefix = match location {
        ConfigLocation::Vault => VAULT_CONFIG_DIR,
        ConfigLocation::App => APP_CONFIG_KEY_PREFIX,
    };
    format!("{prefix}/{}", file.name())
}

/// Which file a key is and which sede it belongs to; `None` for anything that is not configuration.
pub fn parse_key(key: &str) -> Option<(ConfigFile, ConfigLocation)> {
    [(APP_CONFIG_KEY_PREFIX, ConfigLocation::App), (VAULT_CONFIG_DIR, ConfigLocation::Vault)]
        .into_iter()
        .find_map(|(prefix, location)| {
            let name = key.strip_prefix(prefix)?.strip_prefix('/')?;
            Some((ConfigFile::from_name(name)?, location))
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigMove {
    pub file: ConfigFile,
    pub source: String,
    pub destination: String,
}

/// What has to be copied when the switch changes; empty when both sedi are the same folder.
pub fn migration_plan(
    from: ConfigLocation,
    to: ConfigLocation,
    app_config_dir: &str,
    vault_folder: &str,
) -> Vec<ConfigMove> {
    let source = config_dir(from, app_config_dir, vault_folder);
    let destination = config_dir(to, app_config_dir, vault_folder);
    if source == destination {
        return Vec::new();
    }
    let join = |dir: &str, file: ConfigFile| format!("{dir}{}{}", separator(dir), file.name());
    ConfigFile::ALL
        .into_iter()
        .map(|file| ConfigMove { file, source: join(&source, file), destination: join(&destination, file) })
        .collect()
}
