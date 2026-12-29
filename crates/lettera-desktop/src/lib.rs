//! The native app of Lettera, on GPUI: windows with tabs and panes, files, menus. What it does with
//! them is decided in the crates below, which know nothing of windows.

use std::path::{Path, PathBuf};

use futures::StreamExt as _;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};

mod abbreviations;
mod backup;
mod capitals;
mod cards;
mod cards_export;
mod cards_panel;
mod compile;
mod controls;
mod divider;
mod document;
mod environment;
mod export;
mod files;
mod find;
mod fonts;
mod format_bar;
mod frame;
mod icons;
mod instance;
mod languages;
mod link_hint;
mod look;
mod manuscript;
mod menus;
mod mixer;
mod modes;
mod motion;
mod keys;
mod news;
mod prose;
mod question;
mod shade;
mod templates;
mod title;
mod welcome;
mod picture_dialog;
mod picture_edit;
mod picture_handle;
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
mod report;
mod restore;
mod scrollbar;
mod search;
mod settings_controls;
mod settings_panel;
mod settings_rows;
mod side;
mod shortcuts_panel;
mod snippets;
mod sound;
mod spelling;
mod sync;
mod sync_panel;
mod start_screen;
mod status_bar;
mod synonyms;
mod table_handles;
mod tables;
#[cfg(test)]
mod tests;
mod texts;
mod time;
mod ui;
mod variables;
mod versions;
mod window;
mod writing;

pub use environment::Environment;
pub use texts::Texts;
pub use window::LetteraWindow;

/// If this is the version that an update puts in the place of today's app: for the system it is that one, and it goes on
/// with its files. The other versions can be installed beside it.
const IN_PLACE: bool = option_env!("LETTERA_IN_PLACE").is_some();

/// What the system knows this app by.
const IDENTITY: &str = if IN_PLACE { "com.lettera.editor" } else { "com.lettera.editor.native" };

/// The name of the program in the packages, and of the entry that Linux has for it.
const PROGRAM: &str = if IN_PLACE { "lettera" } else { "lettera-nuova" };

/// The folder of today's app, as in `app_config_dir` of `src-tauri`.
const TODAY: &str = "lettera";

/// Where this app keeps its settings. Not where today's app does, until it takes its place: what is
/// not finished here must not touch the files of who writes there.
fn config_dir() -> PathBuf {
    if let Some(folder) = std::env::var_os("LETTERA_CONFIG") {
        return folder.into();
    }
    if IN_PLACE {
        return folder_of(TODAY);
    }
    let folder = folder_of(IDENTITY);
    if let Err(error) = environment::take_over(&folder_of(TODAY), &folder) {
        crate::report::complain!("the settings of today's app were not taken: {error}");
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
    #[cfg(all(target_os = "macos", not(test)))]
    thin_letters();
    fonts::load(cx);
    fonts::draw_formulas(cx);
    cx.set_global(environment);
    cx.set_reduce_motion(moves_little());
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

/// If the user asked the system for less motion. In the tests nothing moves.
fn moves_little() -> bool {
    #[cfg(all(target_os = "macos", not(test)))]
    {
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{class, msg_send};
        // SAFETY: two methods of AppKit without arguments: the first answers an object, the other a BOOL.
        unsafe {
            let workspace: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
            let little: Bool = msg_send![&*workspace, accessibilityDisplayShouldReduceMotion];
            little.as_bool()
        }
    }
    #[cfg(all(windows, not(test)))]
    {
        const CLIENT_AREA_ANIMATION: u32 = 0x1042;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut std::ffi::c_void, changes: u32) -> i32;
        }
        let mut moves = 1_i32;
        // SAFETY: this question writes a BOOL, that is an i32, where it is told.
        let answered = unsafe { SystemParametersInfoW(CLIENT_AREA_ANIMATION, 0, (&raw mut moves).cast(), 0) };
        answered != 0 && moves == 0
    }
    #[cfg(any(test, not(any(target_os = "macos", windows))))]
    cfg!(test)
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
    let on_linux = Path::new("../lib").join(PROGRAM);
    let places = [Path::new("../Resources"), Path::new("."), &on_linux].map(|place| folder.join(place).join(name));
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
    open_window_with(start, Vec::new(), cx);
}

