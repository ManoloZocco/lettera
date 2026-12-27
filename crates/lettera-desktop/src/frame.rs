//! What the system does not draw around a window: the three buttons on Windows, and where the desktop
//! leaves the whole frame to the apps (GNOME on Wayland) also how it is moved and resized.

use std::rc::Rc;

use gpui::{App, ClickEvent, Context, CursorStyle, Decorations, Div, MouseButton, ResizeEdge, Role, Stateful, Window, WindowControlArea, div, prelude::*, px, rgb};
use lettera_theme::Palette;

use crate::Environment;
use crate::icons::sized;
use crate::look::color;
use crate::modes::TITLE_HEIGHT;
use crate::window::LetteraWindow;

/// As wide as those of Windows.
const BUTTON: f32 = 46.;
/// The room of the three buttons.
pub(crate) const BUTTONS: f32 = BUTTON * 3.;
/// How far from the side the window can be taken to resize it, and from a corner.
const SIDE: f32 = 4.;
const CORNER: f32 = 12.;
/// The red of the system for who closes.
const CLOSE: u32 = 0xc42b1c;

/// The app draws the frame by itself.
pub(crate) fn is_ours(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// The three buttons are to draw. On Windows GPUI hides them with the title bar.
pub(crate) fn has_buttons(window: &Window) -> bool {
    cfg!(target_os = "windows") || is_ours(window)
}

/// The bar moves the window. Windows and macOS do it by themselves, from the area.
pub(crate) fn moves(bar: Stateful<Div>, window: &Window) -> Stateful<Div> {
    bar.window_control_area(WindowControlArea::Drag).when(is_ours(window), |bar| {
        bar.on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
    })
}

/// Minimize, maximize and close, over everything: they work also with a dialog open.
pub(crate) fn buttons(close: impl Fn(&(), &mut Window, &mut App) + 'static, colors: &Palette, window: &Window, cx: &App) -> Stateful<Div> {
    let texts = &cx.global::<Environment>().texts;
    let close = Rc::new(close);
        let maximize = if window.is_maximized() { "window.restore" } else { "window.maximize" };
        let buttons = [
            ("window.minimize", "window-minimize", WindowControlArea::Min),
            (maximize, "window-maximize", WindowControlArea::Max),
            ("window.close", "window-close", WindowControlArea::Close),
        ];
        let ink = color(colors.foreground);
        let buttons = buttons.map(|(name, picture, area)| {
            let closes = area == WindowControlArea::Close;
            let hover = if closes { rgb(CLOSE).into() } else { ink.opacity(0.1) };
            let close = close.clone();
            div()
                .id(name)
                .role(Role::Button)
                .debug_selector(|| format!("button {}", texts.get(name)))
                .aria_label(texts.get(name))
                .group(name)
                // It is not the area to drag, that is behind.
                .occlude()
                .window_control_area(area)
                .flex()
                .items_center()
                .justify_center()
                .w(px(BUTTON))
                .h_full()
                .hover(move |s| s.bg(hover))
                .child(sized(picture, 10., ink).when(closes, |icon| icon.group_hover(name, |s| s.text_color(gpui::white()))))
                .on_click(move |event, window, cx| {
                    // There the system acts on the mouse by itself, from the area.
                    if cfg!(target_os = "windows") && matches!(event, ClickEvent::Mouse(_)) {
                        return;
                    }
                    match area {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => close(&(), window, cx),
                    }
                })
        });
        div().id("window-buttons").absolute().top_0().right_0().h(TITLE_HEIGHT).flex().children(buttons)
    }

impl LetteraWindow {
    pub(crate) fn window_buttons(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let close = cx.listener(|this, (): &(), window, cx| {
            if this.should_close(window, cx) {
                window.remove_window();
            }
        });
        buttons(close, colors, window, cx)
    }
    /// From where the window is resized, when the frame is of the app.
    pub(crate) fn resize_edges(window: &Window) -> Vec<Stateful<Div>> {
        if !is_ours(window) || window.is_maximized() || window.is_fullscreen() {
            return Vec::new();
        }
        let (side, corner) = (px(SIDE), px(CORNER));
        let strip = |edge: ResizeEdge, cursor| {
            div().id(("resize", edge as usize)).absolute().occlude().cursor(cursor).on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
        };
        let (row, column) = (CursorStyle::ResizeUpDown, CursorStyle::ResizeLeftRight);
        let (falls, rises) = (CursorStyle::ResizeUpLeftDownRight, CursorStyle::ResizeUpRightDownLeft);
        // The corners come after: they win where they meet the sides.
        vec![
            strip(ResizeEdge::Top, row).top_0().left_0().right_0().h(side),
            strip(ResizeEdge::Bottom, row).bottom_0().left_0().right_0().h(side),
            strip(ResizeEdge::Left, column).left_0().top_0().bottom_0().w(side),
            strip(ResizeEdge::Right, column).right_0().top_0().bottom_0().w(side),
            strip(ResizeEdge::TopLeft, falls).top_0().left_0().w(corner).h(side),
            strip(ResizeEdge::TopRight, rises).top_0().right_0().w(corner).h(side),
            strip(ResizeEdge::BottomLeft, rises).bottom_0().left_0().size(corner),
            strip(ResizeEdge::BottomRight, falls).bottom_0().right_0().size(corner),
        ]
    }
}
