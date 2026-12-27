//! All the keys, in one place. Those of the commands are changed here too.

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Keystroke, Role, ScrollHandle, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use lettera_theme::Palette;

use crate::scrollbar::Scrolls as _;
use crate::Environment;
use crate::icons::sized;
use crate::keys::{self, Shortcut};
use crate::look::{self, color};
use crate::settings_controls::title;
use crate::ui::{Keys, Reads as _, Sights, Spoken as _, bare, hint, ring, sheet, sheet_title, step_inside};

/// The groups of the commands, by the last word of their names in the texts.
const GROUPS: [&str; 6] = ["file", "edit", "format", "headings", "view", "writingModes"];

/// The keys that nobody can change.
const TABLE: [(&str, &str); 3] = [
    ("keybindings.action.table.deleteRow", "Mod+Shift+Backspace"),
    ("keybindings.action.table.deleteColumn", "Mod+Alt+Backspace"),
    ("keybindings.action.table.deleteTable", "Mod+Shift+Alt+Backspace"),
];
const EDITOR: [(&str, &str); 13] = [
    ("shortcuts.fixed.print", "Mod+P"),
    ("shortcuts.fixed.toolbar", "Alt+F10"),
    ("shortcuts.fixed.moveBlock", "Mod+Alt+Up"),
    ("shortcuts.fixed.cardAdd", "Mod+Shift+Enter"),
    ("shortcuts.fixed.cardMove", "Mod+Shift+Up"),
    ("shortcuts.fixed.cardDelete", "Mod+Shift+Backspace"),
    ("shortcuts.fixed.cardUndo", "Mod+Alt+Z"),
    ("shortcuts.fixed.cardCopy", "Mod+Shift+C"),
    ("shortcuts.fixed.editLink", "Mod+Shift+K"),
    ("shortcuts.fixed.openLink", "Mod+Enter"),
    ("shortcuts.fixed.exitBlock", "Mod+Enter"),
    ("shortcuts.fixed.tab", "Tab"),
    ("shortcuts.fixed.leaveText", "Esc, Tab"),
];

/// A row that is seen only under the pointer in part.
const ROW: &str = "shortcut-row";

pub struct Closed;

/// The command that waits for its keys.
struct Waiting {
    shortcut: &'static Shortcut,
    /// The name of the command that has those that were pressed.
    taken: Option<SharedString>,
    _events: Subscription,
}

pub struct ShortcutsPanel {
    focus: FocusHandle,
    /// Where the keys of a command are, or were, being chosen.
    place: FocusHandle,
    at: Option<&'static str>,
    waiting: Option<Waiting>,
    scroll: ScrollHandle,
    sights: Sights,
}

impl EventEmitter<Closed> for ShortcutsPanel {}

impl Focusable for ShortcutsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The keys as they are on a keyboard, one by one.
fn caps(keys: &str, colors: &Palette) -> Div {
    let quiet = color(colors.muted_foreground);
    let written = keys::written(keys);
    let caps = written.split('+').enumerate().map(|(ix, key)| {
        let cap = div()
            .flex()
            .justify_center()
            .min_w(px(20.))
            .px_1p5()
            .py_0p5()
            .rounded_sm()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.foreground).opacity(0.05))
            .font_family("JetBrains Mono")
            .child(key.to_owned());
        div().flex().items_center().when(ix > 0, |cap| cap.child(div().mx_0p5().text_size(px(16.)).child("+"))).child(cap)
    });
    div().h(px(24.5)).flex().items_center().gap_0p5().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).children(caps.collect::<Vec<_>>())
}

fn row(name: SharedString, colors: &Palette) -> Div {
    let name = div().flex_1().min_w_0().text_size(px(12.)).line_height(px(16.)).text_color(color(colors.muted_foreground)).child(name);
    div().w_full().flex().items_center().justify_between().py_1p5().px_2().rounded_lg().child(name)
}

