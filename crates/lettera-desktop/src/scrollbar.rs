//! The thin bars at the right of what scrolls, as in the app of today (`::-webkit-scrollbar` in `globals.css`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, Entity, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle, Stateful, Window, fill, point, prelude::*, px, size,
};
use lettera_editor::EditorView;
use lettera_theme::Palette;

use crate::look::{self, color};
use crate::ui::SCROLL_BAR;

/// The shortest that what moves can be.
const LEAST: Pixels = px(24.);

/// How long the bar of a panel takes to come when the pointer is over it, and to go.
const FADE: Duration = Duration::from_millis(200);

/// What scrolls.
#[derive(Clone)]
pub(crate) enum Moves {
    Part(ScrollHandle),
    Document(Entity<EditorView>),
}

impl Moves {
    fn view(&self, cx: &App) -> Bounds<Pixels> {
        match self {
            Self::Part(part) => part.bounds(),
            Self::Document(document) => document.read(cx).viewport(),
        }
    }

    /// How far it is, and how far it can go.
    fn place(&self, cx: &App) -> (Pixels, Pixels) {
        match self {
            Self::Part(part) => (-part.offset().y, part.max_offset().y),
            Self::Document(document) => document.read(cx).scrolled(),
        }
    }

    fn go(&self, to: Pixels, cx: &mut App) {
        let to = to.clamp(px(0.), self.place(cx).1.max(px(0.)));
        match self {
            Self::Part(part) => part.set_offset(point(part.offset().x, -to)),
            Self::Document(document) => document.update(cx, |document, cx| document.scroll_to(to, cx)),
        }
    }
}

enum Part {
    Div(Box<Stateful<Div>>),
    Any(AnyElement),
}

/// What scrolls, with its bar over it.
pub(crate) struct Scrolled {
    id: ElementId,
    part: Option<Part>,
    moves: Option<Moves>,
    /// It is seen only while the pointer is over what scrolls.
    hides: bool,
    colors: Option<Palette>,
}

/// What a bar remembers from a frame to the next.
#[derive(Clone, Default)]
pub(crate) struct Grip {
    own: ScrollHandle,
    /// How far from the top of what moves the user took it.
    held: Rc<Cell<Option<Pixels>>>,
    lit: Rc<Cell<bool>>,
    near: Rc<Cell<(bool, Option<Instant>)>>,
}

pub(crate) trait Scrolls: Sized {
    /// Puts its bar on a part that scrolls down, and keeps how far it is.
    fn scrolled(self, id: impl Into<ElementId>) -> Scrolled;
    /// The same, for one whose place is already kept by someone.
    fn scrolled_by(self, id: impl Into<ElementId>, by: &ScrollHandle) -> Scrolled;
}

impl Scrolls for Stateful<Div> {
    fn scrolled(self, id: impl Into<ElementId>) -> Scrolled {
        Scrolled { id: id.into(), part: Some(Part::Div(Box::new(self))), moves: None, hides: false, colors: None }
    }

    fn scrolled_by(self, id: impl Into<ElementId>, by: &ScrollHandle) -> Scrolled {
        Scrolled { moves: Some(Moves::Part(by.clone())), ..self.track_scroll(by).scrolled(id) }
    }
}

impl Scrolled {
    /// The bar of something that is already tracked by a handle.
    pub fn over(id: impl Into<ElementId>, part: impl IntoElement, by: ScrollHandle) -> Self {
        Self { id: id.into(), part: Some(Part::Any(part.into_any_element())), moves: Some(Moves::Part(by)), hides: false, colors: None }
    }

    pub fn document(id: impl Into<ElementId>, document: Entity<EditorView>, colors: Palette) -> Self {
        Self { id: id.into(), part: Some(Part::Any(document.clone().into_any_element())), moves: Some(Moves::Document(document)), hides: false, colors: Some(colors) }
    }

    pub fn hides(mut self) -> Self {
        self.hides = true;
        self
    }
}

/// Where what moves is in a bar as high as what is seen. None if all of it is seen.
fn thumb(view: Bounds<Pixels>, (at, most): (Pixels, Pixels)) -> Option<Bounds<Pixels>> {
    let high = view.size.height;
    if most <= px(0.5) || high <= LEAST {
        return None;
    }
    let long = (high * (high / (high + most))).max(LEAST);
    let share = (at / most).clamp(0., 1.);
    Some(Bounds::new(point(view.right() - px(SCROLL_BAR), view.top() + (high - long) * share), size(px(SCROLL_BAR), long)))
}

