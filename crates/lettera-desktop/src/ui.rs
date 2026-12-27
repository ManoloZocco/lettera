//! How a window looks.

use std::cell::Cell;
use std::ops::Range;
use std::panic::Location;
use std::rc::Rc;

use gpui::{
    AccessibleAction, AnyElement, AnyView, App, BoxShadow, Element, ElementId, Entity, Focusable, GlobalElementId, InspectorElementId, LayoutId, Bounds, ClickEvent, Context, Div, DragMoveEvent, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Render, Role, Toggled,
    ExternalPaths, FocusHandle, ScrollHandle, SharedString, Stateful, Subscription, Svg, Window, anchored, canvas, deferred, div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgba,
};
use gpui::accesskit::Live;
use lettera_editor::EditorView;
use lettera_model::NodeType;
use lettera_theme::Palette;
use lettera_workspace::{MainView, vault};
use lettera_workspace::panes::{Kind, PreviewStatus, Split, TabId};

use crate::scrollbar::Scrolled;
use crate::motion::{Enters as _, Pace};
use crate::capitals::capitals;
use crate::shade::{Shade, Shaded as _};
use crate::backup::IGNORE_CASE;
use crate::controls::{Size, Tone, action};
use crate::divider::{self, Edge};
use crate::look::{self, color, palette};
use crate::modes::{Mode, STATUS_HEIGHT, TITLE_HEIGHT};
use crate::menus::{
    CloseTab, CommandPalette, CompileProject, CreateProject, CopyAsHtml, CopyReport, Import, Export, InsertFootnote, ShowTemplates, ShowMixer, ShowPomodoro, ToggleSounds, ShowFiles, ShowOutline, ShowSearch, ShowStatistics, ShowNews, ShowShortcuts, ShowWelcome, ShowVersions, ZoomIn, ZoomOut, ZoomReset, ExportHtml, ExportMarkdown, ExportOdt, ExportPdf, ExportWord, Find, FocusNext, FocusPrevious, GoToLine, InsertPictures, Minimize, New, NextTab, Print, Open, OpenFolder, PreviousTab, RenameTab, Replace, Save, SaveAs, SwapPanes, Synonyms, ContextMenu, InsertFormula, FormulaBlock, Diagram, EditLink, FocusFormatBar, ToggleCards, TogglePreview, FollowSource, ToggleTypewriter, ToggleFocus, ToggleDialogue, TogglePage, LeavePage, PageLarger, PageSmaller, PageWider, PageNarrower,
    ToggleOrientation, ToggleSidebar, ToggleSplit, Zoom,
};
use crate::export::Format;
use crate::frame;
use crate::palette::Dismiss;
use crate::pictures;
use crate::icons::{sized, thin_path};
use crate::settings_panel;
use crate::side::Panel;
use crate::{sound, sync};
use crate::picture_dialog::For;
use crate::picture_edit::{EditPicture, InsertFromWeb, InsertPlaceholder};
use crate::tables::{EditTable, InsertTable};
use crate::window::LetteraWindow;

/// How far from the sides of the window is what the bars show.
pub(crate) const INSET: f32 = 14.;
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
    let hover = color(colors.foreground.with_alpha(0.05));
    bare(id, label, colors).tab_index(0).px_2().py_1().hover(move |s| s.bg(hover))
}

/// The line around what has the keys.
/// For who does not see if something is on.
pub(crate) fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

pub(crate) fn ring(colors: &Palette) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), color(colors.ring)).spread_radius(px(2.)).inset()]
}

