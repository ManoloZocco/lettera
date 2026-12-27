//! What all the windows share: the settings, and the words in the language of the user.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;
use gpui::Global;
use lettera_config::{Json, Names, Object, file::{self, Opened, OpenedList}, location::{self, ConfigFile}, presets::{self, Preset}, settings::Settings, snippets::{self, Snippet}};

use crate::abbreviations;
use crate::languages::{self, Language};
use crate::texts::Texts;
use crate::writing;

/// The settings of this computer.
pub const MACHINE: &str = "lettera-settings.json";

pub const SHORTCUTS: &str = "keybindings.json";

pub const SNIPPETS: &str = "snippets.json";

pub const PRESETS: &str = "card-presets.json";

pub struct Environment {
    /// The folder of the app, with the session in it.
    pub config_dir: PathBuf,
    pub settings: Settings,
    pub texts: Texts,
    /// The keys that the user chose: the command and them, as in [`SHORTCUTS`].
    pub shortcuts: Vec<(String, String)>,
    pub snippets: Vec<Snippet>,
    /// The looks of the cards that the user saved.
    pub presets: Vec<Preset>,
    /// The translations of the community that this computer has.
    pub languages: Vec<Language>,
    /// When the user chose the language of the text by hand.
    pub language_chosen: Option<i64>,
    /// The abbreviations that the user gave to the system, and what each stands for.
    pub abbreviations: Arc<[(String, String)]>,
    /// Who sends to the other devices what is written here.
    pub(crate) share: Option<UnboundedSender<(ConfigFile, String)>>,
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

/// The names that are taken in a folder.
fn names_in(folder: &Path) -> Names {
    let mut names = Names::default();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        names.take(&entry.file_name().to_string_lossy());
    }
    names
}

/// Gives a new folder the settings of today's app, that keeps its own. Only the first time: from then on the two are on
/// their own. What a vault has is there for both already.
pub fn take_over(today: &Path, folder: &Path) -> std::io::Result<()> {
    if folder.join(MACHINE).exists() || !today.join(MACHINE).is_file() {
        return Ok(());
    }
    let is_there = |entry: &std::fs::DirEntry| entry.file_type().is_ok_and(|kind| kind.is_file());
    let languages = std::fs::read_dir(today.join(languages::FOLDER)).into_iter().flatten().flatten().filter(is_there);
    let languages = languages.map(|entry| Path::new(languages::FOLDER).join(entry.file_name()));
    let files = [SHORTCUTS, SNIPPETS, PRESETS, writing::FILE, "settings.json"].map(PathBuf::from);
    // The last one says that all of it was done.
    for name in languages.chain(files).chain([PathBuf::from(MACHINE)]) {
        let (from, to) = (today.join(&name), folder.join(&name));
        if from.is_file() && !to.exists() {
            std::fs::create_dir_all(to.parent().unwrap_or(folder))?;
            // One that was copied only in part would be taken for whole at the next start.
            let half = to.with_extension("part");
            std::fs::copy(from, &half)?;
            std::fs::rename(half, to)?;
        }
    }
    Ok(())
}

