//! The settings, on top of the window: only those that this app already follows. A change is seen at
//! once in every window.

use std::rc::Rc;
use std::sync::LazyLock;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, ScrollHandle, ScrollStrategy, UniformListScrollHandle, KeyDownEvent, Keystroke, Orientation,
    PathPromptOptions, PromptButton, PromptLevel, Role, SharedString, Stateful, Subscription, Window, div,
    prelude::*, px, rgba, uniform_list,
};
use lettera_config::settings::{
    AccentColor, Background, DocxStyle, EditorWidth, FocusScope, FontFamily, ParagraphIndent, PdfLineSpacing, PdfMargins, Settings, Spacing,
    ThemeMode, TypingSound, UpdateChannel,
};
use lettera_config::{Json, json};
use lettera_editor::{EditorEvent, EditorView, Style};
use lettera_theme::{Color, Palette, Theme};

use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::mixer::Mixer;
use crate::snippets::SnippetList;
use crate::sync_panel::SyncPanel;
use crate::menus::{self, FocusNext, FocusPrevious, ShowBackups, ShowNews, ShowWelcome};
use crate::palette::{Dismiss, field_style};
use crate::ui::{Step, button, choice, option, plain, step_inside, steps, switch};
use crate::environment::MACHINE;
use crate::keys::{self, Shortcut};
use crate::{Environment, LetteraWindow, Texts, backup, pomodoro, sound, update};

/// The user is done.
pub struct Done;

/// A change of the settings that a control makes.
type Set = Rc<dyn Fn(&mut Settings)>;

#[derive(Clone)]
struct Choice {
    label: SharedString,
    selected: bool,
    swatch: Option<Color>,
    set: Set,
}

enum Control {
    Switch(bool, Set),
    Choices(Vec<Choice>),
    /// A number with its text, and the changes that make it smaller and bigger.
    Steps { value: f64, range: (f64, f64), text: SharedString, less: Set, more: Set },
    /// A folder of the user, what to say without one and how to have none.
    Folder { path: String, none: SharedString, clear: SharedString, set: fn(&mut Settings, String) },
    /// Something to open, in place of the settings.
    Open(fn(&mut Window, &mut App)),
    /// The keys of a command, and if the user chose them.
    Keys { shortcut: &'static Shortcut, keys: String, chosen: bool },
    /// The first keys, for all the commands.
    FirstKeys,
    /// The fonts of this computer, and how the text looks.
    Fonts,
    /// The mixer of the ambient sounds.
    Mixer,
    /// The snippets, and what is in each one of them for the search.
    Snippets(Vec<SharedString>),
    /// The vault on the other devices.
    Sync,
    /// Something to read, and a page of the web about it.
    Page(Option<&'static str>),
}

/// Something to choose, with its name.
pub(crate) struct Row {
    pub id: &'static str,
    pub label: SharedString,
    pub about: Option<SharedString>,
    control: Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Editor,
    Writing,
    Sounds,
    Data,
    Language,
    Export,
    Shortcuts,
    Snippets,
    About,
}

impl Section {
    const ALL: [Self; 11] = [
        Self::General, Self::Appearance, Self::Editor, Self::Writing, Self::Sounds, Self::Data, Self::Language, Self::Export, Self::Shortcuts,
        Self::Snippets, Self::About,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::General => "settings.tabs.general",
            Self::Appearance => "settings.tabs.appearance",
            Self::Editor => "settings.tabs.editor",
            Self::Writing => "settings.tabs.writingModes",
            Self::Sounds => "settings.tabs.sounds",
            Self::Shortcuts => "settings.tabs.shortcuts",
            Self::Snippets => "settings.tabs.snippets",
            Self::About => "settings.tabs.about",
            Self::Data => "settings.tabs.vaultData",
            Self::Language => "settings.tabs.language",
            Self::Export => "settings.tabs.export",
        }
    }
}

/// The version of the app: the releases write it there.
pub(crate) fn version() -> &'static str {
    let manifest = include_str!("../../../src-tauri/Cargo.toml");
    manifest.lines().find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"')).unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// The system, for who tells about a defect.
static SYSTEM: LazyLock<String> = LazyLock::new(|| {
    let name = match std::env::consts::OS {
        "macos" => {
            let about = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").unwrap_or_default();
            let version = about.split_once("<key>ProductVersion</key>").and_then(|(_, rest)| rest.split_once("<string>"));
            let version = version.and_then(|(_, rest)| rest.split_once("</string>")).map_or("", |(version, _)| version);
            format!("macOS {version}")
        }
        "windows" => "Windows".into(),
        "linux" => "Linux".into(),
        other => other.into(),
    };
    format!("{} ({})", name.trim(), std::env::consts::ARCH)
});

/// Makes the rows from the settings of now.
pub(crate) struct Rows<'a> {
    pub texts: &'a Texts,
    pub now: Settings,
    pub rows: Vec<Row>,
}

impl<'a> Rows<'a> {
    pub fn new(environment: &'a Environment) -> Self {
        Self { texts: &environment.texts, now: environment.settings.clone(), rows: Vec::new() }
    }

    fn add(&mut self, id: &'static str, about: Option<&str>, control: Control) {
        let about = about.map(|key| self.texts.get(key));
        self.rows.push(Row { id, label: self.texts.get(id), about, control });
    }

    fn switch(&mut self, id: &'static str, about: Option<&str>, field: fn(&mut Settings) -> &mut bool) {
        let on = *field(&mut self.now);
        self.add(id, about, Control::Switch(on, Rc::new(move |settings| *field(settings) = !on)));
    }

