//! The settings of a deck of cards, that are in the sidebar, and what opens from a button of the cards.
//! They look like those of the app of today (`CardSettingsPanel`, `CardExportPopover`, `ColorPicker`).

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Pixels,
    Point, PromptButton, PromptLevel, Role, SharedString, Stateful, Subscription, Window, accesskit::Toggled, anchored, black, deferred, div, point, prelude::*,
    px, white,
};
use lettera_cards::{Align, Corner, Direction, Fill, Format, Gradient, MarkPlace, NumberFormat, Ratio, Resolution, Scope, Settings, Spacing};
use lettera_config::{Json, json, Object, presets::Preset};
use lettera_editor::{EditorEvent, EditorView, Style};
use lettera_theme::Palette;

use crate::Environment;
use crate::cards::{CardsEvent, CardsView};
use crate::controls::{ACTION, Scale, Size, Tone, Track, action, action_icon, chip, scale_slider, segment, segments};
use crate::environment::PRESETS;
use crate::icons::sized;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::palette::{Dismiss, field_style};
use crate::popup::{HasMenus, Item, Menus, Place};
use crate::settings_controls::Sized as _;
use crate::settings_panel::{self, put};
use crate::shade::{Shade, Shaded as _};
use crate::status_bar::Spot;
use crate::ui::{bare, hint, step_inside, switch};

const FONTS: [&str; 4] = ["Inter", "Literata", "JetBrains Mono", "Special Elite"];
/// Those of today's app, with their names.
const COLORS: [(&str, &str); 10] = [
    ("#ffffff", "white"),
    ("#000000", "black"),
    ("#1a1a1a", "darkGray"),
    ("#f5f5f5", "lightGray"),
    ("#faf8f0", "cream"),
    ("#e8f0fe", "blue"),
    ("#fde8ef", "pink"),
    ("#e6f4ea", "green"),
    ("#fef7e0", "yellow"),
    ("#f3e8fd", "purple"),
];
/// Those of the panel that a color opens.
const MORE_COLORS: [&str; 30] = [
    "#ffffff", "#f8fafc", "#f1f5f9", "#e2e8f0", "#cbd5e1", "#94a3b8", "#000000", "#0f172a", "#1e293b", "#334155", "#475569", "#64748b", "#ef4444", "#f97316",
    "#f59e0b", "#84cc16", "#22c55e", "#10b981", "#06b6d4", "#0ea5e9", "#3b82f6", "#6366f1", "#8b5cf6", "#d946ef", "#f43f5e", "#e11d48", "#ea580c", "#d97706",
    "#65a30d", "#16a34a",
];

/// The part of a row that appears under the pointer.
const ROW: &str = "preset";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Canvas,
    Typography,
    Elements,
    Export,
    Presets,
    /// What is under a button of another one.
    Margins,
    LeastSize,
}

/// What is written in a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Name {
    Color,
    From,
    To,
    Header,
    Footer,
    Mark,
    Size,
    LeastSize,
    Top,
    Bottom,
    Left,
    Right,
}

impl Name {
    const ALL: [Self; 12] = [
        Self::Color,
        Self::From,
        Self::To,
        Self::Header,
        Self::Footer,
        Self::Mark,
        Self::Size,
        Self::LeastSize,
        Self::Top,
        Self::Bottom,
        Self::Left,
        Self::Right,
    ];
    const MARGINS: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    /// Its name, and what shows while nothing is written.
    fn labels(self, texts: &crate::Texts) -> (SharedString, SharedString) {
        let margin = |key: &str| format!("{}: {}", texts.get("cardSettings.padding"), texts.get(key)).into();
        let nothing = SharedString::default();
        match self {
            Self::Color | Self::From | Self::To => (texts.get("colorPicker.hex"), nothing),
            Self::Header => (texts.get("cardSettings.headerText"), texts.get("cardSettings.headerPlaceholder")),
            Self::Footer => (texts.get("cardSettings.footerText"), texts.get("cardSettings.footerPlaceholder")),
            Self::Mark => (texts.get("cardMode.watermark.text"), "Lettera".into()),
            Self::Size => (texts.get("cardSettings.fontSize"), nothing),
            Self::LeastSize => (texts.get("cardSettings.minFontSize"), nothing),
            Self::Top => (margin("cardSettings.top"), nothing),
            Self::Bottom => (margin("cardSettings.bottom"), nothing),
            Self::Left => (margin("cardSettings.left"), nothing),
            Self::Right => (margin("cardSettings.right"), nothing),
        }
    }

    fn style(self, window: &Window, cx: &App) -> Style {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        match self {
            Self::Color | Self::From | Self::To => Style { font: "JetBrains Mono".into(), ..style },
            Self::Size | Self::LeastSize => Style { align: lettera_editor::Align::Center, ..style },
            _ => style,
        }
    }

    /// The number that it is, with the least and the most that it can be.
    fn number(self, settings: &mut Settings) -> Option<(&mut f64, f64, f64)> {
        let (tall, wide, size) = (settings.margin_limit(false), settings.margin_limit(true), settings.font_size);
        Some(match self {
            Self::Size => (&mut settings.font_size, 7., 48.),
            Self::LeastSize => (&mut settings.font_size_min, 5., size.max(5.)),
            Self::Top => (&mut settings.margins.top, 0., tall),
            Self::Bottom => (&mut settings.margins.bottom, 0., tall),
            Self::Left => (&mut settings.margins.left, 0., wide),
            Self::Right => (&mut settings.margins.right, 0., wide),
            _ => return None,
        })
    }

    fn now(self, settings: &Settings) -> String {
        let gradient = settings.background.gradient.clone().unwrap_or_default();
        match self {
            Self::Color => settings.background.color.clone(),
            Self::From => gradient.from,
            Self::To => gradient.to,
            Self::Header => settings.header.text.clone(),
            Self::Footer => settings.footer.text.clone(),
            Self::Mark => settings.export.watermark.text.clone(),
            _ => self.number(&mut settings.clone()).map(|(now, ..)| now.to_string()).unwrap_or_default(),
        }
    }