fn write(folder: &Path, name: &str, object: Object) -> Result<(), String> {
    let path = folder.join(name);
    let text = match std::fs::read(&path) {
        Ok(text) => Some(String::from_utf8_lossy(&text).into_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    let mut names = names_in(folder);
    match file::open(name, text.as_deref(), &mut names) {
        Opened::Newer { .. } => return Err("the file there is of a newer version".into()),
        Opened::Read { backup: Some(copy), .. } | Opened::Unreadable { aside: copy } => {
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
        Self { config_dir, settings, texts, shortcuts: Vec::new(), snippets: Vec::new(), presets: Vec::new(), languages: Vec::new(), language_chosen: None, abbreviations: abbreviations::of_the_system(), share: None, changed: false }
    }

    /// Gives a file that was written to the other devices, if it is not of a vault: that is of today's app.
    pub(crate) fn share(&self, name: &str, text: String) {
        let is_own = location::effective(self.settings.config_location, &self.settings.vault_folder) == location::ConfigLocation::App;
        if let (true, Some(share), Some(file)) = (is_own, &self.share, ConfigFile::from_name(name)) {
            let _ = share.unbounded_send((file, text));
        }
    }

    /// Looks for the translations, and takes the words of the language of the user.
    pub fn find_languages(&mut self) {
        self.languages = languages::find(&self.config_dir, &self.settings.vault_folder);
        self.take_words();
    }

    pub fn take_words(&mut self) {
        let wanted = &self.settings.language;
        let own = self.languages.iter().find(|language| language.code == *wanted);
        self.texts = own.map_or_else(|| Texts::new(wanted), |language| Texts::of_the_community(wanted, &language.words));
    }

    /// Changes the settings. [`Environment::save`] writes them.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        self.changed |= self.settings != before;
    }

    /// Writes the settings, if they changed; false if it could not. The file of a
    /// newer version stays as it is; one of an older version, or that cannot be read, is copied first. The settings of a vault are of today's app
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
            let text = Json::Object(location::shared_settings(&object)).to_pretty();
            match write(&self.config_dir, name, object) {
                Ok(()) => self.share(name, text),
                Err(error) => {
                    crate::report::complain!("{name} was not saved: {error}");
                    saved = false;
                }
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
        // Those of a vault are of today's app too: here they are only read, until the user changes them.
        let text = |name: &str| {
            let text = |folder: &Path| std::fs::read_to_string(folder.join(name)).ok();
            text(&config_dir).or_else(|| text(Path::new(&folder)))
        };
        let (shortcuts, snippets, looks) = (text(SHORTCUTS), text(SNIPPETS), text(PRESETS));
        let mut environment = Self::new(config_dir, settings);
        if let OpenedList::Read { entries, .. } = file::open_keybindings(shortcuts.as_deref(), &mut Names::default()) {
            environment.shortcuts = entries;
        }
        if let OpenedList::Read { entries, .. } = snippets::open(snippets.as_deref(), &mut Names::default()) {
            environment.snippets = entries;
        }
        if let OpenedList::Read { entries, .. } = presets::open(looks.as_deref(), &mut Names::default()) {
            environment.presets = entries;
        }
        environment.find_languages();
        environment
    }

    /// Writes the keys; false if it could not.
    pub fn save_shortcuts(&self) -> bool {
        self.save_list(SHORTCUTS, file::open_keybindings, &file::keybindings_to_json(&self.shortcuts))
    }

    /// Writes the snippets; false if it could not.
    pub fn save_snippets(&self) -> bool {
        self.save_list(SNIPPETS, snippets::open, &snippets::to_json(&self.snippets))
    }

    /// Writes the looks of the cards; false if it could not.
    pub fn save_presets(&self) -> bool {
        self.save_list(PRESETS, presets::open, &presets::to_json(&self.presets))
    }

    /// Writes a file that is a list. One that cannot be read whole is copied first.
    fn save_list<T>(&self, name: &str, open: fn(Option<&str>, &mut Names) -> OpenedList<T>, text: &str) -> bool {
        let path = self.config_dir.join(name);
        let save = || {
            let mut names = names_in(&self.config_dir);
            if let Ok(old) = std::fs::read(&path) {
                match open(Some(&String::from_utf8_lossy(&old)), &mut names) {
                    OpenedList::Read { backup: Some(copy), .. } | OpenedList::Unreadable { aside: copy } => {
                        std::fs::copy(&path, self.config_dir.join(copy)).map_err(|error| error.to_string())?;
                    }
                    OpenedList::Read { .. } | OpenedList::Missing => {}
                }
            }
            std::fs::create_dir_all(&self.config_dir).map_err(|error| error.to_string())?;
            lettera_disk::atomic_write(&path, text.as_bytes())
        };
        let saved = save().inspect(|()| self.share(name, text.to_owned()));
        saved.inspect_err(|error| crate::report::complain!("{name} was not saved: {error}")).is_ok()
    }
}
