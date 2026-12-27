//! What the settings are: their sections, in the order of the app of today, and in each one what can be chosen.

use std::rc::Rc;
use std::sync::LazyLock;

use gpui::{App, SharedString, Window};
use lettera_config::location::{self, ConfigLocation};
use lettera_config::settings::*;
use lettera_theme::{Color, Theme};

use crate::keys::{self, Shortcut};
use crate::menus::ShowWelcome;
use crate::writing::Writing;
use crate::{Environment, Texts, pomodoro, update};

/// A change of the settings that a control makes.
pub(crate) type Set = Rc<dyn Fn(&mut Settings)>;

/// The same, with the number that was chosen.
pub(crate) type SetNumber = Rc<dyn Fn(&mut Settings, f64)>;

#[derive(Clone)]
pub(crate) struct Choice {
    pub label: SharedString,
    pub selected: bool,
    pub swatch: Option<Color>,
    pub icon: Option<&'static str>,
    /// Something short after its name.
    pub note: Option<SharedString>,
    pub set: Set,
}

/// How some things to choose from look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Look {
    /// Side by side, in one piece.
    Segments,
    /// In a menu, that opens from a button as wide as this. Without a width it is as wide as the panel.
    Menu(Option<f32>),
    /// Each one on its own, with an edge.
    Options,
    /// The same, but they share the row.
    Shares,
    /// Three in a row, each with its icon.
    Tiles,
    /// Only their colors.
    Swatches,
    /// One below the other.
    List,
    /// The same, with a round sign before each.
    Radios,
}

/// A number on a line.
#[derive(Clone)]
pub(crate) struct Line {
    pub value: f64,
    pub range: (f64, f64),
    pub step: f64,
    pub text: SharedString,
    pub set: SetNumber,
}

