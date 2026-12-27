//! The bar that appears by the selected text, with what can be done to it, and the field for the address
//! of a link.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Action, AnyWindowHandle, Anchor, App, Bounds, Context, Entity, FocusHandle, Focusable, Hsla, KeyDownEvent, MouseButton, Orientation, Pixels, Point, Role,
    SharedString, Subscription, Task, Window, accesskit::Toggled, anchored, canvas, div, point, prelude::*, px,
};
use lettera_doc::commands::{self, BlockType, CurrentBlock};
use lettera_doc::{Node, Selection, State};
use lettera_editor::{EditorEvent, EditorView, actions as editor};
use lettera_lang::synonym::{self, Target};
use lettera_model::{NodeType, Attrs, MarkType, Value};
use lettera_theme::Palette;

use crate::shade::{Shade, Shaded as _};
use crate::controls::{self, Tone};
use crate::icons::sized;
use crate::look::{self, color};
use crate::menus::{EditLink, Synonyms};
use crate::palette::{Dismiss, field_style};
use crate::popup::{Done, Item, Place, Popup};
use crate::picture_edit::{self, EditPicture};
use crate::tables::{EDITS, Edit, EditTable};
use crate::ui::{LIT, bare, hint, lit};
use crate::spelling;
use crate::{Environment, LetteraWindow, Texts};

const HEIGHT: Pixels = px(36.);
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

/// Makes the action of a command.
type Act = fn() -> Box<dyn Action>;

/// What a menu can do.
#[derive(Clone)]
pub(crate) enum Choice {
    /// Another word in place of the one that is wrong.
    Word(Target, SharedString),
    /// Teaches a word to the dictionary, or forgets it.
    Teach(SharedString, bool),
    Block(BlockType),
    Act(Act),
    /// The Writing Tools of macOS.
    #[cfg(target_os = "macos")]
    WritingTools,
    Table(Edit),
    Picture(picture_edit::Edit),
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

/// The types of block of the menu, with their names and icons.
const BLOCKS: [(BlockType, &str, &str); 9] = [
    (BlockType::Paragraph, "toolbar.paragraph", "pilcrow"),
    (BlockType::Heading(1), "toolbar.h1", "heading1"),
    (BlockType::Heading(2), "toolbar.h2", "heading2"),
    (BlockType::Heading(3), "toolbar.h3", "heading3"),
    (BlockType::BulletList, "toolbar.bulletList", "list"),
    (BlockType::OrderedList, "toolbar.orderedList", "list-ordered"),
    (BlockType::TaskList, "toolbar.taskList", "square-check-big"),
    (BlockType::Blockquote, "toolbar.blockquote", "quote"),
    (BlockType::CodeBlock, "toolbar.codeBlock", "code"),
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
                    // Nobody chose it: no button is on.
                    _ => String::new(),
                });
            }
            align.is_none()
        });
        let align = align.unwrap_or_default();
        let (is_empty, is_link) = (selection.is_empty(state.doc()), has(&MarkType::Link));
        let tools = TOOLS.map(|tool| match tool.about {
            About::Mark(kind) => Some(Some(has(&kind))),
            About::Align(name) => Some(Some(align == name)),
            About::Synonyms => synonym::target(state, None).map(|_| None),
            About::Block | About::Nothing => Some(None),
        });
        Known {
            tools,
            block: commands::current_block(&tr),
            is_empty,
            is_node: matches!(selection, Selection::Node(_)),
            is_link,
        }
    }
}

/// What is written in the bar: the address of a link, or the source of a formula.
struct Link {
    field: Entity<EditorView>,
    /// Where the formula is, if it is for one.
    formula: Option<usize>,
    window: AnyWindowHandle,
    /// If what is written cannot be the address of a link.
    is_wrong: bool,
    _events: Subscription,
}

