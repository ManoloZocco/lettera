//! `AppSettings` of `src/stores/app-store.ts`: the typed settings, their defaults, and what
//! `loadSettings`, `resetSettings` and `importSettings` do with them.
//!
//! Unlike the app, a field of an unexpected type or value does not take the place of the one in force:
//! it is reported in the list of [`Rejected`] fields. Numbers are accepted when finite, with no other
//! limit, as today.

use crate::ambient::{normalize_mix, normalize_saved, Mix, SavedMix};
use crate::location::{strip_machine_local, ConfigLocation};
use crate::migrate::{migrate, VERSION, VERSION_KEY};
use crate::{object, optional_text, plain, without, Json, Object, Text};

/// A field that was not taken as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// The JSON name; `themeSchedule.darkFrom` for a part of the schedule.
    pub field: String,
    /// `true` if the value in force stayed, `false` if the list was read without some of its entries.
    pub kept: bool,
}

struct Context<'a> {
    new_id: &'a mut dyn FnMut() -> String,
    rejected: Vec<Rejected>,
}

impl Context<'_> {
    fn reject(&mut self, field: &str, kept: bool) {
        self.rejected.push(Rejected { field: field.to_owned(), kept });
    }
}

/// How a field is read from JSON and written back.
trait Field {
    /// Takes the value, or leaves `self` as it is and reports `name`.
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>);
    fn write(&self) -> Json;
}

impl Field for bool {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match value {
            Json::Bool(b) => *self = *b,
            _ => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        Json::Bool(*self)
    }
}

impl Field for f64 {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match value {
            Json::Number(n) if n.is_finite() => *self = *n,
            _ => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        Json::Number(*self)
    }
}

impl Field for String {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match plain(Some(value)) {
            Some(s) => s.clone_into(self),
            None => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        Json::string(self)
    }
}

impl Field for Option<String> {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match value {
            Json::Null => *self = None,
            Json::String(Text::Utf8(s)) => *self = Some(s.clone()),
            _ => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        self.as_deref().map_or(Json::Null, Json::string)
    }
}

/// A closed choice, written as a string.
macro_rules! choice {
    ($(#[$doc:meta])* $type:ident { $($variant:ident = $name:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $type {
            $($variant),+
        }

        impl $type {
            pub const ALL: &'static [$type] = &[$($type::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($type::$variant => $name),+
                }
            }
        }

        impl Field for $type {
            fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
                match Self::ALL.iter().find(|c| plain(Some(value)) == Some(c.as_str())) {
                    Some(c) => *self = *c,
                    None => context.reject(name, true),
                }
            }

            fn write(&self) -> Json {
                Json::string(self.as_str())
            }
        }
    };
}

choice!(ThemeMode {
    Auto = "auto",
    Light = "light",
    Dark = "dark",
    Sepia = "sepia",
    Paper = "paper",
    Nord = "nord",
    Dracula = "dracula",
    SolarizedDark = "solarized-dark",
    HighContrastLight = "high-contrast-light",
    HighContrastDark = "high-contrast-dark",
});
choice!(
    /// Line height and the spacing scales.
    Spacing { Compact = "compact", Normal = "normal", Airy = "airy" }
);
choice!(EditorWidth { Narrow = "narrow", Normal = "normal", Wide = "wide", Full = "full" });
choice!(ParagraphIndent { None = "none", FirstLine = "first-line" });
choice!(AccentColor {
    Blue = "blue", Purple = "purple", Green = "green", Teal = "teal", Orange = "orange", Rose = "rose",
});
choice!(PdfMargins { Narrow = "narrow", Normal = "normal", Wide = "wide" });
choice!(PdfLineSpacing { Single = "single", OnePointFive = "onePointFive", Double = "double" });
choice!(DocxStyle { Classic = "classic", Modern = "modern" });
choice!(FocusScope { Sentence = "sentence", Paragraph = "paragraph", Line = "line" });
choice!(SpellcheckLanguage { Disabled = "disabled", En = "en", It = "it", Fr = "fr", Es = "es", De = "de", Pt = "pt" });
choice!(UpdateChannel { Stable = "stable", Beta = "beta", Dev = "dev" });
choice!(TypingSound { CherryMx = "cherrymx", CherryMxBrown = "cherry-mx-brown", None = "none" });
choice!(SidebarFileView { Tree = "tree", Card = "card" });
choice!(Background {
    Default = "default",
    WarmPaper = "warm-paper",
    CoolNight = "cool-night",
    DeepOcean = "deep-ocean",
    ForestMist = "forest-mist",
    SunsetGlow = "sunset-glow",
    PureDark = "pure-dark",
});

