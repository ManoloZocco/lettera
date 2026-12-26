//! How a window looks.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

use gpui::{
    AccessibleAction, AnyElement, AnyView, App, BoxShadow, Element, ElementId, Entity, Focusable, GlobalElementId, InspectorElementId, LayoutId, Bounds, ClickEvent, Context, Div, DragMoveEvent, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Render, Role, Toggled,
    ExternalPaths, FocusHandle, ScrollHandle, SharedString, Stateful, Subscription, Svg, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgba,
};
use gpui::accesskit::Live;
use lettera_editor::EditorView;
use lettera_model::NodeType;
use lettera_theme::Palette;
use lettera_workspace::files::Language;
use lettera_workspace::MainView;
use lettera_workspace::panes::{Kind, PreviewStatus, Split, TabId};

use crate::divider::{self, Edge};
use crate::look::{self, color, palette};
use crate::modes::{Mode, STATUS_HEIGHT, TITLE_HEIGHT};
use crate::menus::{
    CloseTab, CommandPalette, CompileProject, CreateProject, CopyAsHtml, OpenSettings, ShowAbout, ShowMixer, ShowPomodoro, ToggleSounds, ShowFiles, ShowOutline, ShowSearch, ShowStatistics, ShowBackups, ShowNews, ShowWelcome, ShowVersions, ZoomIn, ZoomOut, ZoomReset, ExportHtml, ExportMarkdown, ExportOdt, ExportPdf, ExportWord, Find, FocusNext, FocusPrevious, GoToLine, InsertPictures, Minimize, New, NextTab, Print, Open, OpenFolder, PreviousTab, RenameTab, Replace, Save, SaveAs, SwapPanes, Synonyms, ContextMenu, InsertFormula, FormulaBlock, Diagram, EditLink, FocusFormatBar, ToggleCards, TogglePreview, FollowSource, ToggleTypewriter, ToggleFocus, ToggleDialogue, TogglePage, LeavePage, PageLarger, PageSmaller, PageWider, PageNarrower,
    ToggleOrientation, ToggleSidebar, ToggleSplit, Zoom,
};
use crate::export::Format;
use crate::frame;
use crate::palette::Dismiss;
use crate::pictures;
use crate::icons::sized;
use crate::settings_panel;
use crate::side::Panel;
use crate::{sound, sync};
use crate::picture_dialog::For;
use crate::picture_edit::{EditPicture, InsertFromWeb, InsertPlaceholder};
use crate::tables::{EditTable, InsertTable};
use crate::window::LetteraWindow;

/// How far from the sides of the window is what the bars show.
pub(crate) const INSET: f32 = 14.;
/// What a button has around its name.
const PADDING: f32 = 8.;
/// How much of a button is around its icon.
const AROUND: f32 = 5.;
/// Between the groups of the title bar.
const GAP: f32 = 20.;
/// Where the first button starts: its icon is after the three of the window, that are 52 wide.
const TRAFFIC_LIGHTS: f32 = if cfg!(target_os = "macos") { INSET + 52. + GAP - AROUND } else { INSET - AROUND };
/// The place that is left for a bar that scrolls, also when there is none.
pub(crate) const SCROLL_BAR: f32 = 6.;
/// The text goes away in this height before the status bar.
const FADE: f32 = 40.;

pub(crate) fn button(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    pressable(id, label, colors).tab_index(0)
}

/// What a click is for, that never has the keys.
pub(crate) fn pressable(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let hover = color(colors.foreground.with_alpha(0.05));
    bare(id, label, colors).px_2().py_1().hover(move |s| s.bg(hover))
}

/// The line around what has the keys.
pub(crate) fn ring(colors: &Palette) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), color(colors.ring)).spread_radius(px(2.)).inset()]
}

fn bare(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let ring = ring(colors);
    div()
        .id(id)
        .role(Role::Button)
        .debug_selector(|| format!("button {label}"))
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        // WCAG 2.5.8.
        .min_w(px(24.))
        .min_h(px(24.))
        .rounded_lg()
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(ring))
}

/// What a button is for, when the pointer stays on it.
struct Hint(SharedString);

impl Render for Hint {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(window, cx);
        div()
            .px_2()
            .py_1()
            .rounded_sm()
            .border_1()
            .border_color(color(colors.border))
            .shadow_md()
            .bg(color(colors.popover))
            .text_color(color(colors.popover_foreground))
            .font_family("Inter")
            .text_size(px(11.))
            .child(self.0.clone())
    }
}

/// The name of something, for `.tooltip`.
pub(crate) fn hint(name: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let name = name.into();
    move |_, cx| cx.new(|_| Hint(name.clone())).into()
}

/// The name of a button that shows an icon only.
const ICON_BUTTON: &str = "icon-button";

/// A button with an icon alone.
pub(crate) fn icon_button(id: impl Into<gpui::ElementId>, picture: &'static str, label: SharedString, colors: &Palette) -> Stateful<Div> {
    small_icon_button(id, (picture, 16.), label, colors)
}

