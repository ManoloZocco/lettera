//! What all the windows share: the settings, and the words in the language of the user.

use std::path::{Path, PathBuf};

use gpui::Global;
use lettera_config::{Json, Names, Object, file::{self, Opened}, location, settings::Settings};

use crate::texts::Texts;

pub struct Environment {
    /// The folder of the app, with the session in it.
    pub config_dir: PathBuf,
    pub settings: Settings,
    pub texts: Texts,
}

impl Global for Environment {}

fn read(folder: &Path, name: &str) -> Option<Object> {
    let text = std::fs::read_to_string(folder.join(name)).ok();
    match file::open(name, text.as_deref(), &mut Names::default()) {
        Opened::Read { object, .. } | Opened::Newer { object, .. } => Some(object),
        Opened::Missing | Opened::Unreadable { .. } => None,
    }
}

impl Environment {
    pub fn new(config_dir: PathBuf, settings: Settings) -> Self {
        let texts = Texts::new(&settings.language);
        Self { config_dir, settings, texts }
    }

    /// Reads the settings. What cannot be read is as if it were not there, and stays where it is.
    pub fn load(config_dir: PathBuf) -> Self {
        let machine = read(&config_dir, "lettera-settings.json");
        let vault = machine.as_ref().and_then(|m| match m.get("vaultFolder") {
            Some(Json::String(vault)) => Some(vault.lossy().into_owned()),
            _ => None,
        });
        let mut ids = 0;
        let mut new_id = || {
            ids += 1;
            format!("mix-{ids}")
        };
        let (first, _) = Settings::load(machine.as_ref(), None, &mut new_id);
        let folder = location::config_dir(
            first.config_location,
            &config_dir.to_string_lossy(),
            vault.as_deref().unwrap_or_default(),
        );
        let config = read(Path::new(&folder), "settings.json");
        let (settings, _) = Settings::load(machine.as_ref(), config.as_ref(), &mut new_id);
        Self::new(config_dir, settings)
    }
}
