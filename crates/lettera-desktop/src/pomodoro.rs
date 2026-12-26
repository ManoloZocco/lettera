//! The Pomodoro: a timer for the whole app, its button in the status bar and its panel. The count is in
//! `lettera-lang`.

use std::time::Duration;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Global, Role, SharedString, Stateful,
    Subscription, SystemNotification, Task, Window, div, prelude::*, px, relative,
};
use lettera_config::settings::Settings;
use lettera_lang::pomodoro::{Lengths, Phase, Pomodoro, clock};
use lettera_theme::Palette;

use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::palette::Dismiss;
use crate::settings_panel::change;
use crate::status_bar::{self, Ink, Spot};
use crate::icons::sized;
use crate::ui::{Step, bare, close_steps, floating_panel, hint, step_inside};
use crate::{Environment, LetteraWindow, time, writing};

#[derive(Default)]
pub(crate) struct Timer {
    going: Option<Pomodoro>,
    /// What is left, as it was looked at last.
    left: i64,
    _ticking: Option<Task<()>>,
}

impl Global for Timer {}

/// A number of the settings: its id, that is also the name in the settings, the one in the panel, how
/// far it goes, and where it is.
pub(crate) type Length = (&'static str, &'static str, f64, fn(&mut Settings) -> &mut f64);

pub(crate) const LENGTHS: [Length; 4] = [
    ("settings.pomodoro.workDuration", "pomodoro.workMinutes", 120., |s| &mut s.pomodoro_work_duration),
    ("settings.pomodoro.shortBreakDuration", "pomodoro.shortBreakMinutes", 30., |s| &mut s.pomodoro_short_break_duration),
    ("settings.pomodoro.longBreakDuration", "pomodoro.longBreakMinutes", 60., |s| &mut s.pomodoro_long_break_duration),
    ("settings.pomodoro.sessionsUntilLongBreak", "pomodoro.sessionsPerCycle", 10., |s| &mut s.pomodoro_sessions_until_long_break),
];

fn lengths(cx: &App) -> Lengths {
    let settings = &cx.global::<Environment>().settings;
    Lengths {
        work: settings.pomodoro_work_duration,
        short_break: settings.pomodoro_short_break_duration,
        long_break: settings.pomodoro_long_break_duration,
        sessions: settings.pomodoro_sessions_until_long_break,
    }
}

fn start(cx: &mut App) {
    let now = time::now_ms();
    let going = Pomodoro::start(&lengths(cx), now);
    let timer = cx.default_global::<Timer>();
    timer.left = going.ms_left(now);
    timer.going = Some(going);
    wind(cx);
}

fn pause(cx: &mut App) {
    if let Some(going) = &mut cx.default_global::<Timer>().going {
        going.pause(time::now_ms());
    }
    wind(cx);
}

fn stop(cx: &mut App) {
    let timer = cx.default_global::<Timer>();
    (timer.going, timer._ticking) = (None, None);
}

/// Looks at the clock each time that a second is over, while the timer goes.
fn wind(cx: &mut App) {
    let goes = cx.default_global::<Timer>().going.as_ref().is_some_and(|going| !going.is_paused());
    let ticking = goes.then(|| {
        cx.spawn(async move |cx| loop {
            let left = cx.update(|cx| {
                tick(time::now_ms(), cx);
                cx.global::<Timer>().left
            });
            // A little more, for a second that is over and not almost over.
            let rest = u64::try_from(left % 1000).unwrap_or(0);
            cx.background_executor().timer(Duration::from_millis(rest + 5)).await;
        })
    });
    cx.default_global::<Timer>()._ticking = ticking;
}

pub(crate) fn tick(now: i64, cx: &mut App) {
    let lengths = lengths(cx);
    let timer = cx.default_global::<Timer>();
    let Some(going) = &mut timer.going else { return };
    let over = going.tick(&lengths, now);
    timer.left = going.ms_left(now);
    let (Some(over), next) = (over, going.phase()) else { return };
    if over == Phase::Work {
        writing::pomodoro_done(file_in_front(cx).as_deref(), cx);
    }
    let texts = &cx.global::<Environment>().texts;
    let notification = SystemNotification {
        tag: "pomodoro".into(),
        title: texts.get("status.pomodoro"),
        body: texts.get(match next {
            Phase::Work => "pomodoro.notify.breakDone",
            Phase::ShortBreak => "pomodoro.notify.workDone",
            Phase::LongBreak => "pomodoro.notify.workDoneLong",
        }),
        actions: Vec::new(),
    };
    cx.show_system_notification(notification);
}