pub(crate) fn bare(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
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
            .shade(Shade::Medium)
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

/// Something that is on or off.
pub(crate) fn switch(id: &'static str, label: SharedString, on: bool, colors: &Palette) -> Stateful<Div> {
    bare(id, label, colors)
        .tab_index(0)
        .debug_selector(|| id.to_owned())
        .flex_none()
        .rounded_full()
        .role(Role::Switch)
        .aria_toggled(toggled(on))
        .child(
            div()
                .flex()
                .flex_none()
                .w(px(40.))
                .h(px(24.))
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(color(if on { colors.primary } else { colors.muted_foreground }))
                .when(on, |track| track.bg(color(colors.primary)))
                .child(div().size(px(14.)).rounded_full().bg(color(if on { colors.primary_foreground } else { colors.muted_foreground })).slides(on, 16.)),
        )
}

/// The name of some controls of a panel, that go under it.
pub(crate) fn under_caption(name: SharedString, colors: &Palette) -> Div {
    let name = div().text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)).child(capitals(&name));
    div().flex().flex_col().gap(px(6.)).child(name)
}

/// What makes a number bigger, or smaller.
pub(crate) type Step = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A number with its text, between two signs.
pub(crate) fn steps(id: &'static str, label: SharedString, now: (f64, SharedString), range: (f64, f64), step: Step, colors: &Palette) -> Stateful<Div> {
    steps_as_wide_as((48., 8.), id, label, now, range, step, colors)
}

/// The same, where there is little place.
pub(crate) fn close_steps(id: &'static str, label: SharedString, now: (f64, SharedString), range: (f64, f64), step: Step, colors: &Palette) -> Stateful<Div> {
    steps_as_wide_as((24., 4.), id, label, now, range, step, colors).text_color(color(colors.foreground))
}

fn steps_as_wide_as((width, gap): (f32, f32), id: &'static str, label: SharedString, (value, text): (f64, SharedString), range: (f64, f64), step: Step, colors: &Palette) -> Stateful<Div> {
    let sign = |sign: &'static str| {
        let (step, hover) = (step.clone(), color(colors.foreground).opacity(0.1));
        let is_at_the_end = if sign == "+" { value >= range.1 } else { value <= range.0 };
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
            .when(is_at_the_end, |sign| sign.opacity(0.4))
            .child(sized(if sign == "+" { "plus" } else { "minus" }, 14., color(colors.muted_foreground)))
            .on_click(move |_, window, cx| step(sign == "+", window, cx))
    };
    let by_voice = |more: bool| {
        let step = step.clone();
        move |_: Option<&gpui::accesskit::ActionData>, window: &mut Window, cx: &mut App| step(more, window, cx)
    };
    let (less, more, ring) = (sign("−"), sign("+"), ring(colors));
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
        .gap(px(gap))
        .rounded_lg()
        .focus_visible(move |s| s.shadow(ring))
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
        .child(div().min_w(px(width)).flex().justify_center().child(text))
        .child(more)
}

/// The name of a group of buttons where an icon takes the color of its text.
pub(crate) const LIT: &str = "lit";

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
    div().id(text.clone()).reads(text.clone()).text_size(px(11.)).text_color(color(colors.muted_foreground)).child(capitals(&text))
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
        .children(picture.map(|picture| sized(picture, 32., quiet.opacity(0.4)).path(thin_path(picture))))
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
    action(id, label.clone(), Tone::Outline, Size::Medium, colors).child(label)
}

/// Before telling what was found, while one types: VoiceOver says the letter, and would leave out the rest.
pub(crate) const AFTER_THE_LETTER: std::time::Duration = std::time::Duration::from_millis(600);

/// What cannot be used now, for who does not see it.
pub(crate) trait Disabled {
    fn disabled(self) -> Self;
}

impl Disabled for Stateful<Div> {
    fn disabled(self) -> Self {
        self.a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
    }
}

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

/// A panel of a button of the status bar, that a `Spot` puts above it.
pub(crate) fn floating_panel(id: &'static str, title: SharedString, colors: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title)
        .aria_orientation(gpui::accesskit::Orientation::Vertical)
        .absolute()
        .overflow_y_scroll()
        .occlude()
        .p_4()
        .rounded_xl()
        .shade(Shade::Large)
        .border_1()
        .border_color(color(colors.border))
        .bg(color(colors.background))
        .text_color(color(colors.foreground))
        .text_size(px(13.))
}

/// The title of one of them.
pub(crate) fn panel_title(id: &'static str, title: SharedString, colors: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(title.clone())
        .mb_3()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(colors.muted_foreground))
        .child(capitals(&title))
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