    pub fn choices<T: Clone + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        about: Option<&str>,
        field: fn(&mut Settings) -> &mut T,
        options: impl IntoIterator<Item = (T, SharedString)>,
    ) {
        let now = field(&mut self.now).clone();
        let choice = |(value, label): (T, SharedString)| Choice {
            label,
            selected: value == now,
            swatch: None,
            set: Rc::new(move |settings| *field(settings) = value.clone()),
        };
        let choices = options.into_iter().map(choice).collect();
        self.add(id, about, Control::Choices(choices));
    }

    /// The same, with the names of the options in the texts.
    pub fn named<T: Clone + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        field: fn(&mut Settings) -> &mut T,
        options: &[(T, &str)],
    ) {
        let options: Vec<_> = options.iter().map(|(value, key)| (value.clone(), self.texts.get(key))).collect();
        self.choices(id, None, field, options);
    }

    pub fn spacing(&mut self, id: &'static str, field: fn(&mut Settings) -> &mut Spacing) {
        self.named(id, field, &[
            (Spacing::Compact, "settings.editor.compact"),
            (Spacing::Normal, "settings.editor.normal"),
            (Spacing::Airy, "settings.editor.airy"),
        ]);
    }

    pub fn steps(&mut self, id: &'static str, about: Option<&str>, (value, step): (f64, f64), range: (f64, f64), text: String, set: fn(&mut Settings, f64)) {
        let to = |value: f64| -> Set { Rc::new(move |settings| set(settings, value)) };
        self.add(id, about, Control::Steps { value, range, text: text.into(), less: to(value - step), more: to(value + step) });
    }

    /// A time of the day, that goes round midnight.
    fn time(&mut self, id: &'static str, field: fn(&mut Settings) -> &mut String) {
        const DAY: u32 = 24 * 60;
        let text = field(&mut self.now).clone();
        let now = lettera_theme::time(&text).unwrap_or(0);
        let to = |minutes: u32| -> Set {
            let text = format!("{:02}:{:02}", minutes % DAY / 60, minutes % 60);
            Rc::new(move |settings| field(settings).clone_from(&text))
        };
        let (less, more) = (to(now + DAY - 15), to(now + 15));
        self.add(id, None, Control::Steps { value: now.into(), range: (0., f64::from(DAY)), text: text.into(), less, more });
    }

    fn general(&mut self) {
        self.named("settings.about.startupMode", |s| &mut s.skip_start_screen, &[
            (false, "settings.about.startupMode.startScreen"),
            (true, "settings.about.startupMode.blankSheet"),
        ]);
        self.switch("settings.saving.restoreSession", Some("settings.saving.restoreSessionDesc"), |s| &mut s.restore_session);
        let limit = self.now.recent_files_limit;
        let about = Some("settings.editor.recentFilesLimitDesc");
        self.steps("settings.editor.recentFilesLimit", about, (limit, 1.), (1., 20.), limit.to_string(), Settings::set_recent_files_limit);
        let goal = self.now.daily_word_goal;
        let text = format!("{goal} {}", self.texts.get("settings.statistics.wordsPerDay"));
        let about = Some("settings.statistics.dailyGoalDesc");
        self.steps("settings.statistics.dailyGoal", about, (goal, 100.), (0., 100_000.), text, |s, goal| {
            s.daily_word_goal = goal.clamp(0., 100_000.);
        });
        for (id, _, most, field) in pomodoro::LENGTHS {
            let value = *field(&mut self.now);
            let to = |up| -> Set { Rc::new(move |settings| pomodoro::step_length(field(settings), up, most)) };
            let control = Control::Steps { value, range: (1., most), text: value.to_string().into(), less: to(false), more: to(true) };
            self.add(id, None, control);
        }
    }

    fn shortcuts(&mut self, chosen: &[(String, String)]) {
        for shortcut in keys::ALL {
            let (keys, chosen) = shortcut.now(chosen);
            self.add(shortcut.key, None, Control::Keys { shortcut, keys, chosen });
        }
        if !chosen.is_empty() {
            self.add("settings.shortcuts.resetAll", None, Control::FirstKeys);
        }
    }

    /// The theme and the accent color, called `theme` and `accent` in the texts.
    pub fn colors(&mut self, theme: &'static str, accent: &'static str) {
        let name = |mode: &ThemeMode| (*mode, self.texts.get(&format!("themes.{}", mode.as_str())));
        let themes: Vec<_> = ThemeMode::ALL.iter().map(name).collect();
        self.choices(theme, None, |s| &mut s.theme_mode, themes);
        if Theme::resolve(self.now.theme_mode, false).has_fixed_palette() {
            self.add(accent, Some("settings.appearance.accentColorFixed"), Control::Choices(Vec::new()));
        } else {
            let name = |color: &AccentColor| (*color, self.texts.get(&format!("themes.accent.{}", color.as_str())));
            let accents: Vec<_> = AccentColor::ALL.iter().map(name).collect();
            self.choices(accent, None, |s| &mut s.accent_color, accents);
            if let Some(Row { control: Control::Choices(choices), .. }) = self.rows.last_mut() {
                for (choice, color) in choices.iter_mut().zip(AccentColor::ALL) {
                    choice.swatch = Some(lettera_theme::accent_colors(*color, false).0);
                }
            }
        }
    }

    fn appearance(&mut self) {
        self.colors("settings.appearance.theme", "settings.appearance.accentColor");
        let about = Some("settings.appearance.themeSchedule.description");
        self.switch("settings.appearance.themeSchedule.title", about, |s| &mut s.theme_schedule.enabled);
        if self.now.theme_schedule.enabled {
            self.time("settings.appearance.themeSchedule.from", |s| &mut s.theme_schedule.dark_from);
            self.time("settings.appearance.themeSchedule.to", |s| &mut s.theme_schedule.dark_to);
        }
    }

    fn editor(&mut self) {
        self.add("settings.editor.fontFamily", None, Control::Fonts);
        let (size, zoom) = (self.now.font_size, self.now.editor_zoom);
        let about = Some("settings.editor.fontSizeDesc");
        self.steps("settings.editor.fontSize", about, (size, 1.), (12., 28.), format!("{size} px"), Settings::set_font_size);
        let percent = (zoom * 100.).round();
        let about = Some("settings.editor.editorZoomDesc");
        self.steps("settings.editor.editorZoom", about, (percent, 5.), (75., 150.), format!("{percent}%"), |s, percent| {
            s.set_editor_zoom(percent / 100.);
        });
        self.spacing("settings.editor.lineHeight", |s| &mut s.line_height);
        self.spacing("settings.editor.headingSpacing", |s| &mut s.heading_spacing);
        self.spacing("settings.editor.paragraphSpacing", |s| &mut s.paragraph_spacing);
        self.spacing("settings.editor.listSpacing", |s| &mut s.list_spacing);
        self.spacing("settings.editor.listItemSpacing", |s| &mut s.list_item_spacing);
        self.named("settings.editor.editorWidth", |s| &mut s.editor_width, &[
            (EditorWidth::Narrow, "settings.editor.narrow"),
            (EditorWidth::Normal, "settings.editor.normal"),
            (EditorWidth::Wide, "settings.editor.wide"),
            (EditorWidth::Full, "settings.editor.full"),
        ]);
        self.named("settings.editor.paragraphIndent", |s| &mut s.paragraph_indent, &[
            (ParagraphIndent::None, "settings.editor.none"),
            (ParagraphIndent::FirstLine, "settings.editor.firstLine"),
        ]);
        self.switch("settings.editor.spellcheck", None, |s| &mut s.spellcheck);
        self.switch("settings.editor.smartTypography", None, |s| &mut s.smart_typography);
        self.switch("settings.editor.autoCloseBrackets", None, |s| &mut s.auto_close_brackets);
        self.switch("settings.editor.mermaidSplitView", None, |s| &mut s.mermaid_split_view);
        let about = Some("settings.editor.thesaurusAdaptFormHint");
        self.switch("settings.editor.thesaurusAdaptForm", about, |s| &mut s.thesaurus_adapt_form);
    }

    fn writing(&mut self) {
        self.named("settings.editor.focusScope.title", |s| &mut s.focus_mode_scope, &[
            (FocusScope::Sentence, "settings.editor.focusScope.sentence"),
            (FocusScope::Paragraph, "settings.editor.focusScope.paragraph"),
            (FocusScope::Line, "settings.editor.focusScope.line"),
        ]);
        let percent = (self.now.focus_mode_opacity * 100.).round();
        let about = Some("settings.editor.focusOpacity.description");
        self.steps("settings.editor.focusOpacity.label", about, (percent, 5.), (0., 80.), format!("{percent}%"), |s, percent| {
            s.set_focus_mode_opacity(percent.clamp(0., 80.) / 100.);
        });
        let heights = [
            (0.33, "settings.typewriter.positionTop"),
            (0.5, "settings.typewriter.positionCenter"),
            (0.66, "settings.typewriter.positionBottom"),
        ];
        let heights: Vec<_> = heights.iter().map(|(height, key)| (*height, self.texts.get(key))).collect();
        let about = Some("settings.typewriter.positionDescription");
        self.choices("settings.typewriter.positionLabel", about, |s| &mut s.typewriter_position, heights);
        let about = Some("settings.typewriter.scrollOnClickDescription");
        self.switch("settings.typewriter.scrollOnClickLabel", about, |s| &mut s.typewriter_scroll_on_click);
        let (size, width) = (self.now.distraction_free_font_size, self.now.distraction_free_width);
        let title = Some("settings.editor.distractionFree.title");
        self.steps(
            "settings.editor.distractionFree.fontSize", title, (size, 1.), (14., 36.), format!("{size} px"),
            Settings::set_distraction_free_font_size,
        );
        self.steps(
            "settings.editor.distractionFree.width", title, (width, 20.), (500., 1200.), format!("{width} px"),
            Settings::set_distraction_free_width,
        );
        self.named("settings.experience.dfBackground", |s| &mut s.distraction_free_background, &[
            (Background::Default, "settings.experience.dfBg.default"),
            (Background::WarmPaper, "settings.experience.dfBg.warmPaper"),
            (Background::CoolNight, "settings.experience.dfBg.coolNight"),
            (Background::DeepOcean, "settings.experience.dfBg.deepOcean"),
            (Background::ForestMist, "settings.experience.dfBg.forestMist"),
            (Background::SunsetGlow, "settings.experience.dfBg.sunsetGlow"),
            (Background::PureDark, "settings.experience.dfBg.pureDark"),
        ]);
    }

    fn sounds(&mut self) {
        let keyboards = [
            (TypingSound::None, self.texts.get("settings.experience.none")),
            (TypingSound::CherryMx, "Cherry MX Black".into()),
            (TypingSound::CherryMxBrown, "Cherry MX Brown".into()),
        ];
        let about = Some("settings.experience.typingSoundDesc");
        self.choices("settings.experience.typingSound", about, |s| &mut s.typing_sound, keyboards);
        if self.now.typing_sound != TypingSound::None {
            let percent = (self.now.typing_volume * 100.).round();
            self.steps("settings.experience.volume", None, (percent, 5.), (0., 100.), format!("{percent}%"), |s, percent| {
                s.typing_volume = (percent / 100.).clamp(0., 1.);
            });
        }
        self.add("ambient.title", Some("settings.experience.ambientSoundDesc"), Control::Mixer);
    }

    fn about(&mut self) {
        let version = format!("{} {} · {}", self.texts.get("about.version"), version(), *SYSTEM);
        self.rows.push(Row { id: "about", label: "Lettera".into(), about: Some(version.into()), control: Control::Page(None) });
        if update::OFFERED {
            self.named("about.channel", |s| &mut s.update_channel, &[
                (UpdateChannel::Stable, "about.channel.stable"),
                (UpdateChannel::Beta, "about.channel.beta"),
                (UpdateChannel::Dev, "about.channel.dev"),
            ]);
            self.add("about.checkForUpdates", None, Control::Open(|_, cx| update::look(true, cx)));
        }
        self.add("about.whatsNew", None, Control::Open(|window, cx| window.dispatch_action(Box::new(ShowNews), cx)));
        let about = Some("settings.experience.replayWelcomeDesc");
        self.add("settings.experience.replayWelcome", about, Control::Open(|window, cx| window.dispatch_action(Box::new(ShowWelcome), cx)));
        for (key, page) in [
            ("about.links.releases", "https://github.com/ManoloZocco/Lettera/releases"),
            ("about.links.installGuide", "https://github.com/ManoloZocco/Lettera#readme"),
            ("about.links.source", "https://github.com/ManoloZocco/Lettera"),
        ] {
            self.add(key, None, Control::Page(Some(page)));
        }
        let credits = ["about.soundCredit", "about.thesaurusCredit", "about.spellingCredit"].map(|key| self.texts.get(key));
        self.add("about.license", None, Control::Page(None));
        if let Some(license) = self.rows.last_mut() {
            license.about = Some(credits.join("\n").into());
        }
    }

    pub fn folder(&mut self, id: &'static str, about: &str, (none, clear): (&str, &str), path: String, set: fn(&mut Settings, String)) {
        let (none, clear) = (self.texts.get(none), self.texts.get(clear));
        self.add(id, Some(about), Control::Folder { path, none, clear, set });
    }

    fn data(&mut self) {
        let vault = self.now.vault_folder.clone();
        let words = ("settings.vaultData.noVault", "settings.vaultData.clearVault");
        self.folder("settings.vaultData.vault", "settings.vaultData.vaultDesc", words, vault.clone(), |s, path| s.vault_folder = path);
        if !vault.is_empty() {
            self.switch("settings.saving.versionHistory", Some("settings.saving.versionHistoryDesc"), |s| &mut s.version_history);
        }
        self.add("settings.sync.title", Some("settings.sync.description"), Control::Sync);
        let backups = self.now.backup_folder.clone();
        let words = ("settings.saving.noBackupFolder", "settings.saving.disableBackup");
        self.folder("settings.saving.backup", "settings.saving.backupDesc", words, backups.clone(), |s, path| s.backup_folder = path);
        if !backups.is_empty() {
            self.named("settings.saving.interval", |s| &mut s.backup_interval, &[
                (300_000., "settings.saving.every5minutes"),
                (3_600_000., "settings.saving.everyHour"),
                (86_400_000., "settings.saving.daily"),
            ]);
            let open = |window: &mut Window, cx: &mut App| window.dispatch_action(Box::new(ShowBackups), cx);
            self.add("settings.saving.browseBackups", None, Control::Open(open));
        }
        let options = [
            (0., "off"),
            (1000., "1second"),
            (2000., "2seconds"),
            (5000., "5seconds"),
            (15_000., "15seconds"),
            (30_000., "30seconds"),
            (60_000., "1minute"),
        ];
        let options = options.map(|(ms, key)| (ms, self.texts.get(&format!("settings.saving.{key}"))));
        self.choices("settings.saving.autoSave", Some("settings.saving.autoSaveDesc"), |s| &mut s.auto_save_interval, options);
    }

    fn export(&mut self) {
        self.named("settings.export.margins", |s| &mut s.export_pdf_margins, &[
            (PdfMargins::Narrow, "settings.export.margins.narrow"),
            (PdfMargins::Normal, "settings.export.margins.normal"),
            (PdfMargins::Wide, "settings.export.margins.wide"),
        ]);
        let size = self.now.export_pdf_font_size_pt;
        self.steps("settings.export.fontSizePt", None, (size, 1.), (10., 14.), format!("{size} pt"), Settings::set_export_pdf_font_size);
        self.named("settings.export.lineSpacing", |s| &mut s.export_pdf_line_spacing, &[
            (PdfLineSpacing::Single, "settings.export.lineSpacing.single"),
            (PdfLineSpacing::OnePointFive, "settings.export.lineSpacing.onePointFive"),
            (PdfLineSpacing::Double, "settings.export.lineSpacing.double"),
        ]);
        self.named("settings.export.docxStyle", |s| &mut s.export_docx_style, &[
            (DocxStyle::Classic, "settings.export.docxStyle.classic"),
            (DocxStyle::Modern, "settings.export.docxStyle.modern"),
        ]);
    }

    /// The rows of a section that have `wanted` in their words, or all if it is in the name of the section.
    fn of(section: Section, wanted: &str, environment: &Environment) -> Vec<Row> {
        let texts = &environment.texts;
        let mut rows = Rows::new(environment);
        match section {
            Section::General => rows.general(),
            Section::Appearance => rows.appearance(),
            Section::Editor => rows.editor(),
            Section::Writing => rows.writing(),
            Section::Shortcuts => rows.shortcuts(&environment.shortcuts),
            Section::Sounds => rows.sounds(),
            Section::Snippets => {
                let words = environment.snippets.iter().map(|s| format!("{} {}", s.trigger, s.label.as_deref().unwrap_or_default()).into());
                rows.add("settings.tabs.snippets", Some("settings.snippets.description"), Control::Snippets(words.collect()));
            }
            Section::Data => rows.data(),
            Section::Language => {
                let (own, others) = languages(environment);
                rows.choices("settings.language.title", Some("settings.language.description"), |s| &mut s.language, own);
                let vault = !environment.settings.vault_folder.trim().is_empty();
                let place = if vault { "settings.language.communityLocationVault" } else { "settings.language.communityLocationConfig" };
                let none = others.is_empty().then(|| texts.get("settings.language.communityEmpty"));
                rows.choices("settings.language.community", Some(place), |s| &mut s.language, others);
                if let (Some(none), Some(Row { about: Some(about), .. })) = (none, rows.rows.last_mut()) {
                    *about = format!("{about} {none}").into();
                }
            }
            Section::Export => rows.export(),
            Section::About => rows.about(),
        }
        let has = |text: &str| text.to_lowercase().contains(wanted);
        let mut rows = rows.rows;
        if !has(&texts.get(section.key())) {
            rows.retain(|row| {
                let options = match &row.control {
                    Control::Choices(choices) => choices.iter().any(|choice| has(&choice.label)),
                    Control::Snippets(words) => words.iter().any(|words| has(words)),
                    _ => false,
                };
                has(&row.label) || row.about.as_deref().is_some_and(has) || options
            });
        }
        rows
    }
}