pub struct FormatBar {
    tools: [FocusHandle; COUNT],
    pub(crate) view: Option<(Entity<EditorView>, Subscription)>,
    known: Option<Known>,
    link: Option<Link>,
    pub(crate) menu: Option<(Entity<Popup<Choice>>, Subscription)>,
    /// What a wrong word could be: the menu waits for it.
    asking: Option<Task<()>>,
    /// Where it was when it was drawn.
    at: Option<Point<Pixels>>,
    /// Where the button with the kinds of block is.
    turn: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) table: crate::table_handles::Handles,
    pub(crate) picture: crate::picture_handle::Handle,
}

impl FormatBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { tools: std::array::from_fn(|_| cx.focus_handle()), view: None, known: None, link: None, menu: None, asking: None, at: None, turn: Rc::default(), table: crate::table_handles::Handles::new(cx), picture: crate::picture_handle::Handle::new(cx) }
    }

    /// The editor that is in front.
    pub fn look_at(&mut self, view: Option<Entity<EditorView>>, cx: &mut Context<Self>) {
        if self.view.as_ref().map(|(view, _)| view) == view.as_ref() {
            return;
        }
        self.close_link(cx);
        (self.known, self.menu) = (None, None);
        self.table.forget();
        self.picture.forget();
        self.view = view.map(|view| {
            let events = cx.subscribe(&view, |this, _, event, _| {
                if matches!(event, EditorEvent::Changed | EditorEvent::Selected) {
                    this.known = None;
                }
            });
            (view, events)
        });
    }

    pub(crate) fn give_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let formula = self.link.take().and_then(|link| link.formula);
        if let Some((view, _)) = &self.view {
            if let Some(pos) = formula {
                view.update(cx, |view, cx| view.run(window, cx, |tr| commands::leave_formula(tr, pos)));
            }
            window.focus(&view.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Gives the keys to the first button, if the bar is there.
    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = if self.at.is_some() && self.link.is_none() { Some(&self.tools[0]) } else { self.picture.button().or_else(|| self.table.first()) };
        if let Some(first) = first {
            window.focus(first, cx);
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
        let address = view.link().unwrap_or_default();
        self.ask(&address, ("toolbar.linkUrl", "https://…"), None, window, cx);
    }

    /// Asks for the source of the formula that is at a position in a line of text.
    pub fn edit_formula(&mut self, mut pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.view else { return };
        // From the field of another one, that does not stay if it has nothing in it.
        if let Some(other) = self.link.take().and_then(|link| link.formula).filter(|other| *other != pos) {
            view.update(cx, |view, cx| {
                let size = |view: &EditorView| view.editor().state().doc().content().size();
                let before = size(view);
                view.run(window, cx, |tr| commands::drop_blank_formula(tr, other));
                if other < pos {
                    pos -= before - size(view);
                }
            });
        }
        let node = view.read(cx).editor().state().doc().node_at(pos);
        let Some(node) = node.filter(|node| node.kind() == &NodeType::MathInline) else { return };
        let source = node.text_content();
        self.ask(&source, ("command.mathSource", "x^2"), Some(pos), window, cx);
    }

    fn ask(&mut self, now: &str, (label, hint): (&str, &'static str), formula: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(doc) = lettera_doc::plain::document(now) else { return };
        let label = cx.global::<Environment>().texts.get(label);
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let field = cx.new(|cx| {
            let mut field = EditorView::field(doc, label, hint, style, window, cx);
            // An address is replaced; a formula is gone on with.
            if formula.is_some() {
                field.go_to_end(window, cx);
            }
            field
        });
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            EditorEvent::Submitted => this.set_link(window, cx),
            EditorEvent::Changed => {
                if let Some(link) = &mut this.link {
                    link.is_wrong = false;
                    // The formula is drawn while it is being written.
                    if let (Some(pos), Some((view, _))) = (link.formula, &this.view) {
                        let source = link.field.read(cx).text();
                        view.update(cx, |view, cx| view.run(window, cx, |tr| commands::set_formula(tr, pos, &source)));
                    }
                }
                cx.notify();
            }
            _ => {}
        });
        window.focus(&field.focus_handle(cx), cx);
        self.link = Some(Link { field, formula, window: window.window_handle(), is_wrong: false, _events: events });
        cx.notify();
    }

    fn set_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(link), Some((view, _))) = (&mut self.link, &self.view) else { return };
        if link.formula.is_some() {
            return self.give_keys(window, cx);
        }
        let address = link.field.read(cx).text().trim().to_owned();
        if !lettera_formats::is_allowed_uri(&address) {
            link.is_wrong = true;
            return cx.notify();
        }
        view.update(cx, |view, cx| view.run(window, cx, |tr| commands::set_link(tr, &address)));
        self.give_keys(window, cx);
    }

    fn blocks(&self, texts: &Texts) -> Vec<Item<Choice>> {
        let now = self.known.as_ref().map(|known| known.block);
        let item = |(block, name, icon)| {
            Item::new(texts.get(name), Choice::Block(block)).icon(icon).on(now == Some(CurrentBlock::One(block)))
        };
        BLOCKS.map(item).into()
    }

    /// The menu with what the block of the cursor can become.
    pub fn turn_into(&mut self, at: impl Into<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.view else { return };
        self.known = Some(Known::of(view.read(cx).editor().state()));
        let texts = &cx.global::<Environment>().texts;
        self.open_menu(texts.get("turnInto.label"), self.blocks(texts), at, window, cx);
        if let Some((menu, _)) = &self.menu {
            menu.update(cx, |menu, _| menu.is_titled = true);
        }
    }

    pub(crate) fn table_edits(texts: &Texts) -> Vec<Item<Choice>> {
        EDITS.map(|(edit, name, apart)| Item::new(texts.get(name), Choice::Table(edit)).apart(apart)).into()
    }

    /// The menu for what is under the pointer, or by the cursor.
    pub fn open_context(&mut self, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.view else { return };
        let ends = view.update(cx, |view, cx| {
            if let Some(at) = at {
                view.point_at(at, window, cx);
            }
            view.selected_ends(window)
        });
        let wrong = view.update(cx, |view, _| view.wrong_word(window).filter(|_| view.can_write()));
        let Some((from, to, text)) = wrong else {
            self.asking = None;
            self.open_context_with(Vec::new(), ends, at, window, cx);
            return;
        };
        // It takes a moment: some languages make words out of words.
        let found = spelling::suggest(text.clone(), cx);
        self.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| {
                let teach = Choice::Teach(text.clone().into(), true);
                let target = Target { from, to, text, before: None };
                let words = found.into_iter().map(SharedString::from);
                let mut items: Vec<_> = words.map(|word| Item::new(word.clone(), Choice::Word(target.clone(), word))).collect();
                let label = cx.global::<Environment>().texts.get("spelling.teach");
                items.push(Item::new(label, teach).apart(!items.is_empty()));
                this.open_context_with(items, ends, at, window, cx);
            })
            .ok();
        }));
    }

    /// `words` are what can be done with a wrong word: they come first.
    fn open_context_with(&mut self, words: Vec<Item<Choice>>, ends: [Option<Bounds<Pixels>>; 2], at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.view else { return };
        let taught = synonym::target(view.read(cx).editor().state(), None).filter(|_| words.is_empty() && view.read(cx).can_write()).map(|word| word.text);
        let taught = taught.filter(|word| spelling::is_taught(word, cx));
        let Some((view, _)) = &self.view else { return };
        let by_cursor = ends[1].or(ends[0]).map(|end| end.bottom_left());
        let middle = || Bounds::new(Point::default(), window.viewport_size()).center();
        let at = at.or(by_cursor).unwrap_or_else(middle);
        let view = view.read(cx);
        let state = view.editor().state();
        let (writes, is_rich, has_text) = (view.can_write(), !view.editor().is_plain(), !state.selection().is_empty(state.doc()));
        let texts = &cx.global::<Environment>().texts;
        let acts: [(&str, Act, bool, bool); 6] = [
            ("menu.edit.cut", || Box::new(editor::Cut), writes && has_text, false),
            ("menu.edit.copy", || Box::new(editor::Copy), has_text, false),
            ("menu.edit.paste", || Box::new(editor::Paste), writes, false),
            ("command.pastePlainText", || Box::new(editor::PasteText), writes && is_rich, false),
            ("toolbar.link", || Box::new(EditLink), writes && is_rich, true),
            ("toolbar.thesaurus", || Box::new(Synonyms), writes && is_rich && synonym::target(state, None).is_some(), false),
        ];
        let acts = acts.into_iter().filter(|(_, _, can, _)| *can);
        let mut items = words;
        if let Some(word) = taught {
            items.push(Item::new(texts.get("spelling.forget"), Choice::Teach(word.into(), false)));
        }
        let first = items.len();
        items.extend(acts.map(|(name, act, _, apart)| Item::new(texts.get(name), Choice::Act(act)).apart(apart)));
        #[cfg(target_os = "macos")]
        if writes && is_rich && has_text && lettera_editor::macos::has_writing_tools() {
            items.push(Item::new(texts.get("toolbar.writingTools"), Choice::WritingTools));
        }
        if let Some(item) = items.get_mut(first) {
            item.apart = first > 0;
        }
        if let Some((_, node, _)) = view.selected_picture().filter(|_| writes) {
            let from = items.len();
            items.extend(picture_edit::items(&node, texts, Choice::Picture));
            items[from].apart = from > 0;
        }
        if writes && is_rich && commands::in_table(&state.transaction()) {
            let from = items.len();
            items.extend(Self::table_edits(texts));
            items[from].apart = true;
        }
        if !items.is_empty() {
            let label = texts.get("menu.edit.title");
            self.open_menu(label, items, at, window, cx);
        }
    }

    pub(crate) fn open_menu(&mut self, label: SharedString, items: Vec<Item<Choice>>, at: impl Into<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let menu = cx.new(|cx| Popup::new(label, items, at, window, cx));
        let events = cx.subscribe_in(&menu, window, |this, menu, Done(choice), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.menu.as_ref().is_none_or(|(now, _)| now != menu) {
                return;
            }
            this.menu = None;
            if menu.focus_handle(cx).is_focused(window) {
                this.give_keys(window, cx);
            }
            match (choice, &this.view) {
                (Some(Choice::Block(block)), Some((view, _))) => {
                    view.update(cx, |view, cx| view.run(window, cx, |tr| commands::turn_into(tr, *block)));
                }
                (Some(Choice::Word(target, word)), Some((view, _))) => {
                    view.update(cx, |view, cx| view.change(window, cx, |editor, now| synonym::replace(editor, target, word, now)));
                }
                (Some(Choice::Teach(word, known)), _) => spelling::teach(word, *known, cx),
                (Some(Choice::Act(act)), _) => window.dispatch_action(act(), cx),
                // Later: AppKit asks the editor for its text at once, and here it is busy.
                #[cfg(target_os = "macos")]
                (Some(Choice::WritingTools), _) => {
                    cx.foreground_executor().spawn(async { lettera_editor::macos::show_writing_tools() }).detach();
                }
                (Some(Choice::Picture(edit)), _) => window.dispatch_action(Box::new(EditPicture(*edit)), cx),
                (Some(Choice::Table(edit)), _) => window.dispatch_action(Box::new(EditTable(*edit)), cx),
                _ => {}
            }
            cx.notify();
        });
        self.menu = Some((menu, events));
        cx.notify();
    }

    fn press(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match TOOLS[ix].about {
            About::Block => self.turn_into(Place::Under(self.turn.get()), window, cx),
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
            "right" | "down" => if now == last { 0 } else { now + 1 },
            "left" | "up" => now.checked_sub(1).unwrap_or(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        window.focus(&self.tools[there[next]], cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// Closes the field when the user is already elsewhere: a formula with nothing in it does not stay.
    fn close_link(&mut self, cx: &mut Context<Self>) {
        let (Some(link), Some((view, _))) = (self.link.take(), &self.view) else { return };
        let (Some(pos), view, window) = (link.formula, view.clone(), link.window) else { return };
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| view.run(window, cx, |tr| commands::drop_blank_formula(tr, pos)));
            });
        });
    }

    /// If it has something to say now, and the user is there.
    fn is_wanted(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.link.as_ref().is_some_and(|link| !link.field.focus_handle(cx).is_focused(window)) {
            // The user went elsewhere.
            self.close_link(cx);
        }
        let Some((view, _)) = &self.view else { return false };
        let (focus, view) = (view.focus_handle(cx), view.read(cx));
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

    /// Where it goes: under the middle of the text, or above it if there is no room.
    fn find_place(&self, window: &Window, cx: &mut App) -> Option<Point<Pixels>> {
        let (view, _) = self.view.as_ref()?;
        // Who writes an address sees it, also if the text is far.
        let far = self.link.is_some().then(|| point(window.viewport_size().width / 2., px(80.)));
        let formula = self.link.as_ref().and_then(|link| link.formula);
        let [start, end] = view.update(cx, |view, _| match formula {
            Some(pos) => [view.atom_bounds(pos, window); 2],
            None => view.selected_ends(window),
        });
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
            let is_on = on == Some(true);
            let (primary, hover) = (color(colors.primary), color(colors.foreground).opacity(0.05));
            let picture = |name, size| if is_on { sized(name, size, primary) } else { lit(name, size, colors) };
            let turn = self.turn.clone();
            let button = bare(("format", ix), texts.get(tool.label), colors)
                .debug_selector(|| format!("format-{}", tool.icon))
                .track_focus(&self.tools[ix])
                .group(LIT)
                .tooltip(hint(texts.get(tool.label)))
                .map(|button| if is_menu { button.w(px(38.)).h(px(22.)).min_h(px(22.)).gap_0p5() } else { button.size(px(26.)) })
                .when_some(on, |button, on| button.aria_toggled(if on { Toggled::True } else { Toggled::False }))
                .map(|button| if is_on { button.bg(primary.opacity(0.1)) } else { button.hover(move |s| s.bg(hover)) })
                .when(is_menu, |button| {
                    let is_open = self.menu.is_some();
                    button.aria_expanded(is_open).when(is_open, |button| button.bg(color(colors.foreground).opacity(0.08)))
                })
                // The keys stay in the text.
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(picture(if is_menu { block_icon(known.block) } else { tool.icon }, 14.))
                .when(is_menu, |button| {
                    button.child(picture("chevron-down", 10.)).child(canvas(move |bounds, _, _| turn.set(bounds), |_, _, _, _| {}).absolute().inset_0())
                })
                .on_click(cx.listener(move |this, _, window, cx| this.press(ix, window, cx)));
            let line = tool.apart.then(|| div().w(px(1.)).h(px(20.)).mx_0p5().bg(color(colors.border)).into_any_element());
            line.into_iter().chain([button.into_any_element()])
        });
        buttons.collect()
    }

    fn address(link: &Link, colors: &Palette, set: SharedString, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        let edge = color(if link.is_wrong { colors.destructive } else { colors.primary });
        let field = div().w(px(192.)).h(px(24.)).px_2().flex().items_center().overflow_hidden().rounded_sm().border_1().border_color(edge);
        vec![
            field.ml_1().bg(color(colors.secondary)).child(div().h(px(19.)).w_full().child(link.field.clone())).into_any_element(),
            controls::action("format-link-set", set.clone(), Tone::Primary, controls::Size::Small, colors)
                .debug_selector(|| "format-link-set".into())
                .mx_1()
                .text_size(px(12.))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(set)
                .on_click(cx.listener(|this, _, window, cx| this.set_link(window, cx)))
                .into_any_element(),
        ]
    }
}