/// How many rows out of the screen are drawn too.
const MORE: usize = 10;
/// The same, as a distance.
const NEAR: f32 = 300.;

/// The rows of something that scrolls: only those that are on the screen are drawn.
#[derive(Clone)]
pub(crate) struct Seen {
    scroll: ScrollHandle,
    /// Where the first row is, from the top of what scrolls.
    top: Rc<Cell<Pixels>>,
    /// How far it was when the rows were chosen.
    chosen: Rc<Cell<Pixels>>,
    focus: FocusHandle,
}

impl Seen {
    pub fn new(scroll: ScrollHandle, cx: &mut App) -> Self {
        Self { scroll, top: Rc::default(), chosen: Rc::default(), focus: cx.focus_handle() }
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub fn top(&self) -> Pixels {
        self.top.get()
    }

    /// How much of the rows is over the screen.
    fn above(&self) -> f32 {
        // A quick wheel asks for more than there is.
        let at = self.scroll.offset().y.max(-self.scroll.max_offset().y);
        self.chosen.set(at);
        f32::from(-at - self.top.get())
    }

    /// The rows of that height that are on the screen, and a few more.
    pub fn rows(&self, count: usize, height: f32, window: &Window) -> Range<usize> {
        let first = (self.above() / height).max(0.) as usize;
        let many = (f32::from(window.viewport_size().height) / height) as usize;
        first.saturating_sub(MORE).min(count)..(first + many + MORE).min(count)
    }

    /// From where to where the rows are on the screen, or near it. A screen reader has them all, and so do the keys that go from one to the next.
    pub fn view(&self, window: &Window, cx: &App) -> Range<f32> {
        let above = self.above();
        if window.is_a11y_active() || self.focus.contains_focused(window, cx) {
            return 0. ..f32::MAX;
        }
        above - NEAR..above + f32::from(window.viewport_size().height) + NEAR
    }

    /// Goes at the top of what holds the rows, that must be `relative`.
    pub fn look(&self) -> impl IntoElement + use<> {
        let (top, chosen, scroll) = (self.top.clone(), self.chosen.clone(), self.scroll.clone());
        let look = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let now = bounds.top() - scroll.bounds().top() - scroll.offset().y;
            // What is above it has another height, or there is less to scroll than before.
            if Self::is_off(top.replace(now) - now, chosen.get() - scroll.offset().y) {
                window.request_animation_frame();
            }
        };
        canvas(look, |_, (), _, _| {}).absolute().top_0().left_0().size_full()
    }

    fn is_off(top: Pixels, scrolled: Pixels) -> bool {
        top.abs().max(scrolled.abs()) > px(24.)
    }

    #[cfg(test)]
    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// If the rows that were drawn last are the right ones.
    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        !Self::is_off(px(0.), self.chosen.get() - self.scroll.offset().y)
    }

    /// What holds the rows, and knows if one of them has the keys. A click between them does not take the keys from the text.
    pub fn hold(&self) -> Div {
        div().track_focus(&self.focus).on_any_mouse_down(|_, window, _| window.prevent_default()).relative().flex_none()
    }

    /// What holds some rows that are all as tall, of which only the ones on the screen are made.
    pub fn list(&self, count: usize, (height, gap): (f32, f32), window: &Window, cx: &App, mut row: impl FnMut(usize) -> AnyElement) -> Div {
        let step = height + gap;
        let view = self.view(window, cx);
        let first = ((view.start / step).max(0.) as usize).min(count);
        let last = ((view.end / step).ceil().max(0.) as usize).clamp(first, count);
        let rows = (first..last).map(|ix| {
            let row = row(ix);
            div().absolute().left_0().right_0().top(px(step * ix as f32)).h(px(height)).child(row)
        });
        let rows: Vec<_> = rows.collect();
        self.hold().h(px((step * count as f32 - gap).max(0.))).child(self.look()).children(rows)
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

/// The top of a small dialog, that has its buttons at the end.
pub(crate) fn dialog_title(title: SharedString, colors: &Palette) -> AnyElement {
    let head = div().px_4().py_3().border_b_1().border_color(color(colors.border));
    head.text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(title).into_any_element()
}

/// The top of a panel: its title, and what closes it.
pub(crate) fn sheet_title<T: 'static>(title: SharedString, close: fn(&mut Context<T>), colors: &Palette, cx: &mut Context<T>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_5()
        .py_3()
        .border_b_1()
        .border_color(color(colors.border))
        .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(title))
        .child(sheet_close(close, colors, cx))
        .into_any_element()
}

