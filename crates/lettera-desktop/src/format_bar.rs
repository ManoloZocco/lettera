//! The bar that appears by the selected text, with what can be done to it, and the field for the address
//! of a link.

use gpui::{
    Action, Anchor, App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton, Orientation, Pixels, Point, Role,
    SharedString, Subscription, Window, accesskit::Toggled, anchored, canvas, div, point, prelude::*, px,
};
use lettera_doc::commands::{self, BlockType, CurrentBlock};
use lettera_doc::{Selection, State};
use lettera_editor::{EditorEvent, EditorView, actions as editor};
use lettera_lang::synonym;
use lettera_model::{Attrs, MarkType, Value};
use lettera_theme::Palette;

use crate::icons::icon;
use crate::look::{self, color};
use crate::menus::{EditLink, Synonyms};
use crate::palette::{Dismiss, field_style};
use crate::popup::{Done, Item, Popup};
use crate::ui::pressable;
use crate::{Environment, Texts};

const HEIGHT: Pixels = px(34.);
/// Between the bar and the text.
const GAP: Pixels = px(8.);

/// What a button is about.
#[derive(Clone)]
enum About {
    Mark(MarkType),
    Align(&'static str),
    Block,
    Synonyms,
    Nothing,
}

struct Tool {
    icon: &'static str,
    label: &'static str,
    about: About,
    action: fn() -> Box<dyn Action>,
    /// If it is the first of a group.
    apart: bool,
}

macro_rules! tools {
    ($($icon:literal $label:literal $about:expr, $action:expr, $apart:literal;)*) => {
        [$(Tool { icon: $icon, label: $label, about: $about, action: || Box::new($action), apart: $apart }),*]
    };
}

const COUNT: usize = 16;

/// Those of today's app, in its order.
const TOOLS: [Tool; COUNT] = tools! {
    "bold" "toolbar.bold" About::Mark(MarkType::Bold), editor::Bold, false;
    "italic" "toolbar.italic" About::Mark(MarkType::Italic), editor::Italic, false;
    "underline" "toolbar.underline" About::Mark(MarkType::Underline), editor::Underline, false;
    "strikethrough" "toolbar.strikethrough" About::Mark(MarkType::Strike), editor::Strike, false;
    "code" "toolbar.code" About::Mark(MarkType::Code), editor::Code, false;
    "highlighter" "toolbar.highlight" About::Mark(MarkType::Highlight), editor::Highlight, false;
    // The menu opens by itself.
    "pilcrow" "turnInto.label" About::Block, editor::Paragraph, true;
    "align-left" "toolbar.alignLeft" About::Align("left"), editor::AlignLeft, true;
    "align-center" "toolbar.alignCenter" About::Align("center"), editor::AlignCenter, false;
    "align-right" "toolbar.alignRight" About::Align("right"), editor::AlignRight, false;
    "align-justify" "toolbar.alignJustify" About::Align("justify"), editor::Justify, false;
    "superscript" "toolbar.superscript" About::Mark(MarkType::Superscript), editor::Superscript, true;
    "subscript" "toolbar.subscript" About::Mark(MarkType::Subscript), editor::Subscript, false;
    "eraser" "toolbar.clearFormatting" About::Nothing, editor::ClearFormatting, false;
    "link" "toolbar.link" About::Mark(MarkType::Link), EditLink, false;
    "book-a" "toolbar.thesaurus" About::Synonyms, Synonyms, true;
};

/// The types of block of the menu, with their names.
const BLOCKS: [(BlockType, &str); 9] = [
    (BlockType::Paragraph, "toolbar.paragraph"),
    (BlockType::Heading(1), "toolbar.h1"),
    (BlockType::Heading(2), "toolbar.h2"),
    (BlockType::Heading(3), "toolbar.h3"),
    (BlockType::BulletList, "toolbar.bulletList"),
    (BlockType::OrderedList, "toolbar.orderedList"),
    (BlockType::TaskList, "toolbar.taskList"),
    (BlockType::Blockquote, "toolbar.blockquote"),
    (BlockType::CodeBlock, "toolbar.codeBlock"),
];

/// What the selected text is now. It is worked out when it changes, not each time that it is drawn: it can
/// be a whole book.
struct Known {
    /// For each tool, if it is there and if it is on.
    tools: [Option<Option<bool>>; COUNT],
    block: CurrentBlock,
    is_empty: bool,
    is_node: bool,
    is_link: bool,
}

impl Known {
    fn of(state: &State) -> Self {
        let tr = state.transaction();
        let selection = state.selection();
        let has = |kind: &MarkType| commands::is_mark_active(&tr, kind, &Attrs::new()).unwrap_or(false);
        let (from, to) = selection.range(state.doc());
        // That of the first block.
        let mut align = None;
        state.doc().nodes_between(from, to.max(from + 1), |node, _, _, _| {
            if align.is_none() && node.is_textblock() {
                align = Some(match node.attrs().get("textAlign") {
                    Some(Value::String(align)) => align.clone(),
                    _ => "left".into(),
                });
            }
            align.is_none()
        });
        let align = align.unwrap_or_default();
        let tools = TOOLS.map(|tool| match tool.about {
            About::Mark(kind) => Some(Some(has(&kind))),
            About::Align(name) => Some(Some(align == name)),
            About::Synonyms => synonym::target(state, None).map(|_| None),
            About::Block | About::Nothing => Some(None),
        });
        Known {
            tools,
            block: commands::current_block(&tr),
            is_empty: selection.is_empty(state.doc()),
            is_node: matches!(selection, Selection::Node(_)),
            is_link: has(&MarkType::Link),
        }
    }
}

struct Link {
    field: Entity<EditorView>,
    /// If what is written cannot be the address of a link.
    is_wrong: bool,
    _events: Subscription,
}

pub struct FormatBar {
    tools: [FocusHandle; COUNT],
    view: Option<(Entity<EditorView>, Subscription)>,
    known: Option<Known>,
    link: Option<Link>,
    menu: Option<(Entity<Popup<BlockType>>, Subscription)>,
    /// Where it was when it was drawn.
    at: Option<Point<Pixels>>,
}

impl FormatBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { tools: std::array::from_fn(|_| cx.focus_handle()), view: None, known: None, link: None, menu: None, at: None }
    }

    /// The editor that is in front.
    pub fn look_at(&mut self, view: Option<Entity<EditorView>>, cx: &mut Context<Self>) {
        if self.view.as_ref().map(|(view, _)| view) == view.as_ref() {
            return;
        }
        (self.known, self.link, self.menu) = (None, None, None);
        self.view = view.map(|view| {
            let events = cx.subscribe(&view, |this, _, event, _| {
                if matches!(event, EditorEvent::Changed | EditorEvent::Selected) {
                    this.known = None;
                }
            });
            (view, events)
        });
    }

    fn give_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.link = None;
        if let Some((view, _)) = &self.view {
            window.focus(&view.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Gives the keys to the first button, if the bar is there.
    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at.is_some() && self.link.is_none() {
            window.focus(&self.tools[0], cx);
            cx.notify();
        }
    }

    /// Asks where the link goes that the selected text has, or will have.
    pub fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.view else { return };
        let view = view.read(cx);
        if !view.can_write() || view.editor().is_plain() {
            return;
        }
        let Ok(doc) = lettera_doc::plain::document(&view.link().unwrap_or_default()) else { return };
        let label = cx.global::<Environment>().texts.get("toolbar.linkUrl");
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let field = cx.new(|cx| EditorView::field(doc, label, "https://…", style, window, cx));
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            EditorEvent::Submitted => this.set_link(window, cx),
            EditorEvent::Changed => {
                if let Some(link) = &mut this.link {
                    link.is_wrong = false;
                }
                cx.notify();
            }
            _ => {}
        });
        window.focus(&field.focus_handle(cx), cx);
        self.link = Some(Link { field, is_wrong: false, _events: events });
        cx.notify();
    }

    fn set_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(link), Some((view, _))) = (&mut self.link, &self.view) else { return };
        let address = link.field.read(cx).text().trim().to_owned();
        if !lettera_formats::is_allowed_uri(&address) {
            link.is_wrong = true;
            return cx.notify();
        }
        view.update(cx, |view, cx| view.run(window, cx, |tr| commands::set_link(tr, &address)));
        self.give_keys(window, cx);
    }

    fn open_blocks(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.known.as_ref().map(|known| known.block);
        let texts = &cx.global::<Environment>().texts;
        let items = BLOCKS.map(|(block, name)| Item { label: texts.get(name), does: block, on: Some(now == Some(CurrentBlock::One(block))) });
        let label = texts.get("turnInto.label");
        let menu = cx.new(|cx| Popup::new(label, items.into(), at, window, cx));
        let events = cx.subscribe_in(&menu, window, |this, menu, Done(block), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.menu.as_ref().is_none_or(|(now, _)| now != menu) {
                return;
            }
            this.menu = None;
            if let (Some(block), Some((view, _))) = (block, &this.view) {
                view.update(cx, |view, cx| view.run(window, cx, |tr| commands::turn_into(tr, *block)));
            }
            if menu.focus_handle(cx).is_focused(window) {
                this.give_keys(window, cx);
            }
            cx.notify();
        });
        self.menu = Some((menu, events));
        cx.notify();
    }

    fn press(&mut self, ix: usize, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        match TOOLS[ix].about {
            About::Block => self.open_blocks(at, window, cx),
            About::Mark(MarkType::Link) => self.edit_link(window, cx),
            _ => {
                // The commands are for who has the keys.
                self.give_keys(window, cx);
                window.dispatch_action((TOOLS[ix].action)(), cx);
            }
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(known) = &self.known else { return };
        let there: Vec<usize> = (0..COUNT).filter(|ix| known.tools[*ix].is_some()).collect();
        let Some(now) = there.iter().position(|ix| self.tools[*ix].is_focused(window)) else { return };
        let last = there.len() - 1;
        let next = match event.keystroke.key.as_str() {
            "right" => if now == last { 0 } else { now + 1 },
            "left" => now.checked_sub(1).unwrap_or(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        window.focus(&self.tools[there[next]], cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// If it has something to say now, and the user is there.
    fn is_wanted(&mut self, window: &Window, cx: &App) -> bool {
        let Some((view, _)) = &self.view else { return false };
        let (focus, view) = (view.focus_handle(cx), view.read(cx));
        if self.link.as_ref().is_some_and(|link| !link.field.focus_handle(cx).is_focused(window)) {
            // The user went elsewhere.
            self.link = None;
        }
        if !view.can_write() || view.editor().is_plain() || view.is_selecting() {
            return false;
        }
        if self.link.is_some() {
            return true;
        }
        let has_keys = focus.is_focused(window) || self.menu.is_some() || self.tools.iter().any(|tool| tool.is_focused(window));
        let known = self.known.get_or_insert_with(|| Known::of(view.editor().state()));
        has_keys && !known.is_node && (known.is_link || !known.is_empty)
    }

    /// Where the middle of its upper side goes: under the text, or above it if there is no room.
    fn find_place(&self, window: &Window, cx: &mut App) -> Option<Point<Pixels>> {
        let (view, _) = self.view.as_ref()?;
        // Who writes an address sees it, also if the text is far.
        let far = self.link.is_some().then(|| point(window.viewport_size().width / 2., px(80.)));
        let [start, end] = view.update(cx, |view, _| view.selected_ends(window));
        let most = window.viewport_size().height - crate::modes::STATUS_HEIGHT - HEIGHT;
        let under = end.map(|end| end.bottom() + GAP).filter(|top| *top < most);
        let above = start.map(|start| start.top() - GAP - HEIGHT).filter(|top| *top > px(0.));
        let place = || Some(point((start.or(end)?.left() + end.or(start)?.left()) / 2., under.or(above)?));
        place().or(far)
    }

    fn buttons(&self, known: &Known, colors: &Palette, texts: &Texts, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        let shown = TOOLS.iter().enumerate().filter_map(|(ix, tool)| Some((ix, tool, known.tools[ix]?)));
        let buttons = shown.flat_map(|(ix, tool, on)| {
            let is_menu = matches!(tool.about, About::Block);
            let tint = color(if on == Some(true) { colors.primary } else { colors.muted_foreground });
            let button = pressable(("format", ix), texts.get(tool.label), colors)
                .debug_selector(|| format!("format-{}", tool.icon))
                .track_focus(&self.tools[ix])
                .px_1p5()
                .when_some(on, |button, on| button.aria_toggled(if on { Toggled::True } else { Toggled::False }))
                .when(on == Some(true), |button| button.bg(color(colors.primary.with_alpha(0.12))))
                .when(is_menu, |button| button.aria_expanded(self.menu.is_some()))
                // The keys stay in the text.
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(icon(tool.icon, tint))
                .when(is_menu, |button| button.child(icon("chevron-down", tint).size(px(10.))))
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| this.press(ix, event.position(), window, cx)));
            let line = tool.apart.then(|| div().w(px(1.)).h(px(20.)).mx_0p5().bg(color(colors.border)).into_any_element());
            line.into_iter().chain([button.into_any_element()])
        });
        buttons.collect()
    }

    fn address(link: &Link, colors: &Palette, set: SharedString, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        let border = color(if link.is_wrong { colors.destructive } else { colors.border });
        vec![
            div().w(px(260.)).h(px(24.)).px_2().py_0p5().overflow_hidden().rounded_md().border_1().border_color(border).child(link.field.clone()).into_any_element(),
            pressable("format-link-set", set.clone(), colors)
                .debug_selector(|| "format-link-set".into())
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .text_color(color(colors.primary))
                .child(set)
                .on_click(cx.listener(|this, _, window, cx| this.set_link(window, cx)))
                .into_any_element(),
        ]
    }
}

impl Render for FormatBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.is_wanted(window, cx);
        self.at = if wanted { self.find_place(window, cx) } else { None };
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let bar = self.at.map(|at| {
            let content = match (&self.link, &self.known) {
                (Some(link), _) => Self::address(link, &colors, texts.get("common.set"), cx),
                (None, Some(known)) => self.buttons(known, &colors, texts, cx),
                (None, None) => Vec::new(),
            };
            let bar = div()
                .id("format-bar")
                .debug_selector(|| "format-bar".into())
                .key_context("Overlay")
                .role(Role::Toolbar)
                .aria_label(texts.get("toolbar.label"))
                .aria_orientation(Orientation::Horizontal)
                .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.give_keys(window, cx)))
                .on_key_down(cx.listener(Self::key))
                .occlude()
                .h(HEIGHT)
                .flex()
                .items_center()
                .gap_0p5()
                .px_1()
                .rounded_lg()
                .shadow_lg()
                .border_1()
                .border_color(color(colors.border))
                .bg(color(colors.background))
                .text_color(color(colors.foreground))
                .text_size(px(12.))
                .children(content);
            anchored().anchor(Anchor::TopCenter).position(at).snap_to_window_with_margin(px(8.)).child(bar)
        });
        // The editor knows where the text is when it is painted: if it moved, the bar follows it at once.
        let this = cx.entity();
        let after = wanted.then(|| {
            canvas(
                |_, _, _| {},
                move |_, (), window, cx| {
                    let (was, now) = (this.read(cx).at, this.update(cx, |this, cx| this.find_place(window, cx)));
                    if was != now {
                        window.defer(cx, move |_, cx| this.update(cx, |_, cx| cx.notify()));
                    }
                },
            )
            .size_0()
        });
        div().absolute().size_0().children(bar).children(after).children(self.menu.as_ref().map(|(menu, _)| menu.clone()))
    }
}