pub(crate) enum Control {
    /// If it is on, what a click does, and if it cannot be used now.
    Switch(bool, Set, bool),
    Choices(Look, Vec<Choice>),
    /// A number with its text, and the changes that make it smaller and bigger.
    Steps { value: f64, range: (f64, f64), text: SharedString, less: Set, more: Set },
    /// A number on a line. `reset` is the change that takes it back, with its name.
    Line(Line, Option<(SharedString, Set)>),
    /// The same with its ends written below, as wide as this.
    Marked(Line, f32, [SharedString; 2]),
    /// A number to write.
    Number { line: Line, width: f32, unit: Option<SharedString> },
    /// If the dark theme comes and goes by itself, and when.
    Schedule { on: bool, set: Set, times: [(&'static str, SharedString, Line); 2], note: SharedString },
    /// The backgrounds of a page without distractions.
    Papers(Vec<(Background, Choice)>),
    /// A folder of the user, what to say without one and how to have none; and something else about it.
    Folder { path: String, none: SharedString, clear: SharedString, set: fn(&mut Settings, String), with: Option<Box<Row>> },
    /// Something to open, with what its button says.
    Open(SharedString, fn(&mut Window, &mut App)),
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
    /// The backups that there are.
    Backups,
    /// Some numbers to look at, each with its name.
    Figures(Vec<(String, SharedString)>),
    /// The name of the app, its version, and what it runs on.
    Identity,
    /// What one can do with the versions of the app.
    Versions,
    /// The pages of the web about the app.
    Links(Vec<(&'static str, SharedString, &'static str)>),
    /// Something to read.
    Text,
}

/// Where a control is, and how what it is called looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// At the end of the row of its name.
    Beside,
    /// Below its name.
    Below,
    /// Below its name, that is written as a title.
    Titled,
    /// The same, with a small name.
    Noted,
    /// Alone: the name is only said.
    Alone,
}

/// Something to choose, with its name.
pub(crate) struct Row {
    pub id: &'static str,
    pub label: SharedString,
    pub about: Option<SharedString>,
    pub place: Place,
    /// In which part of the section it is.
    pub part: usize,
    pub control: Control,
}

/// Some rows that are together.
#[derive(Default)]
pub(crate) struct Part {
    pub title: Option<SharedString>,
    /// If a line divides it from what is above.
    pub lined: bool,
    /// Between its rows.
    pub gap: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Editor,
    Writing,
    Sounds,
    Data,
    Shortcuts,
    Snippets,
    Daily,
    Language,
    Export,
    About,
}

impl Section {
    pub(crate) const ALL: [Self; 12] = [
        Self::General, Self::Appearance, Self::Editor, Self::Writing, Self::Sounds, Self::Data, Self::Shortcuts, Self::Snippets, Self::Daily,
        Self::Language, Self::Export, Self::About,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::General => "settings.tabs.general",
            Self::Appearance => "settings.tabs.appearance",
            Self::Editor => "settings.tabs.editor",
            Self::Writing => "settings.tabs.writingModes",
            Self::Sounds => "settings.tabs.sounds",
            Self::Data => "settings.tabs.vaultData",
            Self::Shortcuts => "settings.tabs.shortcuts",
            Self::Snippets => "settings.tabs.snippets",
            Self::Daily => "settings.tabs.dailyWriting",
            Self::Language => "settings.tabs.language",
            Self::Export => "settings.tabs.export",
            Self::About => "settings.tabs.about",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::General => "sliders-horizontal",
            Self::Appearance => "palette",
            Self::Editor => "type",
            Self::Writing => "align-center",
            Self::Sounds => "headphones",
            Self::Data => "save",
            Self::Shortcuts => "keyboard",
            Self::Snippets => "text-cursor-input",
            Self::Daily => "chart-column",
            Self::Language => "languages",
            Self::Export => "file-output",
            Self::About => "info",
        }
    }

    /// Between its parts.
    pub(crate) fn gap(self) -> f32 {
        match self {
            Self::General | Self::Writing | Self::Sounds | Self::Daily => 32.,
            Self::Editor | Self::Shortcuts => 20.,
            Self::About => 16.,
            _ => 24.,
        }
    }
}

/// The version of the app: the releases write it there.
pub(crate) fn version() -> &'static str {
    let manifest = include_str!("../../../src-tauri/Cargo.toml");
    manifest.lines().find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"')).unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// The system, for who tells about a defect.
pub(crate) static SYSTEM: LazyLock<String> = LazyLock::new(|| {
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

/// From which version of the sources the app was made.
pub(crate) fn commit() -> &'static str {
    option_env!("GITHUB_SHA").and_then(|sha| sha.get(..7)).unwrap_or("local")
}

/// Makes the rows from the settings of now.
pub(crate) struct Rows<'a> {
    pub texts: &'a Texts,
    pub now: Settings,
    pub rows: Vec<Row>,
    pub parts: Vec<Part>,
}

const PARAGRAPHS: [(Spacing, &str); 3] =
    [(Spacing::Compact, "settings.editor.compact"), (Spacing::Normal, "settings.editor.normal"), (Spacing::Airy, "settings.editor.airy")];

fn icon(theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::Auto => "monitor",
        ThemeMode::Light => "sun",
        ThemeMode::Dark => "moon",
        ThemeMode::Sepia => "book-open",
        ThemeMode::Paper => "file-text",
        ThemeMode::Nord => "snowflake",
        ThemeMode::Dracula => "ghost",
        ThemeMode::SolarizedDark => "tree-palm",
        ThemeMode::HighContrastLight | ThemeMode::HighContrastDark => "eye",
    }
}

impl<'a> Rows<'a> {
    pub fn new(environment: &'a Environment) -> Self {
        Self { texts: &environment.texts, now: environment.settings.clone(), rows: Vec::new(), parts: Vec::new() }
    }

    /// From here on the rows are in a new part.
    fn part(&mut self, title: Option<&str>, gap: f32) -> &mut Part {
        let title = title.map(|key| self.texts.get(key));
        self.parts.push(Part { title, lined: false, gap });
        let last = self.parts.len() - 1;
        &mut self.parts[last]
    }

    fn add(&mut self, id: &'static str, about: Option<&str>, control: Control) {
        self.place(Place::Beside, id, about, control);
    }

    fn place(&mut self, place: Place, id: &'static str, about: Option<&str>, control: Control) {
        let about = about.map(|key| self.texts.get(key));
        let part = self.parts.len().saturating_sub(1);
        self.rows.push(Row { id, label: self.texts.get(id), about, place, part, control });
    }

    fn switch(&mut self, id: &'static str, about: Option<&str>, field: fn(&mut Settings) -> &mut bool) {
        let on = *field(&mut self.now);
        self.add(id, about, Control::Switch(on, Rc::new(move |settings| *field(settings) = !on), false));
    }