impl Field for ConfigLocation {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match plain(Some(value)).and_then(ConfigLocation::from_name) {
            Some(location) => *self = location,
            None => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        Json::string(self.as_str())
    }
}

/// A bundled or system default font, or `os:Family Name` for one installed on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontFamily {
    Literata,
    Inter,
    JetBrainsMono,
    SpecialElite,
    System,
    /// The family name, without `os:`.
    Os(String),
}

impl FontFamily {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Literata" => FontFamily::Literata,
            "Inter" => FontFamily::Inter,
            "JetBrains Mono" => FontFamily::JetBrainsMono,
            "Special Elite" => FontFamily::SpecialElite,
            "system" => FontFamily::System,
            other => FontFamily::Os(other.strip_prefix("os:")?.to_owned()),
        })
    }
}

impl Field for FontFamily {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match plain(Some(value)).and_then(FontFamily::from_name) {
            Some(font) => *self = font,
            None => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        match self {
            FontFamily::Literata => Json::string("Literata"),
            FontFamily::Inter => Json::string("Inter"),
            FontFamily::JetBrainsMono => Json::string("JetBrains Mono"),
            FontFamily::SpecialElite => Json::string("Special Elite"),
            FontFamily::System => Json::string("system"),
            FontFamily::Os(family) => Json::string(&format!("os:{family}")),
        }
    }
}

/// An entry of the recent files. Only the path is needed to keep one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecentFile {
    pub name: Option<String>,
    pub path: String,
    pub folder_path: Option<String>,
    pub last_opened: Option<String>,
    /// The keys this version does not know.
    pub extra: Object,
}

impl RecentFile {
    const KEYS: [&'static str; 4] = ["name", "path", "folderPath", "lastOpened"];

    fn from_json(value: &Json) -> Option<Self> {
        let Json::Object(o) = value else { return None };
        Some(RecentFile {
            name: optional_text(o, "name")?,
            path: plain(o.get("path"))?.to_owned(),
            folder_path: optional_text(o, "folderPath")?,
            last_opened: optional_text(o, "lastOpened")?,
            extra: without(o, |k| Self::KEYS.contains(&k)),
        })
    }

    fn to_json(&self) -> Json {
        let values = [&self.name, &Some(self.path.clone()), &self.folder_path, &self.last_opened];
        let known = Self::KEYS.into_iter().zip(values).filter_map(|(k, v)| Some((k, Json::string(v.as_ref()?))));
        let mut out = object(known);
        out.append(&self.extra);
        Json::Object(out)
    }
}

/// Reads a list, leaving out and reporting the entries that cannot be read.
fn read_list<T>(
    list: &mut Vec<T>,
    value: &Json,
    name: &str,
    context: &mut Context<'_>,
    entry: impl Fn(&Json) -> Option<T>,
) {
    let Json::Array(items) = value else { return context.reject(name, true) };
    *list = items.iter().filter_map(entry).collect();
    if list.len() < items.len() {
        context.reject(name, false);
    }
}

impl Field for Vec<RecentFile> {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        read_list(self, value, name, context, RecentFile::from_json);
    }

    fn write(&self) -> Json {
        Json::Array(self.iter().map(RecentFile::to_json).collect())
    }
}

impl Field for Vec<String> {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        read_list(self, value, name, context, |v| plain(Some(v)).map(str::to_owned));
    }

    fn write(&self) -> Json {
        Json::Array(self.iter().map(|s| Json::string(s)).collect())
    }
}

