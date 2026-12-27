//! The new versions of the app: it finds one, and installs it when the user wants. They go on writing meanwhile: only
//! to open the app again the windows ask what closing them asks.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{App, AppContext, AsyncApp, BorrowAppContext, Context, Global, Role, SharedString, Window, div, prelude::*, px, relative};
use lettera_config::settings::UpdateChannel;
use lettera_theme::Palette;
use lettera_update::{RELEASES, STABLE, Update};

use crate::motion::{Enters as _, Pace};
use crate::ui::Disabled as _;
use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::look::color;
use crate::controls::{Size, Tone, action, action_icon, wheel};
use crate::icons::sized;
use crate::notices::Mood;
use crate::window::LetteraWindow;
use crate::{Environment, Texts, install, menus, web};

/// The key that signs the releases, as today's app has it in its settings.
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFDNzc0NDM3MTJDNEUwREUKUldUZTRNUVNOMFIzckxLRk9VUzdFRUNHWSs5dVEybkEzYUh3eGhLUEw0eW5xazRXTHpNbTNDYWgK";

/// More than any version, and not as much as to fill the memory.
const MOST: u64 = 400 * 1024 * 1024;

/// How long after the start the app looks for a new version.
const PAUSE: Duration = Duration::from_secs(3);

type Get = dyn Fn(&str, u64, &dyn Fn(u64, Option<u64>)) -> Result<Vec<u8>, String> + Send + Sync;

type Install = dyn Fn(&[u8]) -> Result<Option<PathBuf>, String> + Send + Sync;

/// What the updates need from outside: the tests have others.
#[derive(Clone)]
pub struct Source {
    pub get: Arc<Get>,
    pub key: &'static str,
    pub current: &'static str,
    pub targets: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    /// Gives back what there is to start when the app ends.
    pub install: Arc<Install>,
    pub restart: fn(Option<PathBuf>, &mut App),
}

#[derive(Clone, PartialEq)]
enum State {
    Nothing,
    There,
    Coming(u64, Option<u64>),
    Installing,
    /// It is installed, or ready to be: the app has to open again.
    Ready(Option<PathBuf>),
    Failed(SharedString),
}

pub struct Updates {
    source: Source,
    update: Option<Update>,
    state: State,
    looking: bool,
}

impl Global for Updates {}

/// If this app looks for new versions. Only a release does it: one made here would become another app. Until the native
/// app takes the place of today's one, no release has it: the manifest still gives today's app.
pub const OFFERED: bool = option_env!("LETTERA_UPDATES").is_some() || cfg!(test);

/// Looks for a new version a little after the start, and offers it.
#[cfg_attr(test, allow(dead_code))] // The tests have no network.
pub fn start(cx: &mut App) {
    if !OFFERED {
        return;
    }
    let source = Source {
        get: Arc::new(web::get),
        key: KEY,
        current: crate::settings_rows::version(),
        targets: Arc::new(install::targets),
        install: Arc::new(install::install),
        restart,
    };
    follow(source, cx);
}

pub(crate) fn follow(source: Source, cx: &mut App) {
    cx.set_global(Updates { source, update: None, state: State::Nothing, looking: false });
    cx.spawn(async move |cx| {
        cx.background_executor().timer(PAUSE).await;
        cx.update(|cx| look(false, cx));
    })
    .detach();
}


fn restart(installer: Option<PathBuf>, cx: &mut App) {
    if let Some(installer) = installer {
        if let Err(error) = install::start(&installer) {
            return failed(error, cx);
        }
        return cx.quit();
    }
    if let Some(app) = install::app() {
        cx.set_restart_path(app);
    }
    cx.restart();
}

fn find(source: &Source, channel: UpdateChannel) -> Result<Option<Update>, String> {
    let page = |url: &str| {
        let bytes = (source.get)(url, 8 * 1024 * 1024, &|_, _| {})?;
        String::from_utf8(bytes).map_err(|error| error.to_string())
    };
    let manifest = match channel {
        UpdateChannel::Stable => STABLE.to_owned(),
        _ => lettera_update::manifest_of(&page(RELEASES)?, channel.as_str()).map_err(|error| error.to_string())?,
    };
    lettera_update::find(&page(&manifest)?, source.current, &(source.targets)()).map_err(|error| error.to_string())
}

/// Tells something to the window that the user is in.
fn say(mood: Mood, text: SharedString, cx: &mut App) {
    if let Some(settings) = cx.active_window().and_then(|window| window.downcast::<crate::settings_panel::SettingsPanel>()) {
        settings.update(cx, |panel, _, cx| panel.tell(text, cx)).ok();
    } else if let Some(window) = crate::front(cx) {
        window.update(cx, |this, _, cx| this.notify(mood, "update", text, None, None, cx)).ok();
    }
}