/// A language: its code and its name.
type Named = (String, SharedString);

/// The languages of the app, and then those of the community.
pub(crate) fn languages(environment: &Environment) -> ([Named; 2], Vec<Named>) {
    let own = [("it".to_owned(), "Italiano".into()), ("en".to_owned(), "English".into())];
    // A file for one of ours changes its words, and is not another language.
    let others = environment.languages.iter().filter(|language| !["it", "en"].contains(&language.code.as_str()));
    (own, others.map(|language| (language.code.clone(), language.name.clone().into())).collect())
}

/// The fonts of the app, and the one of the system.
pub(crate) fn own_fonts(texts: &Texts) -> [(FontFamily, SharedString); 5] {
    [
        (FontFamily::Literata, "Literata".into()),
        (FontFamily::Inter, "Inter".into()),
        (FontFamily::JetBrainsMono, "JetBrains Mono".into()),
        (FontFamily::SpecialElite, "Special Elite".into()),
        (FontFamily::System, texts.get("themes.font.systemDefault")),
    ]
}

/// Those, and then the ones of the computer.
fn fonts(texts: &Texts, cx: &App) -> Vec<(FontFamily, SharedString)> {
    let own = own_fonts(texts);
    let mut names = crate::fonts::names(cx);
    // Those with a dot are of the system, for itself.
    names.retain(|name| !name.starts_with('.') && own.iter().all(|(_, own)| own != name));
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    let others = names.into_iter().map(|name| (FontFamily::Os(name.clone()), name.into()));
    own.clone().into_iter().chain(others).collect()
}

