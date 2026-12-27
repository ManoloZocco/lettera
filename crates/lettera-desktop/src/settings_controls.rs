//! How the settings look: what changes each of them, as in the app of today (`src/components/settings`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, FontWeight, Role, SharedString, Stateful, accesskit::Toggled, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};
use lettera_config::settings::Background;
use lettera_theme::Palette;

use crate::Environment;
use crate::controls::{Scale, Size, Slide, Tone, Track, action, action_icon, link, scale_slider, segment, segments};
use crate::icons::sized;
use crate::look::color;
use crate::modes::page_colors;
use crate::prose::prose;
use crate::settings_panel::{change, choose_folder};
use crate::settings_rows::{Choice, Control, Line, Look, Row};
use crate::ui::{Reads as _, Step, bare, hint, ring, small_icon_button, steps, switch};

/// How large the texts are, and how high their lines.
pub(crate) const SMALL: (f32, f32) = (11., 16.5);
const MEDIUM: (f32, f32) = (12., 16.);
const NORMAL: (f32, f32) = (14., 20.);

pub(crate) trait Sized: Styled + std::marker::Sized {
    fn sized_as(self, (size, line): (f32, f32)) -> Self {
        self.text_size(px(size)).line_height(px(line))
    }
}

impl<T: Styled> Sized for T {}

/// The small title of some settings.
pub(crate) fn title(id: impl Into<gpui::ElementId>, text: SharedString, colors: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(text.clone())
        .sized_as(MEDIUM)
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(colors.muted_foreground))
        .child(text.to_uppercase())
}

/// What a setting is called.
pub(crate) fn name(text: SharedString, colors: &Palette) -> Div {
    div().sized_as(NORMAL).text_color(color(colors.foreground)).child(prose(text))
}

/// What explains it, each line of the text on its own.
pub(crate) fn about(text: &SharedString, colors: &Palette) -> Div {
    let lines = text.lines().map(|line| prose(line.to_owned())).collect::<Vec<_>>();
    div().flex().flex_col().gap_1().min_w_0().sized_as(SMALL).text_color(color(colors.muted_foreground)).children(lines)
}

/// The same, for who reads it on its own. Two of them may say the same.
pub(crate) fn read_about(id: &'static str, text: &SharedString, colors: &Palette) -> Stateful<Div> {
    about(text, colors).id((id, 100_usize)).reads(text.clone())
}

/// A line around what is chosen, that goes out of it by as much. A shadow would be seen through it.
fn edge(out: f32, ink: gpui::Hsla) -> Div {
    div().absolute().inset(px(-1. - out)).rounded(px(12. + out)).border(px(1. + out)).border_color(ink)
}