    /// A color that is not one yet changes nothing, and so does a number that is still too small.
    fn set(self, settings: &mut Settings, text: String) {
        if let Some((now, least, most)) = self.number(settings) {
            let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(number) = digits.parse::<f64>()
                && number >= least
            {
                *now = number.min(most);
            }
            return;
        }
        let is_color = matches!(self, Self::Color | Self::From | Self::To);
        if is_color && lettera_cards::rgb(&text).is_none() {
            return;
        }
        match self {
            Self::Color => settings.background.color = text,
            Self::From => gradient(settings).from = text,
            Self::To => gradient(settings).to = text,
            Self::Header => settings.header.text = text,
            Self::Footer => settings.footer.text = text,
            Self::Mark => settings.export.watermark.text = text,
            _ => {}
        }
    }

    /// One more, or one less.
    fn step(self, settings: &mut Settings, more: bool) {
        if let Some((now, least, most)) = self.number(settings) {
            *now = (*now + if more { 1. } else { -1. }).clamp(least, most);
        }
    }
}

/// The gradient of the background. A new one starts from the color that there was.
fn gradient(settings: &mut Settings) -> &mut Gradient {
    let from = settings.background.color.clone();
    settings.background.gradient.get_or_insert_with(|| Gradient { from, ..Gradient::default() })
}

pub(crate) struct Fields(Vec<(Name, Entity<EditorView>, [Subscription; 2])>);

impl Fields {
    pub(crate) fn new(settings: &Settings, window: &mut Window, cx: &mut Context<CardsView>) -> Self {
        let made = Name::ALL.into_iter().filter_map(|name| {
            let view = new_field(name.labels(&cx.global::<Environment>().texts), &name.now(settings), name.style(window, cx), window, cx)?;
            let written = cx.subscribe_in(&view, window, move |this, view, event, window, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let text = view.read(cx).text().trim().to_owned();
                    this.change(|settings| name.set(settings, text), window, cx);
                }
            });
            // What is not a color, or a number, does not stay there.
            let left = cx.on_blur(&view.focus_handle(cx), window, |this, window, cx| {
                let deck = this.deck.clone();
                this.fields.follow(&deck.settings, window, cx);
                cx.notify();
            });
            Some((name, view, [written, left]))
        });
        Self(made.collect())
    }

    /// Shows the settings that changed elsewhere. Not in the field where the user is writing.
    pub(crate) fn follow(&self, settings: &Settings, window: &mut Window, cx: &mut App) {
        for (name, view, _) in &self.0 {
            let now = name.now(settings);
            if view.read(cx).text().trim() == now.trim() || view.focus_handle(cx).is_focused(window) {
                continue;
            }
            if let Ok(doc) = lettera_doc::plain::document(&now) {
                view.update(cx, |view, cx| view.follow(&doc, window, cx));
            }
        }
    }

    pub(crate) fn restyle(&self, window: &mut Window, cx: &mut App) {
        for (name, view, _) in &self.0 {
            let style = name.style(window, cx);
            view.update(cx, |view, cx| view.set_style(style, cx));
        }
    }

    fn get(&self, name: Name) -> Option<Entity<EditorView>> {
        self.0.iter().find(|field| field.0 == name).map(|field| field.1.clone())
    }
}

fn new_field((label, placeholder): (SharedString, SharedString), text: &str, style: Style, window: &mut Window, cx: &mut App) -> Option<Entity<EditorView>> {
    let doc = lettera_doc::plain::document(text).ok()?;
    Some(cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx)))
}

/// What opens from a button, over the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pop {
    Export,
    /// The colors for one of the fields.
    Color(Name),
}

/// The buttons that open something, and what is open.
pub(crate) struct Pops {
    open: Option<Pop>,
    inside: FocusHandle,
    buttons: [(Pop, Spot, FocusHandle); 4],
    /// The rows of the colors, that open below them.
    rows: [Spot; 2],
}

impl Pops {
    pub(crate) fn new(cx: &App) -> Self {
        let all = [Pop::Export, Pop::Color(Name::Color), Pop::Color(Name::From), Pop::Color(Name::To)];
        let buttons = all.map(|pop| (pop, Spot::default(), cx.focus_handle().tab_index(0).tab_stop(true)));
        Self { open: None, inside: cx.focus_handle(), buttons, rows: Default::default() }
    }

    fn button(&self, pop: Pop) -> Option<&(Pop, Spot, FocusHandle)> {
        self.buttons.iter().find(|(of, ..)| *of == pop)
    }

    pub(crate) fn is_open(&self, pop: Pop) -> bool {
        self.open == Some(pop)
    }
}

/// What a menu does.
pub(crate) type Set = Rc<dyn Fn(&mut Settings)>;

impl HasMenus<Set> for CardsView {
    fn menus(&mut self) -> &mut Menus<Set> {
        &mut self.menus
    }

    fn chosen(&mut self, set: Set, window: &mut Window, cx: &mut Context<Self>) {
        self.change(|settings| set(settings), window, cx);
    }
}