/// Opens a window, with some files beside what it starts with: it is not there yet when this ends.
fn open_window_with(start: Start, files: Vec<String>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(420.), px(400.))),
        // How a desktop of Linux finds the entry of this window, with its icon.
        app_id: Some(PROGRAM.into()),
        titlebar: Some(TitlebarOptions {
            title: Some("Lettera".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(ui::INSET), px(11.))),
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        #[cfg(target_os = "macos")]
        {
            lettera_editor::macos::install();
            lettera_editor::macos::tell_focus(window, cx);
        }
        #[cfg(not(target_os = "macos"))]
        lettera_editor::exchange::install();
        cx.new(|cx| {
            let mut this = LetteraWindow::new(window, cx);
            this.start(start, window, cx);
            if !files.is_empty() {
                this.start(Start::Files(files), window, cx);
            }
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
            crate::report::complain!("the window did not open: {error}");
        }
    })
    .detach();
}

/// The files of some addresses, as the system writes them.
fn files_of(urls: &[String]) -> Vec<String> {
    let path = |url: &String| Some(reqwest::Url::parse(url).ok()?.to_file_path().ok()?.to_str()?.to_owned());
    urls.iter().filter_map(path).collect()
}

/// The window with documents that is in front of the others: the user may be in the settings, or in another app.
fn front(cx: &App) -> Option<gpui::WindowHandle<LetteraWindow>> {
    let windows = cx.active_window().into_iter().chain(cx.window_stack().unwrap_or_default()).chain(cx.windows());
    windows.into_iter().find_map(|window| window.downcast())
}

/// Opens some files in the window that the user sees, or in a new one with what was open the last time.
/// The window comes to the front.
fn open_files(files: Vec<String>, cx: &mut App) {
    match front(cx) {
        Some(window) => drop(window.update(cx, |this, window, cx| {
            this.start(Start::Files(files), window, cx);
            window.activate_window();
        })),
        None => open_window_with(Start::Session, files, cx),
    }
}

/// After a crash macOS asks, before anything is seen, if the windows have to be opened again. They are
/// opened by us, with what was not saved.
#[cfg(target_os = "macos")]
fn no_windows_of_the_system() {
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};
    let ours: objc2::rc::Retained<NSDictionary<NSString, objc2::runtime::AnyObject>> =
        NSDictionary::from_slices(&[ns_string!("ApplePersistenceIgnoreState")], &[NSNumber::new_bool(true).as_ref()]);
    // SAFETY: a dictionary of what the preferences can hold.
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&ours) };
}

/// The letters as they are drawn, without the weight that macOS adds to them, as in today's app. It is only for this
/// app: GPUI has no option, but it follows what the user can choose for each.
#[cfg(all(target_os = "macos", not(test)))]
fn thin_letters() {
    use objc2_foundation::{NSUserDefaults, ns_string};
    NSUserDefaults::standardUserDefaults().setInteger_forKey(0, ns_string!("AppleFontSmoothing"));
}

/// Starts the app, and gives back control when it ends.
pub fn run() {
    let files = std::env::args_os().skip(1).filter(|file| !file.as_encoded_bytes().starts_with(b"-"));
    let files: Vec<_> = files.filter_map(|file| Some(std::path::absolute(file).ok()?.to_str()?.to_owned())).collect();
    let config = config_dir();
    let (caller, mut calls) = futures::channel::mpsc::unbounded();
    // macOS does it by itself. If something goes wrong, two apps are better than none.
    let turn = (!cfg!(target_os = "macos")).then(|| instance::take_turn(&config, &files, caller));
    let _first = match turn {
        Some(Ok(instance::Turn::Given)) => return,
        Some(Ok(instance::Turn::First(first))) => Some(first),
        Some(Err(error)) => {
            crate::report::complain!("the other app does not answer: {error}");
            None
        }
        None => None,
    };
    report::start(&config);
    // On macOS the files that are opened from the Finder come like this, also those that start the app.
    let (sender, mut from_the_system) = futures::channel::mpsc::unbounded::<Vec<String>>();
    #[cfg(target_os = "macos")]
    no_windows_of_the_system();
    let application = gpui_platform::application().with_assets(pictures::Addresses(Some(the_web())));
    application.on_reopen(|cx| {
        if front(cx).is_none() {
            open_window(Start::Session, cx);
        }
    });
    application.on_open_urls(move |urls| drop(sender.unbounded_send(files_of(&urls))));
    application.run(move |cx| {
        // Who sends the notifications, where the system does not know it from the app.
        cx.set_app_identity(if cfg!(target_os = "linux") { PROGRAM } else { IDENTITY }, "Lettera");
        prepare(Environment::load(config), cx);
        open_window_with(Start::Session, files, cx);
        cx.activate(true);
        cx.spawn(async move |cx| {
            while let Some(files) = from_the_system.next().await {
                cx.update(|cx| {
                    open_files(files, cx);
                    cx.activate(true);
                });
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Some(mut call) = calls.next().await {
                let files = std::mem::take(&mut call.files);
                cx.update(|cx| open_files(files, cx));
                call.done();
            }
        })
        .detach();
    });
}