/// The button of one of some things, without its text.
fn one((id, ix): (&'static str, usize), choice: &Choice, colors: &Palette) -> Stateful<Div> {
    let set = choice.set.clone();
    bare((id, ix), choice.label.clone(), colors)
        .debug_selector(|| format!("{id}-{ix}"))
        .tab_index(0)
        .aria_toggled(if choice.selected { Toggled::True } else { Toggled::False })
        .on_click(move |_, _, cx| change(cx, |settings| set(settings)))
}

fn choices(row: &Row, look: Look, choices: &[Choice], colors: &Palette, cx: &App) -> AnyElement {
    let (strong, quiet, primary, border) = (color(colors.foreground), color(colors.muted_foreground), color(colors.primary), color(colors.border));
    let group = || div().id(row.id).role(Role::Group).aria_label(row.label.clone()).flex();
    let all = choices.iter().enumerate().map(|(ix, choice)| ((row.id, ix), choice));
    match look {
        Look::Segments => {
            let all = all.map(|(id, choice)| {
                let set = choice.set.clone();
                segment(id, choice.label.clone(), choice.selected, false, colors).on_click(move |_, _, cx| change(cx, |settings| set(settings)))
            });
            segments(row.id, row.label.clone(), colors).children(all).into_any_element()
        }
        // The menu needs the panel: without it all of them are here.
        Look::Options | Look::Menu(_) => {
            let all = all.map(|(id, choice)| {
                let selected = choice.selected;
                one(id, choice, colors)
                    .px_3()
                    .py_1p5()
                    .border_1()
                    .sized_as(SMALL)
                    .border_color(if selected { primary } else { border })
                    .bg(if selected { primary } else { color(colors.background) })
                    .text_color(if selected { color(colors.primary_foreground) } else { quiet })
                    .when(selected, |button| button.font_weight(FontWeight::MEDIUM))
                    .when(!selected, |button| button.hover(move |s| s.border_color(quiet)))
                    .child(choice.label.clone())
            });
            group().flex_wrap().gap_2().children(all).into_any_element()
        }
        Look::Shares => {
            let all = all.map(|(id, choice)| {
                let selected = choice.selected;
                one(id, choice, colors)
                    .flex_1()
                    .px_3()
                    .py_1p5()
                    .border_1()
                    .sized_as(MEDIUM)
                    .border_color(if selected { primary } else { border })
                    .when(selected, |button| button.bg(primary).text_color(color(colors.primary_foreground)).font_weight(FontWeight::MEDIUM))
                    .when(!selected, |button| button.text_color(quiet).hover(move |s| s.bg(strong.opacity(0.05)).text_color(strong)))
                    .child(choice.label.clone())
            });
            group().w_full().gap_2().children(all).into_any_element()
        }
        Look::Tiles => {
            const TILE: &str = "tile";
            let all = all.map(|(id, choice)| {
                let selected = choice.selected;
                let icon = choice.icon.map(|name| {
                    sized(name, 16., if selected { primary } else { quiet }).when(!selected, |icon| icon.group_hover(TILE, move |s| s.text_color(strong)))
                });
                let tile = one(id, choice, colors)
                    .group(TILE)
                    .relative()
                    .flex_col()
                    .gap_1p5()
                    .p_3()
                    .rounded_xl()
                    .border_1()
                    .border_color(if selected { primary } else { border })
                    .text_color(if selected { primary } else { quiet })
                    .when(selected, |tile| tile.bg(primary.opacity(0.12)).child(edge(1., primary)))
                    .when(!selected, |tile| tile.hover(move |s| s.bg(strong.opacity(0.05)).text_color(strong)))
                    .children(icon)
                    .child(div().text_center().text_size(px(11.)).line_height(px(13.75)).child(choice.label.clone()))
                    .when(selected, |tile| tile.child(div().absolute().right_2().top_2().child(sized("check", 12., primary))));
                div().w(relative(1. / 3.)).p_1().child(tile)
            });
            div().mx(px(-4.)).my(px(-4.)).child(group().flex_wrap().children(all)).into_any_element()
        }
        Look::Swatches => {
            let is_off = row.about.is_some();
            let all = all.map(|(id, choice)| {
                let (selected, swatch) = (choice.selected, choice.swatch.map(color).unwrap_or(primary));
                let hue = if is_off { swatch.grayscale().opacity(0.4) } else { swatch };
                let (size, around) = if selected { (31., -1.5) } else { (28., 0.) };
                let edge = if selected { if is_off { strong.opacity(0.4) } else { strong } } else { gpui::transparent_black() };
                let dot = div().absolute().left(px(around)).top(px(around)).size(px(size)).rounded_full().bg(hue).border_2().border_color(edge);
                let set = choice.set.clone();
                let button = bare(id, choice.label.clone(), colors)
                    .debug_selector(|| format!("{}-{}", id.0, id.1))
                    .aria_toggled(if selected { Toggled::True } else { Toggled::False })
                    .relative()
                    .size(px(28.))
                    .rounded_full()
                    .tooltip(hint(choice.label.clone()))
                    .child(dot);
                if is_off {
                    return button.a11y_synthetic_children(|b| b.parent_node().set_disabled()).cursor_not_allowed();
                }
                button.tab_index(0).on_click(move |_, _, cx| change(cx, |settings| set(settings)))
            });
            group().gap_2().children(all).into_any_element()
        }
        Look::List => {
            let all = all.map(|(id, choice)| {
                let selected = choice.selected;
                one(id, choice, colors)
                    .w_full()
                    .justify_start()
                    .gap_3()
                    .px_3()
                    .py(px(10.))
                    .rounded_xl()
                    .sized_as(NORMAL)
                    .text_color(if selected { primary } else { quiet })
                    .when(selected, |line| line.bg(primary.opacity(0.1)).font_weight(FontWeight::MEDIUM))
                    .when(!selected, |line| line.hover(move |s| s.bg(strong.opacity(0.05)).text_color(strong)))
                    .child(div().flex_1().child(choice.label.clone()))
                    .children(choice.note.clone().map(|note| div().sized_as(SMALL).text_color(quiet).child(note)))
            });
            group().flex_col().gap_1().children(all).into_any_element()
        }
        Look::Radios => {
            // The second needs a vault.
            let has_vault = !cx.global::<Environment>().settings.vault_folder.is_empty();
            let all = all.map(|(id, choice)| {
                let (selected, set) = (choice.selected, choice.set.clone());
                let radio = radio(id, choice.label.clone(), selected, colors);
                if id.1 == 1 && !has_vault {
                    return radio.a11y_synthetic_children(|b| b.parent_node().set_disabled()).opacity(0.5).cursor_not_allowed();
                }
                radio.on_click(move |_, _, cx| change(cx, |settings| set(settings)))
            });
            group().role(Role::RadioGroup).flex_col().items_start().gap_2().children(all).into_any_element()
        }
    }
}

/// One of some things, with a round sign before it.
pub(crate) fn radio(id: (&'static str, usize), label: SharedString, selected: bool, colors: &Palette) -> Stateful<Div> {
    let primary = color(colors.primary);
    let sign = div()
        .flex_none()
        .size(px(13.))
        .rounded_full()
        .border_1()
        .border_color(if selected { primary } else { color(colors.muted_foreground) })
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |sign| sign.child(div().size(px(7.)).rounded_full().bg(primary)));
    let ring = ring(colors);
    div()
        .id(id)
        .debug_selector(|| format!("{}-{}", id.0, id.1))
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
        .tab_index(0)
        .flex()
        .items_center()
        .gap_2()
        .rounded_sm()
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(ring))
        .sized_as(MEDIUM)
        .text_color(color(colors.foreground))
        .child(sign)
        .child(label)
}

