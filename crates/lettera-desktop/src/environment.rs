//! What all the windows share: the settings, and the words in the language of the user.

use std::path::{Path, PathBuf};

use gpui::Global;
use lettera_config::{Json, Names, Object, file::{self, Opened}, location, settings::Settings};

use crate::texts::Texts;

/// The settings of this computer.
pub const MACHINE: &str = "lettera-settings.json";

pub struct Environment {
    /// The folder of the app, with the session in it.
    pub config_dir: PathBuf,
    pub settings: Settings,
    pub texts: Texts,
    /// The settings changed since they were written.
    changed: bool,
}

impl Global for Environment {}

fn read(folder: &Path, name: &str) -> Option<Object> {
    let text = std::fs::read_to_string(folder.join(name)).ok();
    match file::open(name, text.as_deref(), &mut Names::default()) {
        Opened::Read { object, .. } | Opened::Newer { object, .. } => Some(object),
        Opened::Missing | Opened::Unreadable { .. } => None,
    }
}

fn write(folder: &Path, name: &str, object: Object) -> Result<(), String> {
    let path = folder.join(name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    let mut names = Names::default();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        names.take(&entry.file_name().to_string_lossy());
    }
    match file::open(name, text.as_deref(), &mut names) {
        Opened::Unreadable { .. } | Opened::Newer { .. } => return Err("the file there cannot be read whole".into()),
        Opened::Read { backup: Some(copy), .. } => {
            std::fs::copy(&path, folder.join(copy)).map_err(|error| error.to_string())?;
        }
        Opened::Read { .. } | Opened::Missing => {}
    }
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    lettera_disk::atomic_write(&path, Json::Object(object).to_pretty().as_bytes())
}

impl Environment {
    pub fn new(config_dir: PathBuf, settings: Settings) -> Self {
        let texts = Texts::new(&settings.language);
        Self { config_dir, settings, texts, changed: false }
    }

    /// Changes the settings. [`Environment::save`] writes them.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        self.changed |= self.settings != before;
    }

    /// Writes the settings, if they changed; false if it could not. A file that
    /// this version cannot read whole stays as it is, and one of an older version is copied first. The settings of a vault are of today's app
    /// too: they are not written until this one takes its place.
    pub fn save(&mut self) -> bool {
        if !std::mem::take(&mut self.changed) {
            return true;
        }
        let mut saved = true;
        let settings = self.settings.to_object();
        let mut files = vec![(MACHINE, settings.clone())];
        if location::effective(self.settings.config_location, &self.settings.vault_folder) == location::ConfigLocation::App {
            files.push(("settings.json", location::strip_machine_local(&settings)));
        }
        for (name, object) in files {
            if let Err(error) = write(&self.config_dir, name, object) {
                eprintln!("{name} was not saved: {error}");
                saved = false;
            }
        }
        saved
    }

    /// Reads the settings. What cannot be read is as if it were not there, and stays where it is.
    pub fn load(config_dir: PathBuf) -> Self {
        let machine = read(&config_dir, MACHINE);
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