/// The button that closes a panel.
pub(crate) fn sheet_close<T: 'static>(close: fn(&mut Context<T>), colors: &Palette, cx: &mut Context<T>) -> Stateful<Div> {
    let name = cx.global::<crate::Environment>().texts.get("common.close");
    ghost_button("sheet-close", name, colors)
        .debug_selector(|| "sheet-close".into())
        .size(px(24.))
        .child(lit("x", 16., colors))
        .on_click(cx.listener(move |_, _, _, cx| close(cx)))
}

/// A panel over the documents. A click out of it, and Escape, are `cancel`; Tab, that must not leave it, is `step`. With `focus` it has the keys itself.
pub(crate) fn sheet<T: 'static>(
    about: (&'static str, SharedString, Pixels),
    focus: Option<&FocusHandle>,
    keys: Keys<T>,
    colors: &Palette,
    content: Vec<AnyElement>,
    cx: &mut Context<T>,
) -> impl IntoElement + use<T> {
    cover(keys, cx).items_center().child(leaf(about, focus, colors, content)).enters("veil", 0., VEIL)
}

/// The same, that hangs from above as the palette does.
pub(crate) fn hung_sheet<T: 'static>(
    about: (&'static str, SharedString, Pixels),
    focus: Option<&FocusHandle>,
    keys: Keys<T>,
    colors: &Palette,
    content: Vec<AnyElement>,
    cx: &mut Context<T>,
) -> impl IntoElement + use<T> {
    cover(keys, cx).flex_col().items_center().justify_start().child(div().flex_none().h(relative(0.2))).child(leaf(about, focus, colors, content)).enters("veil", 0., VEIL)
}

fn cover<T: 'static>((cancel, step): Keys<T>, cx: &mut Context<T>) -> Div {
    veil(move |_, _, cx| cancel(cx), step, cx)
}

/// What Escape does, and where Tab goes, for what needs the window to do it.
type WindowKeys<T> = (fn(&mut T, &mut Window, &mut Context<T>), fn(&mut T, bool, &mut Window, &mut Context<T>));

/// A small panel over all the window, from something that can be anywhere in it.
pub(crate) fn sheet_on_top<T: 'static>(
    about: (&'static str, SharedString, Pixels),
    focus: &FocusHandle,
    (cancel, step): WindowKeys<T>,
    colors: &Palette,
    content: AnyElement,
    window: &Window,
    cx: &mut Context<T>,
) -> impl IntoElement + use<T> {
    let size = window.viewport_size();
    let all = veil(cancel, step, cx).items_center().child(leaf(about, Some(focus), colors, vec![content])).enters("veil", 0., VEIL);
    deferred(anchored().position(point(px(0.), px(0.))).child(div().relative().w(size.width).h(size.height).child(all))).with_priority(2)
}

fn veil<T: 'static>(
    cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    step: fn(&mut T, bool, &mut Window, &mut Context<T>),
    cx: &mut Context<T>,
) -> Div {
    div()
        .key_context("Overlay")
        .on_action(cx.listener(move |this, _: &Dismiss, window, cx| cancel(this, window, cx)))
        .on_action(cx.listener(move |this, _: &FocusNext, window, cx| step(this, true, window, cx)))
        .on_action(cx.listener(move |this, _: &FocusPrevious, window, cx| step(this, false, window, cx)))
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x0000004d))
        .flex()
        .justify_center()
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| cancel(this, window, cx)))
}

/// How long what is behind a panel takes to darken.
const VEIL: Pace = Pace::Time(150);