/// The same, with an icon of another size.
pub(crate) fn small_icon_button(id: impl Into<gpui::ElementId>, (picture, size): (&'static str, f32), label: SharedString, colors: &Palette) -> Stateful<Div> {
    let (hover, ink, name) = (color(colors.foreground.with_alpha(0.1)), color(colors.foreground), label.clone());
    bare(id, label, colors)
        .tab_index(0)
        .group(ICON_BUTTON)
        .flex_none()
        .size(px(24.))
        .hover(move |s| s.bg(hover))
        .tooltip(hint(name))
        .child(sized(picture, size, color(colors.muted_foreground)).group_hover(ICON_BUTTON, move |s| s.text_color(ink)))
}

/// The same for what is on or off: it has a color while it is on.
fn icon_toggle(id: &'static str, picture: &'static str, label: SharedString, on: bool, colors: &Palette) -> Stateful<Div> {
    if !on {
        return icon_button(id, picture, label, colors).aria_toggled(Toggled::False);
    }
    let (background, hover, name) = (color(colors.primary.with_alpha(0.1)), color(colors.primary.with_alpha(0.15)), label.clone());
    bare(id, label, colors)
        .tab_index(0)
        .flex_none()
        .size(px(24.))
        .bg(background)
        .hover(move |s| s.bg(hover))
        .tooltip(hint(name))
        .aria_toggled(Toggled::True)
        .child(sized(picture, 16., color(colors.primary)))
}

/// A row of a list where one is chosen. The keys are for the list, also after a click.
pub(crate) fn choice(id: &'static str, at: usize, count: usize, selected: bool, label: SharedString, colors: &Palette) -> Stateful<Div> {
    pressable((id, at), label, colors)
        .debug_selector(|| format!("{id}-{at}"))
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        .aria_position_in_set(at + 1)
        .aria_size_of_set(count)
        .w_full()
        .h(STATUS_HEIGHT)
        .justify_start()
        .when(selected, |row| {
            row.aria_active_descendant().bg(color(colors.primary.with_alpha(0.12))).text_color(color(colors.primary))
        })
}

/// Something that is on or off.
pub(crate) fn switch(id: &'static str, label: SharedString, on: bool, colors: &Palette) -> Stateful<Div> {
    button(id, label, colors)
        .debug_selector(|| id.to_owned())
        .role(Role::Switch)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .child(
            div()
                .flex()
                .w(px(34.))
                .h(px(20.))
                .p(px(2.))
                .rounded_full()
                .bg(color(if on { colors.primary } else { colors.muted_foreground }))
                .when(on, |track| track.justify_end())
                .child(div().size(px(16.)).rounded_full().bg(color(colors.background))),
        )
}

/// One of a few things to choose from, that are all on the screen.
pub(crate) fn option((id, ix): (&'static str, usize), label: SharedString, selected: bool, colors: &Palette) -> Stateful<Div> {
    button((id, ix), label, colors)
        .debug_selector(|| format!("{id}-{ix}"))
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
        .gap_1p5()
        .border_1()
        .border_color(color(if selected { colors.primary } else { colors.border }))
        .when(selected, |button| button.bg(color(colors.primary.with_alpha(0.12))).text_color(color(colors.primary)))
}

/// What makes a number bigger, or smaller.
pub(crate) type Step = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A number with its text, between two signs.
pub(crate) fn steps(id: &'static str, label: SharedString, (value, text): (f64, SharedString), range: (f64, f64), step: Step, colors: &Palette) -> Stateful<Div> {
    let sign = |sign: &'static str| {
        let (step, hover) = (step.clone(), color(colors.muted));
        // Not for the keys nor for a screen reader: for them there is one thing, with its arrows.
        div()
            .id((id, usize::from(sign == "+")))
            .debug_selector(|| format!("{id}{sign}"))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(sign)
            .on_click(move |_, window, cx| step(sign == "+", window, cx))
    };
    let by_voice = |more: bool| {
        let step = step.clone();
        move |_: Option<&gpui::accesskit::ActionData>, window: &mut Window, cx: &mut App| step(more, window, cx)
    };
    let (less, more, ring) = (sign("−"), sign("+"), color(colors.primary));
    div()
        .id(id)
        .role(Role::Slider)
        .aria_label(label)
        .aria_value(text.clone())
        .aria_numeric_value(value)
        .aria_min_numeric_value(range.0)
        .aria_max_numeric_value(range.1)
        .on_a11y_action(AccessibleAction::Decrement, by_voice(false))
        .on_a11y_action(AccessibleAction::Increment, by_voice(true))
        .tab_index(0)
        .flex()
        .items_center()
        .rounded_lg()
        .border_1()
        .border_color(color(colors.border))
        .focus_visible(move |s| s.border_color(ring))
        .on_key_down(move |event, window, cx| {
            let more = match event.keystroke.key.as_str() {
                "left" | "down" => false,
                "right" | "up" => true,
                _ => return,
            };
            cx.stop_propagation();
            step(more, window, cx);
        })
        .child(less)
        .child(div().min_w(px(56.)).flex().justify_center().child(text))
        .child(more)
}

/// The groups of a bar, with a thin line between them.
fn divided(groups: Vec<AnyElement>, colors: &Palette) -> impl Iterator<Item = AnyElement> + use<> {
    let line = color(colors.border);
    groups.into_iter().enumerate().flat_map(move |(at, group)| {
        let line = (at > 0).then(|| div().flex_none().w(px(1.)).h(px(14.)).bg(line).into_any_element());
        line.into_iter().chain([group])
    })
}

/// The name of a group of buttons where an icon takes the color of its text.
const LIT: &str = "lit";

/// A quiet button, as large as it is told: its text and its icons get the color of the text when the pointer is on it.
pub(crate) fn quiet_button(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let ink = color(colors.foreground);
    bare(id, label, colors)
        .tab_index(0)
        .group(LIT)
        .text_color(color(colors.muted_foreground))
        .hover(move |s| s.text_color(ink))
}

/// The same, that also gets a background.
pub(crate) fn ghost_button(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let (ink, back) = (color(colors.foreground), color(colors.foreground.with_alpha(0.1)));
    bare(id, label, colors)
        .tab_index(0)
        .group(LIT)
        .text_color(color(colors.muted_foreground))
        .hover(move |s| s.text_color(ink).bg(back))
}

/// An icon in one of those.
pub(crate) fn lit(picture: &'static str, size: f32, colors: &Palette) -> Svg {
    let ink = color(colors.foreground);
    sized(picture, size, color(colors.muted_foreground)).group_hover(LIT, move |s| s.text_color(ink))
}

/// The name of a part of the sidebar.
pub(crate) fn caption(text: SharedString, colors: &Palette) -> Stateful<Div> {
    div().id(text.clone()).reads(text.clone()).text_size(px(11.)).text_color(color(colors.muted_foreground)).child(text.to_uppercase())
}

/// A row of a list of files or headings: quiet, or with the color of what is in front.
pub(crate) fn list_row(id: impl Into<gpui::ElementId>, is_front: bool, colors: &Palette) -> Stateful<Div> {
    let (ink, back) = (color(colors.foreground), color(colors.foreground.with_alpha(0.05)));
    let row = div().id(id).group(LIT).flex().items_center().w_full().rounded_lg().cursor_pointer();
    if is_front {
        return row.bg(color(colors.primary.with_alpha(0.1))).text_color(color(colors.primary));
    }
    row.text_color(color(colors.muted_foreground)).hover(move |s| s.bg(back).text_color(ink))
}

/// The square of something that is on or off.
pub(crate) fn check_mark(on: bool, colors: &Palette) -> Div {
    let square = div().flex_none().size(px(16.)).rounded_sm().border_1().flex().items_center().justify_center();
    if on {
        return square.border_color(color(colors.primary)).bg(color(colors.primary)).child(sized("check", 12., color(colors.primary_foreground)));
    }
    square.border_color(color(colors.muted_foreground.with_alpha(0.6))).bg(color(colors.background))
}

/// What is shown where there is nothing: an icon, with its text below.
pub(crate) fn nothing(id: &'static str, picture: Option<&'static str>, text: SharedString, colors: &Palette) -> Stateful<Div> {
    let quiet = color(colors.muted_foreground);
    div()
        .id(id)
        .role(Role::Status)
        .spoken()
        .aria_label(text.clone())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .text_size(px(12.))
        .text_color(quiet)
        .children(picture.map(|picture| sized(picture, 32., quiet.opacity(0.4))))
        .child(div().text_center().child(text))
}

/// The box of a field to look for something.
pub(crate) fn search_box(field: &Entity<EditorView>, colors: &Palette, window: &Window, cx: &App) -> Div {
    let has_keys = field.focus_handle(cx).is_focused(window);
    let (edge, back) = if has_keys { (color(colors.primary.with_alpha(0.3)), 0.03) } else { (gpui::transparent_black(), 0.05) };
    div()
        .relative()
        .flex_none()
        .h(px(28.))
        .pl(px(28.))
        .pr(px(7.))
        .py(px(4.))
        .rounded_lg()
        .border_1()
        .border_color(edge)
        .bg(color(colors.foreground.with_alpha(back)))
        .when(has_keys, |field| field.shadow(ring(colors)))
        .child(sized("search", 14., color(colors.muted_foreground)).absolute().left(px(7.)).top(px(6.)))
        .child(field.clone())
}

/// A text that is made of more than one part, or is written shorter than it is said.
pub(crate) trait Reads {
    fn reads(self, text: impl Into<SharedString>) -> Self;
}

impl Reads for Stateful<Div> {
    fn reads(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        // The screen readers take the value of a text, and not its name.
        self.role(Role::Label).aria_label(text.clone()).aria_value(text)
    }
}

/// A text to read, that a screen reader finds too: gpui gives it only what has a role and a name.
pub(crate) fn plain(text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(text.clone()).reads(text.clone()).child(text)
}

/// A button with a border and its name in it.
pub(crate) fn outlined(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    button(id, label.clone(), colors).border_1().border_color(color(colors.border)).child(label)
}

/// Before telling what was found, while one types: VoiceOver says the letter, and would leave out the rest.
pub(crate) const AFTER_THE_LETTER: std::time::Duration = std::time::Duration::from_millis(600);

/// What is told as soon as it is there or changes, without going to it.
pub(crate) trait Spoken {
    /// To be used with the roles `Status` and `Alert`: by themselves they say only what it is.
    fn spoken(self) -> Self;
}

impl Spoken for Stateful<Div> {
    fn spoken(self) -> Self {
        self.a11y_synthetic_children(|builder| {
            let node = builder.parent_node();
            node.set_live(if node.role() == Role::Alert { Live::Assertive } else { Live::Polite });
            // macOS says the value, the others the name.
            if let Some(text) = node.label().filter(|text| cfg!(target_os = "macos") && !text.is_empty()).map(str::to_owned) {
                node.set_value(text);
            }
        })
    }
}

/// A part of the window that a panel can cover: a screen reader does not go to it then.
pub(crate) struct Below {
    pub part: Stateful<Div>,
    pub covered: bool,
}

impl Element for Below {
    type RequestLayoutState = <Stateful<Div> as Element>::RequestLayoutState;
    type PrepaintState = <Stateful<Div> as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.part)
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        self.part.source_location()
    }

    fn a11y_role(&self) -> Option<Role> {
        self.covered.then_some(Role::GenericContainer)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        node.set_hidden();
    }

    fn request_layout(&mut self, id: Option<&GlobalElementId>, inspector: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        self.part.request_layout(id, inspector, window, cx)
    }

    fn prepaint(&mut self, id: Option<&GlobalElementId>, inspector: Option<&InspectorElementId>, bounds: Bounds<Pixels>, layout: &mut Self::RequestLayoutState, window: &mut Window, cx: &mut App) -> Self::PrepaintState {
        self.part.prepaint(id, inspector, bounds, layout, window, cx)
    }

    fn paint(&mut self, id: Option<&GlobalElementId>, inspector: Option<&InspectorElementId>, bounds: Bounds<Pixels>, layout: &mut Self::RequestLayoutState, prepaint: &mut Self::PrepaintState, window: &mut Window, cx: &mut App) {
        self.part.paint(id, inspector, bounds, layout, prepaint, window, cx);
    }
}