/// What shows in a small button to choose something.
#[derive(Clone)]
enum Shown {
    Text(SharedString),
    Icon(&'static str),
}

/// One of a few things to choose from: the value, its name for who does not see it, and what is shown.
type Choice<T> = (T, SharedString, Shown);

/// The name of some settings, with what is at its end.
fn labelled(label: SharedString, colors: &Palette) -> Div {
    let label = div().flex_none().text_color(color(colors.muted_foreground)).child(label);
    div().flex().items_center().justify_between().gap_2().child(label)
}

fn small(text: impl Into<SharedString>, colors: &Palette) -> Div {
    div().flex_none().sized_as((11., 16.5)).text_color(color(colors.muted_foreground)).child(text.into())
}

fn column(gap: f32) -> Div {
    div().flex().flex_col().gap(px(gap))
}

/// A color to look at. The one that is chosen is a little larger, and takes no more room.
fn swatch(id: (&'static str, usize), name: SharedString, value: &str, selected: bool, colors: &Palette) -> Stateful<Div> {
    let size = if selected { 26.4 } else { 24. };
    bare(id, name.clone(), colors)
        .debug_selector(|| format!("{}-{}", id.0, id.1))
        .tab_index(0)
        .tooltip(hint(name))
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
        .flex_none()
        .size(px(size))
        .m(px((24. - size) / 2.))
        .bg(lettera_editor::parse_color(value).unwrap_or_default())
}

/// A text with a small icon, that opens something or does something small.
fn quiet(id: impl Into<gpui::ElementId>, picture: (&'static str, f32), label: SharedString, colors: &Palette) -> Stateful<Div> {
    let (strong, muted) = (color(colors.foreground), color(colors.muted_foreground));
    bare(id, label.clone(), colors)
        .group(ACTION)
        .tab_index(0)
        .self_start()
        .min_h(px(16.))
        .gap_1()
        .rounded_sm()
        .text_color(muted)
        .hover(move |s| s.text_color(strong))
        .child(sized(picture.0, picture.1, muted).group_hover(ACTION, move |s| s.text_color(strong)))
        .child(label)
}

fn percent(part: f64) -> SharedString {
    format!("{}%", (part * 100.).round()).into()
}

impl CardsView {
    fn text(&self, key: &str, cx: &App) -> SharedString {
        self.texts(cx).get(key)
    }

    // The parts.

    /// Some small buttons to choose from.
    fn chips<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        (now, set): (Option<T>, fn(&mut Settings, T)),
        all: impl IntoIterator<Item = Choice<T>>,
        shape: fn(Stateful<Div>) -> Stateful<Div>,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = self.text(id, cx);
        let buttons = all.into_iter().enumerate().map(|(ix, (value, name, shown))| {
            let (picture, text) = match shown {
                Shown::Icon(picture) => (Some(picture), None),
                Shown::Text(text) => (None, Some(text)),
            };
            // One whose text is its name needs not to say it twice.
            let tip = (text.as_ref() != Some(&name)).then(|| hint(name.clone()));
            let button = chip((id, ix), name, picture, now == Some(value), colors).when_some(tip, |button, tip| button.tooltip(tip));
            shape(button.children(text.map(|text| div().truncate().child(text))))
                .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| set(settings, value), window, cx)))
        });
        let buttons: Vec<_> = buttons.collect();
        div().id(id).role(Role::Group).aria_label(label).flex().gap_1().children(buttons)
    }

    /// Some names side by side, of which one is chosen.
    fn segmented<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        (now, set): (Option<T>, fn(&mut Settings, T)),
        all: impl IntoIterator<Item = (T, SharedString)>,
        shape: fn(Stateful<Div>) -> Stateful<Div>,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let buttons = all.into_iter().enumerate().map(|(ix, (value, name))| {
            shape(segment((id, ix), name, now == Some(value), true, colors))
                .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| set(settings, value), window, cx)))
        });
        let buttons: Vec<_> = buttons.collect();
        segments(id, self.text(id, cx), colors).children(buttons)
    }

    fn levels(&self, id: &'static str, now: Option<Spacing>, set: fn(&mut Settings, Spacing), colors: &Palette, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let all = [(Spacing::Compact, "cardSettings.compact"), (Spacing::Normal, "cardSettings.normal"), (Spacing::Wide, "cardSettings.wide")];
        let all = all.map(|(level, name)| (level, self.text(name, cx)));
        let label = labelled(self.text(id, cx), colors);
        [label.into_any_element(), self.segmented(id, (now, set), all, |segment| segment, colors, cx).into_any_element()]
    }

    fn on_off(&self, id: &'static str, on: bool, set: fn(&mut Settings, bool), colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let label = self.text(id, cx);
        let button = switch(id, label.clone(), on, colors)
            .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| set(settings, !on), window, cx)));
        labelled(label, colors).child(button).into_any_element()
    }

    /// The box of a field. In that of a number the arrows make it bigger and smaller.
    fn written(&self, name: Name, height: f32, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(view) = self.fields.get(name) else { return div() };
        let has_keys = view.focus_handle(cx).is_focused(window);
        div()
            .debug_selector(|| format!("card-field-{name:?}"))
            .flex_1()
            .min_w_0()
            .h(px(height))
            .px_2()
            // The line of a text is 18 pixels, and there is a border.
            .py(px((height - 20.) / 2.))
            .rounded_sm()
            .border_1()
            .border_color(color(if has_keys { colors.primary } else { colors.control_border }))
            .bg(color(colors.foreground).opacity(0.05))
            .text_color(color(colors.foreground))
            .overflow_hidden()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let more = match event.keystroke.key.as_str() {
                    "up" => true,
                    "down" => false,
                    _ => return,
                };
                if name.number(&mut this.deck.settings.clone()).is_none() {
                    return;
                }
                cx.stop_propagation();
                this.change(|settings| name.step(settings, more), window, cx);
                if let Some(view) = this.fields.get(name) {
                    put(&view, name.now(&this.deck.settings).into(), window, cx);
                }
            }))
            .child(view)
    }

    /// A number with a button before to make it smaller, and one after to make it bigger.
    fn stepper(&self, id: &'static str, name: Name, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let label = self.text(id, cx);
        let mut settings = self.deck.settings.clone();
        let Some((now, least, most)) = name.number(&mut settings) else { return gpui::Empty.into_any_element() };
        let (at_least, at_most) = (*now <= least, *now >= most);
        let sign = |more: bool, off: bool, cx: &mut Context<Self>| {
            let (key, picture) = if more { ("cardSettings.increase", "plus") } else { ("cardSettings.decrease", "minus") };
            action((id, usize::from(more)), self.texts(cx).with(key, "label", &label), Tone::Ghost, Size::Icon, colors)
                .debug_selector(|| format!("{id}{}", if more { "+" } else { "−" }))
                .child(action_icon(picture, 14., Tone::Ghost, colors))
                .map(|button| {
                    if off {
                        return button.opacity(0.4).a11y_synthetic_children(|builder| builder.parent_node().set_disabled());
                    }
                    button.on_click(cx.listener(move |this, _, window, cx| this.change(|settings| name.step(settings, more), window, cx)))
                })
        };
        let (less, more) = (sign(false, at_least, cx), sign(true, at_most, cx));
        let field = self.written(name, 24., colors, window, cx).flex_none().w(px(48.)).px_1().rounded_lg().bg(color(colors.background));
        labelled(label, colors).child(div().flex().items_center().gap_2().child(less).child(field).child(more)).into_any_element()
    }

    fn font(&mut self, id: &'static str, of: &str, now: String, set: fn(&mut Settings, &'static str), colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let label = texts.with("cardSettings.fontFor", "label", &texts.get(of));
        let shown = SharedString::from(now.clone());
        let button = action(id, label.clone(), Tone::Outline, Size::Medium, colors)
            .role(Role::ComboBox)
            .aria_value(shown.clone())
            .relative()
            .w_full()
            .justify_between()
            .px_2()
            .text_size(px(12.))
            .child(div().min_w_0().truncate().font_family(shown.clone()).child(shown))
            .child(sized("chevron-down", 12., color(colors.muted_foreground)));
        let items = move |_: &App| {
            let item = |font: &'static str| Item::new(font.into(), Rc::new(move |settings: &mut Settings| set(settings, font)) as Set).on(font == now).font(font);
            FONTS.map(item).into()
        };
        self.menus.on(button, (id, label), Place::Flush, items, cx).into_any_element()
    }

    /// The button of more settings, that are under it.
    fn advanced(&self, section: Section, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let is_open = self.open.contains(&section);
        quiet(("card-advanced", section as usize), ("settings-2", 10.), self.text("cardSettings.advanced", cx), colors)
            .debug_selector(|| format!("card-advanced-{section:?}"))
            .aria_expanded(is_open)
            .sized_as((11., 16.5))
            .on_click(cx.listener(move |this, _, _, cx| this.fold(section, cx)))
            .into_any_element()
    }

    /// Opens a section, or closes it.
    fn fold(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.open.contains(&section) {
            self.open.retain(|open| *open != section);
        } else {
            self.open.push(section);
        }
        cx.notify();
    }

    // What opens over the rest.

    /// Makes a button open something, or close it.
    pub(crate) fn opens(&self, button: Stateful<Div>, pop: Pop, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some((_, spot, focus)) = self.pops.button(pop) else { return button };
        button.relative().track_focus(focus).aria_expanded(self.pops.is_open(pop)).child(spot.mark()).on_click(cx.listener(move |this, _, window, cx| {
            if this.pops.is_open(pop) {
                return this.close_pop(window, cx);
            }
            this.pops.open = Some(pop);
            window.focus(&this.pops.inside, cx);
            cx.notify();
        }))
    }

    /// Closes what is open. The keys go back to its button, if they were in there.
    fn close_pop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pop) = self.pops.open.take() else { return };
        if self.pops.inside.contains_focused(window, cx)
            && let Some((_, _, focus)) = self.pops.button(pop)
        {
            window.focus(focus, cx);
        }
        cx.notify();
    }

    /// The panel of what is open.
    fn popped(&self, pop: Pop, label: SharedString, (anchor, at): (Anchor, Point<Pixels>), panel: Div, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let spot = self.pops.button(pop).map(|(_, spot, _)| spot.clone()).unwrap_or_default();
        let panel = panel
            .id("card-pop")
            .debug_selector(|| "card-pop".into())
            .key_context("Overlay")
            .role(Role::Dialog)
            .aria_label(label)
            .track_focus(&self.pops.inside)
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.close_pop(window, cx)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                step_inside(&this.pops.inside, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| {
                step_inside(&this.pops.inside, false, window, cx);
            }))
            // A click on its button closes it by itself.
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if !spot.has(event) {
                    this.close_pop(window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .occlude()
            .p_3()
            .rounded_xl()
            .shade(Shade::Larger)
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.background))
            .sized_as((12., 16.))
            .text_color(color(colors.foreground));
        deferred(anchored().anchor(anchor).position(at).snap_to_window_with_margin(px(8.)).child(panel)).with_priority(1).into_any_element()
    }

    /// A color that opens the others, to choose another one.
    fn color_button(&self, name: Name, label: &str, colors: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let texts = self.texts(cx);
        let now = name.now(&self.deck.settings);
        let label = format!("{} ({})", texts.with("colorPicker.open", "label", &texts.get(label)), texts.with("colorPicker.current", "color", &now));
        let button = bare(("card-pick", name as usize), label.into(), colors)
            .debug_selector(|| format!("card-pick-{name:?}"))
            .tab_index(0)
            .flex_none()
            .size(px(24.))
            .border_1()
            .border_color(color(colors.border))
            .shade(Shade::Small)
            .bg(lettera_editor::parse_color(&now).unwrap_or_default());
        self.opens(button, Pop::Color(name), cx)
    }

    /// The other colors, if they are open for one of these.
    fn colors(&self, row: usize, names: &[(Name, &str)], colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (name, label) = *names.iter().find(|(name, _)| self.pops.is_open(Pop::Color(*name)))?;
        let now = name.now(&self.deck.settings);
        let swatches = MORE_COLORS.into_iter().enumerate().map(|(ix, value)| {
            let selected = now.eq_ignore_ascii_case(value);
            let sign = selected.then(|| sized("check", 12., if ix < 2 { black() } else { white() }));
            let (strong, primary) = (color(colors.foreground).opacity(0.3), color(colors.primary));
            swatch(("card-swatch", ix), self.texts(cx).with("colorPicker.swatch", "color", value), value, selected, colors)
                .border_1()
                .border_color(if selected { primary } else { color(colors.border).opacity(0.5) })
                .when(selected, |swatch| swatch.shade(Shade::Small))
                .when(!selected, |swatch| swatch.hover(move |s| s.border_color(strong)))
                .children(sign)
                .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| name.set(settings, value.to_owned()), window, cx)))
        });
        let swatches: Vec<_> = swatches.collect();
        let hex = div().flex_none().w(px(32.)).font_family("JetBrains Mono").text_color(color(colors.muted_foreground)).child("HEX");
        let field = self.written(name, 26., colors, window, cx).rounded_lg();
        let panel = column(12.)
            .w(px(220.))
            .child(div().flex().items_center().gap_2().child(hex).child(field))
            .child(div().grid().grid_cols(6).gap(px(6.)).children(swatches));
        let at: Bounds<Pixels> = self.pops.rows[row].get();
        Some(self.popped(Pop::Color(name), self.text(label, cx), (Anchor::TopLeft, point(at.left(), at.bottom() + px(8.))), panel, colors, cx))
    }

    // The sections.

    fn canvas_settings(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.deck.settings.clone();
        let is_solid = settings.background.fill == Fill::Solid;
        // 16:9 is not offered in today's app either; a deck that has it keeps it.
        let ratios = Ratio::ALL.iter().filter(|ratio| **ratio != Ratio::Wide || settings.ratio == Ratio::Wide);
        let ratios: Vec<Choice<Ratio>> = ratios.map(|ratio| (*ratio, ratio.name().into(), Shown::Text(ratio.name().into()))).collect();
        let ratios = self.chips("cardSettings.aspectRatio", (Some(settings.ratio), |s, ratio| s.set_ratio(ratio)), ratios, |chip| {
            chip.h(px(24.5)).px_2()
        }, colors, cx);

        let presets = COLORS.into_iter().enumerate().map(|(ix, (value, name))| {
            let selected = is_solid && settings.background.color.eq_ignore_ascii_case(value);
            let (strong, primary) = (color(colors.foreground).opacity(0.3), color(colors.primary));
            swatch(("card-color", ix), self.text(&format!("cardSettings.color.{name}"), cx), value, selected, colors)
                .rounded_full()
                .border_2()
                .border_color(if selected { primary } else { color(colors.border) })
                .when(!selected, |swatch| swatch.hover(move |s| s.border_color(strong)))
                .on_click(cx.listener(move |this, _, window, cx| this.change(|s| s.background.color = value.to_owned(), window, cx)))
        });
        let presets: Vec<_> = presets.collect();
        let other = div()
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .child(self.pops.rows[0].mark())
            .child(small(self.text("cardSettings.custom", cx), colors))
            .child(self.color_button(Name::Color, "cardSettings.background", colors, cx))
            .children(self.colors(0, &[(Name::Color, "cardSettings.background")], colors, window, cx));
        let background = column(6.)
            .child(labelled(self.text("cardSettings.background", cx), colors))
            .child(div().flex().flex_wrap().items_center().gap(px(6.)).children(presets))
            .child(other);

        let mut parts = vec![
            labelled(self.text("cardSettings.aspectRatio", cx), colors).child(ratios).into_any_element(),
            background.into_any_element(),
            self.on_off("cardSettings.gradient", !is_solid, |s, on| {
                s.background.fill = if on { Fill::Gradient } else { Fill::Solid };
                if on {
                    gradient(s);
                }
            }, colors, cx),
        ];
        if !is_solid {
            let names = [(Name::From, "cardSettings.from"), (Name::To, "cardSettings.to")];
            let [from, to] = names.map(|(name, label)| (small(self.text(label, cx), colors), self.color_button(name, label, colors, cx)));
            let ends = div()
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .child(self.pops.rows[1].mark())
                .child(from.0.w(px(32.)))
                .child(from.1)
                .child(to.0.w(px(20.)))
                .child(to.1)
                .children(self.colors(1, &names, colors, window, cx));
            let arrows = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
            let names = ["up", "upRight", "right", "downRight", "down", "downLeft", "left", "upLeft"];
            let ways = Direction::ALL.iter().zip(arrows).zip(names);
            let ways: Vec<Choice<Direction>> =
                ways.map(|((way, arrow), name)| (*way, self.text(&format!("cardSettings.direction.{name}"), cx), Shown::Text(arrow.into()))).collect();
            let now = settings.background.gradient.as_ref().map(|gradient| gradient.direction);
            let id = "cardSettings.gradientDirection";
            let ways = self.chips(id, (now, |s, way| gradient(s).direction = way), ways, |chip| chip.size(px(24.)), colors, cx).flex_wrap();
            parts.push(column(8.).pl_1().child(ends).child(ways).into_any_element());
        }
        parts.extend(self.levels("cardSettings.padding", settings.margins_level(), |s, level| s.margins = s.ratio.margins_of(level), colors, cx));
        parts.push(self.advanced(Section::Margins, colors, cx));
        if self.open.contains(&Section::Margins) {
            let labels = ["cardSettings.top", "cardSettings.bottom", "cardSettings.left", "cardSettings.right"];
            let margins = Name::MARGINS.into_iter().zip(labels).map(|(name, label)| {
                let label = small(self.text(label, cx), colors).w(px(40.));
                div().flex().items_center().gap(px(6.)).child(label).child(self.written(name, 22., colors, window, cx))
            });
            let margins: Vec<_> = margins.collect();
            let reset = quiet("card-reset", ("rotate-ccw", 10.), self.text("cardSettings.resetDefaults", cx), colors)
                .debug_selector(|| "card-reset".into())
                .sized_as((11., 16.5))
                .on_click(cx.listener(|this, _, window, cx| this.change(|settings| settings.margins = settings.ratio.margins(), window, cx)));
            parts.push(column(8.).child(div().grid().grid_cols(2).gap_2().children(margins)).child(reset).into_any_element());
        }
        parts
    }

    fn typography(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.deck.settings.clone();
        let aligns = [(Align::Left, "left"), (Align::Center, "center"), (Align::Right, "right"), (Align::Justify, "justify")];
        let icons = ["align-left", "align-center", "align-right", "align-justify"];
        let aligns = aligns.into_iter().zip(icons).map(|((align, name), icon)| (align, self.text(&format!("cardSettings.alignment.{name}"), cx), Shown::Icon(icon)));
        let aligns: Vec<_> = aligns.collect();
        let id = "cardSettings.alignment";
        let mut parts = vec![
            self.stepper("cardSettings.fontSize", Name::Size, colors, window, cx),
            labelled(self.text("cardSettings.bodyFont", cx), colors).into_any_element(),
            self.font("card-font", "cardSettings.bodyFont", settings.fonts.body.clone(), |s, font| s.fonts.body = font.to_owned(), colors, cx),
        ];
        parts.extend(self.levels("cardSettings.lineHeight", Some(settings.spacing.line_height), |s, level| s.spacing.line_height = level, colors, cx));
        parts.extend(self.levels("cardSettings.paragraphGap", Some(settings.spacing.paragraph_gap), |s, level| s.spacing.paragraph_gap = level, colors, cx));
        parts.push(labelled(self.text(id, cx), colors).into_any_element());
        parts.push(self.chips(id, (Some(settings.align), |s, align| s.align = align), aligns, |chip| chip.size(px(26.)), colors, cx).into_any_element());
        parts.push(self.advanced(Section::LeastSize, colors, cx));
        if self.open.contains(&Section::LeastSize) {
            parts.push(self.stepper("cardSettings.minFontSize", Name::LeastSize, colors, window, cx));
        }
        parts
    }

    fn elements(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let settings = self.deck.settings.clone();
        let mut parts = vec![self.on_off("cardSettings.header", settings.header.enabled, |s, on| s.header.enabled = on, colors, cx)];
        if settings.header.enabled {
            let font = settings.header.font.clone();
            let name = small(font.clone(), colors).font_family(font.clone());
            let set = |s: &mut Settings, font: &'static str| (s.header.font, s.fonts.title) = (font.to_owned(), font.to_owned());
            let field = div().flex().child(self.written(Name::Header, 26., colors, window, cx));
            let head = labelled(self.text("cardSettings.headerFont", cx), colors).child(name);
            parts.push(column(6.).pl_1().child(field).child(head).child(self.font("card-font-header", "cardSettings.header", font, set, colors, cx)).into_any_element());
        }
        parts.push(self.on_off("cardSettings.footer", settings.footer.enabled, |s, on| s.footer.enabled = on, colors, cx));
        if settings.footer.enabled {
            let set = |s: &mut Settings, font: &'static str| (s.footer.font, s.fonts.footer) = (font.to_owned(), font.to_owned());
            let field = div().flex().child(self.written(Name::Footer, 26., colors, window, cx));
            let font = self.font("card-font-footer", "cardSettings.footer", settings.footer.font.clone(), set, colors, cx);
            parts.push(column(6.).pl_1().child(field).child(font).into_any_element());
        }
        parts.push(self.on_off("cardSettings.pageNumbers", settings.page_number.enabled, |s, on| s.page_number.enabled = on, colors, cx));
        if settings.page_number.enabled {
            let formats = [(NumberFormat::Current, "3".into()), (NumberFormat::Total, "3/7".into())];
            let id = "cardSettings.format";
            let formats = self.segmented(id, (Some(settings.page_number.format), |s, format| s.page_number.format = format), formats, |segment| {
                segment.flex_none().rounded_sm()
            }, colors, cx);
            let corners = [(Corner::TopLeft, "topLeft", "↖"), (Corner::TopRight, "topRight", "↗"), (Corner::BottomLeft, "bottomLeft", "↙"), (Corner::BottomRight, "bottomRight", "↘")];
            let corners = corners.map(|(corner, name, sign)| (corner, self.text(&format!("cardSettings.position.{name}"), cx), Shown::Text(sign.into())));
            let id = "cardSettings.position";
            let corners = self.chips(id, (Some(settings.page_number.position), |s, corner| s.page_number.position = corner), corners, |chip| {
                chip.size(px(24.))
            }, colors, cx);
            let row = |label: &str, control: Stateful<Div>| div().flex().items_center().gap_2().child(small(self.text(label, cx), colors)).child(control);
            parts.push(column(8.).pl_1().child(row("cardSettings.format", formats.rounded_sm())).child(row("cardSettings.position", corners)).into_any_element());
        }
        parts
    }

    fn export_settings(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let export = self.deck.settings.export.clone();
        let mark = &export.watermark;
        let id = "cardMode.exportFormat";
        let formats = self.segmented(id, (Some(export.format), |s, format| s.export.format = format), formats(), |segment| segment, colors, cx);
        let toggle = self.on_off("cardMode.watermark.title", mark.enabled, |s, on| s.export.watermark.enabled = on, colors, cx);
        let line = column(8.).pt_2().mt_1().border_t_1().border_color(color(colors.border).opacity(0.5)).child(toggle);
        let more = mark.enabled.then(|| {
            let places = MarkPlace::ALL.iter().zip(["topLeft", "topRight", "center", "bottomLeft", "bottomRight"]).map(|(place, name)| {
                let name = self.text(&format!("cardMode.watermark.position.{name}"), cx);
                (*place, name.clone(), Shown::Text(name))
            });
            let places: Vec<_> = places.collect();
            let id = "cardMode.watermark.position";
            let places = self
                .chips(id, (Some(mark.position), |s, place| s.export.watermark.position = place), places, |chip| chip.min_w_0().w_full().h(px(28.5)).px(px(6.)), colors, cx)
                .grid()
                .grid_cols(3);
            let field = div().flex().child(self.written(Name::Mark, 26., colors, window, cx));
            let id = "cardMode.watermark.opacity";
            let opacity = self.slide(id, (mark.opacity, |s, part| s.export.watermark.opacity = part), 0.05, Track::Filled, colors, cx);
            column(8.)
                .pl_1()
                .child(labelled(self.text("cardMode.watermark.text", cx), colors))
                .child(field)
                .child(labelled(self.text("cardMode.watermark.position", cx), colors))
                .child(places)
                .child(labelled(self.text(id, cx), colors).child(small(percent(mark.opacity), colors)))
                .child(opacity)
        });
        vec![labelled(self.text(id, cx), colors).into_any_element(), formats.rounded_sm().into_any_element(), line.children(more).into_any_element()]
    }

    /// A line for a part of a whole, from a tenth of it.
    fn slide(&self, id: &'static str, (now, set): (f64, fn(&mut Settings, f64)), step: f64, track: Track, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let this = cx.weak_entity();
        // In hundredths: the tenths of a tenth would pile up.
        let scale = Scale { value: (now * 100.).round(), range: (10., 100.), step: step * 100., arrow: step * 100., text: percent(now) };
        let slide = Rc::new(move |to: f64, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.change(|settings| set(settings, to / 100.), window, cx)).ok();
        });
        scale_slider(id, self.text(id, cx), scale, track, false, slide, colors)
    }

    // The presets.

    fn name_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let label = self.text("cardSettings.presetName", cx);
        let Some(view) = new_field((label.clone(), label), "", style, window, cx) else { return };
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.save_preset(window, cx);
            }
            cx.notify();
        });
        window.focus(&view.focus_handle(cx), cx);
        self.preset = Some((view, events));
        cx.notify();
    }

    fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((field, _)) = &self.preset else { return };
        let name = field.read(cx).text().trim().to_owned();
        let Ok(Json::Object(settings)) = json::parse(&self.deck.settings.to_json()) else { return };
        if name.is_empty() {
            return;
        }
        let id = Some(uuid::Uuid::new_v4().to_string());
        self.change_presets(|all| all.push(Preset { id, name, settings, extra: Object::new() }), cx);
        self.leave_preset(window, cx);
    }

    /// The button comes back where the name was, and has the keys.
    fn leave_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preset = None;
        window.focus(&self.preset_focus, cx);
        cx.notify();
    }

    fn change_presets(&self, change: impl FnOnce(&mut Vec<Preset>), cx: &mut Context<Self>) {
        let environment = cx.global_mut::<Environment>();
        change(&mut environment.presets);
        let saved = environment.save_presets();
        // The other decks show them too.
        settings_panel::changed(false, saved.then_some(()).ok_or(PRESETS), cx);
    }

    fn delete_preset(&self, preset: Preset, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let buttons = [PromptButton::ok(texts.get("common.delete")), PromptButton::cancel(texts.get("common.cancel"))];
        let answer = window.prompt(PromptLevel::Warning, &texts.get("cardSettings.deletePresetConfirm"), Some(&preset.name), &buttons, cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| this.change_presets(|all| all.retain(|other| *other != preset), cx)).ok();
            }
        })
        .detach();
    }

    fn presets(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let head = if let Some((field, _)) = &self.preset {
            let (has_keys, is_empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().trim().is_empty());
            let save = action("card-preset-save", self.text("cardSettings.savePresetConfirm", cx), Tone::Ghost, Size::Icon, colors)
                .debug_selector(|| "card-preset-save".into())
                .size(px(26.))
                .rounded_sm()
                .child(sized("check", 14., color(colors.primary)))
                .map(|save| {
                    if is_empty {
                        return save.opacity(0.4).a11y_synthetic_children(|builder| builder.parent_node().set_disabled());
                    }
                    save.on_click(cx.listener(|this, _, window, cx| this.save_preset(window, cx)))
                });
            let name = div()
                .flex_1()
                .min_w_0()
                .h(px(26.))
                .px_2()
                .py(px(3.))
                .rounded_sm()
                .border_1()
                .border_color(color(if has_keys { colors.primary } else { colors.control_border }))
                .bg(color(colors.foreground).opacity(0.05))
                .text_color(color(colors.foreground))
                .overflow_hidden()
                .child(field.clone());
            div()
                .key_context("Overlay")
                .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.leave_preset(window, cx)))
                .flex()
                .items_center()
                .gap_1()
                .child(name)
                .child(save)
                .into_any_element()
        } else {
            quiet("card-preset-new", ("save", 12.), self.text("cardSettings.savePreset", cx), colors)
                .debug_selector(|| "card-preset-new".into())
                .track_focus(&self.preset_focus)
                .on_click(cx.listener(|this, _, window, cx| this.name_preset(window, cx)))
                .into_any_element()
        };
        let presets = cx.global::<Environment>().presets.clone();
        let nothing = presets.is_empty().then(|| small(self.text("cardSettings.noPresets", cx), colors).italic().into_any_element());
        let rows = presets.into_iter().enumerate().map(|(ix, preset)| {
            let texts = self.texts(cx);
            let (apply, delete) = (texts.with("cardSettings.presetApply", "name", &preset.name), texts.with("cardSettings.presetDelete", "name", &preset.name));
            let (name, settings, red) = (SharedString::from(preset.name.clone()), preset.settings.clone(), color(colors.destructive));
            // They are seen under the pointer, and when they have the keys.
            let act = |id: &'static str, label: SharedString, tip: &str| {
                action((id, ix), label, Tone::Ghost, Size::Icon, colors)
                    .debug_selector(|| format!("{id}-{ix}"))
                    .tooltip(hint(texts.get(tip)))
                    .opacity(0.)
                    .group_hover(ROW, |s| s.opacity(1.))
                    .focus(|s| s.opacity(1.))
            };
            let apply = act("card-preset", apply, "cardSettings.applyPreset").child(action_icon("check", 12., Tone::Ghost, colors));
            let trash = sized("trash2", 12., color(colors.muted_foreground)).group_hover(ACTION, move |s| s.text_color(red));
            let delete = act("card-preset-delete", delete, "cardSettings.deletePreset").child(trash);
            let apply = apply.on_click(cx.listener(move |this, _, window, cx| {
                if let Some(look) = Settings::from_json(&Json::Object(settings.clone()).to_pretty()) {
                    this.change(|settings| *settings = look, window, cx);
                }
            }));
            let delete = delete.on_click(cx.listener(move |this, _, window, cx| this.delete_preset(preset.clone(), window, cx)));
            div()
                .group(ROW)
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().min_w_0().truncate().text_color(color(colors.foreground)).child(name))
                .child(div().flex().flex_none().gap(px(2.)).child(apply).child(delete))
        });
        let rows: Vec<_> = rows.collect();
        let rows = (!rows.is_empty()).then(|| column(4.).children(rows).into_any_element());
        [Some(head), nothing, rows].into_iter().flatten().collect()
    }

    /// What the sidebar shows for a deck.
    pub(crate) fn settings_panel(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let title = self.text("cardSettings.title", cx);
        let all = [
            (Section::Canvas, "cardSettings.canvas"),
            (Section::Typography, "cardSettings.typography"),
            (Section::Elements, "cardSettings.elements"),
            (Section::Export, "cardSettings.export"),
            (Section::Presets, "cardSettings.presets"),
        ];
        let sections = all.map(|(section, label)| {
            let (label, is_open, hover) = (self.text(label, cx), self.open.contains(&section), color(colors.foreground).opacity(0.05));
            let head = bare(("card-section", section as usize), label.clone(), colors)
                .debug_selector(|| format!("card-section-{section:?}"))
                .tab_index(0)
                .aria_expanded(is_open)
                .w_full()
                .h(px(32.))
                .justify_start()
                .gap(px(6.))
                .px_3()
                .rounded_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(colors.foreground))
                .hover(move |s| s.bg(hover))
                .child(sized(if is_open { "chevron-down" } else { "chevron-right" }, 12., color(colors.foreground)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.fold(section, cx)));
            let parts = is_open.then(|| match section {
                Section::Typography => self.typography(colors, window, cx),
                Section::Elements => self.elements(colors, window, cx),
                Section::Export => self.export_settings(colors, window, cx),
                Section::Presets => self.presets(colors, window, cx),
                _ => self.canvas_settings(colors, window, cx),
            });
            let line = (section != Section::Presets).then(|| div().h(px(1.)).bg(color(colors.border).opacity(0.5)));
            div().child(head).children(parts.map(|parts| column(10.).px_3().pb_3().children(parts))).children(line)
        });
        let head = div()
            .id("card-settings-title")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(title.clone())
            .h(px(37.))
            .px_3()
            .py(px(10.))
            .border_b_1()
            .border_color(color(colors.border))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color(colors.muted_foreground))
            .child(title.clone());
        div()
            .id("card-settings")
            .debug_selector(|| "card-settings".into())
            .role(Role::Region)
            .aria_label(title)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.panel_scroll)
            .pr_3()
            .sized_as((12., 16.))
            .child(head)
            .children(sections)
            .children(self.menus.open())
            .into_any_element()
    }

    /// How the files will be, and the button that makes them.
    pub(crate) fn export_panel(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, spot, _) = self.pops.button(Pop::Export).filter(|_| self.pops.is_open(Pop::Export))?;
        let at = spot.get();
        let export = self.deck.settings.export.clone();
        let is_pdf = export.format == Format::Pdf;
        let shape = |segment: Stateful<Div>| segment.h(px(28.)).rounded_sm().text_size(px(12.));
        let part = |id: &'static str, control: AnyElement, cx: &App| div().child(labelled(self.text(id, cx), colors).h(px(24.))).child(control);
        let id = "cardSettings.exportFormat";
        let format = self.segmented(id, (Some(export.format), |s, format| s.export.format = format), formats(), shape, colors, cx);
        let format = part(id, format.rounded_sm().into_any_element(), cx);
        let quality = (export.format == Format::Jpeg).then(|| {
            let id = "cardSettings.quality";
            let line = self.slide(id, (export.jpeg_quality, |s, part| s.export.jpeg_quality = part), 0.1, Track::Plain, colors, cx);
            let value = div().flex_none().w(px(32.)).text_right().text_color(color(colors.muted_foreground)).child(percent(export.jpeg_quality));
            part(id, div().flex().items_center().gap_3().child(div().flex_1().min_w_0().child(line)).child(value).into_any_element(), cx)
        });
        // A PDF has neither pixels nor many files.
        let size = (!is_pdf).then(|| {
            let id = "cardSettings.resolution";
            let sizes = Resolution::ALL.iter().map(|size| (*size, size.name().into()));
            let sizes = self.segmented(id, (Some(export.resolution), |s, size| s.export.resolution = size), sizes, shape, colors, cx);
            part(id, sizes.rounded_sm().into_any_element(), cx)
        });
        let id = "cardSettings.scope";
        let scopes = [(Scope::Current, "cardSettings.current"), (Scope::All, "cardSettings.all")].map(|(scope, name)| (scope, self.text(name, cx)));
        let scope = self.segmented(id, (Some(export.scope), |s, scope| s.export.scope = scope), scopes, shape, colors, cx);
        let scope = part(id, scope.rounded_sm().into_any_element(), cx);
        let zip = (!is_pdf && export.scope == Scope::All).then(|| {
            let (label, on, strong) = (self.text("cardSettings.zip", cx), export.zip, color(colors.foreground));
            let check = bare("cardSettings.zip", label.clone(), colors)
                .debug_selector(|| "cardSettings.zip".into())
                .role(Role::CheckBox)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .flex_none()
                .size(px(24.))
                .rounded_sm()
                .border_1()
                .border_color(if on { color(colors.primary) } else { strong.opacity(0.4) })
                .bg(if on { color(colors.primary) } else { strong.opacity(0.05) })
                .when(!on, |check| check.hover(move |s| s.border_color(strong.opacity(0.6))))
                .children(on.then(|| sized("check", 12., color(colors.primary_foreground))))
                .on_click(cx.listener(move |this, _, window, cx| this.change(|settings| settings.export.zip = !on, window, cx)));
            labelled(label, colors).pt_1().child(check)
        });
        let label = self.text("cardMode.exportConfirm", cx);
        let start = action("card-export", label.clone(), Tone::Primary, Size::Medium, colors)
            .debug_selector(|| "card-export".into())
            .w_full()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .child(action_icon("download", 14., Tone::Primary, colors))
            .child(label)
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_pop(window, cx);
                cx.emit(CardsEvent::Export);
            }));
        let panel = column(16.).w(px(256.)).child(format).children(quality).children(size).child(scope).children(zip).child(div().pt_2().child(start));
        let place = (Anchor::TopRight, point(at.right(), at.bottom() + px(8.)));
        Some(self.popped(Pop::Export, self.text("cardMode.exportButton", cx), place, panel, colors, cx))
    }
}

fn formats() -> [(Format, SharedString); 3] {
    [(Format::Png, "PNG".into()), (Format::Jpeg, "JPEG".into()), (Format::Pdf, "PDF".into())]
}
