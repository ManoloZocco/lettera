//! The native app of Lettera, on GPUI: windows with tabs and panes, files, menus. What it does with
//! them is decided in the crates below, which know nothing of windows.

use std::path::PathBuf;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};

mod document;
mod environment;
mod fonts;
mod look;
mod menus;
mod notices;
#[cfg(test)]
mod tests;
mod texts;
mod ui;
mod window;

pub use environment::Environment;
pub use texts::Texts;
pub use window::LetteraWindow;

/// Where this app keeps its settings. Not where today's app does, until it takes its place: what is
/// not finished here must not touch the files of who writes there.
fn config_dir() -> PathBuf {
    if let Some(folder) = std::env::var_os("LETTERA_CONFIG") {
        return folder.into();
    }
    let home = PathBuf::from(std::env::var_os("HOME").or(std::env::var_os("USERPROFILE")).unwrap_or_default());
    match std::env::consts::OS {
        "macos" => home.join("Library/Application Support/com.lettera.editor.native"),
        "windows" => home.join("AppData/Roaming/com.lettera.editor.native"),
        _ => home.join(".config/com.lettera.editor.native"),
    }
}

/// Prepares an app for the windows of Lettera: the fonts, the keys, the menus, the settings.
pub fn prepare(environment: Environment, cx: &mut App) {
    fonts::load(cx);
    cx.set_global(environment);
    menus::install(cx);
}

/// Opens a window, with the session of the last time or with `files`.
pub fn open_window(files: Vec<String>, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(480.), px(320.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Lettera".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(13.), px(13.))),
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        #[cfg(target_os = "macos")]
        lettera_editor::macos::install();
        cx.new(|cx| {
            let mut this = LetteraWindow::new(window, cx);
            if files.is_empty() {
                this.restore(window, cx);
            }
            for path in &files {
                this.open(path, None, window, cx).detach();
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
    let application = gpui_platform::application();
    application.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_window(Vec::new(), cx);
        }
    });
    application.run(move |cx| {
        prepare(Environment::load(config_dir()), cx);
        open_window(files, cx);
        cx.activate(true);
    });
}