/// A panel of a button of the status bar, above it.
pub(crate) fn floating_panel(id: &'static str, title: SharedString, width: Pixels, colors: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title)
        .aria_orientation(gpui::accesskit::Orientation::Vertical)
        .absolute()
        .bottom(px(36.))
        .right(px(12.))
        .w(width)
        .max_h(relative(0.85))
        .overflow_y_scroll()
        .occlude()
        .p_4()
        .rounded_2xl()
        .shadow_xl()
        .border_1()
        .border_color(color(colors.border))
        .bg(color(colors.background))
        .text_color(color(colors.foreground))
        .text_size(px(13.))
}

/// If a click is where the button of such a panel is: that closes it by itself.
pub(crate) fn is_in_status_bar(event: &MouseDownEvent, window: &Window) -> bool {
    event.position.y >= window.viewport_size().height - crate::modes::STATUS_HEIGHT
}

/// Parts of something that scrolls: the one that gets the keys comes in sight.
pub(crate) struct Sights {
    scroll: ScrollHandle,
    parts: Vec<Sight>,
}

struct Sight {
    focus: FocusHandle,
    /// Where it was drawn.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _events: Subscription,
}

impl Sights {
    pub fn new(scroll: ScrollHandle) -> Self {
        Self { scroll, parts: Vec::new() }
    }