/// The line of a number, as wide as what it is in.
pub(crate) fn line(id: &'static str, label: SharedString, line: &Line, track: Track, colors: &Palette) -> Stateful<Div> {
    let set = line.set.clone();
    let slide: Slide = Rc::new(move |to, _, cx| change(cx, |settings| set(settings, to)));
    let (range, step) = (line.range, line.step);
    // A hundred steps would never end.
    let arrow = if (range.1 - range.0) / step > 90. { step * 5. } else { step };
    scale_slider(id, label, Scale { value: line.value, range, step, arrow, text: line.text.clone() }, track, false, slide, colors)
}

/// The backgrounds of a page without distractions, each with some lines on it.
fn papers(row: &Row, papers: &[(Background, Choice)], colors: &Palette) -> AnyElement {
    let (primary, border, quiet) = (color(colors.primary), color(colors.border), color(colors.muted_foreground));
    let all = papers.iter().enumerate().map(|(ix, (paper, choice))| {
        let (back, ink) = page_colors(*paper).map_or((None, color(colors.foreground)), |(from, to, ink)| {
            let [from, to] = [from, to].map(|hue| gpui::Hsla::from(gpui::rgb(hue)));
            (Some(linear_gradient(145., linear_color_stop(from, 0.), linear_color_stop(to, 1.))), gpui::rgb(ink).into())
        });
        let written = [(0.8, 0.5), (0.6, 0.3), (0.7, 0.2)];
        let written = written.map(|(width, strength)| div().h(px(2.)).rounded_full().w(relative(width)).bg(ink.opacity(strength)));
        let page = div()
            .w_full()
            .h(px(61.))
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgba(0x80808026))
            .p_1p5()
            .flex()
            .flex_col()
            .gap(px(2.))
            .map(|page| match back {
                Some(back) => page.bg(back),
                None => page.bg(color(colors.background)),
            })
            .children(written);
        let tile = one((row.id, ix), choice, colors)
            .flex_col()
            .justify_start()
            .gap_1p5()
            .h_full()
            .p_2()
            .rounded_xl()
            .border_1()
            .border_color(if choice.selected { primary } else { border })
            .when(choice.selected, |tile| tile.relative().child(edge(2., primary)))
            .when(!choice.selected, |tile| tile.hover(move |s| s.border_color(quiet)))
            .child(page)
            .child(div().text_center().text_size(px(11.)).line_height(px(13.75)).text_color(quiet).child(choice.label.clone()));
        div().w(relative(0.25)).p_1().child(tile)
    });
    let group = div().id(row.id).role(Role::Group).aria_label(row.label.clone()).flex().flex_wrap().children(all);
    div().mx(px(-4.)).my(px(-4.)).child(group).into_any_element()
}

