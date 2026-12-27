//! The controls of the panels, of the settings and of the dialogs. They look like those of the app of today
//! (`src/components/ui`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Bounds, Div, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, SharedString, Stateful, Transformation, Window,
    accesskit::{Action as AccessibleAction, ActionData}, canvas, div, percentage, prelude::*, px, relative,
};
use lettera_theme::Palette;

use crate::ui::Disabled as _;
use crate::shade::{Shade, Shaded as _};
use crate::icons::sized;
use crate::look::color;
use crate::ui::{bare, ring, toggled};

/// How much a button stands out.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The one thing that a panel is for.
    Primary,
    /// One with an edge.
    Outline,
    /// One that is beside it, for who changes idea.
    Secondary,
    /// One that is seen only under the pointer.
    Ghost,
    /// One that takes something away.
    Destructive,
    /// The same, as the one thing to do.
    Alarm,
}

/// How large it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Small,
    Medium,
    Large,
    /// A square for an icon.
    Icon,
    LargeIcon,
}

/// The name of a button whose icon takes the color of its text.
pub(crate) const ACTION: &str = "action";

/// The colors of a button: its text, what is behind it, and the same under the pointer.
fn inks(tone: Tone, colors: &Palette) -> [Hsla; 4] {
    let (strong, quiet, none) = (color(colors.foreground), color(colors.muted_foreground), gpui::transparent_black());
    let (primary, red) = (color(colors.primary), color(colors.destructive));
    match tone {
        Tone::Primary => [color(colors.primary_foreground), primary, color(colors.primary_foreground), primary.opacity(0.9)],
        Tone::Outline => [quiet, none, strong, strong.opacity(0.05)],
        Tone::Secondary => [quiet, strong.opacity(0.1), strong, strong.opacity(0.2)],
        Tone::Ghost => [quiet, none, strong, strong.opacity(0.1)],
        Tone::Alarm => [color(colors.destructive_foreground), red, color(colors.destructive_foreground), red.opacity(0.9)],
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
        Size::Icon => button.size(px(24.)),
        Size::LargeIcon => button.size(px(32.)),
    }
}

/// The icon of a button of that kind.
pub(crate) fn action_icon(name: &'static str, size: f32, tone: Tone, colors: &Palette) -> gpui::Svg {
    let [ink, _, lit, _] = inks(tone, colors);
    sized(name, size, ink).group_hover(ACTION, move |s| s.text_color(lit))
}

/// A wheel that turns while something is going on.
pub(crate) fn wheel(id: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    let turning = Animation::new(Duration::from_secs(1)).repeat();
    sized("loader-circle", size, color).with_animation(id, turning, |wheel, share| wheel.with_transformation(Transformation::rotate(percentage(share))))
}