/// The document in front, which a finished session is about.
fn file_in_front(cx: &App) -> Option<String> {
    let window = cx.active_window().or_else(|| cx.windows().into_iter().next())?.downcast::<LetteraWindow>()?;
    window.read(cx).ok()?.panes.active()?.path.clone()
}

/// If there is a session, or a break.
pub(crate) fn is_going(cx: &App) -> bool {
    cx.try_global::<Timer>().is_some_and(|timer| timer.going.is_some())
}

fn tint(going: Option<&Pomodoro>, colors: &Palette) -> gpui::Hsla {
    color(match going.map(Pomodoro::phase) {
        None => colors.muted_foreground,
        Some(Phase::Work) => colors.warning,
        Some(Phase::ShortBreak | Phase::LongBreak) => colors.success,
    })
}

/// What a panel says about the timer.
fn state(cx: &App) -> SharedString {
    let environment = cx.global::<Environment>();
    let texts = &environment.texts;
    match &cx.global::<Timer>().going {
        None => texts.get("pomodoro.ready"),
        Some(going) if going.is_paused() => texts.get("pomodoro.paused"),
        Some(going) => match going.phase() {
            Phase::Work => {
                let total = environment.settings.pomodoro_sessions_until_long_break.to_string();
                let text = texts.with("pomodoro.session", "current", &going.session().to_string());
                text.replace("{{total}}", &total).into()
            }
            Phase::ShortBreak => texts.get("pomodoro.shortBreak"),
            Phase::LongBreak => texts.get("pomodoro.longBreak"),
        },
    }
}

/// The user is done with the panel.
pub struct Closed;

pub struct PomodoroPanel {
    /// The button that opens it.
    spot: Spot,
    focus: FocusHandle,
    first: FocusHandle,
    _watching: [Subscription; 2],
}

impl EventEmitter<Closed> for PomodoroPanel {}

impl Focusable for PomodoroPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.first.clone()
    }
}

impl PomodoroPanel {
    fn new(spot: Spot, cx: &mut Context<Self>) -> Self {
        cx.default_global::<Timer>();
        let watching = [cx.observe_global::<Timer>(|_, cx| cx.notify()), cx.observe_global::<Environment>(|_, cx| cx.notify())];
        PomodoroPanel { spot, focus: cx.focus_handle(), first: cx.focus_handle().tab_index(0).tab_stop(true), _watching: watching }
    }

    fn step(&self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !step_inside(&self.focus, next, window, cx) {
            window.focus(&self.first, cx);
        }
    }
}