/// The box of a text that one can write, or only read.
pub(crate) fn field_box(has_keys: bool, colors: &Palette) -> Div {
    div()
        .h(px(32.))
        .px_2()
        .py(px(6.))
        .rounded_lg()
        .border_1()
        .border_color(color(if has_keys { colors.primary } else { colors.control_border }))
        .bg(color(colors.background))
        .text_color(color(colors.foreground))
        .sized_as((12., 18.))
        .overflow_hidden()
}

/// What changes one of the settings, wherever it is shown. What needs the panel is drawn by it.
pub(crate) fn control(row: &Row, colors: &Palette, cx: &App) -> AnyElement {
    let id = row.id;
    match &row.control {
        Control::Switch(on, set, off) => {
            let set = set.clone();
            let switch = switch(id, row.label.clone(), *on, colors).when_some(row.about.clone(), |switch, about| switch.aria_description(about));
            if *off {
                return switch.a11y_synthetic_children(|b| b.parent_node().set_disabled()).opacity(0.4).cursor_not_allowed().into_any_element();
            }
            switch.on_click(move |_, _, cx| change(cx, |settings| set(settings))).into_any_element()
        }
        Control::Choices(look, all) => choices(row, *look, all, colors, cx),
        Control::Papers(all) => papers(row, all, colors),
        Control::Steps { value, range, text, less, more } => {
            let (less, more) = (less.clone(), more.clone());
            let step: Step = Rc::new(move |up, _, cx| change(cx, |settings| if up { more(settings) } else { less(settings) }));
            steps(id, row.label.clone(), (*value, text.clone()), *range, step, colors).sized_as(NORMAL).text_color(color(colors.foreground)).into_any_element()
        }
        Control::Line(scale, _) => line(id, row.label.clone(), scale, Track::Filled, colors).into_any_element(),
        Control::Marked(scale, width, [least, most]) => {
            let marks = div()
                .flex()
                .justify_between()
                .sized_as(SMALL)
                .text_color(color(colors.muted_foreground))
                .child(least.clone())
                .child(div().text_color(color(colors.foreground)).child(scale.text.clone()))
                .child(most.clone());
            let line = line(id, row.label.clone(), scale, Track::Plain, colors);
            div().w(px(*width)).flex().flex_col().gap_2().child(line).child(marks).into_any_element()
        }
        Control::Folder { .. } => folder(row, None, colors, cx),
        Control::Open(shown, open) => {
            let (open, quiet) = (*open, color(colors.muted_foreground));
            bare(id, format!("{shown}: {}", row.label).into(), colors)
                .debug_selector(|| id.to_owned())
                .tab_index(0)
                .px_3()
                .py_1p5()
                .border_1()
                .border_color(color(colors.border))
                .bg(color(colors.background))
                .sized_as(SMALL)
                .text_color(quiet)
                .hover(move |s| s.border_color(quiet))
                .child(shown.clone())
                .on_click(move |_, window, cx| open(window, cx))
                .into_any_element()
        }
        Control::Figures(figures) => {
            let figures = figures.iter().map(|(number, name)| {
                let box_ = div()
                    .id(name.clone())
                    .reads(format!("{name}: {number}"))
                    .p_3()
                    .rounded_xl()
                    .bg(color(colors.foreground).opacity(0.05))
                    .child(div().text_size(px(18.)).line_height(px(28.)).font_weight(FontWeight::MEDIUM).text_color(color(colors.foreground)).child(number.clone()))
                    .child(div().sized_as(SMALL).text_color(color(colors.muted_foreground)).child(name.clone()));
                div().w(relative(0.5)).p(px(6.)).child(box_)
            });
            div().mx(px(-6.)).my(px(-6.)).flex().flex_wrap().children(figures).into_any_element()
        }
        Control::Links(links) => {
            let links = links.iter().map(|(id, name, page)| {
                let page = *page;
                link(*id, name.clone(), 12., colors)
                    .debug_selector(|| (*id).to_owned())
                    .role(Role::Link)
                    .child(action_icon("external-link", 11., Tone::Ghost, colors))
                    .on_click(move |_, _, cx| cx.open_url(page))
            });
            div().flex().flex_col().items_start().gap_1().children(links).into_any_element()
        }
        _ => gpui::Empty.into_any_element(),
    }
}