impl Field for Mix {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        match value {
            Json::Object(_) => *self = normalize_mix(Some(value)),
            _ => context.reject(name, true),
        }
    }

    fn write(&self) -> Json {
        self.to_json()
    }
}

impl Field for Vec<SavedMix> {
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        let Json::Array(items) = value else { return context.reject(name, true) };
        *self = normalize_saved(Some(value), context.new_id);
        if self.len() < items.len() {
            context.reject(name, false);
        }
    }

    fn write(&self) -> Json {
        Json::Array(self.iter().map(SavedMix::to_json).collect())
    }
}

/// Automatic dark mode between two times of day, `HH:MM`.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeSchedule {
    pub enabled: bool,
    pub dark_from: String,
    pub dark_to: String,
    /// The keys this version does not know.
    pub extra: Object,
}

impl Default for ThemeSchedule {
    fn default() -> Self {
        let (dark_from, dark_to) = ("20:00".to_owned(), "07:00".to_owned());
        ThemeSchedule { enabled: false, dark_from, dark_to, extra: Object::new() }
    }
}

impl Field for ThemeSchedule {
    /// The object takes the place of the one in force, but a part that is missing or wrong stays.
    fn read(&mut self, value: &Json, name: &str, context: &mut Context<'_>) {
        let Json::Object(o) = value else { return context.reject(name, true) };
        if let Some(v) = o.get("enabled") {
            self.enabled.read(v, "themeSchedule.enabled", context);
        }
        if let Some(v) = o.get("darkFrom") {
            self.dark_from.read(v, "themeSchedule.darkFrom", context);
        }
        if let Some(v) = o.get("darkTo") {
            self.dark_to.read(v, "themeSchedule.darkTo", context);
        }
        self.extra = without(o, |k| matches!(k, "enabled" | "darkFrom" | "darkTo"));
    }

    fn write(&self) -> Json {
        let mut out = object([
            ("enabled", Json::Bool(self.enabled)),
            ("darkFrom", Json::string(&self.dark_from)),
            ("darkTo", Json::string(&self.dark_to)),
        ]);
        out.append(&self.extra);
        Json::Object(out)
    }
}