impl Element for Scrolled {
    type RequestLayoutState = (AnyElement, Moves, Grip);
    type PrepaintState = Option<(Hitbox, Hitbox)>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let grip = match id {
            Some(id) => window.with_element_state(id, |grip: Option<Grip>, _| {
                let grip = grip.unwrap_or_default();
                (grip.clone(), grip)
            }),
            None => Grip::default(),
        };
        let moves = self.moves.clone().unwrap_or_else(|| Moves::Part(grip.own.clone()));
        let mut part = match self.part.take() {
            Some(Part::Div(part)) if self.moves.is_none() => part.track_scroll(&grip.own).into_any_element(),
            Some(Part::Div(part)) => part.into_any_element(),
            Some(Part::Any(part)) => part,
            None => gpui::Empty.into_any_element(),
        };
        (part.request_layout(window, cx), (part, moves, grip))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (part, moves, _): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        part.prepaint(window, cx);
        let view = moves.view(cx);
        thumb(view, moves.place(cx))?;
        let track = Bounds::new(point(view.right() - px(SCROLL_BAR), view.top()), size(px(SCROLL_BAR), view.size.height));
        Some((window.insert_hitbox(view, HitboxBehavior::Normal), window.insert_hitbox(track, HitboxBehavior::BlockMouseExceptScroll)))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (part, moves, grip): &mut Self::RequestLayoutState,
        hitboxes: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        part.paint(window, cx);
        let Some((area, track)) = hitboxes.take() else { return };
        let Some(thumb) = thumb(moves.view(cx), moves.place(cx)) else { return };
        let colors = self.colors.unwrap_or_else(|| look::palette(window, cx));
        let (held, over) = (grip.held.get().is_some(), track.is_hovered(window));
        let is_near = held || over || area.is_hovered(window);
        let now = cx.background_executor().now();
        let (was, since) = grip.near.get();
        let since = if was == is_near { since } else { Some(now) };
        let gone = since.map_or(1., |since| now.duration_since(since).as_secs_f32() / FADE.as_secs_f32()).min(1.);
        let share = if !self.hides { 1. } else if cx.reduce_motion() { f32::from(u8::from(is_near)) } else if is_near { gone } else { 1. - gone };
        grip.near.set((is_near, since.filter(|_| gone < 1.)));
        if self.hides && gone < 1. && !cx.reduce_motion() {
            window.request_animation_frame();
        }
        let is_lit = held || (over && thumb.contains(&window.mouse_position()));
        grip.lit.set(is_lit);
        if share > 0. {
            let ink = color(if is_lit { colors.scrollbar_thumb_hover } else { colors.scrollbar_thumb });
            window.paint_quad(fill(thumb, ink.opacity(share)).corner_radii(px(SCROLL_BAR / 2.)));
        }
        let view = window.current_view();

        window.on_mouse_event({
            let (moves, grip, track) = (moves.clone(), grip.clone(), track.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if !phase.bubble() || event.button != MouseButton::Left || !track.is_hovered(window) {
                    return;
                }
                cx.stop_propagation();
                window.prevent_default();
                if thumb.contains(&event.position) {
                    grip.held.set(Some(event.position.y - thumb.top()));
                } else {
                    // Out of what moves, a page at a time.
                    let (at, page) = (moves.place(cx).0, moves.view(cx).size.height);
                    moves.go(if event.position.y < thumb.top() { at - page } else { at + page }, cx);
                }
                cx.notify(view);
            }
        });
        window.on_mouse_event({
            let (moves, grip, hides) = (moves.clone(), grip.clone(), self.hides);
            move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.capture() {
                    return;
                }
                if let Some(from) = grip.held.get() {
                    if event.dragging() {
                        let (shown, most) = (moves.view(cx), moves.place(cx).1);
                        let room = shown.size.height - thumb.size.height;
                        moves.go(most * ((event.position.y - from - shown.top()) / room.max(px(1.))), cx);
                        cx.stop_propagation();
                    } else {
                        grip.held.set(None);
                    }
                    return cx.notify(view);
                }
                let is_lit = track.is_hovered(window) && thumb.contains(&event.position);
                let is_near = area.is_hovered(window) || track.is_hovered(window);
                if is_lit != grip.lit.get() || (hides && is_near != grip.near.get().0) {
                    cx.notify(view);
                }
            }
        });
        window.on_mouse_event({
            let grip = grip.clone();
            move |_: &MouseUpEvent, phase, _, cx| {
                if phase.capture() && grip.held.take().is_some() {
                    cx.notify(view);
                }
            }
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_says_how_much_is_seen_and_where() {
        let view = Bounds::new(point(px(10.), px(20.)), size(px(200.), px(100.)));
        assert_eq!(thumb(view, (px(0.), px(0.))), None);
        let first = thumb(view, (px(0.), px(100.))).unwrap();
        assert_eq!((first.top(), first.size.height, first.right()), (px(20.), px(50.), px(210.)));
        assert_eq!(thumb(view, (px(100.), px(100.))).unwrap().bottom(), px(120.));
        assert_eq!(thumb(view, (px(0.), px(100_000.))).unwrap().size.height, LEAST);
    }
}
