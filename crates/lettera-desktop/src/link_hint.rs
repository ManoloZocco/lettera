//! What is said above the link under the mouse: how it opens.

use gpui::prelude::*;
use gpui::{Context, Entity, Window, div, px};
use lettera_editor::EditorView;
use lettera_theme::Palette;

use crate::look::color;
use crate::shade::{Shade, Shaded};
use crate::window::LetteraWindow;

/// How far above the link it is.
const ABOVE: f32 = 24.;

impl LetteraWindow {
    /// A key was pressed or released: what is said above a link can change.
    pub(crate) fn link_key(&self, cx: &mut Context<Self>) {
        if self.views_in_sight(cx).iter().any(|view| view.read(cx).is_on_link()) {
            cx.notify();
        }
    }

    fn views_in_sight(&self, cx: &Context<Self>) -> Vec<Entity<EditorView>> {
        self.panes.panes().iter().filter_map(|pane| self.shown_view(pane.active()?.id(), cx)).collect()
    }

    /// With the key held it says that a click opens the link, and without it which key to hold.
    pub(crate) fn link_hint(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let place = self.views_in_sight(cx).into_iter().find_map(|view| view.update(cx, |view, _| view.link_place(window)))?;
        let is_held = window.modifiers().secondary(cx);
        let text = self.texts(cx).get(match is_held {
            true => "toolbar.link.hintActive",
            false if cfg!(target_os = "macos") => "toolbar.link.hintMac",
            false => "toolbar.link.hintOther",
        });
        let words = div().debug_selector(|| "link-hint".into()).flex_none().whitespace_nowrap().py_0p5().text_size(px(11.)).line_height(px(16.5)).font_weight(gpui::FontWeight::MEDIUM);
        let words = if is_held {
            let edge = color(colors.border.with_alpha(0.2));
            words.px_2().rounded_sm().shade(Shade::Small).bg(color(colors.foreground)).text_color(color(colors.background)).border_1().border_color(edge)
        } else {
            words.px_1().text_color(color(colors.primary))
        };
        // As wide as the window, so that the words can be wider than the link.
        let half = window.viewport_size().width;
        Some(div().absolute().top(place.top() - px(ABOVE)).left(place.center().x - half).w(half * 2.).flex().justify_center().child(words.child(text)))
    }
}