impl ShortcutsPanel {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let scroll = ScrollHandle::new();
        cx.new(|cx| Self {
            focus: cx.focus_handle(),
            place: cx.focus_handle().tab_stop(true),
            at: None,
            waiting: None,
            sights: Sights::new(scroll.clone()),
            scroll,
        })
    }

    fn wait(&mut self, shortcut: &'static Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // Before the commands that have those keys now.
        let events = cx.intercept_keystrokes(move |event, window, cx| {
            this.update(cx, |this, cx| this.key_came(&event.keystroke, window, cx)).ok();
        });
        (self.at, self.waiting) = (Some(shortcut.key), Some(Waiting { shortcut, taken: None, _events: events }));
        window.focus(&self.place, cx);
        cx.notify();
    }

    fn key_came(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let Some(waiting) = &mut self.waiting else { return };
        // On the button that stops, the keys are for it.
        if !self.place.is_focused(window) || (key.key == "tab" && !key.modifiers.platform && !key.modifiers.control && !key.modifiers.alt) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
        if key.key == "escape" {
            self.waiting = None;
            return;
        }
        let Some(pressed) = keys::pressed(key, window.modifiers()) else { return };
        let environment = cx.global::<Environment>();
        if let Some(other) = keys::taken(&pressed, waiting.shortcut, &environment.shortcuts) {
            waiting.taken = Some(environment.texts.get(other.key));
            return;
        }
        let shortcut = waiting.shortcut;
        self.waiting = None;
        keys::choose(shortcut, &pressed, cx);
    }

    /// The keys of a command, or what waits for them.
    fn keys(&self, shortcut: &'static Shortcut, keys: &str, is_own: bool, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let (strong, quiet, primary) = (color(colors.foreground), color(colors.muted_foreground), color(colors.primary));
        let name = texts.get(shortcut.key);
        let row = row(name.clone(), colors);
        let small = |id: &'static str, label: SharedString| {
            bare((shortcut.key, usize::from(id == "shortcut-cancel")), label, colors)
                .debug_selector(|| format!("{id}-{}", shortcut.key))
                .tab_index(0)
                .rounded_sm()
                .text_color(quiet)
                .hover(move |s| s.text_color(strong).bg(strong.opacity(0.08)))
        };
        if let Some(waiting) = self.waiting.as_ref().filter(|waiting| waiting.shortcut.key == shortcut.key) {
            let (said, ink, role) = match &waiting.taken {
                Some(other) => (texts.with("shortcuts.conflict", "name", other), color(colors.destructive), Role::Alert),
                None => (texts.get("settings.shortcuts.pressKey"), primary, Role::Status),
            };
            let cancel = texts.get("common.cancel");
            let said = div()
                .id("shortcut-place")
                .role(role)
                .spoken()
                .aria_label(format!("{name}: {said}"))
                .track_focus(&self.place)
                .max_w(px(140.))
                .truncate()
                .text_color(ink)
                .child(said);
            let cancel = small("shortcut-cancel", cancel.clone()).min_h(px(20.5)).px_1p5().py_0p5().child(cancel).on_click(cx.listener(|this, _, window, cx| {
                this.waiting = None;
                window.focus(&this.place, cx);
                cx.notify();
            }));
            let place = div().flex().items_center().gap_2().text_size(px(11.)).line_height(px(16.5)).child(said).child(cancel);
            // Not a shadow: it would be seen through the row.
            let edge = div().absolute().inset(px(-1.)).rounded(px(9.)).border_1().border_color(primary.opacity(0.3));
            return row.relative().bg(primary.opacity(0.08)).child(edge).child(place);
        }
        let change = texts.get("shortcuts.clickToRebind");
        let button = bare((shortcut.key, 2_usize), format!("{name}: {}. {change}", keys::written(keys)).into(), colors)
            .debug_selector(|| format!("shortcut-{}", shortcut.key))
            .tab_index(0)
            .when(self.at == Some(shortcut.key), |button| button.track_focus(&self.place))
            .rounded_sm()
            .px_1()
            .py_0p5()
            .hover(move |s| s.bg(strong.opacity(0.08)))
            .tooltip(hint(change))
            .child(caps(keys, colors))
            .on_click(cx.listener(move |this, _, window, cx| this.wait(shortcut, window, cx)));
        let back = is_own.then(|| {
            let label = texts.get("settings.shortcuts.resetToDefault");
            let ring = ring(colors);
            small("shortcut-reset", format!("{label}: {name}").into())
                .p_1p5()
                .opacity(0.)
                .group_hover(ROW, |s| s.opacity(1.))
                .focus_visible(move |s| s.opacity(1.).shadow(ring))
                .tooltip(hint(label))
                .child(sized("rotate-ccw", 10., quiet))
                .on_click(cx.listener(move |this, _, window, cx| {
                    keys::reset(Some(shortcut), cx);
                    // This button goes away: the keys would be nowhere.
                    this.at = Some(shortcut.key);
                    window.focus(&this.place, cx);
                }))
        });
        row.group(ROW).hover(move |s| s.bg(strong.opacity(0.04))).child(div().flex().items_center().gap_1().child(button).children(back))
    }

    fn group(name: &'static str, rows: Vec<AnyElement>, colors: &Palette, cx: &App) -> Div {
        let head = cx.global::<Environment>().texts.get(name);
        div().flex().flex_col().gap_0p5().child(div().mb_1p5().child(title((name, 0_usize), head, colors).font_weight(FontWeight::MEDIUM))).children(rows)
    }
}

