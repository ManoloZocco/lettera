//! A menu that opens where the user clicked.

use std::time::{Duration, Instant};

use gpui::{
    Anchor, App, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton, Pixels, Point, Role, ScrollHandle, SharedString, Stateful, Subscription, Window,
    anchored, deferred, div, point, prelude::*, px,
};

use crate::capitals::capitals;
use crate::ui::toggled;
use crate::status_bar::Spot;
use crate::shade::{Shade, Shaded as _};
use crate::icons::sized;
use crate::look::{self, color};
use crate::palette::Dismiss;
use lettera_theme::Palette;

/// After this what is typed is another word.
const PAUSE: Duration = Duration::from_millis(700);

/// A row of a menu.
pub struct Item<T> {
    pub label: SharedString,
    pub does: T,
    /// If there is a line above it.
    pub apart: bool,
    /// If it is the one of some that is on.
    pub on: Option<bool>,
    pub icon: Option<&'static str>,
    /// It takes something away.
    pub is_red: bool,
    /// Why it cannot be done now.
    pub why_not: Option<SharedString>,
    /// The one that its name is written in.
    pub font: Option<SharedString>,
}

impl<T> Item<T> {
    pub fn new(label: SharedString, does: T) -> Self {
        Self { label, does, apart: false, on: None, icon: None, is_red: false, why_not: None, font: None }
    }

    pub fn apart(self, apart: bool) -> Self {
        Self { apart, ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Self { on: Some(on), ..self }
    }

    pub fn icon(self, icon: &'static str) -> Self {
        Self { icon: Some(icon), ..self }
    }

    pub fn why_not(self, why_not: Option<SharedString>) -> Self {
        Self { why_not, ..self }
    }

    pub fn font(self, font: &'static str) -> Self {
        Self { font: Some(font.into()), ..self }
    }

    pub fn red(self) -> Self {
        Self { is_red: true, ..self }
    }
}

/// Where a menu opens.
#[derive(Clone, Copy)]
pub enum Place {
    At(Point<Pixels>),
    /// Above a button, and it ends where the button does.
    Above(Bounds<Pixels>),
    /// The same, for the formats of a file. Its rows go from side to side.
    Over(Bounds<Pixels>),
    /// Below a button, and it ends where the button does.
    End(Bounds<Pixels>),
    /// Below the button of a choice from a list, and at least as wide.
    Below(Bounds<Pixels>),
    /// The same, with nothing around its rows.
    Flush(Bounds<Pixels>),
    /// Below the middle of a round button.
    Under(Bounds<Pixels>),
    /// Below a button that is over a picture, and it ends where the button does. Its rows are larger.
    Large(Bounds<Pixels>),
}

/// How a menu looks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Plain,
    /// Its name is above the rows.
    Titled,
    /// The list of a choice.
    List,
    /// The same, with nothing around its rows.
    Flush,
    /// The same, of a round button.
    Round,
    /// The formats of a file.
    Formats,
    Large,
}

impl From<Point<Pixels>> for Place {
    fn from(at: Point<Pixels>) -> Self {
        Self::At(at)
    }
}

/// Who has some buttons that open a menu.
pub(crate) trait HasMenus<T>: Sized {
    fn menus(&mut self) -> &mut Menus<T>;
    fn chosen(&mut self, what: T, window: &mut Window, cx: &mut Context<Self>);
}

