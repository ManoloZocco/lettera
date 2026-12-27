//! The controls of the panels, of the settings and of the dialogs. They look like those of the app of today
//! (`src/components/ui`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, SharedString, Stateful, Window,
    accesskit::{Action as AccessibleAction, ActionData, Toggled}, canvas, div, prelude::*, px, relative,
};
use lettera_theme::Palette;

use crate::shade::{Shade, Shaded as _};
use crate::icons::sized;
use crate::look::color;
use crate::ui::{bare, ring};

/// How much a button stands out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The one thing that a panel is for.
    Primary,
    /// One with an edge.
    Outline,
    /// One that is seen only under the pointer.
    Ghost,
    /// One that takes something away.
    Destructive,
}

/// How large it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Small,
    Medium,
    Large,
    /// A square for an icon.
    LargeIcon,
}

/// The name of a button whose icon takes the color of its text.
const ACTION: &str = "action";

/// The colors of a button: its text, what is behind it, and the same under the pointer.
fn inks(tone: Tone, colors: &Palette) -> [Hsla; 4] {
    let (strong, quiet, none) = (color(colors.foreground), color(colors.muted_foreground), gpui::transparent_black());
    let (primary, red) = (color(colors.primary), color(colors.destructive));
    match tone {
        Tone::Primary => [color(colors.primary_foreground), primary, color(colors.primary_foreground), primary.opacity(0.9)],
        Tone::Outline => [quiet, none, strong, strong.opacity(0.05)],
        Tone::Ghost => [quiet, none, strong, strong.opacity(0.1)],
        Tone::Destructive => [red, none, red, red.opacity(0.1)],
    }
}

/// A button without its text.
pub(crate) fn action(id: impl Into<gpui::ElementId>, label: SharedString, tone: Tone, size: Size, colors: &Palette) -> Stateful<Div> {
    let [ink, back, lit_ink, lit_back] = inks(tone, colors);
    let edge = match tone {
        Tone::Outline => Some(color(colors.border)),
        Tone::Destructive => Some(color(colors.destructive).opacity(0.4)),
        _ => None,
    };
    let button = bare(id, label, colors)
        .group(ACTION)
        .tab_index(0)
        .flex_none()
        .gap_1p5()
        .rounded_lg()
        .text_size(px(if size == Size::Large { 12. } else { 11. }))
        .text_color(ink)
        .bg(back)
        .when_some(edge, |button, edge| button.border_1().border_color(edge))
        .hover(move |s| s.text_color(lit_ink).bg(lit_back));
    match size {
        Size::Small => button.h(px(24.)).px_2(),
        Size::Medium => button.h(px(28.)).px(px(10.)),
        Size::Large => button.h(px(32.)).px_3(),
        Size::LargeIcon => button.size(px(32.)),
    }
}

/// The icon of a button of that kind.
pub(crate) fn action_icon(name: &'static str, size: f32, tone: Tone, colors: &Palette) -> gpui::Svg {
    let [ink, _, lit, _] = inks(tone, colors);
    sized(name, size, ink).group_hover(ACTION, move |s| s.text_color(lit))
}

/// What holds the parts of a choice among a few things, side by side.
pub(crate) fn segments(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    div().id(id).role(Role::Group).aria_label(label).flex().rounded_xl().p(px(2.)).bg(color(colors.foreground).opacity(0.05))
}