/// The icon of a kind of block.
fn block_icon(block: CurrentBlock) -> &'static str {
    let icon = BLOCKS.iter().find(|(kind, ..)| block == CurrentBlock::One(*kind)).map(|(.., icon)| *icon);
    icon.unwrap_or("pilcrow")
}

/// Draws what a block is, by its grip.
pub(crate) fn paint_sign(node: &Node, place: Bounds<Pixels>, ink: Hsla, window: &mut Window, cx: &mut App) {
    let level = || node.attrs().get("level").and_then(|level| if let Value::Number(level) = *level { Some(level as u8) } else { None });
    let icon = match node.kind() {
        NodeType::Heading => match level() {
            Some(2) => "heading2",
            Some(3) => "heading3",
            _ => "heading1",
        },
        NodeType::BulletList => "list",
        NodeType::OrderedList => "list-ordered",
        NodeType::TaskList => "square-check-big",
        NodeType::Blockquote => "quote",
        NodeType::CodeBlock => "code",
        NodeType::Table => "table2",
        NodeType::Callout => "circle-alert",
        NodeType::Image => "image",
        kind => {
            let sign = match kind {
                NodeType::Paragraph => "¶",
                NodeType::MathBlock => "∑",
                _ => "·",
            };
            let font = gpui::Font { weight: gpui::FontWeight::SEMIBOLD, ..gpui::font("Inter") };
            let run = gpui::TextRun { len: sign.len(), font, color: ink, background_color: None, underline: None, strikethrough: None };
            let line = window.text_system().shape_line(sign.into(), px(13.), &[run], None);
            let height = px(19.5);
            let at = point(place.center().x - line.width / 2., place.center().y - height / 2.);
            let _ = line.paint(at, height, gpui::TextAlign::Left, None, window, cx);
            return;
        }
    };
    let icon_place = Bounds::centered_at(place.center(), gpui::size(px(16.), px(16.)));
    let _ = window.paint_svg(icon_place, crate::icons::path(icon).into(), None, Default::default(), ink, cx);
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
                .flex()
                .items_center()
                .gap_0p5()
                .h(HEIGHT)
                .px(px(4.))
                .rounded_xl()
                .shade(Shade::Deep)
                .border_1()
                .border_color(color(colors.border))
                .bg(color(colors.background).opacity(0.95))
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
        let handles = self.table_handles(&colors, window, cx);
        let picture = self.picture_handle(&colors, window, cx);
        div().absolute().size_0().children(handles).children(picture).children(bar).children(after).children(self.menu.as_ref().map(|(menu, _)| menu.clone()))
    }
}