/// The place in the list of the font of the settings.
fn font_now(fonts: &[(FontFamily, SharedString)], cx: &App) -> Option<usize> {
    let now = &cx.global::<Environment>().settings.font_family;
    fonts.iter().position(|(family, _)| family == now)
}

pub struct SettingsPanel {
    section: Section,
    query: Entity<EditorView>,
    wanted: String,
    fonts: Rc<Vec<(FontFamily, SharedString)>>,
    /// Around everything: the keys do not go to the window below.
    focus: FocusHandle,
    /// Around each row, to know which one the keys are in.
    rows: Vec<FocusHandle>,
    scroll: ScrollHandle,
    font_scroll: UniformListScrollHandle,
    tabs: [FocusHandle; Section::ALL.len()],
    message: Option<SharedString>,
    mixer: Entity<Mixer>,
    snippets: Entity<SnippetList>,
    sync: Option<Entity<SyncPanel>>,
    /// The command that waits for its keys, those that it has got, and who listens to them.
    waiting: Option<(&'static Shortcut, Option<String>, Subscription)>,
    /// Where the keys of a command are, or were, being chosen.
    waiting_focus: FocusHandle,
    waiting_at: Option<&'static str>,
    /// The look of the documents.
    example: Style,
    _events: Subscription,
}

impl EventEmitter<Done> for SettingsPanel {}

impl Focusable for SettingsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tabs[self.section as usize].clone()
    }
}