/// A small button among some to choose from, each with its own background.
pub(crate) fn chip((id, ix): (&'static str, usize), label: SharedString, picture: Option<&'static str>, selected: bool, colors: &Palette) -> Stateful<Div> {
    let strong = color(colors.foreground);
    let ink = color(if selected { colors.primary_foreground } else { colors.muted_foreground });
    let chip = bare((id, ix), label, colors)
        .debug_selector(|| format!("{id}-{ix}"))
        .group(ACTION)
        .tab_index(0)
        .aria_toggled(toggled(selected))
        .flex_none()
        .rounded_sm()
        .text_size(px(11.))
        .line_height(px(16.5))
        .text_color(ink)
        .children(picture.map(|picture| sized(picture, 14., ink).when(!selected, |icon| icon.group_hover(ACTION, move |s| s.text_color(strong)))));
    if selected {
        return chip.bg(color(colors.primary)).font_weight(FontWeight::MEDIUM);
    }
    chip.bg(strong.opacity(0.05)).hover(move |s| s.text_color(strong))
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
        .aria_toggled(toggled(selected))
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

/// The numbers of a slider.
#[derive(Clone)]
pub(crate) struct Scale {
    pub value: f64,
    pub range: (f64, f64),
    /// The least that a value changes by.
    pub step: f64,
    /// How far an arrow goes.
    pub arrow: f64,
    /// The value, as it is said.
    pub text: SharedString,
}

/// How a slider looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Track {
    /// A ring on a grey line.
    Plain,
    /// The line has a color up to the handle, as in the controls of the system.
    Filled,
    /// A full handle on a thin grey line.
    Thin,
    /// The same, a little smaller and on something dark.
    Small,
}

/// A value from 0 to 1 on a line.
pub(crate) fn slider(id: &'static str, label: SharedString, value: f64, off: bool, slide: Slide, colors: &Palette) -> Stateful<Div> {
    let percent = (value * 100.).round();
    let scale = Scale { value: percent, range: (0., 100.), step: 1., arrow: 5., text: format!("{percent}%").into() };
    scale_slider(id, label, scale, Track::Plain, off, Rc::new(move |to, window, cx| slide(to / 100., window, cx)), colors)
}

/// A number on a line.
pub(crate) fn scale_slider(id: &'static str, label: SharedString, scale: Scale, track: Track, off: bool, slide: Slide, colors: &Palette) -> Stateful<Div> {
    // That of macOS: a white capsule.
    let is_capsule = cfg!(target_os = "macos") && track == Track::Filled;
    // How large the handle is, how high the line, and how much of a color it has.
    let (handle, tall, ink) = match track {
        Track::Filled if is_capsule => (24., 8., 0.1),
        Track::Plain | Track::Filled => (16., 6., 0.1),
        Track::Thin => (16., 4., 0.1),
        Track::Small => (14., 4., 0.2),
    };
    let Scale { value, range: (least, most), step, arrow, text } = scale;
    let on_a_step = move |to: f64| (least + ((to - least) / step).round() * step).clamp(least, most);
    let by = move |more: bool| on_a_step(value + if more { arrow } else { -arrow });
    let by_voice = |more: bool| {
        let slide = slide.clone();
        move |_: Option<&ActionData>, window: &mut Window, cx: &mut App| slide(by(more), window, cx)
    };
    let at = move |place: Pixels, line: Bounds<Pixels>| {
        let along = (place - line.left() - px(handle / 2.)) / (line.size.width - px(handle));
        on_a_step(least + f64::from(along).clamp(0., 1.) * (most - least))
    };
    let share = ((value - least) / (most - least)).clamp(0., 1.) as f32;
    let is_filled = track == Track::Filled;
    let middle = if is_capsule { 9. } else { 10. };
    let high = if is_capsule { 17. } else { handle };
    // Up to the middle of the handle.
    let filled = is_filled.then(|| {
        let end = div().absolute().left(relative(share)).w(px(handle / 2.));
        div()
            .absolute()
            .top(px(middle - tall / 2.))
            .left_0()
            .right(px(handle))
            .h(px(tall))
            .child(div().absolute().left_0().w(relative(share)).h_full().rounded_l_full().bg(color(colors.primary)))
            .child(end.h_full().bg(color(colors.primary)))
    });
    let thumb = div()
        .w(px(handle))
        .h(px(high))
        .flex_none()
        .rounded_full()
        .map(|thumb| match (is_capsule, track) {
            (true, _) => thumb.bg(gpui::white()),
            (_, Track::Plain) => thumb.border_2().border_color(color(colors.primary)).bg(color(colors.background)),
            _ => thumb.bg(color(colors.primary)),
        })
        .shade(Shade::Small);
    let place = div().absolute().top(px(middle - high / 2.)).left_0().right(px(handle)).h(px(high)).child(div().absolute().left(relative(share)).child(thumb));
    let slider = div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .role(Role::Slider)
        .aria_label(label)
        .aria_value(text)
        .aria_numeric_value(value)
        .aria_min_numeric_value(least)
        .aria_max_numeric_value(most)
        .relative()
        .w_full()
        .h(px(20.))
        .rounded_full()
        .child(div().absolute().top(px(middle - tall / 2.)).h(px(tall)).left_0().right_0().rounded_full().bg(color(colors.foreground).opacity(ink)))
        .children(filled)
        .child(place);
    if off {
        return slider.disabled().opacity(0.4).cursor_not_allowed();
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
                "home" => least,
                "end" => most,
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

/// A text that does something, with a line under it.
pub(crate) fn link(id: impl Into<gpui::ElementId>, label: SharedString, size: f32, colors: &Palette) -> Stateful<Div> {
    let strong = color(colors.foreground);
    bare(id, label.clone(), colors)
        .group(ACTION)
        .tab_index(0)
        .flex_none()
        .gap_1p5()
        .h(px(24.))
        .text_size(px(size))
        .text_color(color(colors.muted_foreground))
        .hover(move |s| s.text_color(strong))
        // The line is a little below the text.
        .child(div().relative().child(label).child(div().absolute().left_0().right_0().bottom(px(1.)).h(px(1.)).bg(color(colors.muted_foreground))))
}

/// The button of a choice from a list, with what is chosen. It opens a menu below it.
pub(crate) fn select(id: impl Into<gpui::ElementId>, label: SharedString, picture: Option<&'static str>, shown: SharedString, colors: &Palette) -> Stateful<Div> {
    let primary = color(colors.primary);
    bare(id, label, colors)
        .role(Role::ComboBox)
        .aria_value(shown.clone())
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

/// The same in a small row, as wide as the longest of its options.
pub(crate) fn small_select(id: &'static str, label: SharedString, shown: SharedString, options: impl IntoIterator<Item = SharedString>, colors: &Palette) -> Stateful<Div> {
    let options = options.into_iter().map(|option| div().h_0().overflow_hidden().invisible().child(option));
    bare(id, label, colors)
        .role(Role::ComboBox)
        .aria_value(shown.clone())
        .tab_index(0)
        .relative()
        .flex_none()
        .h(px(26.))
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(color(colors.control_border))
        .pl_3()
        .pr(px(3.))
        .text_size(px(11.))
        .line_height(px(16.5))
        .text_color(color(colors.foreground))
        .child(div().flex().flex_col().whitespace_nowrap().children(options).child(shown))
        .child(sized("chevron-down", 12., color(colors.foreground)))
}