    /// Before drawing: there will be this many.
    pub fn prepare<T: 'static>(&mut self, count: usize, window: &mut Window, cx: &mut Context<T>) {
        while self.parts.len() < count {
            let (focus, bounds, scroll) = (cx.focus_handle(), Rc::new(Cell::new(Bounds::default())), self.scroll.clone());
            let events = cx.on_focus_in(&focus, window, {
                let bounds = bounds.clone();
                move |_, window, _| {
                    let (part, view): (Bounds<Pixels>, _) = (bounds.get(), scroll.bounds());
                    let (above, below) = (view.top() - part.top(), part.bottom() - view.bottom());
                    let by = if above > px(0.) { above } else { -below.min(-above).max(px(0.)) };
                    if by != px(0.) {
                        scroll.set_offset(scroll.offset() + gpui::point(px(0.), by));
                        window.refresh();
                    }
                }
            });
            self.parts.push(Sight { focus, bounds, _events: events });
        }
    }

    pub fn around(&self, at: usize, part: impl IntoElement) -> Div {
        let Some(Sight { focus, bounds, .. }) = self.parts.get(at) else { return div().child(part) };
        let bounds = bounds.clone();
        let look = canvas(move |now, _, _| bounds.set(now), |_, _, _, _| {}).absolute().size_full();
        div().relative().track_focus(focus).child(look).child(part)
    }
}

/// Gives the keys to what comes next in a panel, without going out of it. False if there is nothing.
pub(crate) fn step_inside(panel: &FocusHandle, next: bool, window: &mut Window, cx: &mut App) -> bool {
    // As many as there can be out of here: one round finds the panel again.
    (0..500).any(|_| {
        if next { window.focus_next(cx) } else { window.focus_prev(cx) }
        panel.contains_focused(window, cx)
    })
}

/// How wide most panels are.
pub(crate) const PANEL_WIDTH: Pixels = px(640.);

/// What Escape and Tab do in a panel. Tab says if it goes on, and not back.
pub(crate) type Keys<T> = (fn(&mut Context<T>), fn(&mut T, bool, &mut Window, &mut Context<T>));

/// A panel over the documents. A click out of it, and Escape, are `cancel`; Tab, that must not leave it, is `step`. With `focus` it has the keys itself.
pub(crate) fn dialog<T: 'static>(
    (id, title, width): (&'static str, SharedString, Pixels),
    focus: Option<&FocusHandle>,
    (cancel, step): Keys<T>,
    colors: &Palette,
    content: Vec<AnyElement>,
    cx: &mut Context<T>,
) -> impl IntoElement + use<T> {
    let border = color(colors.border);
    div()
        .key_context("Overlay")
        .on_action(cx.listener(move |_, _: &Dismiss, _, cx| cancel(cx)))
        .on_action(cx.listener(move |this, _: &FocusNext, window, cx| step(this, true, window, cx)))
        .on_action(cx.listener(move |this, _: &FocusPrevious, window, cx| step(this, false, window, cx)))
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x00000033))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, _, cx| cancel(cx)))
        .child(
            div()
                .id(id)
                .role(Role::Dialog)
                .aria_label(title.clone())
                .when_some(focus, |panel, focus| panel.track_focus(focus))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(width)
                .max_w(relative(0.96))
                .overflow_hidden()
                .rounded_2xl()
                .shadow_xl()
                .bg(color(colors.background))
                .border_1()
                .border_color(border)
                .child(div().px_4().py_2p5().border_b_1().border_color(border).font_weight(FontWeight::MEDIUM).child(title))
                .children(content),
        )
}

/// For what changes while the pointer is on a tab, or on what closes it.
const TAB: &str = "tab";
const CLOSE: &str = "tab-close";

/// How high the tabs of a pane are, when there are two.
const TABS_HEIGHT: Pixels = px(43.);

/// A tab that the user is dragging, and how it looks under the pointer.
#[derive(Clone)]
struct Dragged {
    pane: usize,
    id: TabId,
    name: SharedString,
    colors: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_lg()
            .text_size(px(13.))
            .bg(color(self.colors.background))
            .text_color(color(self.colors.foreground))
            .border_1()
            .border_color(color(self.colors.border))
            .child(self.name.clone())
    }
}