/// The keys that nobody can change.
fn fixed(rows: &[(&'static str, &'static str)], colors: &Palette, cx: &App) -> Vec<AnyElement> {
    let texts = &cx.global::<Environment>().texts;
    let row = |(name, keys): &(&'static str, &'static str)| {
        let (label, said) = (texts.get(name), keys::written(keys));
        div().id((*name, 3_usize)).reads(format!("{label}: {said}")).child(row(label, colors).child(caps(keys, colors))).into_any_element()
    };
    rows.iter().map(row).collect()
}

impl Render for ShortcutsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        self.sights.prepare(keys::ALL.len(), window, cx);
        let name = cx.global::<Environment>().texts.get("shortcuts.title");
        let chosen = cx.global::<Environment>().shortcuts.clone();
        let close: fn(&mut Context<Self>) = |cx| cx.emit(Closed);
        let keys: Keys<Self> = (close, |this, forward, window, cx| {
            step_inside(&this.focus, forward, window, cx);
        });
        let mut groups = Vec::new();
        for of in GROUPS {
            let mut rows = Vec::new();
            for (ix, shortcut) in keys::ALL.iter().enumerate().filter(|(_, shortcut)| shortcut.group() == of) {
                let (keys, is_own) = shortcut.now(&chosen);
                if !keys.is_empty() {
                    rows.push(self.sights.around(ix, self.keys(shortcut, &keys, is_own, &colors, cx)).w_full().into_any_element());
                }
            }
            let name = match of {
                "file" => "keybindings.group.file",
                "edit" => "keybindings.group.edit",
                "format" => "keybindings.group.format",
                "headings" => "keybindings.group.headings",
                "view" => "keybindings.group.view",
                _ => "keybindings.group.writingModes",
            };
            if !rows.is_empty() {
                groups.push(Self::group(name, rows, &colors, cx));
            }
        }
        groups.push(Self::group("keybindings.group.table", fixed(&TABLE, &colors, cx), &colors, cx));
        groups.push(Self::group("keybindings.group.fixedEditor", fixed(&EDITOR, &colors, cx), &colors, cx));
        let body = div()
            .id("shortcuts-list")
            .overflow_y_scroll()
            .max_h(window.viewport_size().height * 0.7 - px(51.))
            .px_5()
            .py_4()
            .flex()
            .flex_col()
            .gap_5()
            .children(groups)
            .scrolled_by("bar", &self.scroll)
            .into_any_element();
        let head = sheet_title(name.clone(), close, &colors, cx);
        sheet(("shortcuts", name, px(512.)), Some(&self.focus), keys, &colors, vec![head, body], cx)
    }
}