/// Looks for a new version. What it finds, or what goes wrong, is said only to who asked.
pub fn look(asked: bool, cx: &mut App) {
    if !cx.has_global::<Updates>() {
        return;
    }
    let updates = cx.global_mut::<Updates>();
    // One that is coming, or that is there already, is not to be looked for again.
    if updates.looking || matches!(updates.state, State::Coming(..) | State::Installing | State::Ready(_)) {
        return;
    }
    updates.looking = true;
    let source = updates.source.clone();
    let channel = cx.global::<Environment>().settings.update_channel;
    if asked {
        say(Mood::Plain, cx.global::<Environment>().texts.get("update.connecting"), cx);
    }
    let found = cx.background_spawn(async move { find(&source, channel) });
    cx.spawn(async move |cx| {
        let found = found.await;
        cx.update(|cx| {
            let updates = cx.global_mut::<Updates>();
            updates.looking = false;
            let texts = &cx.global::<Environment>().texts;
            let said = match &found {
                Ok(Some(update)) => texts.with("update.available", "version", &update.version),
                Ok(None) => texts.get("update.upToDate"),
                Err(error) => texts.with("update.failed", "message", error),
            };
            let is_good = found.is_ok();
            if let Ok(update) = found {
                let updates = cx.global_mut::<Updates>();
                (updates.state, updates.update) = (if update.is_some() { State::There } else { State::Nothing }, update);
                cx.refresh_windows();
            }
            if asked {
                say(Mood::of(is_good), said, cx);
            }
        });
    })
    .detach();
}

fn set(state: State, cx: &mut App) {
    cx.update_global::<Updates, _>(|updates, _| updates.state = state);
    cx.refresh_windows();
}

fn failed(error: String, cx: &mut App) {
    set(State::Failed(error.into()), cx);
}

/// Takes the new version, installs it and opens the app again.
fn go_on(cx: &mut App) {
    let updates = cx.global::<Updates>();
    let Some(update) = updates.update.clone() else { return };
    let source = updates.source.clone();
    match updates.state.clone() {
        State::Coming(..) | State::Installing | State::Nothing => return,
        State::Ready(installer) => return open_again(installer, cx),
        State::There | State::Failed(_) => {}
    }
    set(State::Coming(0, None), cx);
    let (sender, mut heard) = mpsc::unbounded();
    let taken = cx.background_spawn(async move {
        let said = sender.clone();
        let progress = move |done: u64, total: Option<u64>| {
            let _ = said.unbounded_send(State::Coming(done, total));
        };
        let bytes = (source.get)(&update.url, MOST, &progress)?;
        update.verify(&bytes, source.key).map_err(|error| error.to_string())?;
        let _ = sender.unbounded_send(State::Installing);
        (source.install)(&bytes)
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(mut state) = heard.next().await {
            // The windows are drawn once for all that came meanwhile.
            while let Ok(newer) = heard.try_recv() {
                state = newer;
            }
            cx.update(|cx| set(state, cx));
        }
        match taken.await {
            Ok(installer) => cx.update(|cx| {
                set(State::Ready(installer.clone()), cx);
                open_again(installer, cx);
            }),
            Err(error) => cx.update(|cx| failed(error, cx)),
        }
    })
    .detach();
}

/// Every window has its say, as when the app ends. If one stays, the new version waits for the next time.
fn open_again(installer: Option<PathBuf>, cx: &mut App) {
    let restart = cx.global::<Updates>().source.restart;
    cx.spawn(async move |cx| {
        if menus::may_end(cx).await {
            cx.update(|cx| restart(installer, cx));
        }
    })
    .detach();
}

fn put_off(cx: &mut App) {
    set(State::Nothing, cx);
}

fn words(update: &Update, state: &State, texts: &Texts) -> (SharedString, Option<SharedString>) {
    let megabytes = |bytes: u64| {
        let tenths = (bytes as f64 / 104_857.6).round() as u64;
        format!("{}{}{}", tenths / 10, if texts.is_italian() { "," } else { "." }, tenths % 10)
    };
    let version = update.version.as_str();
    let text = match state {
        State::Coming(0, _) => texts.get("update.connecting"),
        State::Coming(done, total) => match lettera_update::fraction(*done, *total) {
            Some(fraction) => {
                let text = texts.with("update.downloadingPercent", "version", version);
                let text = text.replace("{{percent}}", &((fraction * 100.) as u64).to_string()).replace("{{done}}", &megabytes(*done));
                text.replace("{{total}}", &megabytes(total.unwrap_or(0))).into()
            }
            None => texts.with("update.downloadingBytes", "version", version).replace("{{done}}", &megabytes(*done)).into(),
        },
        State::Installing => texts.with("update.installing", "version", version),
        State::Failed(error) => return (texts.get("updateBanner.failed"), Some(error.clone())),
        State::Nothing | State::There | State::Ready(_) => texts.with("updateBanner.available", "version", version),
    };
    (text, None)
}