/// The fields, in the order of `DEFAULT_SETTINGS`: name, JSON name, type and default.
macro_rules! settings {
    ($($(#[$doc:meta])* $field:ident: $type:ty, $name:literal = $default:expr;)+) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct Settings {
            $($(#[$doc])* pub $field: $type,)+
            /// The keys this version does not know, as they were.
            pub extra: Object,
        }

        impl Default for Settings {
            /// `DEFAULT_SETTINGS`.
            fn default() -> Self {
                Settings { $($field: $default,)+ extra: Object::new() }
            }
        }

        impl Settings {
            /// The JSON names of the fields.
            pub const FIELDS: &'static [&'static str] = &[$($name),+];

            fn read_field(&mut self, key: &str, value: &Json, context: &mut Context<'_>) -> bool {
                match key {
                    $($name => self.$field.read(value, $name, context),)+
                    _ => return false,
                }
                true
            }

            fn write_fields(&self) -> Object {
                object([$(($name, self.$field.write())),+])
            }
        }
    };
}

settings! {
    theme_mode: ThemeMode, "themeMode" = ThemeMode::Auto;
    skip_start_screen: bool, "skipStartScreen" = false;
    recent_files: Vec<RecentFile>, "recentFiles" = Vec::new();
    pinned_files: Vec<String>, "pinnedFiles" = Vec::new();
    /// Editor font size in px.
    font_size: f64, "fontSize" = 18.0;
    editor_zoom: f64, "editorZoom" = 1.0;
    spellcheck: bool, "spellcheck" = true;
    font_family: FontFamily, "fontFamily" = FontFamily::Literata;
    line_height: Spacing, "lineHeight" = Spacing::Normal;
    heading_spacing: Spacing, "headingSpacing" = Spacing::Normal;
    paragraph_spacing: Spacing, "paragraphSpacing" = Spacing::Normal;
    list_spacing: Spacing, "listSpacing" = Spacing::Normal;
    list_item_spacing: Spacing, "listItemSpacing" = Spacing::Normal;
    editor_width: EditorWidth, "editorWidth" = EditorWidth::Normal;
    paragraph_indent: ParagraphIndent, "paragraphIndent" = ParagraphIndent::None;
    accent_color: AccentColor, "accentColor" = AccentColor::Blue;
    smart_typography: bool, "smartTypography" = true;
    auto_close_brackets: bool, "autoCloseBrackets" = false;
    thesaurus_adapt_form: bool, "thesaurusAdaptForm" = true;
    /// 0 is disabled.
    daily_word_goal: f64, "dailyWordGoal" = 0.0;
    /// Debounce in ms; 0 is off.
    auto_save_interval: f64, "autoSaveInterval" = 2000.0;
    restore_session: bool, "restoreSession" = true;
    /// Empty is disabled.
    backup_folder: String, "backupFolder" = String::new();
    version_history: bool, "versionHistory" = true;
    backup_interval: f64, "backupInterval" = 300_000.0;
    vault_folder: String, "vaultFolder" = String::new();
    config_location: ConfigLocation, "configLocation" = ConfigLocation::App;
    sync_folder: String, "syncFolder" = String::new();
    sync_prompt_dismissed: bool, "syncPromptDismissed" = false;
    sync_folder_migrated: bool, "syncFolderMigrated" = false;
    language: String, "language" = "it".to_owned();
    export_pdf_margins: PdfMargins, "exportPdfMargins" = PdfMargins::Normal;
    export_pdf_font_size_pt: f64, "exportPdfFontSizePt" = 11.0;
    export_pdf_line_spacing: PdfLineSpacing, "exportPdfLineSpacing" = PdfLineSpacing::OnePointFive;
    export_docx_style: DocxStyle, "exportDocxStyle" = DocxStyle::Classic;
    /// Minutes, as the two breaks.
    pomodoro_work_duration: f64, "pomodoroWorkDuration" = 25.0;
    pomodoro_short_break_duration: f64, "pomodoroShortBreakDuration" = 5.0;
    pomodoro_long_break_duration: f64, "pomodoroLongBreakDuration" = 15.0;
    pomodoro_sessions_until_long_break: f64, "pomodoroSessionsUntilLongBreak" = 4.0;
    typing_sound: TypingSound, "typingSound" = TypingSound::None;
    ambient_mix: Mix, "ambientMix" = Mix::default();
    ambient_playing: bool, "ambientPlaying" = false;
    ambient_mixes: Vec<SavedMix>, "ambientMixes" = Vec::new();
    typing_volume: f64, "typingVolume" = 0.5;
    ambient_volume: f64, "ambientVolume" = 0.3;
    typewriter_position: f64, "typewriterPosition" = 0.5;
    typewriter_scroll_on_click: bool, "typewriterScrollOnClick" = false;
    focus_mode_opacity: f64, "focusModeOpacity" = 0.25;
    focus_mode_scope: FocusScope, "focusModeScope" = FocusScope::Paragraph;
    spellcheck_language: SpellcheckLanguage, "spellcheckLanguage" = SpellcheckLanguage::En;
    /// In px.
    sidebar_width: f64, "sidebarWidth" = 260.0;
    sidebar_file_view: SidebarFileView, "sidebarFileView" = SidebarFileView::Tree;
    mermaid_split_view: bool, "mermaidSplitView" = false;
    markdown_preview_scroll_sync: bool, "markdownPreviewScrollSync" = true;
    distraction_free_background: Background, "distractionFreeBackground" = Background::Default;
    distraction_free_font_size: f64, "distractionFreeFontSize" = 20.0;
    distraction_free_width: f64, "distractionFreeWidth" = 720.0;
    theme_schedule: ThemeSchedule, "themeSchedule" = ThemeSchedule::default();
    recent_files_limit: f64, "recentFilesLimit" = 5.0;
    update_channel: UpdateChannel, "updateChannel" = UpdateChannel::Stable;
    /// `None` on a fresh install.
    last_seen_version: Option<String>, "lastSeenVersion" = None;
    welcome_seen: bool, "welcomeSeen" = false;
}

/// The keys of the files from before, which are never carried on.
const RETIRED: [&str; 2] = ["ambientSound", "onboardingSeen"];

/// What an import leaves as it is: the user's data and this machine's state.
const NOT_IMPORTED: [&str; 4] = ["recentFiles", "pinnedFiles", "syncFolder", "syncFolderMigrated"];

impl Settings {
    /// The settings at startup: the defaults, over them `lettera-settings.json`, which says where the rest
    /// is, and over them `settings.json`, which has no say on what belongs to this machine.
    pub fn load(
        machine: Option<&Object>,
        config: Option<&Object>,
        new_id: &mut dyn FnMut() -> String,
    ) -> (Self, Vec<Rejected>) {
        let mut settings = Settings::default();
        let mut rejected = machine.map_or_else(Vec::new, |file| settings.apply(file, new_id));
        if let Some(file) = config {
            rejected.extend(settings.apply(&strip_machine_local(file), new_id));
        }
        (settings, rejected)
    }

    /// The spread of `loadSettings` over the settings in force: only the keys of `patch` change. An
    /// old patch is migrated first, and a newer one is taken as far as it is understood. `new_id` names
    /// the saved mixes that have no identifier.
    pub fn apply(&mut self, patch: &Object, new_id: &mut dyn FnMut() -> String) -> Vec<Rejected> {
        let (patch, _) = migrate(patch.clone());
        let mut context = Context { new_id, rejected: Vec::new() };
        let mut unknown = Vec::new();
        for (key, value) in patch.iter() {
            let name = match key {
                Text::Utf8(name) => Some(name.as_str()),
                Text::Utf16(_) => None,
            };
            match name {
                // The version is of the file, and `to_json` writes its own.
                Some(VERSION_KEY) => {}
                Some(name) if RETIRED.contains(&name) => {}
                Some(name) if self.read_field(name, value, &mut context) => {}
                _ => unknown.push((key, value)),
            }
        }
        if !unknown.is_empty() {
            self.extra = merged(&self.extra, &unknown);
        }
        context.rejected
    }

    /// `resetSettings`: the defaults, keeping recent and pinned files.
    pub fn reset(&mut self) {
        *self = Settings {
            recent_files: std::mem::take(&mut self.recent_files),
            pinned_files: std::mem::take(&mut self.pinned_files),
            ..Settings::default()
        };
    }

    /// `importSettings`: the defaults with the imported file over them, keeping recent and pinned
    /// files and the state of the retired cloud folder. Unlike the app, an old file is migrated first.
    pub fn import(&mut self, incoming: &Object, new_id: &mut dyn FnMut() -> String) -> Vec<Rejected> {
        let safe = without(incoming, |k| NOT_IMPORTED.contains(&k));
        let sync_folder = std::mem::take(&mut self.sync_folder);
        let sync_folder_migrated = self.sync_folder_migrated;
        self.reset();
        self.sync_folder = sync_folder;
        self.sync_folder_migrated = sync_folder_migrated;
        self.apply(&safe, new_id)
    }

    /// The object of `settings.json`: the known fields, the version and the rest.
    pub fn to_object(&self) -> Object {
        let mut out = self.write_fields();
        out.push(VERSION_KEY, Json::Number(VERSION as f64));
        out.append(&self.extra);
        out
    }

    /// The text of `settings.json`, as `JSON.stringify(settings, null, 2)`.
    pub fn to_json(&self) -> String {
        Json::Object(self.to_object()).to_pretty()
    }
}

/// `{ ...old, ...new }`.
fn merged(old: &Object, new: &[(&Text, &Json)]) -> Object {
    let mut replaced: std::collections::HashMap<&Text, &Json> = new.iter().copied().collect();
    let mut out = Object::new();
    for (key, value) in old.iter() {
        out.push_entry(key.clone(), replaced.remove(key).unwrap_or(value).clone());
    }
    for (key, value) in new {
        if replaced.remove(key).is_some() {
            out.push_entry((*key).clone(), (*value).clone());
        }
    }
    out
}
