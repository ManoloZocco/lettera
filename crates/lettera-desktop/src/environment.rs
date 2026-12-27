//! What all the windows share: the settings, and the words in the language of the user.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;
use gpui::Global;
use lettera_config::{Json, Names, Object, file::{self, Opened, OpenedList}, location::{self, ConfigFile, ConfigLocation}, presets::{self, Preset}, settings::Settings, snippets::{self, Snippet}};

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
    pub(crate) share: Option<UnboundedSender<(String, String)>>,
    /// The settings changed since they were written.
    changed: bool,
    /// The vault that has the settings was not there when they were read: its own must not be written over.
    is_apart: bool,
}

/// What came of [`Environment::follow`].
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Followed {
    Stayed,
    /// The settings are those of the new place.
    Took,
    /// They are the same as before, in the new place too.
    Brought { is_asked: bool, saved: bool },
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
/// their own, also if those of today's app are in a vault: this one writes there only if the user asks.
pub fn take_over(today: &Path, folder: &Path) -> std::io::Result<()> {
    if folder.join(MACHINE).exists() || !today.join(MACHINE).is_file() {
        return Ok(());
    }
    let is_there = |entry: &std::fs::DirEntry| entry.file_type().is_ok_and(|kind| kind.is_file());
    let languages = std::fs::read_dir(today.join(languages::FOLDER)).into_iter().flatten().flatten().filter(is_there);
    let languages = languages.map(|entry| Path::new(languages::FOLDER).join(entry.file_name()));
    let machine = read(today, MACHINE);
    let first = Settings::load(machine.as_ref(), None, &mut mix_ids()).0;
    let home = PathBuf::from(location::config_dir(first.config_location, &today.to_string_lossy(), &first.vault_folder));
    let files = [SHORTCUTS, SNIPPETS, PRESETS, writing::FILE, "settings.json"].map(PathBuf::from);
    // The last one says that all of it was done.
    for name in languages.chain(files).chain([PathBuf::from(MACHINE)]) {
        let is_config = name.to_str().is_some_and(|name| ConfigFile::from_name(name).is_some());
        let (from, to) = (if is_config { home.join(&name) } else { today.join(&name) }, folder.join(&name));
        if from.is_file() && !to.exists() {
            std::fs::create_dir_all(to.parent().unwrap_or(folder))?;
            // One that was copied only in part would be taken for whole at the next start.
            let half = to.with_extension("part");
            match &machine {
                Some(machine) if name == Path::new(MACHINE) && home != today => {
                    let mut own = machine.clone();
                    own.set("configLocation", Json::string(ConfigLocation::App.as_str()));
                    std::fs::write(&half, Json::Object(own).to_pretty())?;
                }
                _ => drop(std::fs::copy(from, &half)?),
            }
            std::fs::rename(half, to)?;
        }
    }
    Ok(())
}

/// Names for the mixes that have none.
fn mix_ids() -> impl FnMut() -> String {
    let mut ids = 0;
    move || {
        ids += 1;
        format!("mix-{ids}")
    }
}

fn entries<T: Default>(list: OpenedList<T>) -> T {
    match list {
        OpenedList::Read { entries, .. } => entries,
        OpenedList::Missing | OpenedList::Unreadable { .. } => T::default(),
    }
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
        Self { config_dir, settings, texts, shortcuts: Vec::new(), snippets: Vec::new(), presets: Vec::new(), languages: Vec::new(), language_chosen: None, abbreviations: abbreviations::of_the_system(), share: None, changed: false, is_apart: false }
    }

    /// Gives a file that was written to the other devices.
    pub(crate) fn share(&self, name: &str, text: String) {
        let place = self.place();
        // Without its vault what is written is of this device only.
        if let (true, Some(share), Some(file)) = (place == self.wanted_place(), &self.share, ConfigFile::from_name(name)) {
            let _ = share.unbounded_send((location::sync_key(place, file), text));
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
    /// newer version stays as it is; one of an older version, or that cannot be read, is copied first.
    pub fn save(&mut self) -> bool {
        if !std::mem::take(&mut self.changed) {
            return true;
        }
        let mut saved = true;
        let settings = self.settings.to_object();
        let shared = location::strip_machine_local(&settings);
        for (name, folder, object) in [(MACHINE, self.config_dir.clone(), settings), ("settings.json", self.home(), shared)] {
            let text = Json::Object(location::shared_settings(&object)).to_pretty();
            match write(&folder, name, object) {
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
        // This one alone says where the vault is, and if the rest is there.
        let (first, _) = Settings::load(machine.as_ref(), None, &mut mix_ids());
        let mut environment = Self::new(config_dir, first);
        environment.is_apart = environment.place() != environment.wanted_place();
        environment.take(machine.as_ref());
        environment.find_languages();
        environment
    }

    /// Where the user wants the settings.
    pub(crate) fn wanted_place(&self) -> ConfigLocation {
        location::effective(self.settings.config_location, &self.settings.vault_folder)
    }

    /// Where the settings are: in the folder of the app too, if the vault is on a disk that is not there.
    pub(crate) fn place(&self) -> ConfigLocation {
        let is_there = || !self.is_apart && Path::new(&self.settings.vault_folder).is_dir();
        match self.wanted_place() {
            ConfigLocation::Vault if is_there() => ConfigLocation::Vault,
            _ => ConfigLocation::App,
        }
    }

    /// The folder of the settings that do not describe this computer.
    pub(crate) fn home(&self) -> PathBuf {
        location::config_dir(self.place(), &self.config_dir.to_string_lossy(), &self.settings.vault_folder).into()
    }

    /// Reads what is in [`Environment::home`], over the settings of this computer.
    fn take(&mut self, machine: Option<&Object>) {
        let home = self.home();
        // Those that the folder of the app has are older than the ones of this computer, if they went to a vault.
        let config = if self.is_apart { None } else { read(&home, "settings.json") };
        (self.settings, _) = Settings::load(machine, config.as_ref(), &mut mix_ids());
        let text = |name: &str| std::fs::read_to_string(home.join(name)).ok();
        self.shortcuts = entries(file::open_keybindings(text(SHORTCUTS).as_deref(), &mut Names::default()));
        self.snippets = entries(snippets::open(text(SNIPPETS).as_deref(), &mut Names::default()));
        self.presets = entries(presets::open(text(PRESETS).as_deref(), &mut Names::default()));
    }

    /// Goes where the settings have to be now, after `before` said where they were. Who asks for another place brings
    /// them there, and what was in the old one stays. Another vault gives its own instead, if it has them.
    pub(crate) fn follow(&mut self, before: &Settings) -> Followed {
        let was = location::effective(before.config_location, &before.vault_folder);
        let now = self.wanted_place();
        if was == now && (now == ConfigLocation::App || before.vault_folder == self.settings.vault_folder) {
            return Followed::Stayed;
        }
        self.is_apart = false;
        let is_asked = before.config_location != self.settings.config_location;
        if !is_asked && self.home().join("settings.json").is_file() {
            self.take(Some(&self.settings.to_object()));
            return Followed::Took;
        }
        self.changed = true;
        let saved = [self.save_shortcuts(), self.save_snippets(), self.save_presets()];
        Followed::Brought { is_asked, saved: !saved.contains(&false) }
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
        let home = self.home();
        let path = home.join(name);
        let save = || {
            let mut names = names_in(&home);
            if let Ok(old) = std::fs::read(&path) {
                match open(Some(&String::from_utf8_lossy(&old)), &mut names) {
                    OpenedList::Read { backup: Some(copy), .. } | OpenedList::Unreadable { aside: copy } => {
                        std::fs::copy(&path, home.join(copy)).map_err(|error| error.to_string())?;
                    }
                    OpenedList::Read { .. } | OpenedList::Missing => {}
                }
            }
            std::fs::create_dir_all(&home).map_err(|error| error.to_string())?;
            lettera_disk::atomic_write(&path, text.as_bytes())
        };
        let saved = save().inspect(|()| self.share(name, text.to_owned()));
        saved.inspect_err(|error| crate::report::complain!("{name} was not saved: {error}")).is_ok()
    }
}