impl Render for PomodoroPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let (environment, timer) = (cx.global::<Environment>(), cx.global::<Timer>());
        let (texts, going) = (&environment.texts, timer.going.as_ref());
        let title = texts.get("pomodoro.title");
        let left = if going.is_some() { timer.left } else { (environment.settings.pomodoro_work_duration * 60_000.) as i64 };
        let tint = tint(going, &colors);
        let strong = color(colors.foreground);
        let act = |id: &'static str, key: &str| {
            let name = texts.get(key);
            bare(id, name.clone(), &colors).debug_selector(|| id.into()).tab_index(0).gap_1().rounded_sm().tooltip(hint(name))
        };
        let quiet = |id: &'static str, key: &str, picture: &'static str| {
            act(id, key).px(px(10.)).h(px(24.)).bg(strong.opacity(0.08)).hover(move |s| s.bg(strong.opacity(0.15))).child(sized(picture, 10., strong))
        };
        // The first button is the same one, so that it keeps the keys.
        let first = match going {
            None => {
                let (ink, back) = (color(colors.warning_foreground), color(colors.warning));
                act("pomodoro-first", "pomodoro.start")
                    .px_3()
                    .h(px(28.))
                    .bg(back)
                    .hover(move |s| s.bg(back.opacity(0.9)))
                    .text_color(ink)
                    .font_weight(FontWeight::MEDIUM)
                    .child(sized("play", 10., ink))
                    .child(texts.get("pomodoro.start"))
                    .on_click(|_, _, cx| start(cx))
            }
            Some(going) => {
                let (key, picture) = if going.is_paused() { ("pomodoro.resume", "play") } else { ("pomodoro.pause", "pause") };
                quiet("pomodoro-first", key, picture).on_click(|_, _, cx| pause(cx))
            }
        };
        let first = first.track_focus(&self.first);
        let focus = self.first.clone();
        let stop = going.map(|_| {
            quiet("pomodoro-stop", "pomodoro.stop", "square").on_click(move |_, window, cx| {
                stop(cx);
                window.focus(&focus, cx);
            })
        });
        let mut settings = environment.settings.clone();
        let numbers = LENGTHS.map(|(id, name, most, field)| {
            let (value, name) = (*field(&mut settings), texts.get(name));
            let step: Step = std::rc::Rc::new(move |up, _, cx| change(cx, |settings| step_length(field(settings), up, most)));
            let steps = close_steps(id, name.clone(), (value, value.to_string().into()), (1., most), step, &colors);
            div().flex().items_center().gap_2().child(div().flex_1().child(name)).child(steps)
        });
        let said = state(cx);
        self.spot.place(floating_panel("pomodoro-panel", title, &colors), px(224.), false, window)
            .key_context("Overlay Lettera")
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Closed)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if !this.spot.has(event) {
                    cx.emit(Closed);
                }
            }))
            .p_3()
            .text_size(px(11.))
            .line_height(relative(1.5))
            .text_color(color(colors.muted_foreground))
            .child(
                div()
                    .mb_2()
                    .text_center()
                    .font_family("JetBrains Mono")
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tint)
                    .child(clock(left)),
            )
            .child(div().id("pomodoro-state").role(Role::Status).spoken().aria_label(said.clone()).mb_3().text_center().child(said))
            .child(div().flex().justify_center().gap_2().mb_3().child(first).children(stop))
            .child(div().flex().flex_col().gap_1p5().pt_2().border_t_1().border_color(color(colors.border)).children(numbers))
    }
}

pub(crate) fn step_length(value: &mut f64, up: bool, most: f64) {
    // One chosen by hand in the file can be beyond: it does not jump back when it goes up.
    *value = if up { (*value + 1.).min(most.max(*value)) } else { (*value - 1.).max(1.) };
}

impl LetteraWindow {
    pub(crate) fn toggle_pomodoro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pomodoro.is_some() {
            self.close_pomodoro(window, cx);
            // The button has them now, and the next thing is to write.
            return self.give_keys(window, cx);
        }
        // They are in the same place.
        self.close_mixer(window, cx);
        let panel: Entity<PomodoroPanel> = cx.new(|cx| PomodoroPanel::new(self.bar.pomodoro.clone(), cx));
        let events = cx.subscribe_in(&panel, window, |this, _, _: &Closed, window, cx| this.close_pomodoro(window, cx));
        window.focus(&panel.focus_handle(cx), cx);
        self.pomodoro = Some((panel, events));
        cx.notify();
    }

    pub(crate) fn close_pomodoro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((panel, _)) = self.pomodoro.take() else { return };
        if panel.read(cx).focus.contains_focused(window, cx) {
            self.give_keys(window, cx);
        }
        cx.notify();
    }

    /// The button of the status bar, with the time that is left.
    pub(crate) fn pomodoro_button(&self, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let environment = cx.global::<Environment>();
        let timer = cx.try_global::<Timer>();
        let going = timer.and_then(|timer| timer.going.as_ref());
        let name = environment.texts.get("status.pomodoro");
        let (label, shown, sessions) = match (going, timer) {
            (Some(going), Some(timer)) => {
                let left = clock(timer.left);
                let sessions = format!("{}/{}", going.session(), environment.settings.pomodoro_sessions_until_long_break);
                (format!("{name}, {}, {left}", state(cx)).into(), left.into(), Some(sessions))
            }
            _ => (name.clone(), name, None),
        };
        let ink = if going.is_some() { Ink::On(tint(going, colors)) } else { Ink::Lit };
        status_bar::item("pomodoro", label, &ink, colors)
            .aria_expanded(self.pomodoro.is_some())
            .gap_1p5()
            .child(self.bar.pomodoro.mark())
            .child(status_bar::picture("timer", 10., &ink, colors))
            .child(div().font_weight(FontWeight::MEDIUM).child(shown))
            .children(sessions.map(|sessions| status_bar::after_a_line(sessions, &ink, colors)))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_pomodoro(window, cx)))
    }
}