impl LetteraWindow {
    fn tab_bar(&self, pane: usize, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let is_split = self.panes.split().is_some();
        let (unsaved, new) = (texts.get("tabs.unsaved"), texts.get("tabs.newTab"));
        let active = self.panes.panes()[pane].active().map(|tab| tab.id());
        let tabs = self.panes.panes()[pane].tabs();
        let count = tabs.len();
        let ink = |alpha| color(colors.foreground.with_alpha(alpha));
        let (front, hover) = if is_split { (ink(0.07), ink(0.05)) } else { (ink(0.05), ink(0.04)) };
        let tabs: Vec<_> = tabs.iter().enumerate().map(|(ix, tab)| {
            let (id, selected) = (tab.id(), Some(tab.id()) == active);
            let label = if tab.unsaved { format!("{}, {unsaved}", tab.title) } else { tab.title.clone() };
            let shape = div()
                .id(("tab", ix + pane * 1000))
                // In the title bar, on Windows a click would move the window.
                .occlude()
                .flex()
                .flex_shrink_1()
                .items_center()
                .max_w(px(200.))
                .rounded_lg()
                .text_size(px(12.))
                .line_height(px(16.))
                .map(|tab| if is_split { tab.h(px(36.)).px_3().gap_1().rounded(px(6.)) } else { tab.h(px(28.)).pl_3().pr_1().gap_1() })
                .text_color(color(if selected { colors.foreground } else { colors.muted_foreground }))
                .when(selected, |tab| tab.bg(front));
            let picture = if selected { colors.primary.with_alpha(0.7) } else { colors.muted_foreground.with_alpha(0.5) };
            let picture = sized("file-text", 12., color(picture));
            let renaming = self.renaming.as_ref().filter(|(renamed, ..)| *renamed == id).map(|(_, field, _)| field.clone());
            if let Some(field) = renaming {
                return shape
                    .key_context("Overlay")
                    .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_rename(false, window, cx)))
                    .w(px(200.))
                    .child(picture)
                    .child(
                        div()
                            .flex_1()
                            .h(px(18.))
                            .px_1()
                            .rounded_sm()
                            .border_1()
                            .border_color(color(colors.primary.with_alpha(0.3)))
                            .bg(color(colors.background))
                            .child(field),
                    );
            }
            let (name, can_rename) = (SharedString::from(tab.title.clone()), tab.path.is_some());
            let (ring, lit, quiet, strong) = (ring(colors), ink(0.1), color(colors.muted_foreground), color(colors.foreground));
            let dragged = Dragged { pane, id, name, colors: *colors };
            shape
                .debug_selector(|| format!("tab-{pane}-{ix}"))
                .group(TAB)
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .when_some(self.tab_focus.get(&id), |tab, focus| tab.track_focus(focus))
                .tab_index(0)
                .tab_stop(selected)
                .cursor_pointer()
                .when(!selected, |tab| tab.hover(move |s| s.bg(hover)))
                .focus_visible(move |s| s.shadow(ring))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    this.tab_key(pane, id, &event.keystroke, window, cx);
                }))
                .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                .drag_over::<Dragged>(move |s, _, _, _| s.bg(hover))
                .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                    let from = this.panes.panes()[pane].tabs().iter().position(|tab| tab.id() == dragged.id);
                    if let Some(from) = from.filter(|_| dragged.pane == pane) {
                        this.move_tab(pane, from, ix, window, cx);
                    }
                }))
                // The name of the one that is in front can be written again.
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.activate(pane, id, window, cx);
                    if selected && can_rename && matches!(event, ClickEvent::Mouse(_)) {
                        this.rename_tab(id, window, cx);
                    }
                }))
                .on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if event.is_middle_click() {
                        this.close(id, window, cx);
                    }
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // The keys are for the menu, and not for the tab.
                    window.prevent_default();
                    this.open_tab_menu(id, event.position, window, cx);
                }))
                .child(
                    div().flex().flex_shrink_1().min_w_0().items_center().gap_2().child(picture).child(div().max_w(px(120.)).truncate().child(tab.title.clone())).when(tab.unsaved, |tab| {
                        let ink = colors.muted_foreground.with_alpha(if selected { 0.8 } else { 0.6 });
                        tab.child(div().debug_selector(|| format!("unsaved-{pane}-{ix}")).size(px(6.)).flex_none().rounded_full().bg(color(ink)))
                    }),
                )
                .child(
                    // Not for who uses the keys or a screen reader: Delete closes a tab.
                    div()
                        .id(("close", ix + pane * 1000))
                        .debug_selector(|| format!("close-{pane}-{ix}"))
                        .group(CLOSE)
                        .flex_none()
                        .p(px(6.))
                        .rounded_sm()
                        .cursor_pointer()
                        .opacity(0.)
                        .group_hover(TAB, |s| s.opacity(1.))
                        .hover(move |s| s.bg(lit))
                        .child(sized("x", 12., quiet).group_hover(CLOSE, move |s| s.text_color(strong)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close(id, window, cx);
                        })),
                )
        }).collect();
        div()
            .id(("tabs", pane))
            .role(Role::TabList)
            .aria_label(if is_split {
                texts.with("tabs.listPane", "pane", &(pane + 1).to_string())
            } else {
                texts.get("tabs.list")
            })
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(2.))
            .children(tabs)
            .child(icon_button(("new", pane), "plus", new, colors).occlude().when(!is_split, |new| new.ml(px(2.))).on_click(cx.listener(move |this, _, window, cx| {
                this.focus_pane(pane, window, cx);
                this.new_document(window, cx);
            })))
            .into_any_element()
    }

    /// The name of the document in front, where there are no tabs in the title bar.
    fn document_title(&self, colors: &Palette) -> impl IntoElement {
        let title = match self.panes.active() {
            None => "Lettera".to_owned(),
            Some(tab) if tab.unsaved => format!("• {}", tab.title),
            Some(tab) => tab.title.clone(),
        };
        div().flex_1().flex().justify_center().min_w_0().font_family("Literata").text_size(px(14.)).text_color(color(colors.muted_foreground)).child(div().truncate().child(title))
    }

    fn title_bar(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let texts = self.texts(cx);
        let buttons = if frame::has_buttons(window) { frame::BUTTONS } else { 0. };
        let (is_split, preview) = (self.panes.split().is_some(), self.panes.preview_status());
        let has_tabs = self.panes.active().is_some() && !is_split;
        let sides = |side: Div| if has_tabs { side.flex_none() } else { side.flex_1() };
        let sync = sync::state(cx).map(|(said, is_paused, count)| {
            let tint = color(if is_paused { colors.warning } else if count > 0 { colors.success } else { colors.muted_foreground });
            div()
                .id("sync")
                .reads(said.clone())
                .tooltip(move |_, cx| cx.new(|_| Hint(said.clone())).into())
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .text_size(px(11.))
                .text_color(tint)
                .child(sized(if is_paused { "wifi-off" } else { "wifi" }, 12., tint))
                .when(!is_paused, |sync| sync.child(count.to_string()))
        });
        let left = sides(div())
            .flex()
            .items_center()
            .gap_1()
            .child(
                icon_button("sidebar", "panel-left", texts.get("titlebar.toggleSidebar"), colors)
                    .occlude()
                    .aria_expanded(self.sidebar_open)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .when(self.panes.active().is_some(), |left| {
                left.child(
                    icon_toggle("split", "columns2", texts.get("keybindings.action.view.splitToggle"), is_split, colors)
                        .occlude()
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_split(window, cx))),
                )
            })
            .when(preview != PreviewStatus::Unavailable, |left| {
                left.child(
                    icon_toggle("preview", "markdown", texts.get("keybindings.action.view.markdownPreview"), matches!(preview, PreviewStatus::Active { .. }), colors)
                        .occlude()
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_preview(window, cx))),
                )
            });
        let right = sides(div()).flex().items_center().justify_end().children(sync).child(
            icon_button("settings", "settings", texts.get("titlebar.settings"), colors)
                .occlude()
                .mr(px(if cfg!(target_os = "macos") { INSET - AROUND } else { 4. }))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
        );
        frame::moves(div().id("title-bar"), window)
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .flex()
            .flex_none()
            .items_center()
            .h(TITLE_HEIGHT)
            .pl(px(TRAFFIC_LIGHTS))
            .pr(px(buttons))
            .bg(color(colors.background))
            .child(left)
            .map(|bar| if has_tabs { bar.child(div().flex().flex_1().min_w_0().ml(px(GAP - AROUND)).child(self.tab_bar(0, colors, cx))) } else { bar.child(self.document_title(colors)) })
            .child(right)
    }

    fn pane(&mut self, pane: usize, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id: Option<TabId> = self.panes.panes()[pane].active().map(|tab| tab.id());
        let view = id.and_then(|id| self.view(id, window, cx));
        let missing = self.texts(cx).get("imageViewer.cannotDisplay");
        let picture = id.and_then(|id| self.panes.tab(id)).and_then(|tab| pictures::viewer(tab, colors, missing));
        let follow = if let Some(id) = id { self.follow_button(id, colors, cx) } else { None };
        let split = self.panes.split();
        let ratio = if pane == 0 { self.panes.ratio() } else { 1. - self.panes.ratio() };
        let is_focused = self.panes.focused() == pane;
        let bar = split.filter(|_| id.is_some()).map(|_| {
            div()
                .relative()
                .flex()
                .flex_none()
                .h(TABS_HEIGHT)
                .px(px(6.))
                .items_center()
                .bg(color(colors.background))
                .border_b_1()
                .border_color(color(colors.border))
                .child(self.tab_bar(pane, colors, cx))
                .map(|bar| match is_focused {
                    true => bar.child(div().absolute().top_0().left_0().right_0().h(px(2.)).bg(color(colors.primary))),
                    false => bar.opacity(0.45),
                })
        });
        let is_page = self.modes.is_page();
        let bar = bar.map(|bar| if is_page && !self.modes.top { Self::hidden_bar(TABS_HEIGHT) } else { bar });
        div()
            .debug_selector(|| format!("pane-{pane}"))
            .flex()
            .flex_col()
            .flex_grow_1()
            .flex_shrink_1()
            .flex_basis(relative(if split.is_some() { ratio } else { 1. }))
            .min_w_0()
            .min_h_0()
            .when(!is_page, |pane| pane.bg(color(colors.background)))
            // Half of what is between them is over each.
            .map(|p| match (split, pane) {
                (None, _) => p,
                (Some(Split::Horizontal), 0) => p.pr(divider::HALF),
                (Some(Split::Horizontal), _) => p.pl(divider::HALF),
                (Some(Split::Vertical), 0) => p.pb(divider::HALF),
                (Some(Split::Vertical), _) => p.pt(divider::HALF),
            })
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)))
            .children(bar)
            .children(view.map(|view| {
                let deck = id.and_then(|id| self.decks.get(&id)).map(|(cards, _)| cards.clone().into_any_element());
                let is_deck = deck.is_some();
                let view = deck.unwrap_or_else(|| view.into_any_element());
                let menu = cx.listener(|this, event: &MouseDownEvent, window, cx| this.open_context(Some(event.position), window, cx));
                let fade = (!is_page && !is_deck).then(|| {
                    let page = color(colors.background);
                    let fade = linear_gradient(180., linear_color_stop(page.opacity(0.), 0.), linear_color_stop(page, 1.));
                    div().absolute().bottom_0().left_0().right_0().h(px(FADE)).bg(fade)
                });
                div().relative().flex_1().min_h_0().on_mouse_down(MouseButton::Right, menu).child(view).children(fade).children(follow)
            }))
            .children(picture.map(|picture| div().flex_1().min_h_0().child(picture)))
            .into_any_element()
    }

    fn status_bar(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let tab = self.panes.active().filter(|tab| tab.kind != Kind::Image)?;
        let mode = self.mode_button(colors, cx).into_any_element();
        let language = (tab.kind == Kind::Rich).then(|| self.language_button(colors, cx).into_any_element());
        let texts = self.texts(cx);
        let state = if self.saving > 0 {
            "statusBar.saving"
        } else if tab.unsaved {
            "statusBar.unsaved"
        } else {
            "statusBar.saved"
        };
        let counts = self.status.counts.map(|counts| {
            let minutes = lettera_lang::count::reading_minutes(counts.words);
            let (words, characters) = self.status.selected;
            let one = |id: &'static str, all: usize, unit: &str, selected: usize, said: &str| {
                let count = format!("{} {}", texts.number(all), texts.get(unit));
                let said = texts.with(said, "count", &selected.to_string());
                let label = if selected > 0 { format!("{count}, {said}") } else { count.clone() };
                let selected = (selected > 0).then(|| div().text_color(color(colors.primary)).child(format!("({})", texts.number(selected))));
                div().id(id).reads(label).flex().gap_1().child(count).children(selected).into_any_element()
            };
            [
                one("words", counts.words, "common.words", words, "statusBar.selectedWords"),
                one("characters", counts.characters, "common.chars", characters, "statusBar.selectedChars"),
                plain(format!("{minutes} {}", texts.get("status.minRead"))).into_any_element(),
            ]
        });
        let place = format!(
            "{} {} · {} {}",
            texts.get("statusBar.ln"), self.status.line, texts.get("statusBar.col"), self.status.column
        );
        let place = button("place", format!("{}: {place}", texts.get("statusBar.cursorPosition")).into(), colors)
            .debug_selector(|| "place".into())
            .child(place)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_palette(":", window, cx)));
        let code = tab.content.is_plain().then(|| {
            let language = tab.path.as_deref().and_then(Language::of).map(Language::label);
            let language = language.map_or_else(|| texts.get("code.language.plain"), SharedString::from);
            div().flex().gap_4().child(plain(language)).children(tab.content.old_encoding())
        });
        // The name of a button is as far from the others as a plain text.
        let button = |button: AnyElement| div().mx(px(-PADDING)).child(button).into_any_element();
        let left: Vec<AnyElement> = code
            .map(IntoElement::into_any_element)
            .into_iter()
            .chain(counts.into_iter().flatten())
            .chain(self.goal(colors, cx).map(IntoElement::into_any_element))
            .collect();
        let mut right: Vec<AnyElement> = language.map(button).into_iter().collect();
        right.extend([
            button(self.sounds_button(colors, cx).into_any_element()),
            button(self.pomodoro_button(colors, cx).into_any_element()),
            button(mode),
            button(place.into_any_element()),
        ]);
        if tab.path.is_some() || tab.unsaved {
            right.push(div().child(texts.get(state)).into_any_element());
        }
        Some(
            div()
                .id("status")
                .role(Role::Status).spoken()
                .aria_label(texts.get("statusBar.label"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(STATUS_HEIGHT)
                .px(px(INSET))
                .text_size(px(12.))
                .bg(color(colors.background))
                .text_color(color(colors.muted_foreground))
                .child(div().debug_selector(|| "status-start".into()).flex().items_center().gap(px(10.)).children(divided(left, colors)))
                .child(div().flex_1())
                .child(div().debug_selector(|| "status-end".into()).flex().items_center().gap(px(10.)).children(divided(right, colors))),
        )
    }

    fn notices(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let close = self.texts(cx).get("common.close");
        let notices: Vec<_> = self.notices.iter().enumerate().map(|(ix, notice)| {
            let (key, other) = (notice.key.clone(), notice.key.clone());
            let button_ = notice.button.clone().map(|(label, remedy)| {
                button(("remedy", ix), label.clone(), colors).text_color(color(colors.primary)).child(label).on_click(
                    cx.listener(move |this, _, window, cx| this.remedy(&key, &remedy, window, cx)),
                )
            });
            div()
                .id(("notice", ix))
                .role(Role::Alert).spoken()
                .aria_label(notice.text.clone())
                .flex()
                .items_center()
                .gap_3()
                .max_w(px(460.))
                .p_3()
                .rounded_xl()
                .shadow_lg()
                .occlude()
                .bg(color(colors.popover))
                .text_color(color(colors.popover_foreground))
                .border_1()
                .border_color(color(colors.border))
                .child(
                    div().flex_1().min_w_0().child(notice.text.clone()).children(notice.detail.clone().map(|detail| {
                        div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(detail)
                    })),
                )
                .children(button_)
                .child(button(("dismiss", ix), close.clone(), colors).child("×").on_click(
                    cx.listener(move |this, _, _, cx| this.dismiss(&other, cx)),
                ))
        }).collect();
        div().absolute().bottom(px(40.)).right(px(16.)).flex().flex_col().gap_2().children(notices)
    }
}