impl LetteraWindow {
    /// The strip at the bottom that offers a new version.
    pub(crate) fn update_banner(&self, colors: &Palette, _: &Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let updates = cx.try_global::<Updates>().filter(|updates| updates.state != State::Nothing)?;
        let (update, state) = (updates.update.clone()?, updates.state.clone());
        let texts = self.texts(cx);
        let (text, detail) = words(&update, &state, texts);
        let working = matches!(state, State::Coming(..) | State::Installing);
        let has_failed = matches!(state, State::Failed(_));
        let label = texts.get(if has_failed { "updateBanner.retry" } else { "updateBanner.updateAndRelaunch" });
        let close = texts.get("common.close");
        let done = if let State::Coming(done, total) = state { lettera_update::fraction(done, total) } else { None };
        // A screen reader hears the steps, and not each percent.
        let spoken = if done.is_some() { texts.with("updateBanner.available", "version", &update.version) } else { text.clone() };
        let quiet = color(colors.muted_foreground);
        let primary = color(colors.primary);
        let picture = match &state {
            _ if has_failed => sized("circle-alert", 15., color(colors.destructive)).into_any_element(),
            _ if working => wheel("update-works", 15., primary).into_any_element(),
            _ => sized("download", 15., primary).into_any_element(),
        };
        let words = div().flex_1().min_w_0().text_size(px(14.)).line_height(px(20.)).child(text);
        let words = words.children(detail.map(|detail| crate::ui::plain(detail).mt_0p5().text_size(px(12.)).line_height(px(16.)).text_color(quiet)));
        let go = (!working).then(|| {
            let go = action("update-go", label.clone(), Tone::Primary, Size::Large, colors).debug_selector(|| "update-go".into());
            go.font_weight(gpui::FontWeight::MEDIUM).child(label).on_click(|_, _, cx| go_on(cx))
        });
        let close = action("update-close", close, Tone::Ghost, Size::Icon, colors).child(action_icon("x", 14., Tone::Ghost, colors)).debug_selector(|| "update-close".into());
        let close = if working {
            close.opacity(0.5).cursor_default().disabled()
        } else {
            close.on_click(|_, _, cx| put_off(cx))
        };
        let track = working.then(|| {
            let bar = match done {
                Some(done) => div().h_full().w(relative(done as f32)).bg(primary),
                None => div().size_full().bg(primary.opacity(0.4)),
            };
            div().absolute().left_0().right_0().bottom_0().h(px(2.)).bg(color(colors.foreground).opacity(0.05)).child(bar)
        });
        let strip = div()
            .id("update")
            .debug_selector(|| "update".into())
            .role(Role::Status).spoken()
            .aria_label(spoken)
            .relative()
            .w(px(440.))
            .max_w(relative(0.94))
            .min_h(px(54.))
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .overflow_hidden()
            .rounded_2xl()
            .shade(Shade::Larger)
            .occlude()
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .text_size(px(13.))
            .border_1()
            .border_color(color(colors.border))
            .child(picture)
            .child(words)
            .children(go)
            .child(close)
            .children(track)
            .enters("strip", 40., Pace::Spring(400., 30.));
        Some(div().absolute().bottom_4().left_0().right_0().flex().justify_center().child(strip).into_any_element())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_says_how_much_is_done() {
        let manifest = r#"{"version":"1.2.0","platforms":{"a":{"url":"https://github.com/ManoloZocco/lettera/releases/download/a","signature":""}}}"#;
        let update = lettera_update::find(manifest, "1.0.0", &["a".into()]).unwrap().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let settings = lettera_config::settings::Settings { language: "it".into(), ..Default::default() };
        let texts = Environment::new(folder.path().into(), settings).texts;
        let said = |state: State| words(&update, &state, &texts).0.to_string();
        let mega = 1024 * 1024;
        assert_eq!(said(State::Coming(5 * mega / 2, Some(10 * mega))), "Scarico Lettera 1.2.0: 25% (2,5 di 10,0 MB)");
        assert_eq!(said(State::Coming(3 * mega, None)), "Scarico Lettera 1.2.0: 3,0 MB");
        assert_eq!(said(State::Coming(0, None)), "Contatto il server degli aggiornamenti…");
        assert_eq!(said(State::Installing), "Installo Lettera 1.2.0…");
    }
}