/// The buttons that open a menu, and the one that is open.
pub(crate) struct Menus<T> {
    buttons: Vec<(&'static str, Spot, FocusHandle)>,
    open: Option<(&'static str, Entity<Popup<T>>, Subscription)>,
}

impl<T> Default for Menus<T> {
    fn default() -> Self {
        Self { buttons: Vec::new(), open: None }
    }
}

impl<T: Clone + 'static> Menus<T> {
    /// The menu that is open, to draw over the rest.
    pub fn open(&self) -> Option<Entity<Popup<T>>> {
        self.open.as_ref().map(|(_, menu, _)| menu.clone())
    }

    /// Makes a button open a menu.
    pub fn on<V: HasMenus<T> + 'static>(
        &mut self,
        button: Stateful<Div>,
        (id, label): (&'static str, SharedString),
        place: fn(Bounds<Pixels>) -> Place,
        items: impl Fn(&App) -> Vec<Item<T>> + 'static,
        cx: &mut Context<V>,
    ) -> Stateful<Div> {
        let at = self.buttons.iter().position(|(of, ..)| *of == id).unwrap_or_else(|| {
            self.buttons.push((id, Spot::default(), cx.focus_handle().tab_index(0).tab_stop(true)));
            self.buttons.len() - 1
        });
        let (_, spot, focus) = &self.buttons[at];
        let is_open = self.open.as_ref().is_some_and(|(of, ..)| *of == id);
        button.debug_selector(|| id.to_owned()).track_focus(focus).aria_expanded(is_open).child(spot.mark()).on_click(cx.listener(move |this, _, window, cx| {
            let items = items(cx);
            let (_, spot, focus) = &this.menus().buttons[at];
            let (place, focus) = (place(spot.get()), focus.clone());
            let menu = cx.new(|cx| Popup::new(label.clone(), items, place, window, cx));
            let events = cx.subscribe_in(&menu, window, move |this, menu, Done(what), window, cx| {
                // A menu that closes loses the keys, and says it again.
                if this.menus().open.as_ref().is_none_or(|(_, now, _)| now != menu) {
                    return;
                }
                this.menus().open = None;
                if menu.focus_handle(cx).is_focused(window) {
                    window.focus(&focus, cx);
                }
                if let Some(what) = what.clone() {
                    this.chosen(what, window, cx);
                }
                cx.notify();
            });
            this.menus().open = Some((id, menu, events));
            cx.notify();
        }))
    }
}

/// A menu that is open, and what hears it.
pub(crate) type Open<T> = Option<(Entity<Popup<T>>, Subscription)>;

/// Opens a menu in its `slot`. When it closes, `back` gives the keys to who had them, if the user did not go on
/// somewhere else, and `then` does what was chosen.
pub(crate) fn open<T: Clone + 'static, V: 'static>(
    this: &mut V,
    menu: Entity<Popup<T>>,
    slot: fn(&mut V) -> &mut Open<T>,
    back: fn(&mut V, &mut Window, &mut Context<V>),
    then: impl Fn(&mut V, T, &mut Window, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let events = cx.subscribe_in(&menu, window, move |this, menu, Done(what), window, cx| {
        // A menu that closes loses the keys, and says it again.
        if slot(this).as_ref().is_none_or(|(now, _)| now != menu) {
            return;
        }
        *slot(this) = None;
        if menu.focus_handle(cx).is_focused(window) {
            back(this, window, cx);
        }
        if let Some(what) = what.clone() {
            then(this, what, window, cx);
        }
        cx.notify();
    });
    *slot(this) = Some((menu, events));
    cx.notify();
}

/// What the user chose, or nothing.
pub struct Done<T>(pub Option<T>);

pub struct Popup<T> {
    label: SharedString,
    /// If it shows its name, and the one that is on has its sign after it.
    pub is_titled: bool,
    /// How wide it is at least, if it is not a list of a choice.
    pub min_width: f32,
    /// What is said above the rows.
    pub note: Option<SharedString>,
    items: Vec<Item<T>>,
    at: Place,
    selected: usize,
    /// If the selected one is shown: not before the pointer is on one, in a menu that the mouse opened.
    is_lit: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The first letters of what the user looks for, and when the last one came.
    typed: (String, Instant),
}

impl<T: 'static> EventEmitter<Done<T>> for Popup<T> {}

impl<T: 'static> Focusable for Popup<T> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<T: Clone + 'static> Popup<T> {
    pub fn new(label: SharedString, items: Vec<Item<T>>, at: impl Into<Place>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.on_blur(&focus, window, |_, _, cx| cx.emit(Done(None))).detach();
        let on = items.iter().position(|item| item.on == Some(true));
        let at = at.into();
        // In a list of a choice the one that is on is shown at once.
        let is_list = matches!(Self::face_at(at), Face::List | Face::Flush | Face::Round);
        let (selected, is_lit) = (on.unwrap_or(0), (is_list && on.is_some()) || window.last_input_was_keyboard());
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(selected);
        Self { label, is_titled: false, min_width: 160., note: None, items, at, selected, is_lit, focus, scroll, typed: (String::new(), Instant::now()) }
    }

    fn face_at(at: Place) -> Face {
        match at {
            Place::At(_) | Place::Above(_) | Place::End(_) => Face::Plain,
            Place::Over(_) => Face::Formats,
            Place::Below(_) => Face::List,
            Place::Flush(_) => Face::Flush,
            Place::Under(_) => Face::Round,
            Place::Large(_) => Face::Large,
        }
    }

    fn face(&self) -> Face {
        if self.is_titled { Face::Titled } else { Self::face_at(self.at) }
    }

    #[cfg(test)]
    pub fn labels(&self) -> Vec<SharedString> {
        self.items.iter().map(|item| item.label.clone()).collect()
    }

    /// The one that is shown as chosen.
    #[cfg(test)]
    pub fn lit(&self) -> Option<usize> {
        self.is_lit.then_some(self.selected)
    }

    /// Goes to the next row that starts with what is being typed.
    fn find(&mut self, typed: &str) {
        let now = Instant::now();
        if now.duration_since(self.typed.1) > PAUSE {
            self.typed.0.clear();
        }
        self.typed.0.push_str(&typed.to_lowercase());
        self.typed.1 = now;
        // The same letter again is for the one after.
        let from = self.selected + usize::from(self.typed.0 == typed.to_lowercase());
        let order = (from..self.items.len()).chain(0..from.min(self.items.len()));
        let found = |ix: &usize| self.items[*ix].label.to_lowercase().starts_with(&self.typed.0);
        if let Some(found) = order.into_iter().find(found) {
            self.selected = found;
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let count = self.items.len();
        // The keys begin from the one that is on, and without one from the first.
        let was_lit = std::mem::replace(&mut self.is_lit, true) || self.items.iter().any(|item| item.on == Some(true));
        match event.keystroke.key.as_str() {
            "down" if !was_lit => {}
            "enter" | "space" if !was_lit => self.is_lit = false,
            "down" => self.selected = (self.selected + 1) % count,
            "up" => self.selected = (self.selected + count - 1) % count,
            "home" => self.selected = 0,
            "end" => self.selected = count - 1,
            "enter" | "space" => {
                let item = self.items.get(self.selected);
                if item.is_none_or(|item| item.why_not.is_none()) {
                    cx.emit(Done(item.map(|item| item.does.clone())));
                }
            }
            _ => match &event.keystroke.key_char {
                Some(typed) if !event.keystroke.modifiers.modified() || event.keystroke.modifiers.shift => self.find(typed),
                _ => return,
            },
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }
}

impl<T: Clone + 'static> Popup<T> {
    /// What is in a row, and its colors.
    fn dress(row: Stateful<Div>, item: &Item<T>, face: Face, selected: bool, colors: &Palette) -> Stateful<Div> {
        let is_on = item.on == Some(true);
        let quiet = if item.is_red { colors.destructive } else { colors.muted_foreground };
        let (ink, lit) = if item.is_red { (quiet, quiet.with_alpha(0.1)) } else { (colors.foreground, colors.foreground.with_alpha(0.05)) };
        let choice = if is_on { colors.primary } else { colors.foreground };
        match face {
            Face::Plain => {
                let quiet = if is_on { ink } else { quiet };
                let on = item.on.map(|on| div().w(px(12.)).children(on.then(|| sized("check", 12., color(ink)))));
                row.px_3()
                    .h(px(28.))
                    .text_color(color(quiet))
                    .when(selected, |row| row.bg(color(lit)).text_color(color(ink)))
                    .children(on)
                    .children(item.icon.map(|name| sized(name, 13., color(if selected { ink } else { quiet }))))
                    .child(item.label.clone())
            }
            Face::Titled => {
                let ink = color(if selected || is_on { colors.foreground } else { colors.muted_foreground });
                row.px_3()
                    .h(px(28.))
                    .text_color(ink)
                    .when(selected, |row| row.bg(color(lit)))
                    .children(item.icon.map(|name| sized(name, 14., ink)))
                    .child(div().flex_1().child(item.label.clone()))
                    .when(is_on, |row| row.child(sized("check", 12., color(colors.primary))))
            }
            Face::List | Face::Flush | Face::Round => {
                let is_off = item.why_not.is_some();
                let lit = color(if face == Face::Round { colors.accent } else { colors.foreground.with_alpha(0.1) });
                row.flex_wrap()
                    .px_2()
                    .map(|row| match face {
                        Face::Flush => row.h(px(28.)),
                        Face::Round => row.h(px(28.)).py(px(5.)).rounded_sm(),
                        _ => row.py(px(5.)).rounded_sm(),
                    })
                    .text_color(color(choice))
                    .when(is_on, |row| row.font_weight(FontWeight::MEDIUM))
                    .when(selected, |row| row.bg(lit))
                    .when_some(item.font.clone(), |row, font| row.font_family(font))
                    .children(item.icon.map(|name| sized(name, 13., color(choice)).when(is_off, |icon| icon.opacity(0.5))))
                    .child(div().flex_1().min_w_0().truncate().when(is_off, |text| text.opacity(0.5)).child(item.label.clone()))
                    .when(is_on, |row| row.child(sized("check", 12., color(choice))))
            }
            Face::Formats => row
                .px_3()
                .h(px(32.5))
                .text_color(color(choice))
                .when(is_on, |row| row.font_weight(FontWeight::MEDIUM))
                .when(selected, |row| row.bg(color(colors.foreground.with_alpha(0.1))))
                .child(item.label.clone()),
            Face::Large => {
                let (ink, lit) = if item.is_red { (ink, lit) } else { (colors.popover_foreground, colors.accent) };
                row.px_4()
                    .h(px(40.))
                    .text_color(color(ink))
                    .when(selected, |row| row.bg(color(lit)))
                    .when(is_on, |row| row.font_weight(FontWeight::SEMIBOLD))
                    .child(item.label.clone())
            }
        }
    }
}

impl<T: Clone + 'static> Render for Popup<T> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let face = self.face();
        let items = self.items.iter().enumerate().flat_map(|(ix, item)| {
            let (does, selected) = (item.does.clone(), self.is_lit && ix == self.selected);
            let line = item.apart.then(|| div().h(px(1.)).my_1().bg(color(colors.border)).into_any_element());
            let row = div()
                .id(ix)
                .debug_selector(|| format!("menu-{ix}"))
                .role(if item.on.is_some() { Role::MenuItemRadio } else { Role::MenuItem })
                .aria_label(item.label.clone())
                .when_some(item.on, |row, on| row.aria_toggled(toggled(on)))
                .when(selected, |row| row.aria_active_descendant())
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer();
            let row = Self::dress(row, item, face, selected, &colors);
            let row = row
                .children(item.why_not.clone().map(|why| div().w_full().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(why)))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.selected != ix || !this.is_lit {
                        (this.selected, this.is_lit) = (ix, true);
                        cx.notify();
                    }
                }))
                .when(item.why_not.is_none(), |row| row.on_click(cx.listener(move |_, _, _, cx| cx.emit(Done(Some(does.clone()))))));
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
            .shade(Shade::Large)
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.popover))
            .text_size(px(12.))
            .map(|menu| match (face, self.at) {
                (Face::List, Place::Below(button)) => menu.min_w(button.size.width.max(px(140.))).max_h(px(288.)),
                (Face::Flush, Place::Flush(button)) => menu.min_w(button.size.width),
                (Face::Round, _) => menu.min_w(px(170.)),
                (Face::Titled, _) => menu.min_w(px(200.)),
                (Face::Large, _) => menu.min_w(px(180.)),
                _ => menu.min_w(px(self.min_width)),
            })
            .map(|menu| match face {
                Face::List | Face::Round => menu.p_1().rounded_lg().max_w(px(420.)).overflow_y_scroll().track_scroll(&self.scroll),
                Face::Flush => menu.rounded_sm().overflow_hidden(),
                Face::Formats => menu.rounded_xl().overflow_hidden().text_size(px(11.)).line_height(px(16.5)),
                Face::Large => menu.py(px(6.)).rounded_xl().text_size(px(14.)),
                Face::Plain | Face::Titled => menu.py_1().rounded_xl(),
            })
            .when(face == Face::Titled, |menu| {
                let title = div().px_3().py_1().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight::MEDIUM);
                menu.child(title.text_color(color(colors.muted_foreground)).child(capitals(&self.label).nearer()))
            })
            .children(self.note.clone().map(|note| div().px_2().py(px(6.)).text_color(color(colors.muted_foreground)).child(note)))
            .children(items);
        let place = match self.at {
            Place::At(at) => anchored().position(at),
            Place::Above(button) => anchored().anchor(Anchor::BottomRight).position(point(button.right(), button.top() - px(6.))),
            Place::Over(button) => anchored().anchor(Anchor::BottomRight).position(point(button.right(), button.top() - px(4.))),
            Place::End(button) => anchored().anchor(Anchor::TopRight).position(point(button.right(), button.bottom() + px(4.))),
            Place::Below(button) | Place::Flush(button) => anchored().position(point(button.left(), button.bottom() + px(4.))),
            Place::Large(button) => anchored().anchor(Anchor::TopRight).position(point(button.right(), button.bottom() + px(5.))),
            Place::Under(button) => {
                let away = px(if self.is_titled { 4. } else { 6. });
                anchored().anchor(Anchor::TopCenter).position(point(button.center().x, button.bottom() + away))
            }
        };
        deferred(place.snap_to_window_with_margin(px(8.)).child(menu)).with_priority(1)
    }
}
