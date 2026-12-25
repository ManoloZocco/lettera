//! The native app of Lettera, on GPUI: windows with tabs and panes, files, menus. What it does with
//! them is decided in the crates below, which know nothing of windows.

use std::path::{Path, PathBuf};

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};

mod abbreviations;
mod backup;
mod cards;
mod cards_export;
mod cards_panel;
mod compile;
mod divider;
mod document;
mod environment;
mod export;
mod files;
mod find;
mod fonts;
mod format_bar;
mod icons;
mod languages;
mod look;
mod manuscript;
mod menus;
mod mixer;
mod modes;
mod keys;
mod news;
mod welcome;
mod picture_dialog;
mod picture_edit;
mod web;
mod install;
mod update;
mod notices;
mod pages;
mod palette;
pub mod pictures;
mod pomodoro;
mod popup;
mod preview;
mod print;
mod recent;
mod recovery;
mod restore;
mod search;
mod settings_panel;
mod side;
mod snippets;
mod sound;
mod spelling;
mod sync;
mod sync_panel;
mod start_screen;
mod synonyms;
mod tables;
#[cfg(test)]
mod tests;
mod texts;
mod time;
mod ui;
mod versions;
mod window;
mod writing;

pub use environment::Environment;
pub use texts::Texts;
pub use window::LetteraWindow;

/// What the system knows this app by. It is not that of today's app: the two can be installed together.
const IDENTITY: &str = "com.lettera.editor.native";

/// The folder of today's app, as in `app_config_dir` of `src-tauri`.
const TODAY: &str = "lettera";

/// Where this app keeps its settings. Not where today's app does, until it takes its place: what is
/// not finished here must not touch the files of who writes there.
fn config_dir() -> PathBuf {
    if let Some(folder) = std::env::var_os("LETTERA_CONFIG") {
        return folder.into();
    }
    let folder = folder_of(IDENTITY);
    if let Err(error) = environment::take_over(&folder_of(TODAY), &folder) {
        eprintln!("the settings of today's app were not taken: {error}");
    }
    folder
}

/// Where the system keeps the settings of an app.
fn folder_of(app: &str) -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").or(std::env::var_os("USERPROFILE")).unwrap_or_default());
    match std::env::consts::OS {
        "macos" => home.join("Library/Application Support").join(app),
        "windows" => home.join("AppData/Roaming").join(app),
        _ => std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from).join(app),
    }
}

/// Prepares an app for the windows of Lettera: the fonts, the keys, the menus, the settings.
pub fn prepare(environment: Environment, cx: &mut App) {
    fonts::load(cx);
    fonts::draw_formulas(cx);
    cx.set_global(environment);
    menus::install(cx);
    backup::schedule(cx);
    writing::start(cx);
    #[cfg(not(test))]
    {
        sound::start(cx);
        update::start(cx);
        sync::start(cx);
        cx.set_global(the_web());
    }
    #[cfg(test)]
    tests::sounds(cx);
}

/// The web, for the pictures.
pub fn the_web() -> web::Web {
    let wait = std::time::Duration::from_secs(60);
    web::Web(std::sync::Arc::new(move |url, most, progress| web::get_within(wait, url, most, progress)))
}

/// A folder that comes with the app; while the app is being made it is in the sources.
fn resources(name: &str, in_the_sources: &str) -> PathBuf {
    let app = std::env::current_exe().unwrap_or_default();
    let folder = app.parent().unwrap_or(Path::new("."));
    let places = ["../Resources", ".", "../lib/lettera"].map(|place| folder.join(place).join(name));
    let sources = cfg!(debug_assertions).then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(in_the_sources));
    places.into_iter().chain(sources).find(|place| place.is_dir()).unwrap_or_default()
}

/// What is in a window that opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// What was open the last time.
    Session,
    Files(Vec<String>),
    /// Nothing: the start screen.
    Empty,
    /// A new document.
    New,
    /// The panel to choose a file.
    Ask,
}

/// Opens a window.
pub fn open_window(start: Start, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(480.), px(320.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Lettera".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(ui::INSET), px(13.))),
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        #[cfg(target_os = "macos")]
        lettera_editor::macos::install();
        cx.new(|cx| {
            let mut this = LetteraWindow::new(window, cx);
            this.start(start, window, cx);
            let has_news = news::are_to_show(cx);
            if !cx.global::<Environment>().settings.welcome_seen {
                this.show_welcome(window, cx);
            } else if has_news {
                this.show_news(window, cx);
            }
            this
        })
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            eprintln!("the window did not open: {error}");
        }
    })
    .detach();
}

/// Starts the app, and gives back control when it ends.
pub fn run() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let application = gpui_platform::application().with_assets(pictures::Addresses(Some(the_web())));
    application.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_window(Start::Session, cx);
        }
    });
    application.run(move |cx| {
        // Who sends the notifications, where the system does not know it from the app.
        cx.set_app_identity(IDENTITY, "Lettera");
        prepare(Environment::load(config_dir()), cx);
        open_window(if files.is_empty() { Start::Session } else { Start::Files(files) }, cx);
        cx.activate(true);
    });
}