impl Render for LetteraWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.active_view(window, cx);
        self.format.update(cx, |bar, cx| bar.look_at(view, cx));
        let colors = palette(window, cx);
        let main = match MainView::new(self.panes.active().is_some(), self.restoring, true) {
            MainView::Editor => {
                let split = self.panes.split();
                let mut panes = vec![self.pane(0, &colors, window, cx)];
                if split.is_some() {
                    panes.push(self.pane(1, &colors, window, cx));
                }
                let main = div().relative().flex().flex_1().min_w_0().min_h_0().children(panes);
                let main = if split == Some(Split::Vertical) { main.flex_col() } else { main };
                main.children(split.map(|split| self.edge(Edge::Panes(split), &colors, window, cx)))
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Edge>, window, cx| {
                        if *event.drag(cx) != Edge::Sidebar {
                            this.drag_edge(event, window, cx);
                        }
                    }))
                    .children(self.find.as_ref().map(|(find, _)| find.clone())).into_any_element()
            }
            MainView::Start => div().flex_1().min_w_0().children(self.start_screen(window, cx)).into_any_element(),
            MainView::Nothing => div().flex_1().into_any_element(),
        };
        // The menus of what cannot be done now are off.
        let active = self.panes.active();
        let kind = active.map(|tab| tab.kind);
        // A card has formatted text too, but it is exported in its own way.
        let (text, whole, rich) = (kind.is_some(), kind == Some(Kind::Rich), matches!(kind, Some(Kind::Rich | Kind::Cards)));
        let can_save = active.is_some_and(|tab| tab.path.is_some() || tab.unsaved);
        let has_preview = self.panes.preview_status() != PreviewStatus::Unavailable;
        let sidebar = self.sidebar_open.then(|| self.sidebar(&colors, window, cx).into_any_element());
        let page = self.modes.is_page();
        let title = if page && !self.modes.top {
            Self::hidden_bar(TITLE_HEIGHT).into_any_element()
        } else {
            self.title_bar(&colors, window, cx).into_any_element()
        };
        let status = self.status_bar(&colors, cx).map(|bar| {
            if page && !self.modes.bottom && self.modes.menu.is_none() {
                Self::hidden_bar(STATUS_HEIGHT).into_any_element()
            } else {
                bar.into_any_element()
            }
        });
        let background = if page {
            look::page_background(&self.page_palette(window, cx), cx)
        } else {
            color(colors.background).into()
        };
        div()
            .key_context(if page { "Lettera Page" } else { "Lettera" })
            .track_focus(&self.focus)
            .capture_key_up(|event, _, cx| sound::released(&event.keystroke, cx))
            .on_modifiers_changed(|event, _, cx| sound::modifiers(event, cx))
            .on_action(cx.listener(|this, _: &New, window, cx| this.new_document(window, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| this.toggle_palette("", window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.toggle_settings(window, cx)))
            .on_action(cx.listener(|this, _: &ShowAbout, window, cx| this.show_about(window, cx)))
            .on_action(cx.listener(|this, _: &ShowNews, window, cx| this.show_news(window, cx)))
            .on_action(cx.listener(|this, _: &ShowWelcome, window, cx| this.show_welcome(window, cx)))
            .on_action(cx.listener(|this, _: &ShowBackups, window, cx| this.show_backups(window, cx)))
            .on_action(cx.listener(|this, _: &CompileProject, window, cx| this.compile_project(false, window, cx)))
            .on_action(cx.listener(|this, _: &CreateProject, window, cx| this.compile_project(true, window, cx)))
            .when(text, |page| page.on_action(cx.listener(|this, _: &ShowVersions, window, cx| this.show_versions(window, cx))))
            .on_action(cx.listener(|this, _: &ShowFiles, _, cx| this.open_panel(Panel::Files, cx)))
            .on_action(cx.listener(|this, _: &ShowSearch, window, cx| this.search_folder(window, cx)))
            .on_action(cx.listener(|this, _: &ShowOutline, _, cx| this.open_panel(Panel::Outline, cx)))
            .on_action(cx.listener(|this, _: &ShowStatistics, _, cx| this.open_panel(Panel::Statistics, cx)))
            .on_action(|_: &ZoomIn, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(s.editor_zoom + 0.05)))
            .on_action(|_: &ZoomOut, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(s.editor_zoom - 0.05)))
            .on_action(|_: &ZoomReset, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(1.)))
            .when(text, |page| page.on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(false, window, cx))))
            .when(text, |page| page.on_action(cx.listener(|this, _: &Replace, window, cx| this.open_find(true, window, cx))))
            .on_action(cx.listener(|this, _: &ShowMixer, window, cx| this.toggle_mixer(window, cx)))
            .on_action(cx.listener(|this, _: &ShowPomodoro, window, cx| this.toggle_pomodoro(window, cx)))
            .on_action(|_: &ToggleSounds, _, cx| settings_panel::change(cx, |s| s.ambient_playing = !s.ambient_playing))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &Synonyms, window, cx| this.open_synonyms(window, cx))))
            .on_action(cx.listener(|this, _: &EditLink, window, cx| {
                if !this.is_covered() {
                    this.format.update(cx, |bar, cx| bar.edit_link(window, cx));
                }
            }))
            .when(rich, |page| page.on_action(cx.listener(|this, edit: &EditTable, window, cx| this.edit_table(edit.0, window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, size: &InsertTable, window, cx| this.insert_table(size, window, cx))))
            .on_action(cx.listener(|this, _: &ContextMenu, window, cx| this.open_context(None, window, cx)))
            .on_action(cx.listener(|this, _: &FocusFormatBar, window, cx| this.format.update(cx, |bar, cx| bar.enter(window, cx))))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &ExportMarkdown, window, cx| this.export(Format::Markdown, window, cx))))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &ExportHtml, window, cx| this.export(Format::Html, window, cx))))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &CopyAsHtml, _, cx| this.copy_as_html(cx))))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &ExportPdf, window, cx| this.export(Format::Pdf, window, cx))))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &ExportWord, window, cx| this.export(Format::Word, window, cx))))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &ExportOdt, window, cx| this.export(Format::Odt, window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &InsertFormula, window, cx| this.insert_formula(window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &FormulaBlock, window, cx| this.turn_into_source(NodeType::MathBlock, window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &Diagram, window, cx| this.turn_into_source(NodeType::MermaidDiagram, window, cx))))
            .on_action(cx.listener(|this, EditPicture(what), window, cx| this.edit_picture(*what, window, cx)))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &InsertFromWeb, window, cx| this.insert_picture(For::Web, window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &InsertPlaceholder, window, cx| this.insert_picture(For::Size, window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &InsertPictures, window, cx| this.ask_pictures(window, cx))))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| this.dragged = Some(event.drag(cx).clone())))
            // GPUI does not see a drop when the last thing that the user did here was to write.
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                if let Some(files) = this.dragged.take().filter(|_| window.last_input_was_keyboard()) {
                    this.dropped(&files, event.position, window, cx);
                }
            }))
            .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| this.dropped(files, window.mouse_position(), window, cx)))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &Print, window, cx| this.print(window, cx))))
            .when(text, |page| page.on_action(cx.listener(|this, _: &RenameTab, window, cx| this.start_rename(window, cx))))
            .when(text, |page| page.on_action(cx.listener(|this, _: &GoToLine, window, cx| this.toggle_palette(":", window, cx))))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.ask_file(window, cx)))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.ask_folder(window, cx)))
            .when(can_save, |page| page.on_action(cx.listener(|this, _: &Save, window, cx| this.save_active(window, cx))))
            .when(text, |page| {
                page.on_action(cx.listener(|this, _: &SaveAs, window, cx| {
                    if let Some(id) = this.panes.active().map(|tab| tab.id()) {
                        this.save_as(id, window, cx).detach();
                    }
                }))
            })
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| match this.panes.active().map(|tab| tab.id()) {
                Some(id) => this.close(id, window, cx),
                None => window.remove_window(),
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ToggleSplit, window, cx| this.toggle_split(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleOrientation, _, cx| this.toggle_orientation(cx)))
            .on_action(cx.listener(|this, _: &SwapPanes, window, cx| this.swap_panes(window, cx)))
            .when(has_preview, |page| page.on_action(cx.listener(|this, _: &TogglePreview, window, cx| this.toggle_preview(window, cx))))
            .when(rich, |page| page.on_action(cx.listener(|this, _: &ToggleCards, window, cx| this.toggle_cards(window, cx))))
            .on_action(cx.listener(|this, _: &FollowSource, window, cx| this.toggle_following(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleTypewriter, window, cx| this.toggle_typewriter(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleFocus, window, cx| this.toggle_mode(Mode::Focus, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleDialogue, window, cx| this.toggle_mode(Mode::Dialogue, window, cx)))
            .on_action(cx.listener(|this, _: &TogglePage, window, cx| this.toggle_mode(Mode::Page, window, cx)))
            .on_action(cx.listener(|this, _: &LeavePage, window, cx| this.leave_page(window, cx)))
            .on_action(cx.listener(|this, _: &PageLarger, _, cx| this.change_page_text(2., cx)))
            .on_action(cx.listener(|this, _: &PageSmaller, _, cx| this.change_page_text(-2., cx)))
            .on_action(cx.listener(|this, _: &PageWider, _, cx| this.change_page_width(40., cx)))
            .on_action(cx.listener(|this, _: &PageNarrower, _, cx| this.change_page_width(-40., cx)))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_mouse_down(MouseButton::Left, |_, _, _| {})
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family("Inter")
            .text_size(px(13.))
            .bg(background)
            .text_color(color(colors.foreground))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| this.mouse_at(event, window, cx)))
            .child(Below { part: div().id("below").flex().flex_col().flex_1().min_h_0().child(title).child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Edge>, window, cx| {
                        if *event.drag(cx) == Edge::Sidebar {
                            this.drag_edge(event, window, cx);
                        }
                    }))
                    .children(sidebar)
                    .child(main),
            )
            .children(status), covered: self.is_covered() || self.palette.is_some() })
            .children(self.update_banner(&colors, window, cx))
            .child(self.notices(&colors, cx))
            .when(!self.said.is_empty(), |page| page.child(div().id("said").role(Role::Status).spoken().aria_label(self.said.clone()).absolute().size_0()))
            .child(self.format.clone())
            .children(self.mixer.as_ref().map(|(mixer, _)| mixer.clone()))
            .children(self.pomodoro.as_ref().map(|(panel, _)| panel.clone()))
            .children(self.synonyms.as_ref().map(|(synonyms, _)| synonyms.clone()))
            .children(self.backups.as_ref().map(|(backups, _)| backups.clone()))
            .children(self.news.as_ref().map(|(news, _)| news.clone()))
            .children(self.welcome.as_ref().map(|(welcome, _)| welcome.clone()))
            .children(self.picture_dialog.as_ref().map(|(dialog, _)| dialog.clone()))
            .children(self.compile.as_ref().map(|(compile, _)| compile.clone()))
            .children(self.settings.as_ref().map(|(settings, _)| settings.clone()))
            .children(self.palette.as_ref().map(|(palette, _)| palette.clone()))
            .children(self.modes.menu.as_ref().map(|(menu, _)| menu.clone()))
            .children((frame::has_buttons(window) && (!page || self.modes.top)).then(|| self.window_buttons(&colors, window, cx)))
            .children(Self::resize_edges(window))
    }
}