fn choices(row: &Row, choices: &[Choice], colors: &Palette) -> AnyElement {
    let choices = choices.iter().cloned().enumerate().map(|(ix, choice)| {
        let set = choice.set;
        option((row.id, ix), choice.label.clone(), choice.selected, colors)
            .children(choice.swatch.map(|swatch| div().size(px(12.)).rounded_full().bg(color(swatch))))
            .child(choice.label)
            .on_click(move |_, _, cx| change(cx, |settings| set(settings)))
    });
    div()
        .id(row.id)
        .role(Role::Group)
        .aria_label(row.label.clone())
        .flex()
        .flex_wrap()
        .gap_1()
        .children(choices)
        .into_any_element()
}

/// What changes one of the settings, wherever it is shown.
pub(crate) fn control(row: &Row, colors: &Palette, cx: &App) -> AnyElement {
    match &row.control {
        Control::Switch(on, set) => {
            let set = set.clone();
            switch(row.id, row.label.clone(), *on, colors)
                .when_some(row.about.clone(), |switch, about| switch.aria_description(about))
                .on_click(move |_, _, cx| change(cx, |settings| set(settings)))
                .into_any_element()
        }
        Control::Steps { value, range, text, less, more } => {
            let (less, more) = (less.clone(), more.clone());
            let step: Step = Rc::new(move |up, _, cx| change(cx, |settings| if up { more(settings) } else { less(settings) }));
            steps(row.id, row.label.clone(), (*value, text.clone()), *range, step, colors).into_any_element()
        }
        Control::Folder { path, none, clear, set } => {
            let set = *set;
            let shown = if path.is_empty() { none.clone() } else { path.clone().into() };
            let browse = cx.global::<Environment>().texts.get("common.browse");
            let outline = |id: (&'static str, usize), name: &SharedString| {
                button(id, name.clone(), colors).border_1().border_color(color(colors.border)).child(name.clone())
            };
            let browse = outline((row.id, 0), &browse)
                .debug_selector(|| row.id.to_owned())
                .aria_description(row.label.clone())
                .on_click(move |_, _, cx| choose_folder(set, cx));
            let clear = (!path.is_empty()).then(|| {
                outline((row.id, 1), clear)
                    .debug_selector(|| format!("{}-clear", row.id))
                    .on_click(move |_, _, cx| change(cx, |settings| set(settings, String::new())))
            });
            div()
                .id(row.id)
                .role(Role::Group)
                .aria_label(format!("{}: {shown}", row.label))
                .flex()
                .flex_col()
                .items_end()
                .gap_1p5()
                .w(px(240.))
                .child(div().w_full().truncate().text_color(color(colors.muted_foreground)).child(shown))
                .child(div().flex().gap_1().children(clear).child(browse))
                .into_any_element()
        }
        Control::Page(Some(page)) => {
            let (page, shown) = (*page, "↗");
            button(row.id, row.label.clone(), colors)
                .debug_selector(|| row.id.to_owned())
                .role(Role::Link)
                .border_1()
                .border_color(color(colors.border))
                .child(shown)
                .on_click(move |_, _, cx| cx.open_url(page))
                .into_any_element()
        }
        Control::Open(open) => {
            let (open, name) = (*open, cx.global::<Environment>().texts.get("settings.saving.open"));
            button(row.id, row.label.clone(), colors)
                .debug_selector(|| row.id.to_owned())
                .border_1()
                .border_color(color(colors.border))
                .child(name)
                .on_click(move |_, window, cx| open(window, cx))
                .into_any_element()
        }
        Control::Choices(choices) => self::choices(row, choices, colors),
        // They need a place of their own.
        Control::Keys { .. } | Control::FirstKeys | Control::Fonts | Control::Mixer | Control::Snippets(_) | Control::Sync | Control::Page(None) => div().into_any_element(),
    }
}

/// Asks for a folder, for one of the settings.
pub(crate) fn choose_folder(set: fn(&mut Settings, String), cx: &mut App) {
    let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
    let path = cx.prompt_for_paths(options);
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = path.await
            && let Some(path) = paths.into_iter().next()
        {
            let path = path.to_string_lossy().into_owned();
            let mut then = cx.update(|cx| cx.global::<Environment>().settings.clone());
            let vault = then.vault_folder.clone();
            set(&mut then, path.clone());
            if then.vault_folder != vault && !crate::sync::may_change_vault(then.vault_folder, cx).await {
                return;
            }
            cx.update(|cx| change(cx, |settings| set(settings, path)));
        }
    })
    .detach();
}

/// Changes the settings, and how every window looks.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let environment = cx.global_mut::<Environment>();
    let language = environment.settings.language.clone();
    let vault = environment.settings.vault_folder.clone();
    let backups = |settings: &Settings| (settings.backup_folder.clone(), settings.backup_interval);
    let before = backups(&environment.settings);
    environment.change(change);
    let saved = environment.save();
    let mut new_language = environment.settings.language != language;
    if environment.settings.vault_folder != vault {
        // A vault can have its own translations, also of the language of now.
        environment.find_languages();
        new_language |= environment.languages.iter().any(|own| own.code == environment.settings.language);
    }
    if new_language {
        environment.take_words();
        menus::in_the_menu_bar(cx);
    }
    if backups(&cx.global::<Environment>().settings) != before {
        backup::schedule(cx);
    }
    sound::follow(cx);
    changed(new_language, saved.then_some(()).ok_or(MACHINE), cx);
}

/// Tells every window. `saved` is an error with the name of the file that could not be written.
pub fn changed(new_language: bool, saved: Result<(), &'static str>, cx: &mut App) {
    // The window that asks is busy until this is over.
    cx.defer(move |cx| {
        for window in cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()) {
            window
                .update(cx, |this, window, cx| {
                    this.settings_changed(new_language, window, cx);
                    if let Err(name) = saved {
                        let text = cx.global::<Environment>().texts.with("save.failed", "name", name);
                        this.notify("settings", text, None, None, cx);
                    }
                })
                .ok();
        }
    });
}

