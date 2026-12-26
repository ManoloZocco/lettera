//! The edges that the user drags: that of the sidebar, and the one between the two panes.

use gpui::{
    AnyElement, ClickEvent, Context, DragMoveEvent, Empty, Hsla, KeyDownEvent, Orientation, Pixels, Role, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};
use lettera_theme::Palette;
use lettera_workspace::panes::Split;

use crate::look::{self, color};
use crate::window::LetteraWindow;
use crate::{Environment, settings_panel};

const WIDTH: f32 = 260.;
const LEAST: f32 = 160.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Sidebar,
    Panes(Split),
}

/// Half of what is between two panes.
pub(crate) const HALF: Pixels = px(3.);

impl LetteraWindow {
    /// How wide the sidebar is: what the user chose, if the window has the room.
    pub(crate) fn sidebar_width(&self, window: &Window, cx: &gpui::App) -> f32 {
        let most = (f32::from(window.viewport_size().width) * 0.4).max(LEAST);
        (cx.global::<Environment>().settings.sidebar_width as f32).min(most)
    }

    fn set_sidebar_width(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) {
        let most = (f32::from(window.viewport_size().width) * 0.3).max(LEAST);
        settings_panel::change(cx, |settings| settings.set_sidebar_width(width.clamp(LEAST, most).into()));
    }

    pub(crate) fn set_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        self.panes.set_ratio(ratio);
        self.remember_later(cx);
        cx.notify();
    }

    /// The user is dragging an edge: `event` has the place of what the two parts are in.
    pub(crate) fn drag_edge(&mut self, event: &DragMoveEvent<Edge>, window: &mut Window, cx: &mut Context<Self>) {
        let at = event.event.position - event.bounds.origin;
        let size = event.bounds.size;
        match *event.drag(cx) {
            Edge::Sidebar => self.set_sidebar_width(at.x.into(), window, cx),
            Edge::Panes(Split::Horizontal) => self.set_ratio(at.x / size.width, cx),
            Edge::Panes(Split::Vertical) => self.set_ratio(at.y / size.height, cx),
        }
    }

    fn edge_key(&mut self, edge: Edge, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let (less, more) = if edge == Edge::Panes(Split::Vertical) { ("up", "down") } else { ("left", "right") };
        let way = match event.keystroke.key.as_str() {
            "home" => 0.,
            key if key == less => -1.,
            key if key == more => 1.,
            _ => return,
        };
        let far = event.keystroke.modifiers.shift;
        cx.stop_propagation();
        match edge {
            _ if way == 0. => self.reset_edge(edge, window, cx),
            Edge::Sidebar => {
                let step = if far { 48. } else { 16. };
                self.set_sidebar_width(self.sidebar_width(window, cx) + way * step, window, cx);
            }
            Edge::Panes(_) => self.set_ratio(self.panes.ratio() + way * if far { 0.1 } else { 0.02 }, cx),
        }
    }

    fn reset_edge(&mut self, edge: Edge, window: &Window, cx: &mut Context<Self>) {
        match edge {
            Edge::Sidebar => self.set_sidebar_width(WIDTH, window, cx),
            Edge::Panes(_) => self.set_ratio(0.5, cx),
        }
    }

    pub(crate) fn edge(&self, edge: Edge, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let most = (f32::from(window.viewport_size().width) * 0.3).max(LEAST);
        let (id, label, now, range) = match edge {
            Edge::Sidebar => ("sidebar-edge", texts.get("sidebar.resize"), self.sidebar_width(window, cx), (LEAST, most)),
            Edge::Panes(_) => ("panes-edge", texts.get("split.resize"), (self.panes.ratio() * 100.).round(), (20., 80.)),
        };
        let bar = div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Splitter)
            .aria_label(label)
            .aria_numeric_value(now.into())
            .aria_min_numeric_value(range.0.into())
            .aria_max_numeric_value(range.1.into())
            .tab_index(0)
            .absolute()
            .occlude()
            .hover(|s| s.bg(color(if edge == Edge::Sidebar { colors.primary.with_alpha(0.2) } else { colors.primary })))
            .group(id)
            .focus(|s| s.bg(color(colors.primary)))
            .on_drag(edge, |_, _, _, cx| cx.new(|_| Empty))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.reset_edge(edge, window, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event, window, cx| this.edge_key(edge, event, window, cx)));
        // The line that divides goes down between two things that are side by side.
        let bar = match edge {
            Edge::Panes(Split::Vertical) => {
                let bar = bar.aria_orientation(Orientation::Horizontal).cursor_row_resize();
                bar.left_0().w_full().h(HALF * 2.).top(relative(self.panes.ratio())).mt(-HALF)
            }
            _ => {
                let bar = bar.aria_orientation(Orientation::Vertical).cursor_col_resize().top_0().h_full();
                if edge == Edge::Sidebar { bar.w(px(4.)).right_0() } else { bar.w(HALF * 2.).left(relative(self.panes.ratio())).ml(-HALF) }
            }
        };
        if let Edge::Panes(split) = edge {
            let grip = div().rounded_full().bg(color(colors.muted_foreground.with_alpha(0.35))).group_hover(id, |s| s.opacity(0.));
            let grip = if split == Split::Vertical { grip.w(px(24.)).h(px(2.)) } else { grip.w(px(2.)).h(px(24.)) };
            return bar.bg(color(colors.border)).flex().items_center().justify_center().child(grip).into_any_element();
        }
        // The bars and the page are one sheet: the line goes away before it meets them.
        let line = color(colors.border);
        let none = if look::has_high_contrast(window, cx) { line } else { line.opacity(0.) };
        let end = |from: Hsla, to: Hsla| {
            div().h(px(72.)).flex_shrink_1().bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
        };
        bar.child(
            div()
                .absolute()
                .right_0()
                .w(px(1.))
                .h_full()
                .flex()
                .flex_col()
                .child(end(none, line))
                .child(div().flex_1().bg(line))
                .child(end(line, none)),
        )
        .into_any_element()
    }
}