    fn choices_of<T: Clone + PartialEq + 'static>(
        &mut self,
        field: fn(&mut Settings) -> &mut T,
        options: impl IntoIterator<Item = (T, SharedString)>,
    ) -> Vec<Choice> {
        let now = field(&mut self.now).clone();
        let choice = |(value, label): (T, SharedString)| Choice {
            label,
            selected: value == now,
            swatch: None,
            icon: None,
            note: None,
            set: Rc::new(move |settings| *field(settings) = value.clone()),
        };
        options.into_iter().map(choice).collect()
    }

    pub fn choices<T: Clone + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        about: Option<&str>,
        field: fn(&mut Settings) -> &mut T,
        options: impl IntoIterator<Item = (T, SharedString)>,
    ) {
        let choices = self.choices_of(field, options);
        self.add(id, about, Control::Choices(Look::Options, choices));
    }

    /// The same, with the names of the options in the texts.
    fn named<T: Clone + PartialEq + 'static>(&mut self, look: Look, id: &'static str, field: fn(&mut Settings) -> &mut T, options: &[(T, &str)]) {
        let options: Vec<_> = options.iter().map(|(value, key)| (value.clone(), self.texts.get(key))).collect();
        let choices = self.choices_of(field, options);
        self.add(id, None, Control::Choices(look, choices));
    }

    /// The row that was added last.
    fn last(&mut self, change: impl FnOnce(&mut Row, &Texts)) {
        if let Some(row) = self.rows.last_mut() {
            change(row, self.texts);
        }
    }

    pub fn spacing(&mut self, id: &'static str, field: fn(&mut Settings) -> &mut Spacing) {
        self.named(Look::Segments, id, field, &PARAGRAPHS);
    }

    pub fn steps(&mut self, id: &'static str, about: Option<&str>, (value, step): (f64, f64), range: (f64, f64), text: String, set: fn(&mut Settings, f64)) {
        let to = |value: f64| -> Set { Rc::new(move |settings| set(settings, value)) };
        self.add(id, about, Control::Steps { value, range, text: text.into(), less: to(value - step), more: to(value + step) });
    }

    fn line(&mut self, id: &'static str, about: Option<&str>, (value, step): (f64, f64), range: (f64, f64), text: String, set: fn(&mut Settings, f64)) {
        self.add(id, about, Control::Line(Line { value, range, step, text: text.into(), set: Rc::new(set) }, None));
    }

    fn general(&mut self) {
        self.part(Some("settings.general.startup"), 16.);
        self.named(Look::Menu(Some(224.)), "settings.about.startupMode", |s| &mut s.skip_start_screen, &[
            (false, "settings.about.startupMode.startScreen"),
            (true, "settings.about.startupMode.blankSheet"),
        ]);
        self.switch("settings.saving.restoreSession", Some("settings.saving.restoreSessionDesc"), |s| &mut s.restore_session);
        self.part(Some("settings.general.sidebar"), 16.);
        self.named(Look::Segments, "settings.editor.sidebarFileView", |s| &mut s.sidebar_file_view, &[
            (SidebarFileView::Tree, "settings.editor.sidebarFileView.tree"),
            (SidebarFileView::Card, "settings.editor.sidebarFileView.card"),
        ]);
        self.last(|row, texts| row.about = Some(texts.get("settings.editor.sidebarFileViewDesc")));
        let limit = self.now.recent_files_limit;
        let about = Some("settings.editor.recentFilesLimitDesc");
        self.line("settings.editor.recentFilesLimit", about, (limit, 1.), (1., 20.), limit.to_string(), Settings::set_recent_files_limit);
    }

    fn shortcuts(&mut self, chosen: &[(String, String)]) {
        for group in ["file", "edit", "format", "headings", "view", "writingModes"] {
            self.part(Some(&format!("keybindings.group.{group}")), 2.);
            for shortcut in keys::ALL.iter().filter(|shortcut| shortcut.group() == group) {
                let (keys, chosen) = shortcut.now(chosen);
                self.place(Place::Alone, shortcut.key, None, Control::Keys { shortcut, keys, chosen });
            }
        }
        if !chosen.is_empty() {
            self.part(None, 0.).lined = true;
            self.place(Place::Alone, "settings.shortcuts.resetAll", None, Control::FirstKeys);
        }
    }

    /// The theme and the accent color, called `theme` and `accent` in the texts.
    pub fn colors(&mut self, theme: &'static str, accent: &'static str) {
        let name = |mode: &ThemeMode| (*mode, self.texts.get(&format!("themes.{}", mode.as_str())));
        let themes: Vec<_> = ThemeMode::ALL.iter().map(name).collect();
        let mut themes = self.choices_of(|s| &mut s.theme_mode, themes);
        for (choice, theme) in themes.iter_mut().zip(ThemeMode::ALL) {
            choice.icon = Some(icon(*theme));
        }
        self.place(Place::Titled, theme, None, Control::Choices(Look::Tiles, themes));
        let name = |color: &AccentColor| (*color, self.texts.get(&format!("themes.accent.{}", color.as_str())));
        let accents: Vec<_> = AccentColor::ALL.iter().map(name).collect();
        let mut accents = self.choices_of(|s| &mut s.accent_color, accents);
        for (choice, color) in accents.iter_mut().zip(AccentColor::ALL) {
            choice.swatch = Some(lettera_theme::accent_colors(*color, false).0);
        }
        let fixed = Theme::resolve(self.now.theme_mode, false).has_fixed_palette();
        self.place(Place::Titled, accent, fixed.then_some("settings.appearance.accentColorFixed"), Control::Choices(Look::Swatches, accents));
    }

    fn appearance(&mut self) {
        self.part(None, 24.);
        self.colors("settings.appearance.theme", "settings.appearance.accentColor");
        /// A time of the day, as its minutes.
        fn time(id: &'static str, texts: &Texts, now: &str, field: fn(&mut Settings) -> &mut String) -> (&'static str, SharedString, Line) {
            let value = f64::from(lettera_theme::time(now).unwrap_or(0));
            let set = move |settings: &mut Settings, minutes: f64| *field(settings) = clock(minutes);
            (id, texts.get(id), Line { value, range: (0., 24. * 60. - 1.), step: 15., text: clock(value).into(), set: Rc::new(set) })
        }
        let schedule = self.now.theme_schedule.clone();
        let times = [
            time("settings.appearance.themeSchedule.from", self.texts, &schedule.dark_from, |s| &mut s.theme_schedule.dark_from),
            time("settings.appearance.themeSchedule.to", self.texts, &schedule.dark_to, |s| &mut s.theme_schedule.dark_to),
        ];
        let (on, note) = (schedule.enabled, self.texts.get("settings.appearance.themeSchedule.note"));
        let set: Set = Rc::new(move |settings| settings.theme_schedule.enabled = !on);
        let about = Some("settings.appearance.themeSchedule.description");
        self.place(Place::Alone, "settings.appearance.themeSchedule.title", about, Control::Schedule { on, set, times, note });
    }

    fn editor(&mut self) {
        self.part(None, 20.);
        self.place(Place::Alone, "settings.editor.fontFamily", None, Control::Fonts);
        let (size, zoom) = (self.now.font_size, self.now.editor_zoom);
        let about = Some("settings.editor.fontSizeDesc");
        self.steps("settings.editor.fontSize", about, (size, 1.), (12., 28.), size.to_string(), Settings::set_font_size);
        let percent = (zoom * 100.).round();
        let about = Some("settings.editor.editorZoomDesc");
        self.line("settings.editor.editorZoom", about, (percent, 5.), (75., 150.), format!("{percent}%"), |s, percent| {
            s.set_editor_zoom(percent / 100.);
        });
        self.last(|row, texts| {
            if let Control::Line(_, reset) = &mut row.control {
                *reset = Some((texts.get("settings.editor.resetZoom"), Rc::new(|s| s.set_editor_zoom(1.))));
            }
        });
        self.spacing("settings.editor.lineHeight", |s| &mut s.line_height);
        self.spacing("settings.editor.headingSpacing", |s| &mut s.heading_spacing);
        self.spacing("settings.editor.paragraphSpacing", |s| &mut s.paragraph_spacing);
        self.spacing("settings.editor.listSpacing", |s| &mut s.list_spacing);
        self.spacing("settings.editor.listItemSpacing", |s| &mut s.list_item_spacing);
        self.named(Look::Segments, "settings.editor.editorWidth", |s| &mut s.editor_width, &[
            (EditorWidth::Narrow, "settings.editor.narrow"),
            (EditorWidth::Normal, "settings.editor.normal"),
            (EditorWidth::Wide, "settings.editor.wide"),
            (EditorWidth::Full, "settings.editor.full"),
        ]);
        self.named(Look::Segments, "settings.editor.paragraphIndent", |s| &mut s.paragraph_indent, &[
            (ParagraphIndent::None, "settings.editor.none"),
            (ParagraphIndent::FirstLine, "settings.editor.firstLine"),
        ]);
        self.switch("settings.editor.spellcheck", None, |s| &mut s.spellcheck);
        self.switch("settings.editor.smartTypography", None, |s| &mut s.smart_typography);
        self.switch("settings.editor.autoCloseBrackets", None, |s| &mut s.auto_close_brackets);
        let about = Some("settings.editor.thesaurusAdaptFormHint");
        self.switch("settings.editor.thesaurusAdaptForm", about, |s| &mut s.thesaurus_adapt_form);
        self.switch("settings.editor.mermaidSplitView", None, |s| &mut s.mermaid_split_view);
    }

    fn writing(&mut self) {
        self.part(Some("settings.writingModes.focus"), 16.);
        self.named(Look::Segments, "settings.editor.focusScope.title", |s| &mut s.focus_mode_scope, &[
            (FocusScope::Sentence, "settings.editor.focusScope.sentence"),
            (FocusScope::Paragraph, "settings.editor.focusScope.paragraph"),
            (FocusScope::Line, "settings.editor.focusScope.line"),
        ]);
        let percent = (self.now.focus_mode_opacity * 100.).round();
        let about = Some("settings.editor.focusOpacity.description");
        self.line("settings.editor.focusOpacity.label", about, (percent, 5.), (0., 80.), format!("{percent}%"), |s, percent| {
            s.set_focus_mode_opacity(percent.clamp(0., 80.) / 100.);
        });
        self.part(Some("settings.tabs.typewriter"), 16.);
        self.named(Look::Shares, "settings.typewriter.positionLabel", |s| &mut s.typewriter_position, &[
            (0.33, "settings.typewriter.positionTop"),
            (0.5, "settings.typewriter.positionCenter"),
            (0.66, "settings.typewriter.positionBottom"),
        ]);
        self.last(|row, texts| (row.place, row.about) = (Place::Below, Some(texts.get("settings.typewriter.positionDescription"))));
        let about = Some("settings.typewriter.scrollOnClickDescription");
        self.switch("settings.typewriter.scrollOnClickLabel", about, |s| &mut s.typewriter_scroll_on_click);
        self.part(Some("settings.editor.distractionFree.title"), 16.);
        let (size, width) = (self.now.distraction_free_font_size, self.now.distraction_free_width);
        self.steps(
            "settings.editor.distractionFree.fontSize", None, (size, 1.), (14., 24.), format!("{size}px"),
            Settings::set_distraction_free_font_size,
        );
        self.line(
            "settings.editor.distractionFree.width", None, (width, 10.), (520., 920.), format!("{width}px"),
            Settings::set_distraction_free_width,
        );
        let papers = [
            (Background::Default, "default"),
            (Background::WarmPaper, "warmPaper"),
            (Background::CoolNight, "coolNight"),
            (Background::DeepOcean, "deepOcean"),
            (Background::ForestMist, "forestMist"),
            (Background::SunsetGlow, "sunsetGlow"),
            (Background::PureDark, "pureDark"),
        ];
        let names = papers.map(|(paper, key)| (paper, self.texts.get(&format!("settings.experience.dfBg.{key}"))));
        let choices = self.choices_of(|s| &mut s.distraction_free_background, names);
        let papers = papers.iter().map(|(paper, _)| *paper).zip(choices).collect();
        self.place(Place::Below, "settings.experience.dfBackground", Some("settings.experience.dfBackgroundDesc"), Control::Papers(papers));
        self.last(|row, texts| row.label = texts.get("settings.writingModes.dfBackground"));
    }

    fn sounds(&mut self) {
        self.part(None, 16.);
        let keyboards = [
            (TypingSound::None, self.texts.get("settings.experience.none")),
            (TypingSound::CherryMx, "Cherry MX Black".into()),
            (TypingSound::CherryMxBrown, "Cherry MX Brown".into()),
        ];
        self.choices("settings.experience.typingSound", Some("settings.experience.typingSoundDesc"), |s| &mut s.typing_sound, keyboards);
        self.last(|row, _| row.place = Place::Titled);
        if self.now.typing_sound != TypingSound::None {
            let percent = (self.now.typing_volume * 100.).round();
            self.line("settings.experience.volume", None, (percent, 1.), (0., 100.), format!("{percent}%"), |s, percent| {
                s.typing_volume = (percent / 100.).clamp(0., 1.);
            });
            self.last(|row, _| row.place = Place::Noted);
        }
        self.part(None, 0.);
        self.place(Place::Titled, "ambient.title", Some("settings.experience.ambientSoundDesc"), Control::Mixer);
    }

    fn daily(&mut self, stats: Option<&Writing>) {
        self.part(None, 24.);
        /// A number of the settings, to write.
        fn number(value: f64, range: (f64, f64), step: f64, set: SetNumber) -> Line {
            Line { value, range, step, text: value.to_string().into(), set }
        }
        let goal = number(self.now.daily_word_goal, (0., 100_000.), 100., Rc::new(|s, goal| s.daily_word_goal = goal));
        let unit = Some(self.texts.get("settings.statistics.wordsPerDay"));
        self.place(
            Place::Titled, "settings.statistics.dailyGoal", Some("settings.statistics.dailyGoalDesc"),
            Control::Number { line: goal, width: 96., unit },
        );
        if let Some(stats) = stats.map(|writing| &writing.stats) {
            let figures = [
                (stats.daily.len(), "settings.statistics.daysTracked"),
                (lettera_lang::stats::all_time_words(stats) as usize, "settings.statistics.totalWords"),
                (stats.longest_streak as usize, "settings.statistics.longestStreak"),
                (stats.monthly.len(), "settings.statistics.monthsArchived"),
            ];
            let figures = figures.map(|(number, key)| (self.texts.number(number), self.texts.get(key)));
            self.place(Place::Titled, "settings.statistics.overview", None, Control::Figures(figures.into()));
        }
        self.part(Some("settings.pomodoro.title"), 16.).lined = true;
        for (id, _, most, field) in pomodoro::LENGTHS {
            let line = number(*field(&mut self.now), (1., most), 1., Rc::new(move |settings, value| *field(settings) = value));
            self.add(id, None, Control::Number { line, width: 80., unit: None });
        }
    }

    fn language(&mut self, environment: &Environment) {
        self.part(None, 24.);
        let (own, others) = languages(environment);
        let list = |rows: &mut Self, id, about, names: Vec<Named>| {
            let choices = rows.choices_of(|s| &mut s.language, names);
            rows.place(Place::Titled, id, Some(about), Control::Choices(Look::List, choices));
        };
        list(self, "settings.language.title", "settings.language.description", own.into());
        let has_vault = !environment.settings.vault_folder.trim().is_empty();
        let place = if has_vault { "settings.language.communityLocationVault" } else { "settings.language.communityLocationConfig" };
        let codes: Vec<_> = others.iter().map(|(code, _)| code.to_uppercase()).collect();
        list(self, "settings.language.community", place, others);
        self.last(|row, texts| {
            let Control::Choices(_, choices) = &mut row.control else { return };
            for (choice, code) in choices.iter_mut().zip(&codes) {
                choice.note = Some(code.into());
            }
            if codes.is_empty() {
                let place = row.about.take().unwrap_or_default();
                row.about = Some(format!("{place}\n{}", texts.get("settings.language.communityEmpty")).into());
            }
        });
    }

    fn about(&mut self) {
        self.part(None, 0.);
        self.place(Place::Alone, "about.version", None, Control::Identity);
        self.last(|row, texts| {
            let about = format!("{} {}\n{} {}\n{} {}", row.label, version(), texts.get("about.commit"), commit(), texts.get("about.os"), *SYSTEM);
            (row.label, row.about) = ("Lettera".into(), Some(about.into()));
        });
        self.part(None, 12.).lined = true;
        if update::OFFERED {
            self.named(Look::Segments, "about.channel", |s| &mut s.update_channel, &[
                (UpdateChannel::Stable, "about.channel.stable"),
                (UpdateChannel::Beta, "about.channel.beta"),
                (UpdateChannel::Dev, "about.channel.dev"),
            ]);
            self.last(|row, texts| row.about = Some(texts.get("about.channelDesc")));
        }
        self.place(Place::Alone, "about.whatsNew", None, Control::Versions);
        self.part(None, 0.).lined = true;
        let links = [
            ("about.links.releases", "https://github.com/ManoloZocco/Lettera/releases"),
            ("about.links.installGuide", "https://github.com/ManoloZocco/Lettera#readme"),
            ("about.links.source", "https://github.com/ManoloZocco/Lettera"),
        ];
        let links = links.map(|(key, page)| (key, self.texts.get(key), page));
        self.place(Place::Alone, "about.links.source", None, Control::Links(links.into()));
        self.part(None, 0.).lined = true;
        let replay = self.texts.get("settings.experience.replay");
        self.add("settings.experience.replayWelcome", Some("settings.experience.replayWelcomeDesc"), Control::Open(replay, |window, cx| {
            window.dispatch_action(Box::new(ShowWelcome), cx);
        }));
        self.part(None, 4.).lined = true;
        for key in ["app.tagline", "about.license", "about.soundCredit", "about.thesaurusCredit", "about.spellingCredit"] {
            self.place(Place::Alone, key, None, Control::Text);
        }
    }

    pub fn folder(&mut self, id: &'static str, about: &str, (none, clear): (&str, &str), path: String, set: fn(&mut Settings, String)) {
        let (none, clear) = (self.texts.get(none), self.texts.get(clear));
        self.place(Place::Titled, id, Some(about), Control::Folder { path, none, clear, set, with: None });
    }

    fn data(&mut self) {
        let vault = self.now.vault_folder.clone();
        let has_vault = !vault.is_empty();
        self.part(None, 16.);
        let words = ("settings.vaultData.noVault", "settings.vaultData.clearVault");
        self.folder("settings.vaultData.vault", "settings.vaultData.vaultDesc", words, vault.clone(), |s, path| s.vault_folder = path);
        self.now.config_location = location::effective(self.now.config_location, &vault);
        self.named(Look::Radios, "settings.configLocation.label", |s| &mut s.config_location, &[
            (ConfigLocation::App, "settings.configLocation.app"),
            (ConfigLocation::Vault, "settings.configLocation.vault"),
        ]);
        let about = if has_vault { "settings.configLocation.description" } else { "settings.configLocation.needsVault" };
        self.last(|row, texts| (row.place, row.about) = (Place::Noted, Some(texts.get(about))));
        self.part(None, 0.);
        let options = [
            (0., "settings.saving.off"),
            (1000., "settings.saving.1second"),
            (2000., "settings.saving.2seconds"),
            (5000., "settings.saving.5seconds"),
            (15_000., "settings.saving.15seconds"),
            (30_000., "settings.saving.30seconds"),
            (60_000., "settings.saving.1minute"),
        ];
        self.named(Look::Menu(None), "settings.saving.autoSave", |s| &mut s.auto_save_interval, &options);
        self.last(|row, texts| (row.place, row.about) = (Place::Titled, Some(texts.get("settings.saving.autoSaveDesc"))));
        self.part(None, 0.);
        self.place(Place::Titled, "settings.sync.title", Some("settings.sync.description"), Control::Sync);
        self.part(None, 8.);
        let backups = self.now.backup_folder.clone();
        let words = ("settings.saving.noBackupFolder", "settings.saving.disableBackup");
        self.named(Look::Menu(Some(128.)), "settings.saving.interval", |s| &mut s.backup_interval, &[
            (300_000., "settings.saving.every5minutes"),
            (3_600_000., "settings.saving.everyHour"),
            (86_400_000., "settings.saving.daily"),
        ]);
        let interval = self.rows.pop().filter(|_| !backups.is_empty()).map(Box::new);
        self.folder("settings.saving.backup", "settings.saving.backupDesc", words, backups, |s, path| s.backup_folder = path);
        self.last(|row, _| {
            if let Control::Folder { with, .. } = &mut row.control {
                *with = interval;
            }
        });
        let about = if has_vault { "settings.saving.versionHistoryDesc" } else { "settings.saving.versionHistoryNeedsVault" };
        self.switch("settings.saving.versionHistory", Some(about), |s| &mut s.version_history);
        self.last(|row, _| {
            if let Control::Switch(on, _, off) = &mut row.control {
                (*on, *off) = (*on && has_vault, !has_vault);
            }
        });
        self.place(Place::Alone, "settings.saving.browseBackups", None, Control::Backups);
    }

    fn export(&mut self) {
        self.part(Some("settings.export.pdfDefaults"), 16.);
        self.named(Look::Segments, "settings.export.margins", |s| &mut s.export_pdf_margins, &[
            (PdfMargins::Narrow, "settings.export.margins.narrow"),
            (PdfMargins::Normal, "settings.export.margins.normal"),
            (PdfMargins::Wide, "settings.export.margins.wide"),
        ]);
        let value = self.now.export_pdf_font_size_pt;
        let line = Line { value, range: (10., 14.), step: 1., text: format!("{value}pt").into(), set: Rc::new(Settings::set_export_pdf_font_size) };
        self.add("settings.export.fontSizePt", None, Control::Marked(line, 256., ["10pt".into(), "14pt".into()]));
        self.named(Look::Segments, "settings.export.lineSpacing", |s| &mut s.export_pdf_line_spacing, &[
            (PdfLineSpacing::Single, "settings.export.lineSpacing.single"),
            (PdfLineSpacing::OnePointFive, "settings.export.lineSpacing.onePointFive"),
            (PdfLineSpacing::Double, "settings.export.lineSpacing.double"),
        ]);
        self.part(Some("settings.export.docxDefaults"), 16.);
        self.named(Look::Segments, "settings.export.docxStyle", |s| &mut s.export_docx_style, &[
            (DocxStyle::Classic, "settings.export.docxStyle.classic"),
            (DocxStyle::Modern, "settings.export.docxStyle.modern"),
        ]);
        self.part(None, 0.);
        self.place(Place::Alone, "settings.export.desc", None, Control::Text);
    }

    /// The rows of a section that have `wanted` in their words, or all if it is in the name of the section; with its parts.
    pub fn of(section: Section, wanted: &str, environment: &'a Environment, stats: Option<&Writing>) -> Self {
        let mut rows = Rows::new(environment);
        match section {
            Section::General => rows.general(),
            Section::Appearance => rows.appearance(),
            Section::Editor => rows.editor(),
            Section::Writing => rows.writing(),
            Section::Sounds => rows.sounds(),
            Section::Data => rows.data(),
            Section::Shortcuts => rows.shortcuts(&environment.shortcuts),
            Section::Snippets => {
                let words = environment.snippets.iter().map(|s| format!("{} {}", s.trigger, s.label.as_deref().unwrap_or_default()).into());
                rows.part(None, 0.);
                rows.place(Place::Alone, "settings.tabs.snippets", Some("settings.snippets.description"), Control::Snippets(words.collect()));
            }
            Section::Daily => rows.daily(stats),
            Section::Language => rows.language(environment),
            Section::Export => rows.export(),
            Section::About => rows.about(),
        }
        if !has(&environment.texts.get(section.key()), wanted) {
            let parts = &rows.parts;
            rows.rows.retain(|row| parts[row.part].title.as_ref().is_some_and(|title| has(title, wanted)) || row.has(wanted));
        }
        rows
    }
}

fn has(text: &str, wanted: &str) -> bool {
    text.to_lowercase().contains(wanted)
}

/// Some minutes after midnight, as a clock shows them.
pub(crate) fn clock(minutes: f64) -> String {
    let minutes = minutes as u32;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

impl Row {
    /// If what is looked for is in its words.
    fn has(&self, wanted: &str) -> bool {
        let has = |text: &SharedString| has(text, wanted);
        let inside = match &self.control {
            Control::Choices(_, choices) => choices.iter().any(|choice| has(&choice.label)),
            Control::Papers(papers) => papers.iter().any(|(_, choice)| has(&choice.label)),
            Control::Snippets(words) => words.iter().any(has),
            Control::Folder { with: Some(row), .. } => row.has(wanted),
            Control::Schedule { times, .. } => times.iter().any(|(_, name, _)| has(name)),
            Control::Links(links) => links.iter().any(|(_, name, _)| has(name)),
            Control::Figures(figures) => figures.iter().any(|(_, name)| has(name)),
            _ => false,
        };
        inside || has(&self.label) || self.about.as_ref().is_some_and(has)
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