impl LetteraWindow {
    /// The menu of the text, where the user clicked or by the cursor.
    pub(crate) fn open_context(&mut self, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let view = self.active_view(window, cx);
        self.format.update(cx, |bar, cx| {
            bar.look_at(view, cx);
            bar.open_context(at, window, cx);
        });
    }
}

impl LetteraWindow {
    /// Puts a formula in the line, or changes the one that is selected.
    pub(crate) fn insert_formula(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_view(window, cx).filter(|view| view.read(cx).can_write() && !view.read(cx).editor().is_plain()) else { return };
        if self.is_covered() {
            return;
        }
        let selected = |view: &EditorView| match view.editor().state().selection() {
            Selection::Node(pos) => view.editor().state().doc().node_at(pos).filter(|node| node.kind() == &NodeType::MathInline).map(|_| pos),
            _ => None,
        };
        if selected(view.read(cx)).is_none() {
            view.update(cx, |view, cx| view.run(window, cx, commands::insert_formula));
        }
        if let Some(pos) = selected(view.read(cx)) {
            self.format.update(cx, |bar, cx| {
                bar.look_at(Some(view), cx);
                bar.edit_formula(pos, window, cx);
            });
        }
    }

    /// Makes the block a formula or a diagram.
    /// Puts a note at the end of the document, and its number where the cursor is.
    pub(crate) fn insert_footnote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_view(window, cx).filter(|view| !view.read(cx).editor().is_plain()) else { return };
        // The same keys look in the folder, when they are not of the text.
        if !self.is_covered() && !view.focus_handle(cx).is_focused(window) {
            return self.search_folder(window, cx);
        }
        if !self.is_covered() {
            let (id, text) = (format!("fn-{}", uuid::Uuid::new_v4()), self.texts(cx).get("footnote.newText"));
            view.update(cx, |view, cx| view.run(window, cx, |tr| commands::add_footnote(tr, &id, &text)));
        }
    }

    pub(crate) fn turn_into_source(&mut self, kind: NodeType, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_view(window, cx).filter(|view| !view.read(cx).editor().is_plain()) else { return };
        if !self.is_covered() {
            view.update(cx, |view, cx| view.run(window, cx, |tr| commands::turn_into_source(tr, &kind)));
        }
    }
}
