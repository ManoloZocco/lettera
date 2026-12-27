//! What is over the picture that is selected: the button of its menu, and under it the field for one of its texts.

use gpui::{Anchor, AnyElement, App, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Window, anchored, div, point, prelude::*, px, white};
use lettera_editor::EditorView;
use lettera_theme::Palette;

use crate::Environment;
use crate::format_bar::{Choice, FormatBar};
use crate::icons::sized;
use crate::look::color;
use crate::palette::Dismiss;
use crate::picture_edit;
use crate::popup::Place;
use crate::shade::{Shade, Shaded as _};
use crate::ui::{bare, hint};

const SIZE: Pixels = px(32.);
/// How far the button is from the corner.
const AWAY: Pixels = px(8.);

pub(crate) struct Handle {
    key: FocusHandle,
    /// Where the picture was when it was drawn.
    pub(crate) at: Option<Bounds<Pixels>>,
    /// The text that is being written.
    field: Option<Entity<EditorView>>,
}

impl Handle {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { key: cx.focus_handle(), at: None, field: None }
    }

    pub(crate) fn forget(&mut self) {
        (self.at, self.field) = (None, None);
    }

    /// The button, if it is there.
    pub(crate) fn button(&self) -> Option<&FocusHandle> {
        self.at.map(|_| &self.key)
    }
}

impl FormatBar {
    pub(crate) fn picture_now(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let view = self.view.as_ref()?.0.read(cx);
        let (picture, shown) = view.selected_picture_place().filter(|_| view.can_write())?;
        picture.intersects(&shown).then_some(picture)
    }

    /// Shows the field for a text of the picture under it, with the keys.
    pub(crate) fn write_under_picture(&mut self, field: Entity<EditorView>, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&field.focus_handle(cx), cx);
        self.picture.field = Some(field);
        cx.notify();
    }

    fn open_picture_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(at), Some((view, _))) = (self.picture.at, &self.view) else { return };
        let Some((_, node, _)) = view.read(cx).selected_picture() else { return };
        let texts = &cx.global::<Environment>().texts;
        let items = picture_edit::own_items(&node, texts, Choice::Picture);
        self.open_menu(texts.get("image.menu"), items, Place::Large(button_place(at)), window, cx);
    }

    pub(crate) fn picture_handle(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.picture.at = self.picture_now(cx);
        // Who goes elsewhere has finished.
        self.picture.field.take_if(|field| self.picture.at.is_none() || !field.focus_handle(cx).is_focused(window));
        let (Some(at), Some((view, _))) = (self.picture.at, &self.view) else { return Vec::new() };
        let shown = view.read(cx).selected_picture_place().map(|(_, shown)| shown).unwrap_or_default();
        let label = cx.global::<Environment>().texts.get("image.menu");
        let place = button_place(at);
        let button = (shown.top() <= place.top() && place.bottom() <= shown.bottom()).then(|| {
            let button = bare("picture-menu", label.clone(), colors)
                .debug_selector(|| "picture-menu".into())
                .track_focus(&self.picture.key)
                .aria_expanded(self.menu.is_some())
                .tooltip(hint(label))
                .size(SIZE)
                .rounded_lg()
                .bg(gpui::black().opacity(0.7))
                .hover(|s| s.bg(gpui::black().opacity(0.85)))
                .occlude()
                // The keys stay in the text.
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
                .child(sized("ellipsis", 16., white()))
                .on_click(cx.listener(|this, _, window, cx| this.open_picture_menu(window, cx)));
            let button = div().id("picture-handle").key_context("Overlay").on_action(cx.listener(|this, _: &Dismiss, window, cx| this.give_keys(window, cx))).child(button);
            anchored().position(place.origin).child(button).into_any_element()
        });
        let field = self.picture.field.clone().map(|field| {
            let field = div()
                .id("picture-text")
                .debug_selector(|| "picture-text".into())
                .key_context("Overlay")
                .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.give_keys(window, cx)))
                .occlude()
                .w(at.size.width.clamp(px(200.), px(448.)))
                .px_3()
                .py(px(6.))
                .min_h(px(34.))
                .rounded_lg()
                .border_1()
                .border_color(color(colors.ring))
                .bg(color(colors.background))
                .shade(Shade::Small)
                .text_size(px(14.))
                .child(field);
            let under = point(at.center().x, at.bottom() + AWAY);
            anchored().anchor(Anchor::TopCenter).position(under).snap_to_window_with_margin(px(8.)).child(field).into_any_element()
        });
        button.into_iter().chain(field).collect()
    }
}

/// The corner at the top, on the right.
fn button_place(picture: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(picture.top_right() + point(-AWAY - SIZE, AWAY), gpui::size(SIZE, SIZE))
}