impl SettingsPanel {
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let texts = &cx.global::<Environment>().texts;
        let placeholder = texts.get("settings.search.placeholder");
        let fonts = Rc::new(fonts(texts, cx));
        let example = look::style(false, &look::palette(window, cx), cx);
        let font_scroll = UniformListScrollHandle::new();
        if let Some(at) = font_now(&fonts, cx) {
            font_scroll.scroll_to_item(at, ScrollStrategy::Center);
        }
        let query = cx.new(|cx| EditorView::field(doc, placeholder.clone(), placeholder, style, window, cx));
        let scroll = ScrollHandle::new();
        let mixer = cx.new(|cx| Mixer::new(None, scroll.clone(), cx));
        let snippets = cx.new(|cx| SnippetList::new(scroll.clone(), cx));
        let sync = SyncPanel::new(scroll.clone(), window, cx);
        Some(cx.new(|cx| {
            let events = cx.subscribe(&query, |this: &mut Self, field, event, cx| {
                if matches!(event, EditorEvent::Changed) {
                    this.wanted = field.read(cx).text().trim().to_lowercase();
                    let visible = this.visible(cx);
                    // What is found may be in another section.
                    if !visible.contains(&this.section)
                        && let Some(first) = visible.first()
                    {
                        this.section = *first;
                    }
                    cx.notify();
                }
            });
            Self {
                section: Section::General,
                query,
                wanted: String::new(),
                fonts,
                focus: cx.focus_handle(),
                rows: Vec::new(),
                scroll,
                font_scroll,
                tabs: std::array::from_fn(|_| cx.focus_handle()),
                message: None,
                mixer,
                snippets,
                sync,
                waiting: None,
                waiting_focus: cx.focus_handle(),
                waiting_at: None,
                example,
                _events: events,
            }
        }))
    }

    /// After a change of the theme.
    pub fn restyle(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.example = look::style(false, &look::palette(window, cx), cx);
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        self.query.update(cx, |query, cx| query.set_style(style, cx));
        cx.notify();
    }

    fn visible(&self, cx: &App) -> Vec<Section> {
        let environment = cx.global::<Environment>();
        let found = |section: &Section| self.wanted.is_empty() || !Rows::of(*section, &self.wanted, environment).is_empty();
        Section::ALL.into_iter().filter(found).collect()
    }

    pub(crate) fn show(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.section = section;
        self.waiting = None;
        self.scroll.set_offset(gpui::Point::default());
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    fn tab_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible(cx);
        let Some(at) = visible.iter().position(|section| *section == self.section) else { return };
        let to = match event.keystroke.key.as_str() {
            "down" => (at + 1) % visible.len(),
            "up" => (at + visible.len() - 1) % visible.len(),
            "home" => 0,
            "end" => visible.len() - 1,
            _ => return,
        };
        cx.stop_propagation();
        self.show(visible[to], window, cx);
    }

    /// The keys stay in the panel.
    fn step(&self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !step_inside(&self.focus, next, window, cx) {
            window.focus(&self.focus_handle(cx), cx);
        } else if let Some(row) = self.rows.iter().position(|row| row.contains_focused(window, cx)) {
            // It may be below what is on the screen. What is higher than it does this by itself.
            if self.scroll.bounds_for_item(row).is_none_or(|row| row.size.height <= self.scroll.bounds().size.height) {
                self.scroll.scroll_to_item(row);
            }
        }
    }

    fn control(&self, row: &Row, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        match &row.control {
            Control::Keys { shortcut, keys, chosen } => self.keys(row, shortcut, keys, *chosen, colors, cx),
            Control::FirstKeys => {
                let name = cx.global::<Environment>().texts.get("common.reset");
                button(row.id, row.label.clone(), colors)
                    .debug_selector(|| row.id.to_owned())
                    .border_1()
                    .border_color(color(colors.border))
                    .child(name)
                    .on_click(cx.listener(|this, _, window, cx| {
                        keys::reset(None, cx);
                        window.focus(&this.focus_handle(cx), cx);
                    }))
                    .into_any_element()
            }
            _ => control(row, colors, cx),
        }
    }

    // The keys of the commands.

    fn wait_for_keys(&mut self, shortcut: &'static Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // Before the commands that have those keys now.
        let events = cx.intercept_keystrokes(move |event, window, cx| {
            this.update(cx, |this, cx| this.key_came(&event.keystroke, window, cx)).ok();
        });
        self.waiting = Some((shortcut, None, events));
        window.focus(&self.waiting_focus, cx);
        cx.notify();
    }

    fn key_came(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting.is_none() || !self.focus.contains_focused(window, cx) {
            return;
        }
        let bare = !key.modifiers.modified();
        let in_place = self.waiting_focus.is_focused(window);
        match key.key.as_str() {
            // The keys still go around, and press what they are on.
            "tab" if !key.modifiers.platform && !key.modifiers.control && !key.modifiers.alt => return,
            "enter" | "space" if bare && !in_place => return,
            "escape" if bare => self.end_keys(false, window, cx),
            "enter" if bare => self.end_keys(true, window, cx),
            _ => {
                if let Some(keys) = keys::pressed(key, window.modifiers())
                    && let Some((_, got, _)) = &mut self.waiting
                {
                    *got = Some(keys);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn end_keys(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        if wanted && self.waiting.as_ref().is_some_and(|(_, got, _)| got.is_none()) {
            return;
        }
        let Some((shortcut, got, _)) = self.waiting.take() else { return };
        if let Some(keys) = got.filter(|_| wanted) {
            keys::choose(shortcut, &keys, cx);
        }
        window.focus(&self.waiting_focus, cx);
        cx.notify();
    }

    fn keys(&self, row: &Row, shortcut: &'static Shortcut, keys: &str, chosen: bool, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let outline = |id: (&'static str, usize), name: SharedString| {
            button(id, name, colors).border_1().border_color(color(colors.border))
        };
        let is_last = self.waiting_at == Some(shortcut.key);
        let line = div().flex().flex_wrap().justify_end().items_center().gap_1p5();
        if let Some((_, got, _)) = self.waiting.as_ref().filter(|(waiting, ..)| waiting.key == shortcut.key) {
            let shown = got.as_deref().map_or_else(|| texts.get("settings.shortcuts.pressKey"), keys::shown);
            let taken = got.as_deref().and_then(|got| keys::taken(got, shortcut, &environment.shortcuts));
            let taken = taken.map(|other| texts.with("settings.shortcuts.swapConflict", "action", &texts.get(other.key)));
            let said = taken.as_ref().map_or_else(|| shown.clone(), |taken| format!("{shown}. {taken}").into());
            let (ok, cancel) = (texts.get("common.ok"), texts.get("common.cancel"));
            let place = div()
                .id("keys-place")
                .debug_selector(|| "keys-place".to_owned())
                .role(Role::Status).spoken()
                .aria_label(format!("{}: {said}", row.label))
                .track_focus(&self.waiting_focus)
                .px_2()
                .py_1()
                .rounded_lg()
                .border_2()
                .border_color(color(colors.primary))
                .child(shown);
            return line
                .child(place)
                .children(taken.map(|taken| div().text_size(px(12.)).text_color(color(colors.destructive)).child(taken)))
                .when(got.is_some(), |line| {
                    line.child(outline((row.id, 1), ok.clone()).debug_selector(|| "keys-ok".into()).child(ok).on_click(cx.listener(|this, _, window, cx| {
                        this.end_keys(true, window, cx);
                    })))
                })
                .child(outline((row.id, 2), cancel.clone()).debug_selector(|| "keys-cancel".into()).child(cancel).on_click(cx.listener(|this, _, window, cx| {
                    this.end_keys(false, window, cx);
                })))
                .into_any_element();
        }
        let (shown, said) = if keys.is_empty() { ("—".into(), texts.get("settings.shortcuts.unassigned")) } else { (keys::shown(keys), keys::shown(keys)) };
        let reset = texts.get("common.reset");
        line.when(chosen, |line| {
            line.child(
                button((row.id, 3_usize), format!("{reset}: {}", row.label).into(), colors)
                    .debug_selector(|| format!("{}-reset", row.id))
                    .text_color(color(colors.muted_foreground))
                    .child(reset)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        keys::reset(Some(shortcut), cx);
                        // This button goes away: the keys would be nowhere.
                        this.waiting_at = Some(shortcut.key);
                        window.focus(&this.waiting_focus, cx);
                    })),
            )
        })
        .child(
            outline((row.id, 0), format!("{}: {said}", row.label).into())
                .debug_selector(|| row.id.to_owned())
                .when(is_last, |button| button.track_focus(&self.waiting_focus))
                .min_w(px(60.))
                .child(shown)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.waiting_at = Some(shortcut.key);
                    this.wait_for_keys(shortcut, window, cx);
                })),
        )
        .into_any_element()
    }

    fn font_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let now = font_now(&self.fonts, cx);
        let last = self.fonts.len().saturating_sub(1);
        let to = match event.keystroke.key.as_str() {
            "down" => now.map_or(0, |at| last.min(at + 1)),
            "up" => now.map_or(0, |at| at.saturating_sub(1)),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.font_scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        let family = self.fonts[to].0.clone();
        change(cx, |settings| settings.font_family = family);
    }

    /// The fonts, in a list, and a line written with the one of now.
    fn font_list(&self, row: &Row, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let example = cx.global::<Environment>().texts.get("settings.editor.fontPreview");
        let (fonts, colors_, ring) = (self.fonts.clone(), *colors, color(colors.primary));
        let chosen = font_now(&fonts, cx).map(|at| fonts[at].1.clone()).unwrap_or_default();
        let list = uniform_list("fonts", fonts.len(), move |range, _, cx| {
            let now = cx.global::<Environment>().settings.font_family.clone();
            range
                .map(|ix| {
                    let (family, name) = fonts[ix].clone();
                    choice("font", ix, fonts.len(), family == now, name.clone(), &colors_)
                        .h(px(26.))
                        .child(name)
                        .on_click(move |_, _, cx| change(cx, |settings| settings.font_family = family.clone()))
                })
                .collect::<Vec<_>>()
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id(row.id)
                    .role(Role::ListBox)
                    .aria_label(row.label.clone())
                    .aria_value(chosen)
                    .tab_index(0)
                    .focus_visible(move |s| s.border_color(ring))
                    .on_key_down(cx.listener(|this, event, _, cx| this.font_key(event, cx)))
                    .h(px(140.))
                    .rounded_lg()
                    .border_1()
                    .border_color(color(colors.border))
                    .child(list.track_scroll(&self.font_scroll).size_full()),
            )
            .child(
                div()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(color(colors.border))
                    .bg(color(colors.background))
                    .font_family(self.example.font.clone())
                    .text_size(self.example.size)
                    .line_height(gpui::relative(1.5))
                    .child(example),
            )
            .into_any_element()
    }

    fn row(&self, row: Row, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let quiet = color(colors.muted_foreground);
        // A control says its name, and a switch also its explanation: the others are texts to read.
        let is_text = matches!(row.control, Control::Page(None));
        let about = row.about.clone().map(|about| match row.control {
            Control::Switch(..) => div().child(about).into_any_element(),
            // Two of them may say the same.
            _ => plain(about).id((row.id, 100usize)).into_any_element(),
        });
        let words = div()
            .flex_1()
            .min_w(px(140.))
            .child(if is_text { plain(row.label.clone()).into_any_element() } else { row.label.clone().into_any_element() })
            .children(about.map(|about| div().mt_0p5().text_size(px(12.)).text_color(quiet).child(about)));
        let line = div().flex().items_start().gap_4().child(words);
        if matches!(row.control, Control::Fonts) {
            let list = self.font_list(&row, colors, cx);
            return div().flex().flex_col().gap_2().child(line).child(list).into_any_element();
        }
        if matches!(row.control, Control::Mixer) {
            return div().flex().flex_col().gap_3().child(line).child(self.mixer.clone()).into_any_element();
        }
        if matches!(row.control, Control::Snippets(_)) {
            return div().flex().flex_col().gap_3().child(line).child(self.snippets.clone()).into_any_element();
        }
        if matches!(row.control, Control::Sync) {
            return div().flex().flex_col().gap_3().child(line).children(self.sync.clone()).into_any_element();
        }
        if matches!(row.control, Control::Choices(_)) {
            return line.child(div().max_w(px(330.)).child(control(&row, colors, cx))).into_any_element();
        }
        line.child(self.control(&row, colors, cx)).into_any_element()
    }

    // The file of the settings.

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texts = &cx.global::<Environment>().texts;
        let buttons = [PromptButton::ok(texts.get("settings.reset.action")), PromptButton::cancel(texts.get("common.cancel"))];
        let (question, done) = (texts.get("settings.reset.confirm"), texts.get("settings.reset.success"));
        let answer = window.prompt(PromptLevel::Warning, &question, None, &buttons, cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    change(cx, Settings::reset);
                    this.message = Some(done);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let text = cx.global::<Environment>().settings.to_json();
        let folder = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&folder, Some("lettera-settings.json"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else { return };
            let written = lettera_disk::atomic_write(&path, text.as_bytes());
            let key = if written.is_ok() { "settings.export.success" } else { "settings.export.error" };
            this.update(cx, |this, cx| this.say(key, cx)).ok();
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let path = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = path.await else { return };
            let read = cx.background_spawn(async move {
                let bytes = lettera_disk::read_capped(paths.first()?).ok()?;
                String::from_utf8(bytes).ok()
            });
            let text = read.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                let object = match json::parse(&text) {
                    Ok(Json::Object(object)) => Some(object),
                    _ => None,
                };
                // Any other file of JSON would only reset everything.
                let known = ["themeMode", "fontFamily", "language", "fontSize"];
                let object = object.filter(|object| known.iter().any(|key| object.get(key).is_some()));
                let Some(object) = object else { return this.say("settings.import.error", cx) };
                let mut ids = 0;
                change(cx, |settings| {
                    settings.import(&object, &mut || {
                        ids += 1;
                        format!("mix-{ids}")
                    });
                });
                this.say("settings.import.success", cx);
            })
            .ok();
        })
        .detach();
    }

    fn say(&mut self, key: &str, cx: &mut Context<Self>) {
        self.message = Some(cx.global::<Environment>().texts.get(key));
        cx.notify();
    }

    fn head(&self, title: SharedString, close: SharedString, colors: &Palette, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(color(colors.border))
            .child(
                div().id("settings-title").role(Role::Heading).aria_level(2).aria_label(title.clone()).flex_1().font_weight(FontWeight::MEDIUM).child(title),
            )
            .child(
                div()
                    .id("settings-search")
                    .debug_selector(|| "settings-search".into())
                    .role(Role::Search)
                    .w(px(240.))
                    .h(px(28.))
                    .px_2()
                    .py(px(5.))
                    .rounded_lg()
                    .border_1()
                    .border_color(color(colors.border))
                    .child(self.query.clone()),
            )
            .child(button("settings-close", close, colors).child("×").on_click(cx.listener(|_, _, _, cx| cx.emit(Done))))
    }

    fn sections(&self, visible: &[Section], colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let texts = &cx.global::<Environment>().texts;
        let count = visible.len();
        let tabs = visible.iter().enumerate().map(|(ix, &section)| {
            let (name, selected) = (texts.get(section.key()), section == self.section);
            let ring = color(colors.primary);
            div()
                .id(section.key())
                .debug_selector(|| section.key().to_owned())
                .role(Role::Tab)
                .aria_label(name.clone())
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .track_focus(&self.tabs[section as usize])
                .tab_index(0)
                .tab_stop(selected)
                .px_3()
                .py_1p5()
                .rounded_lg()
                .cursor_pointer()
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(move |s| s.border_color(ring))
                .text_color(color(if selected { colors.primary } else { colors.muted_foreground }))
                .when(selected, |tab| tab.bg(color(colors.primary.with_alpha(0.1))))
                .child(name)
                .on_key_down(cx.listener(|this, event, window, cx| this.tab_key(event, window, cx)))
                .on_click(cx.listener(move |this, _, window, cx| this.show(section, window, cx)))
        });
        div()
            .id("settings-sections")
            .role(Role::TabList)
            .aria_label(texts.get("settings.title"))
            .aria_orientation(Orientation::Vertical)
            .flex()
            .flex_col()
            .flex_none()
            .gap_0p5()
            .w(px(170.))
            .p_2()
            .border_r_1()
            .border_color(color(colors.border))
            .children(tabs)
    }

    fn foot(&self, colors: &Palette, cx: &Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let action = |id: &'static str, key: &str| {
            let name = texts.get(key);
            button(id, name.clone(), colors).debug_selector(|| id.to_owned()).border_1().border_color(color(colors.border)).child(name)
        };
        let message = self.message.clone().unwrap_or_default();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(color(colors.border))
            .child(action("settings-reset", "settings.reset.action").on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))))
            .child(
                div().id("settings-message").role(Role::Status).spoken().aria_label(message.clone()).flex_1().truncate().text_color(color(colors.muted_foreground)).child(message),
            )
            .child(action("settings-import", "settings.import.action").on_click(cx.listener(|this, _, _, cx| this.import(cx))))
            .child(action("settings-export", "settings.export.action").on_click(cx.listener(|this, _, _, cx| this.export(cx))))
    }

    #[cfg(test)]
    pub fn labels(&self, cx: &App) -> Vec<String> {
        let rows = Rows::of(self.section, &self.wanted, cx.global::<Environment>());
        rows.iter().map(|row| row.label.to_string()).collect()
    }

    #[cfg(test)]
    pub fn row_with_keys(&self, window: &Window, cx: &App) -> Option<String> {
        let at = self.rows.iter().position(|row| row.contains_focused(window, cx))?;
        self.labels(cx).get(at).cloned()
    }

    #[cfg(test)]
    pub fn query_focus(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let visible = self.visible(cx);
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let (title, close, none) =
            (texts.get("settings.title"), texts.get("settings.close"), texts.get("settings.search.noResults"));
        let name = texts.get(self.section.key());
        let rows = Rows::of(self.section, &self.wanted, environment);
        self.rows.resize_with(rows.len(), || cx.focus_handle());
        let around = self.rows.clone().into_iter();
        let rows: Vec<_> =
            rows.into_iter().zip(around).map(|(row, focus)| div().track_focus(&focus).child(self.row(row, &colors, cx))).collect();
        let empty = rows.is_empty().then(|| {
            div().id("settings-none").role(Role::Status).spoken().aria_label(none.clone()).text_color(color(colors.muted_foreground)).child(none)
        });
        let body = div()
            .id("settings-body")
            .role(Role::TabPanel)
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_5()
            .flex()
            .flex_col()
            .gap_5()
            .children(rows)
            .children(empty);
        div()
            .key_context("Overlay Lettera")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Done)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000033))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Done)))
            .child(
                div()
                    .id("settings")
                    .track_focus(&self.focus)
                    .role(Role::Dialog)
                    .aria_label(title.clone())
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .flex_col()
                    .w(px(760.))
                    .max_w(gpui::relative(0.96))
                    .h(px(560.))
                    .max_h(gpui::relative(0.92))
                    .overflow_hidden()
                    .rounded_2xl()
                    .shade(Shade::Larger)
                    .bg(color(colors.background))
                    .border_1()
                    .border_color(color(colors.border))
                    .child(self.head(title, close, &colors, cx))
                    .child(div().flex().flex_1().min_h_0().child(self.sections(&visible, &colors, cx)).child(body))
                    .child(self.foot(&colors, cx)),
            )
    }
}
