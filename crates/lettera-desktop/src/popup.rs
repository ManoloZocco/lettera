//! A menu that opens where the user clicked.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, Pixels, Point, Role, SharedString, Window,
    accesskit::Toggled, anchored, deferred, div, prelude::*, px,
};

use crate::look::{self, color};
use crate::palette::Dismiss;

/// A row of a menu.
pub struct Item<T> {
    pub label: SharedString,
    pub does: T,
    /// If there is a line above it.
    pub apart: bool,
    /// If it is the one of some that is on.
    pub on: Option<bool>,
}

/// What the user chose, or nothing.
pub struct Done<T>(pub Option<T>);

pub struct Popup<T> {
    label: SharedString,
    items: Vec<Item<T>>,
    at: Point<Pixels>,
    selected: usize,
    focus: FocusHandle,
}

impl<T: 'static> EventEmitter<Done<T>> for Popup<T> {}

impl<T: 'static> Focusable for Popup<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: Clone + 'static> Popup<T> {
    pub fn new(label: SharedString, items: Vec<Item<T>>, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.on_blur(&focus, window, |_, _, cx| cx.emit(Done(None))).detach();
        let selected = items.iter().position(|item| item.on == Some(true)).unwrap_or(0);
        Self { label, items, at, selected, focus }
    }

    #[cfg(test)]
    pub fn labels(&self) -> Vec<SharedString> {
        self.items.iter().map(|item| item.label.clone()).collect()
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let count = self.items.len();
        match event.keystroke.key.as_str() {
            "down" => self.selected = (self.selected + 1) % count,
            "up" => self.selected = (self.selected + count - 1) % count,
            "home" => self.selected = 0,
            "end" => self.selected = count - 1,
            "enter" | "space" => cx.emit(Done(self.items.get(self.selected).map(|item| item.does.clone()))),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl<T: Clone + 'static> Render for Popup<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let items = self.items.iter().enumerate().flat_map(|(ix, item)| {
            let (does, selected) = (item.does.clone(), ix == self.selected);
            let line = item.apart.then(|| div().h(px(1.)).my_1().bg(color(colors.border)).into_any_element());
            let row = div()
                .id(ix)
                .debug_selector(|| format!("menu-{ix}"))
                .role(if item.on.is_some() { Role::MenuItemRadio } else { Role::MenuItem })
                .aria_label(item.label.clone())
                .when_some(item.on, |row, on| row.aria_toggled(if on { Toggled::True } else { Toggled::False }))
                .when(selected, |row| row.aria_active_descendant().bg(color(colors.muted)))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(26.))
                .rounded_md()
                .cursor_pointer()
                .when(item.on.is_some(), |row| row.child(div().w(px(12.)).child(if item.on == Some(true) { "✓" } else { "" })))
                .child(item.label.clone())
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.selected != ix {
                        this.selected = ix;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Done(Some(does.clone())))));
            line.into_iter().chain([row.into_any_element()])
        });
        let menu = div()
            .id("popup")
            .key_context("Overlay")
            .role(Role::Menu)
            .aria_label(self.label.clone())
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Done(None))))
            .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(Done(None))))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .occlude()
            .min_w(px(180.))
            .p_1()
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .text_size(px(13.))
            .children(items);
        deferred(anchored().position(self.at).snap_to_window_with_margin(px(8.)).child(menu)).with_priority(1)
    }
}