/// One of them. In a narrow panel they `fill` the row.
pub(crate) fn segment((id, ix): (&'static str, usize), label: SharedString, selected: bool, fill: bool, colors: &Palette) -> Stateful<Div> {
    let strong = color(colors.foreground);
    let segment = bare((id, ix), label.clone(), colors)
        .debug_selector(|| format!("{id}-{ix}"))
        .tab_index(0)
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
        .rounded_lg()
        .py_1()
        .child(div().truncate().child(label));
    let segment = if fill { segment.flex_1().min_w_0().px_2().text_size(px(11.)).line_height(px(16.5)) } else { segment.px_3().text_size(px(12.)).line_height(px(16.)) };
    if selected {
        return segment.bg(color(colors.primary)).text_color(color(colors.primary_foreground)).font_weight(FontWeight::MEDIUM);
    }
    segment.text_color(color(colors.muted_foreground)).hover(move |s| s.text_color(strong))
}

/// What a slider does with a new value.
pub(crate) type Slide = Rc<dyn Fn(f64, &mut Window, &mut App)>;

/// A value from 0 to 1 on a line.
pub(crate) fn slider(id: &'static str, label: SharedString, value: f64, off: bool, slide: Slide, colors: &Palette) -> Stateful<Div> {
    /// How large the handle is.
    const THUMB: f32 = 16.;
    /// How far an arrow goes.
    const STEP: f64 = 0.05;
    let percent = (value * 100.).round();
    let by = move |more: bool| ((percent / 100. + if more { STEP } else { -STEP }) * 100.).round().clamp(0., 100.) / 100.;
    let by_voice = |more: bool| {
        let slide = slide.clone();
        move |_: Option<&ActionData>, window: &mut Window, cx: &mut App| slide(by(more), window, cx)
    };
    let at = move |place: Pixels, line: Bounds<Pixels>| {
        let along = (place - line.left() - px(THUMB / 2.)) / (line.size.width - px(THUMB));
        (f64::from(along).clamp(0., 1.) * 100.).round() / 100.
    };
    let line = div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(7.))
        .h(px(6.))
        .rounded_full()
        .bg(color(colors.foreground).opacity(0.1));
    let share = value.clamp(0., 1.) as f32;
    let thumb = div()
        .size(px(THUMB))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(color(colors.primary))
        .bg(color(colors.background))
        .shade(Shade::Small);
    let place = div().absolute().top(px(2.)).left_0().right(px(THUMB)).h(px(THUMB)).child(div().absolute().left(relative(share)).child(thumb));
    let slider = div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .role(Role::Slider)
        .aria_label(label)
        .aria_value(format!("{percent}%"))
        .aria_numeric_value(percent)
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
        .relative()
        .w_full()
        .h(px(20.))
        .rounded_full()
        .child(line)
        .child(place);
    if off {
        return slider.a11y_synthetic_children(|builder| builder.parent_node().set_disabled()).opacity(0.4).cursor_not_allowed();
    }
    let (ring, slide_, dragged) = (ring(colors), slide.clone(), slide.clone());
    slider
        .on_a11y_action(AccessibleAction::Decrement, by_voice(false))
        .on_a11y_action(AccessibleAction::Increment, by_voice(true))
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(ring))
        .on_key_down(move |event, window, cx| {
            let to = match event.keystroke.key.as_str() {
                "left" | "down" => by(false),
                "right" | "up" => by(true),
                "home" => 0.,
                "end" => 1.,
                _ => return,
            };
            cx.stop_propagation();
            slide_(to, window, cx);
        })
        .child(
            canvas(|_, _, _| (), move |line, (), window, cx| {
                let held = window.use_keyed_state((id, 1_usize), cx, |_, _| Rc::new(Cell::new(false))).read(cx).clone();
                window.on_mouse_event({
                    let (held, slide) = (held.clone(), dragged.clone());
                    let mask = window.content_mask().bounds;
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble() && event.button == MouseButton::Left && line.contains(&event.position) && mask.contains(&event.position) {
                            held.set(true);
                            slide(at(event.position.x, line), window, cx);
                        }
                    }
                });
                window.on_mouse_event({
                    let (held, slide) = (held.clone(), dragged.clone());
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase.capture() && held.get() {
                            if event.dragging() { slide(at(event.position.x, line), window, cx) } else { held.set(false) }
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, _| held.set(false));
            })
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}

/// The button of a choice from a list, with what is chosen. It opens a menu below it.
pub(crate) fn select(id: impl Into<gpui::ElementId>, label: SharedString, picture: Option<&'static str>, shown: SharedString, colors: &Palette) -> Stateful<Div> {
    let primary = color(colors.primary);
    bare(id, label, colors)
        .tab_index(0)
        .relative()
        .w_full()
        .justify_start()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(color(colors.control_border))
        .bg(color(colors.background))
        .px_2()
        .py(px(6.))
        .text_color(color(colors.foreground))
        .hover(move |s| s.border_color(primary))
        .children(picture.map(|name| sized(name, 13., color(colors.muted_foreground))))
        .child(div().flex_1().min_w_0().truncate().child(shown))
        .child(sized("chevron-down", 14., color(colors.muted_foreground)))
}