/// The folder of a setting; below it, how to have none, after something else about it.
pub(crate) fn folder(row: &Row, with: Option<AnyElement>, colors: &Palette, cx: &App) -> AnyElement {
    let (id, Control::Folder { path, none, clear, set, .. }) = (row.id, &row.control) else { return gpui::Empty.into_any_element() };
    let set = *set;
    let shown = if path.is_empty() { none.clone() } else { path.clone().into() };
    let browse = cx.global::<Environment>().texts.get("common.browse");
    let ink = if path.is_empty() { colors.muted_foreground } else { colors.foreground };
    let path_shown = field_box(false, colors)
        .flex_1()
        .min_w_0()
        .text_color(color(ink))
        .child(div().id((id, 2_usize)).reads(shown.clone()).truncate().child(shown));
    let browse = action((id, 0_usize), format!("{browse} — {}", row.label).into(), Tone::Outline, Size::Large, colors)
        .debug_selector(|| id.to_owned())
        .gap_1()
        .child(action_icon("folder-open", 12., Tone::Outline, colors))
        .child(browse)
        .on_click(move |_, _, cx| choose_folder(set, cx));
    let clear = (!path.is_empty()).then(|| {
        link((id, 1_usize), clear.clone(), 11., colors)
            .debug_selector(|| format!("{id}-clear"))
            .on_click(move |_, _, cx| change(cx, |settings| set(settings, String::new())))
    });
    let below = (with.is_some() || clear.is_some()).then(|| div().pt(px(2.)).flex().items_center().gap_3().children(with).children(clear));
    let field = div().flex().items_center().gap_2().child(path_shown).child(browse);
    div().w_full().flex().flex_col().gap_2().child(field).children(below).into_any_element()
}

/// The button that takes a number back to what it was at first.
pub(crate) fn back(id: &'static str, label: SharedString, colors: &Palette) -> Stateful<Div> {
    small_icon_button((id, 3_usize), ("rotate-ccw", 14.), label, colors).debug_selector(|| format!("{id}-back"))
}