fn leaf((id, title, width): (&'static str, SharedString, Pixels), focus: Option<&FocusHandle>, colors: &Palette, content: Vec<AnyElement>) -> AnyElement {
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title)
        .when_some(focus, |panel, focus| panel.track_focus(focus))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .w(width)
        .max_w(relative(0.96))
        .overflow_hidden()
        .rounded_2xl()
        .shade(Shade::Largest)
        .bg(color(colors.background))
        .border_1()
        .border_color(color(colors.border))
        .children(content)
        .enters("leaf", 12., Pace::Spring(420., 32.))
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
            let is_guest = tab.path.as_deref().is_some_and(|path| vault::is_guest(&cx.global::<crate::Environment>().settings.vault_folder, path, IGNORE_CASE));
            let guest = is_guest.then(|| {
                let label = self.texts(cx).get("settings.vaultData.guestFile");
                let edge = color(colors.muted_foreground.with_alpha(0.7));
                let mark = div().id(("guest", ix + pane * 1000)).debug_selector(|| format!("guest-{pane}-{ix}")).role(Role::Image).aria_label(label.clone());
                mark.size(px(6.)).flex_none().rounded_full().border_1().border_color(edge).tooltip(hint(label))
            });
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
                    div().flex().flex_shrink_1().min_w_0().items_center().gap_2().child(picture).child(div().max_w(px(120.)).truncate().child(tab.title.clone())).children(guest).when(tab.unsaved, |tab| {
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
                .on_click(|_, _, cx| crate::settings_panel::open(None, cx)),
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
        let picture = id.and_then(|id| self.panes.tab(id)).and_then(|tab| pictures::viewer(tab, colors, missing, window));
        let follow = if let Some(id) = id { self.follow_button(id, colors, cx) } else { None };
        let split = self.panes.split();
        let ratio = if pane == 0 { self.panes.ratio() } else { 1. - self.panes.ratio() };
        let is_focused = self.panes.focused() == pane;
        let is_page = self.modes.is_page();
        let bar = split.filter(|_| id.is_some()).map(|_| {
            if is_page && !self.modes.top {
                return Self::hidden_bar(TABS_HEIGHT);
            }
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
                let has_panel = self.sidebar_open && self.panel == Panel::Cards;
                let deck = id.and_then(|id| self.decks.get(&id)).map(|(cards, _)| {
                    cards.update(cx, |cards, _| cards.has_panel = has_panel);
                    cards.clone().into_any_element()
                });
                let is_deck = deck.is_some();
                let view = deck.unwrap_or_else(|| {
                    let colors = self.page_palette(window, cx);
                    Scrolled::document(("document-bar", pane), view, colors).into_any_element()
                });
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
                let find = self.find.iter().map(|(find, _)| find.clone().into()).collect();
                let main = div().debug_selector(|| "documents".into()).relative().flex().flex_1().min_w_0().min_h_0().children(panes);
                let main = if split == Some(Split::Vertical) { main.flex_col() } else { main };
                main.children(split.map(|split| self.edge(Edge::Panes(split), &colors, window, cx)))
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<Edge>, window, cx| {
                        if *event.drag(cx) != Edge::Sidebar {
                            this.drag_edge(event, window, cx);
                        }
                    }))
                    .children(self.fading_find.show(find, window, cx)).into_any_element()
            }
            MainView::Start => div().flex_1().min_w_0().min_h_0().children(self.start_screen(window, cx)).into_any_element(),
            MainView::Nothing => div().flex_1().into_any_element(),
        };
        // The menus of what cannot be done now are off.
        let active = self.panes.active();
        let kind = active.map(|tab| tab.kind);
        // A card has formatted text too, but it is exported in its own way.
        let (text, whole, rich) = (kind.is_some(), kind == Some(Kind::Rich), matches!(kind, Some(Kind::Rich | Kind::Cards)));
        let can_save = active.is_some_and(|tab| tab.path.is_some() || tab.unsaved);
        let has_preview = self.panes.preview_status() != PreviewStatus::Unavailable;
        let sidebar = self.slide.is_seen(self.sidebar_open, window, cx).then(|| {
            let sidebar = self.sidebar(&colors, window, cx).into_any_element();
            self.slide.show(sidebar, self.sidebar_width(window, cx))
        });
        let page = self.modes.is_page();
        let title = if page && !self.modes.top {
            Self::hidden_bar(TITLE_HEIGHT).into_any_element()
        } else {
            self.title_bar(&colors, window, cx).into_any_element()
        };
        let status = if page && !self.modes.bottom && self.modes.menu.is_none() {
            self.has_status_bar().then(|| Self::hidden_bar(STATUS_HEIGHT).into_any_element())
        } else {
            self.status_bar(&colors, window, cx).map(|bar| bar.enters("status", 5., Pace::Spring(300., 30.)))
        };
        fn seen<T: Render>(panel: Option<&(Entity<T>, gpui::Subscription)>) -> Option<gpui::AnyView> {
            panel.map(|(panel, _)| panel.clone().into())
        }
        let panels = [
            seen(self.mixer.as_ref()),
            seen(self.pomodoro.as_ref()),
            seen(self.synonyms.as_ref()),
            seen(self.news.as_ref()),
            seen(self.shortcuts.as_ref()),
            seen(self.templates.as_ref()),
            seen(self.welcome.as_ref()),
            seen(self.picture_dialog.as_ref()),
            seen(self.compile.as_ref()),
            seen(self.palette.as_ref()),
        ];
        let panels = self.fading.show(panels.into_iter().flatten().collect(), window, cx);
        let background = if page {
            look::page_background(&self.page_palette(window, cx), cx)
        } else {
            color(colors.background).into()
        };
        div()
            .key_context(if page { "Lettera Page" } else { "Lettera" })
            .track_focus(&self.focus)
            .capture_key_up(|event, _, cx| sound::released(&event.keystroke, cx))
            .on_modifiers_changed(cx.listener(|this, event, _, cx| {
                sound::modifiers(event, cx);
                this.link_key(cx);
            }))
            .on_action(cx.listener(|this, _: &New, window, cx| this.new_document(window, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| this.toggle_palette("", window, cx)))
            .on_action(cx.listener(|this, _: &ShowTemplates, window, cx| this.show_templates(window, cx)))
            .on_action(cx.listener(|_, _: &CopyReport, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(crate::report::text()))))
            .on_action(|_: &Import, window, cx| window.dispatch_action(Box::new(Open), cx))
            .when(whole, |page| page.on_action(cx.listener(|this, _: &Export, window, cx| {
                let kind = this.texts(cx).get("command.category.export");
                this.toggle_palette(&kind, window, cx);
            })))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| this.show_shortcuts(window, cx)))
            .on_action(cx.listener(|this, _: &ShowNews, window, cx| this.show_news(window, cx)))
            .on_action(cx.listener(|this, _: &ShowWelcome, window, cx| this.show_welcome(window, cx)))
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
            .when(rich, |page| page.on_action(cx.listener(|this, _: &InsertFootnote, window, cx| this.insert_footnote(window, cx))))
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
                    .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().child(main).children(status)),
            ), covered: self.is_covered() || self.palette.is_some() })
            .children(self.update_banner(&colors, window, cx))
            .children(self.page_controls(&colors, cx))
            .children(self.notices(look::is_dark(window, cx), &colors, window, cx))
            .when(!self.said.is_empty(), |page| page.child(div().id("said").role(Role::Status).spoken().aria_label(self.said.clone()).absolute().size_0()))
            .child(self.format.clone())
            .children(self.variable_field(&colors, window, cx))
            .children(self.link_hint(&colors, window, cx))
            .children(self.name_box(&colors, cx))
            .children(panels)
            .children(self.modes.menu.as_ref().map(|(menu, _)| menu.clone()))
            .children((frame::has_buttons(window) && (!page || self.modes.top)).then(|| self.window_buttons(&colors, window, cx)))
            .children(Self::resize_edges(window))
    }
}
