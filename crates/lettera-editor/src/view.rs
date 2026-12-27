//! The editor as a GPUI view.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AvailableSpace, Bounds, ClipboardEntry, ClipboardItem, ContentMask, Context, CursorStyle,
    Element, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, ListAlignment,
    ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels,
    Point, Render, SharedString, Task, TextAlign, TextRun, UTF16Selection, Window, accesskit,
    canvas, div, fill, list, point, prelude::*, px, quad, size,
};
use lettera_doc::commands::{self, Done};
use lettera_doc::{Axis, Bias, Editor, Key, Node, Recording, Selection, Slice, State, Transaction};
use lettera_model::{Attrs, MarkType, NodeType, Value};

use crate::a11y::{Reading, RunIds, Spoken};
use crate::actions::*;
use crate::clipboard::Rich;
use crate::flow::{
    AROUND_CHECK, Flow, Formulas, Icon, PICTURE_RADIUS, Part, Placed, PlacedPicture, PlacedText,
    lay_out,
};
use crate::focus::{self, Fade, Lit, Typewriter};
use crate::formula::{Drawer, FormulaKind};
use crate::inline::Look;
use crate::layout::Caret;
use crate::motion::{self, Step};
use crate::pictures::{self, Extent, FindPicture, Name, Picture, Sizes};
use crate::spelling::Spelling;
use crate::style::Style;
use crate::syntax::{self, Progress, Tokens};

/// How long the colours of the code can take in a frame.
const COLORING: Duration = Duration::from_millis(4);
/// How long the cursor stays on, and then off.
const BLINK: Duration = Duration::from_millis(530);

/// What the editor tells to who shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorEvent {
    /// The document changed.
    Changed,
    /// The selection changed.
    Selected,
    /// Someone clicked on the formula that is at this position, in a line of text.
    Formula(usize),
    /// Someone wants to open a link.
    OpenLink(String),
    /// Someone wants to change the value of the variable at this position.
    Variable(usize),
    /// The code of a block was copied.
    CodeCopied,
    /// The mouse came on a link, or left it: see [`EditorView::link_place`].
    LinkHovered,
    /// Enter, in a field.
    Submitted,
    /// The size of a picture is known, so that of the document is another.
    Measured,
    /// Some pictures were pasted. The application keeps them somewhere, and then tells where with
    /// [`EditorView::insert_pictures`].
    Pictures(Vec<NewPicture>, Place),
    /// The keys moved a block: the place that it has now, from 1, and how many there are. None if it
    /// could not go further.
    BlockMoved(Option<(usize, usize)>),
    /// Someone clicked on the sign of a block, that has the cursor now: its menu opens below it.
    BlockMenu(Bounds<Pixels>),
    /// Someone wrote a slash in an empty paragraph, that is still empty: where the cursor is. Only
    /// after [`EditorView::set_slash`].
    Slash(Bounds<Pixels>),
}

/// A picture that is not in the document yet.
#[derive(Debug, Clone, PartialEq)]
pub enum NewPicture {
    /// A file, that stays where it is.
    File(PathBuf),
    /// A picture that is only in memory.
    Memory(gpui::Image),
}

/// A place in the document that something is for, when it is ready. It stays at its text while the
/// document changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place(u64);

/// Where something to put in the document comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// This editor, or another one like it.
    Ours,
    /// Another program: its text can be written in Markdown or in LaTeX.
    Elsewhere,
    /// A service that got the selected text, and gives back what takes its place.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Service,
}

/// A block of the document, the children of its root.
struct Block {
    /// The same as long as the block is there, even if its content changes.
    id: u64,
    node: Node,
    /// The layout, with the width that it was made for: no width if it is no longer good.
    flow: Option<(Option<Pixels>, Rc<Flow>)>,
    /// What a screen reader is told, with the layout that it comes from.
    reading: Option<(Option<Rc<Flow>>, Rc<Reading>)>,
    /// The colours of a line of code, and where the grammar is at its end.
    code: Option<(Tokens, Rc<syntax::State>)>,
    /// The parts that do not fade, when they do not depend on the cursor.
    lit: Option<Rc<[Range<usize>]>>,
}

/// The unit of a selection made with the mouse.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// What was selected when the button went down.
    from: usize,
    to: usize,
    clicks: usize,
}

/// The selected text, that the mouse is taking somewhere else.
#[derive(Debug, Clone, Copy)]
struct Carried {
    /// Where the button went down, in the window and in the document.
    from: (Point<Pixels>, usize),
    /// Where it would go; none until the mouse moves.
    to: Option<usize>,
}

/// An edge of the selected picture, that the mouse is taking to make it wider or narrower.
#[derive(Debug, Clone, Copy)]
struct Sizing {
    /// The position of the picture.
    pos: usize,
    /// Where the button went down, and 1 for the right edge or -1 for the left one.
    from: (Pixels, f32),
    /// How wide it was, and what it is in.
    width: (Pixels, Pixels),
    /// The share that it would have; none until the mouse moves.
    to: Option<f64>,
}

/// The least and the most that a picture can take of its column, in hundredths.
pub const PICTURE_SHARES: (f64, f64) = (10., 150.);

/// How near to an edge of a picture the mouse takes it, from out of it.
const EDGE: Pixels = px(6.);

/// What shows that an edge can be taken, and how far it is from the edge.
const SIDE: gpui::Size<Pixels> = gpui::Size {
    width: px(6.),
    height: px(48.),
};
const SIDE_INSET: Pixels = px(6.);

/// A block that the mouse took by its grip.
#[derive(Debug, Clone, Copy)]
struct Gripped {
    /// The block, and the height where the button went down.
    id: u64,
    from: Pixels,
    /// The block that it would go before; none until the mouse moves.
    to: Option<usize>,
}

/// What is at the left of a block, for the mouse: its sign and its grip, with the space around them, and how
/// far the box is from the text.
const HANDLE: gpui::Size<Pixels> = gpui::Size {
    width: px(68.),
    height: px(40.),
};
const HANDLE_AWAY: Pixels = px(88.);
/// Around the two, which are closer than this to what is over them.
const HANDLE_SPACE: Pixels = px(6.);
const SIGN: Pixels = px(28.);
const GRIP: Pixels = px(26.);

/// Draws what a block is, in the place of its sign.
pub type PaintSign = fn(&Node, Bounds<Pixels>, Hsla, &mut Window, &mut App);

/// The sign and the grip of a block.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Handle {
    ix: usize,
    sign: Bounds<Pixels>,
    grip: Bounds<Pixels>,
}

impl Handle {
    fn at(ix: usize, origin: Point<Pixels>) -> Self {
        let middle = origin.y + HANDLE.height / 2.;
        let sign = point(origin.x + HANDLE_SPACE, middle - SIGN / 2.);
        let grip = point(sign.x + SIGN + px(2.), middle - GRIP / 2.);
        Self {
            ix,
            sign: Bounds::new(sign, size(SIGN, SIGN)),
            grip: Bounds::new(grip, size(GRIP, GRIP)),
        }
    }

    fn part(&self, at: Point<Pixels>) -> Option<HandlePart> {
        if self.sign.contains(&at) {
            return Some(HandlePart::Sign);
        }
        self.grip.contains(&at).then_some(HandlePart::Grip)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandlePart {
    Sign,
    Grip,
}

/// Where a table is, and the cell of it that something is about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TablePlace {
    /// The whole table, also what is scrolled away.
    pub table: Bounds<Pixels>,
    /// The cell.
    pub cell: Bounds<Pixels>,
    /// Where the cell is in the document.
    pub pos: usize,
    /// What is seen of the document.
    pub view: Bounds<Pixels>,
}

/// A text that an input method is composing.
#[derive(Debug, Clone)]
struct Marked {
    range: Range<usize>,
    id: u32,
}

/// A plain text of one line, in a dialog or in a bar.
#[derive(Debug, Clone, Default)]
struct Field {
    label: SharedString,
    placeholder: SharedString,
    /// It has more than one line: Enter and the arrows are for it.
    is_area: bool,
}

/// An editor.
pub struct EditorView {
    focus: FocusHandle,
    field: Option<Field>,
    editor: Editor,
    style: Rc<Style>,
    blocks: Vec<Block>,
    /// The position of each block.
    starts: Vec<usize>,
    list: ListState,
    /// The blocks drawn in the last frame, and where.
    placed: HashMap<usize, (Point<Pixels>, Rc<Flow>)>,
    width: Pixels,
    marked: Option<Marked>,
    compositions: u32,
    /// The column that the cursor keeps going up and down.
    goal: Option<Pixels>,
    /// The cursor is at the end of the line, not at the start of the next.
    upstream: bool,
    drag: Option<Drag>,
    carried: Option<Carried>,
    /// If the blocks have a grip to move them with, and how their sign is drawn.
    grips: Option<PaintSign>,
    /// The mouse is over the document, and not over something that covers it.
    is_over: bool,
    /// The handle that is drawn.
    handle: Option<Handle>,
    gripped: Option<Gripped>,
    /// The mouse is on this part of it.
    on_handle: Option<HandlePart>,
    sizing: Option<Sizing>,
    /// The mouse is over an edge of the selected picture.
    on_edge: bool,
    /// Something is over the selected picture, that has its own frame.
    is_picture_covered: bool,
    /// The cursor has to be brought into view.
    reveal: bool,
    /// What a search found, in order, and which one it is at.
    found: Vec<(usize, usize)>,
    current: usize,
    spelling: Option<Spelling>,
    /// When a frame stops asking the spelling: the rest waits for the next one.
    checks_until: Instant,
    /// The last thing that happened is a change: the word at the cursor is not finished.
    writes: bool,
    clock: Instant,
    cursor_on: bool,
    blink: Option<Task<()>>,
    /// The end of a note that someone has just gone to.
    flash: Option<Flash>,
    /// The mouse is on the number of a note, or on a variable.
    on_link: bool,
    /// The block of code that has the mouse, and if it is on the button that copies it.
    on_code: Option<(usize, bool)>,
    /// The one that was just copied.
    copied: Option<(usize, Task<()>)>,
    find_picture: Option<FindPicture>,
    /// The places that wait for something: their ends.
    places: Vec<(Place, usize, usize)>,
    last_place: u64,
    /// The pictures that this editor holds, by their `src`.
    loaded: HashMap<Name, pictures::Origin>,
    snippets: Rc<[Snippet]>,
    slash: bool,
    hints: Hints,
    /// The link under the mouse, from its start to its end.
    over_link: Option<(usize, usize)>,
    sizes: Sizes,
    formulas: Formulas,
    last_block: u64,
    language: Option<String>,
    /// The nodes given to the screen reader.
    spoken: RunIds,
    /// What this is, if it is only to be read.
    read_only: Option<SharedString>,
    /// What a screen reader calls it, such as the name of the file.
    name: Option<SharedString>,
    /// Escape was the last key: Tab goes out of the document, for who has only the keyboard.
    escaped: bool,
    /// The colours of a file of code.
    code: Option<Progress>,
    loading: Option<Task<()>>,
    fade: Option<Fade>,
    typewriter: Option<Typewriter>,
    /// The space above and below the document.
    around: (Pixels, Pixels),
}

impl EventEmitter<EditorEvent> for EditorView {}

fn height_of(
    doc: &Node,
    style: &Style,
    width: Pixels,
    look: (&Sizes, Formulas),
    window: &Window,
) -> Pixels {
    let mut previous = None;
    let mut height = Pixels::ZERO;
    for block in doc.content().iter() {
        height += lay_out((block, None), previous, width, style, look, None, window).height;
        previous = Some(block);
    }
    height
}

/// Where the button that copies a block of code is.
fn copy_button(code: Bounds<Pixels>) -> Bounds<Pixels> {
    let side = px(28.);
    let place = point(code.right() - px(8.) - side, code.top() + px(8.));
    Bounds::new(place, size(side, side))
}

/// How long the button says that it copied.
const COPIED: Duration = Duration::from_secs(2);

/// What is said where there is no text yet.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    /// In a document with nothing in it.
    pub document: SharedString,
    /// On the empty last line of a callout, where Enter leaves it.
    pub callout: SharedString,
    /// The same, in a quote.
    pub quote: SharedString,
}

/// The end of a note that is lit.
struct Flash {
    pos: usize,
    /// From 1 to 0.
    strength: f32,
    _task: Task<()>,
}

/// How long it is lit, and how often it changes.
const FLASH: Duration = Duration::from_secs(2);
const FLASH_STEP: Duration = Duration::from_millis(33);

/// The sign in the box of a task that is done. It is drawn: the fonts of the text may not have it.
fn paint_tick(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let side = bounds.size.width;
    let at = |x: f32, y: f32| bounds.origin + point(side * x, side * y);
    let mut path = PathBuilder::stroke(side * 0.12);
    path.move_to(at(0.25, 0.53));
    path.line_to(at(0.43, 0.71));
    path.line_to(at(0.76, 0.31));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl EditorView {
    /// An editor for a document.
    pub fn new(doc: Node, style: Style, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with(Editor::new(State::new(doc)), style, window, cx)
    }

    /// An editor for a plain text, as [`lettera_doc::plain::document`] makes it. `tab` is what Tab
    /// writes.
    pub fn plain(
        doc: Node,
        tab: &str,
        style: Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with(Editor::plain(doc, tab), style, window, cx)
    }

    /// A field for a text of one line, as [`lettera_doc::plain::document`] makes it. `label` is for who does not see it, and `placeholder` is what
    /// it shows when it is empty. The keys that a field does not need go to what is around it.
    pub fn field(
        doc: Node,
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        style: Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::with(Editor::plain(doc, ""), style, window, cx);
        view.field = Some(Field {
            label: label.into(),
            placeholder: placeholder.into(),
            is_area: false,
        });
        // Among the buttons around it: Tab arrives here, and goes on.
        view.focus = view.focus.clone().tab_index(0).tab_stop(true);
        view.select_text(window, cx);
        view
    }

    /// Gives a field the same words in another language.
    pub fn set_words(
        &mut self,
        label: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = &mut self.field {
            (field.label, field.placeholder) = (label.into(), placeholder.into());
            cx.notify();
        }
    }

    /// Lets a field have more than one line. Enter makes a new one, and with Cmd or Ctrl it is as
    /// Enter in the others.
    pub fn with_lines(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.is_area = true;
        }
        self
    }

    /// Selects the whole text of a field, if there is one: who writes replaces it.
    pub fn select_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.text().is_empty() {
            self.select(Selection::All, window, cx);
        }
    }

    /// Puts the cursor after the text: who writes goes on with it.
    pub fn go_to_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let end = Selection::at_end(self.doc());
        self.select(end, window, cx);
    }

    /// The text of a plain editor.
    pub fn text(&self) -> String {
        lettera_doc::plain::text(self.doc().content())
    }

    /// The text of the blocks that are drawn, as it is read: with the values of the variables.
    pub fn shown_text(&self) -> String {
        let mut blocks: Vec<_> = self.placed.iter().collect();
        blocks.sort_by_key(|(ix, _)| **ix);
        let texts = blocks.iter().flat_map(|(_, (_, flow))| &flow.texts);
        let texts = texts.filter(|text| !text.label);
        let lines: Vec<&str> = texts.map(|text| text.text.inline.text.as_ref()).collect();
        lines.join("\n")
    }

    fn with(editor: Editor, style: Style, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |this, _window, cx| {
            #[cfg(target_os = "macos")]
            crate::macos::set_editor(cx.weak_entity(), _window, cx);
            this.blink(cx);
        })
        .detach();
        cx.on_blur(&focus, window, |this, _, cx| {
            this.blink = None;
            cx.notify();
        })
        .detach();
        cx.on_release(|this, cx| this.release_pictures(None, cx))
            .detach();
        let around = (style.top, style.bottom);
        let mut view = EditorView {
            focus,
            field: None,
            editor,
            style: Rc::new(style),
            blocks: Vec::new(),
            starts: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            placed: HashMap::new(),
            width: Pixels::ZERO,
            marked: None,
            compositions: 0,
            goal: None,
            upstream: false,
            drag: None,
            carried: None,
            grips: None,
            is_over: false,
            handle: None,
            gripped: None,
            on_handle: None,
            sizing: None,
            is_picture_covered: false,
            on_edge: false,
            reveal: false,
            found: Vec::new(),
            current: 0,
            spelling: None,
            checks_until: Instant::now(),
            writes: false,
            clock: cx.background_executor().now(),
            cursor_on: true,
            blink: None,
            flash: None,
            on_link: false,
            on_code: None,
            copied: None,
            find_picture: None,
            places: Vec::new(),
            last_place: 0,
            loaded: HashMap::new(),
            snippets: Rc::new([]),
            slash: false,
            hints: Hints::default(),
            over_link: None,
            sizes: Sizes::new(),
            formulas: Formulas {
                split: false,
                drawn: cx.has_global::<Drawer>(),
                open: None,
            },
            last_block: 0,
            language: None,
            spoken: Rc::default(),
            read_only: None,
            name: None,
            escaped: false,
            code: None,
            loading: None,
            fade: None,
            typewriter: None,
            around,
        };
        view.sync();
        view
    }

    /// The document being edited. To change it, use [`EditorView::run`].
    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// The look.
    pub fn style(&self) -> &Style {
        &self.style
    }

    /// Changes the look.
    pub fn set_style(&mut self, mut style: Style, cx: &mut Context<Self>) {
        // They are of the document, and not of how it looks.
        style.variables = self.style.variables.clone();
        self.restyle(style, cx);
    }

    /// Gives the values of the variables, by their name.
    pub fn set_variables(
        &mut self,
        variables: Option<Rc<BTreeMap<String, String>>>,
        cx: &mut Context<Self>,
    ) {
        if self.style.variables != variables {
            let style = Style {
                variables,
                ..(*self.style).clone()
            };
            self.restyle(style, cx);
        }
    }

    fn restyle(&mut self, style: Style, cx: &mut Context<Self>) {
        if *self.style != style {
            self.style = Rc::new(style);
            for block in &mut self.blocks {
                block.flow = None;
            }
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Fades the document around what is being written, or stops.
    pub fn set_fade(&mut self, fade: Option<Fade>, cx: &mut Context<Self>) {
        self.fade = fade;
        for block in &mut self.blocks {
            block.lit = None;
        }
        cx.notify();
    }

    /// Keeps the line with the cursor at the same height, or stops.
    pub fn set_typewriter(&mut self, typewriter: Option<Typewriter>, cx: &mut Context<Self>) {
        if self.typewriter != typewriter {
            self.typewriter = typewriter;
            self.reveal = true;
            cx.notify();
        }
    }

    /// What fades, if something does.
    pub fn fade(&self) -> Option<&Fade> {
        self.fade.as_ref()
    }

    /// The typewriter, if it is on.
    pub fn typewriter(&self) -> Option<Typewriter> {
        self.typewriter
    }

    /// The first and the last line can be at the height of a typewriter, too.
    fn make_space(&mut self, window: &Window) {
        let height = window.viewport_size().height;
        let below = height * self.style.bottom_share;
        let mut around = (self.style.top, self.style.bottom.max(below));
        if let Some(Typewriter { position, .. }) = self.typewriter {
            around.0 = around.0.max(height * position);
            around.1 = around.1.max(height * (1. - position));
        }
        if self.around != around {
            self.around = around;
            let count = self.blocks.len();
            self.list.remeasure_items(0..1);
            self.list.remeasure_items(count - 1..count);
        }
    }

    /// The block with the cursor, or with the start of the selection.
    fn active_block(&self) -> usize {
        let (anchor, _) = self.editor.state().selection().anchor_head(self.doc());
        self.starts
            .partition_point(|start| *start <= anchor)
            .saturating_sub(1)
    }

    /// How much is left of a block that fades as a whole.
    pub(crate) fn faded(&self, ix: usize) -> Option<f32> {
        let fade = self.fade.as_ref()?;
        (!matches!(fade.lit, Lit::Parts(_)) && ix != self.active_block()).then_some(fade.opacity)
    }

    /// The parts of a block that do not fade, from its start, if the rest of it does.
    pub(crate) fn lit(&mut self, ix: usize) -> Option<Rc<[Range<usize>]>> {
        let lit = self.fade.as_ref()?.lit.clone();
        let find = match lit {
            Lit::Block => return None,
            Lit::Parts(find) => {
                let block = &mut self.blocks[ix];
                let node = &block.node;
                let lit = block
                    .lit
                    .get_or_insert_with(|| focus::parts(node, &find).into());
                return Some(lit.clone());
            }
            Lit::Around(find) => find,
        };
        if ix != self.active_block() {
            return None;
        }
        let (anchor, _) = self.editor.state().selection().anchor_head(self.doc());
        let here = self.doc().resolve(anchor).ok()?;
        // Not on a picture, or on a formula of its own.
        if !here.parent().is_textblock() {
            return None;
        }
        let start = here.start(here.depth());
        let from = start - self.starts[ix];
        let found = find(here.parent(), anchor - start);
        Some(
            found
                .map(|r| from + r.start..from + r.end)
                .into_iter()
                .collect(),
        )
    }

    /// Makes it a text that can be read, selected and copied, and not changed: only
    /// [`EditorView::follow`] gives it another one. `label` is for who does not see it.
    pub fn set_read_only(&mut self, label: impl Into<SharedString>) {
        self.read_only = Some(label.into());
    }

    /// What a screen reader calls this document.
    pub fn set_name(&mut self, name: impl Into<SharedString>) {
        self.name = Some(name.into());
    }

    /// Where the blocks are seen.
    pub fn viewport(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    /// How tall each block is: a guess from how long it is, for those that were never shown.
    fn tall(&self) -> impl Iterator<Item = Pixels> + '_ {
        let letters = (self.width / (self.style.size * 0.5)).max(20.);
        let line = self.style.size * self.style.line_height;
        let gap = self.style.size * self.style.paragraph_gap;
        let end = self.doc().content().size();
        self.blocks.iter().enumerate().map(move |(ix, block)| {
            if let Some((_, flow)) = &block.flow {
                return flow.height;
            }
            let next = self.starts.get(ix + 1).copied().unwrap_or(end);
            let long = next.saturating_sub(self.starts[ix]) as f32;
            line * (long / letters).ceil().max(1.) + gap
        })
    }

    /// How far the document has gone by and how far it can go, for a bar.
    pub fn scrolled(&self) -> (Pixels, Pixels) {
        let top = self.list.logical_scroll_top();
        let (mut at, mut all) = (Pixels::ZERO, Pixels::ZERO);
        for (ix, high) in self.tall().enumerate() {
            if ix == top.item_ix {
                at = all + top.offset_in_item;
            }
            all += high;
        }
        if top.item_ix >= self.blocks.len() {
            at = all;
        }
        let most = all + self.around.0 + self.around.1 - self.viewport().size.height;
        (at.min(most.max(Pixels::ZERO)), most.max(Pixels::ZERO))
    }

    /// Goes to a place told in the same way.
    pub fn scroll_to(&mut self, to: Pixels, cx: &mut Context<Self>) {
        let mut left = to.max(Pixels::ZERO);
        let mut item_ix = 0;
        for high in self.tall() {
            if left < high {
                break;
            }
            left -= high;
            item_ix += 1;
        }
        let last = self.blocks.len().saturating_sub(1);
        if item_ix > last {
            (item_ix, left) = (last, Pixels::ZERO);
        }
        self.list.scroll_to(gpui::ListOffset {
            item_ix,
            offset_in_item: left,
        });
        cx.notify();
    }

    /// The first block that is shown, counting from 0, and the part of it that has gone by.
    pub fn first_shown(&self) -> f32 {
        let top = self.list.logical_scroll_top();
        let flow = self
            .blocks
            .get(top.item_ix)
            .and_then(|block| block.flow.as_ref());
        let gone = flow.map_or(0., |(_, flow)| top.offset_in_item / flow.height.max(px(1.)));
        top.item_ix as f32 + gone.clamp(0., 1.)
    }

    /// How tall a document would be with another look and another width, without the space around it.
    pub fn height_with(&self, style: &Style, width: Pixels, window: &Window) -> Pixels {
        height_of(
            self.doc(),
            style,
            width,
            (&self.sizes, self.formulas),
            window,
        )
    }

    /// The same for a document that no editor shows.
    pub fn height(doc: &Node, style: &Style, width: Pixels, window: &Window) -> Pixels {
        let look = (&Sizes::default(), Formulas::default());
        height_of(doc, style, width, look, window)
    }

    /// How tall what can be seen is, and how tall are some of the blocks. None before the first frame.
    pub fn heights(&mut self, blocks: Range<usize>, window: &Window) -> Option<(Pixels, Pixels)> {
        let visible = self.list.viewport_bounds().size.height;
        if self.width == Pixels::ZERO || visible == Pixels::ZERO {
            return None;
        }
        let end = blocks.end.min(self.blocks.len());
        let mut all = Pixels::ZERO;
        for ix in blocks.start..end {
            all += self.block_height(ix, window);
        }
        Some((visible, all))
    }

    /// Puts at the top what is at some distance below the start of a block.
    pub fn scroll_to_block(
        &mut self,
        mut block: usize,
        mut below: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        while block + 1 < self.blocks.len() {
            let height = self.block_height(block, window);
            if below < height {
                break;
            }
            below -= height;
            block += 1;
        }
        self.list.scroll_to(gpui::ListOffset {
            item_ix: block,
            offset_in_item: below,
        });
        // Who asks for a place does not want that of the cursor.
        self.reveal = false;
        cx.notify();
    }

    /// Scrolls down, or up if the distance is negative.
    pub fn scroll_by(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        self.list.scroll_by(distance);
        cx.notify();
    }

    /// Changes what typing does by itself.
    pub fn set_typing(&mut self, typing: lettera_doc::Typing) {
        self.editor.typing = typing;
    }

    /// Whether a slash in an empty paragraph asks for a menu, instead of being written.
    pub fn set_slash(&mut self, asks: bool) {
        self.slash = asks;
    }

    /// Where the slash that was just written asks for a menu.
    fn slash_menu(&mut self, window: &Window) -> Option<Bounds<Pixels>> {
        let Selection::Text { anchor, head } = self.editor.state().selection() else {
            return None;
        };
        let at = self.doc().resolve(head).ok()?;
        let empty = at.parent().kind() == &NodeType::Paragraph && at.parent().content().size() == 0;
        if !self.slash || anchor != head || !empty {
            return None;
        }
        self.position_bounds(head, false, window)
    }

    /// The abbreviations of the user, and what each stands for, in one line.
    pub fn set_abbreviations(&mut self, short: std::sync::Arc<[(String, String)]>) {
        self.editor.abbreviations = short;
    }

    /// Shows the source of the diagrams above them, always, or only while it is being written.
    pub fn set_split_diagrams(&mut self, split: bool, cx: &mut Context<Self>) {
        if self.formulas.split != split {
            self.formulas.split = split;
            for block in &mut self.blocks {
                block.flow = None;
            }
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Which words are wrong, or none if nobody looks for them.
    pub fn set_spelling(&mut self, spelling: Option<Spelling>, cx: &mut Context<Self>) {
        if self.spelling != spelling {
            self.spelling = spelling;
            cx.notify();
        }
    }

    /// The wrong word that the cursor is in, or that is selected: where it is, and how it is written.
    pub fn wrong_word(&mut self, window: &Window) -> Option<(usize, usize, String)> {
        let spelling = self.spelling.clone()?;
        let selection = self.editor.state().selection();
        if !matches!(selection, Selection::Text { .. }) {
            return None;
        }
        let (from, to) = selection.range(self.doc());
        let ix = self.block_of(from);
        let flow = self.flow(ix, self.width, window);
        let text = Self::text_at(&flow, from - self.starts[ix])?;
        let (start, inline) = (self.starts[ix] + text.start, &text.text.inline);
        let wrong = text.text.wrong(&spelling, &self.style);
        let mut words = wrong.iter().map(|word| {
            let place = start + inline.unit(word.start)..start + inline.unit(word.end);
            (place, &inline.text[word.clone()])
        });
        let (place, word) = words.find(|(word, _)| word.start <= from && to <= word.end)?;
        Some((place.start, place.end, word.to_owned()))
    }

    /// The snippets that Tab and the space put in place of their abbreviations.
    pub fn set_snippets(&mut self, snippets: Vec<Snippet>) {
        self.snippets = snippets.into();
    }

    /// The language of a plain text, by its name or by the end of its files: its words get their
    /// colours.
    pub fn set_syntax(&mut self, language: Option<&str>, cx: &mut Context<Self>) {
        if self.code.as_ref().map(|code| code.language.as_str()) == language {
            return;
        }
        for block in &mut self.blocks {
            if block.code.take().is_some() {
                block.flow = None;
            }
        }
        self.code = language.map(|language| Progress {
            language: language.to_owned(),
            ..Progress::default()
        });
        cx.notify();
    }

    /// The pieces of the first text of a block, with their colours.
    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    pub(crate) fn colors_of(&self, ix: usize) -> Vec<(String, gpui::Hsla)> {
        let flow = &self.blocks[ix].flow.as_ref().unwrap().1;
        let inline = &flow.texts[0].text.inline;
        let piece = |item: &crate::inline::Item| {
            (inline.text[item.bytes.clone()].to_owned(), item.look.color)
        };
        inline.items.iter().map(piece).collect()
    }

    /// The colours of each line of code, when they are all done.
    #[cfg(test)]
    pub(crate) fn code_lines(&self) -> Option<Vec<Tokens>> {
        self.code
            .as_ref()
            .filter(|code| code.done >= self.blocks.len())?;
        let tokens = |block: &Block| Some(block.code.as_ref()?.0.clone());
        self.blocks.iter().map(tokens).collect()
    }

    /// Gives the colours to the lines that miss them, for a while: the rest waits for the next frame.
    fn color(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_missing = self
            .code
            .as_ref()
            .is_some_and(|code| code.done < self.blocks.len())
            || self.placed.values().any(|(_, flow)| flow.uncolored);
        if !is_missing {
            return;
        }
        if !syntax::is_ready() {
            if self.loading.is_none() {
                let load = cx.background_spawn(async { syntax::load() });
                self.loading = Some(cx.spawn(async move |this, cx| {
                    load.await;
                    this.update(cx, |this, cx| {
                        for block in &mut this.blocks {
                            if let Some((width, flow)) = &mut block.flow
                                && flow.uncolored
                            {
                                *width = None;
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                }));
            }
            return;
        }
        let Some(code) = &mut self.code else { return };
        let Some(start) = syntax::State::of_file(&code.language) else {
            // An unknown language: there is nothing to do.
            code.done = self.blocks.len();
            return;
        };
        let until = Instant::now() + COLORING;
        while code.done < self.blocks.len() && Instant::now() < until {
            let ix = code.done;
            let before = ix
                .checked_sub(1)
                .and_then(|ix| self.blocks[ix].code.as_ref());
            let mut state = before.map_or_else(|| start.clone(), |(_, state)| (**state).clone());
            let block = &mut self.blocks[ix];
            let tokens = state.line(&block.node.text_content());
            let old = block.code.take();
            let same = old.as_ref().is_some_and(|(_, old)| **old == state);
            if old.is_none_or(|(old, _)| old != tokens)
                && let Some((width, _)) = &mut block.flow
            {
                *width = None;
            }
            // Most of the lines end as the one before.
            let state = match ix
                .checked_sub(1)
                .and_then(|ix| self.blocks[ix].code.as_ref())
            {
                Some((_, before)) if **before == state => before.clone(),
                _ => Rc::new(state),
            };
            self.blocks[ix].code = Some((tokens, state));
            code.step(same);
        }
        if code.done < self.blocks.len() {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
    }

    /// How to find the pictures. Without it, they are shown as empty frames.
    pub fn set_pictures(&mut self, find: FindPicture, cx: &mut Context<Self>) {
        self.find_picture = Some(find);
        self.release_pictures(None, cx);
        cx.notify();
    }

    /// Where the picture of a node is read from.
    pub fn picture_source(&self, node: &Node) -> Option<gpui::Resource> {
        self.find_picture.as_ref().and_then(|find| find(node))
    }

    /// Now the size of a picture is known, or what is wrong with it: the blocks that have it are laid out again.
    pub(crate) fn picture_loaded(
        &mut self,
        name: &Name,
        own: Result<Extent, SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.sizes.insert(name.clone(), own);
        for (ix, block) in self.blocks.iter_mut().enumerate() {
            let Some((width, flow)) = &mut block.flow else {
                continue;
            };
            if flow.pictures.iter().any(|picture| picture.name == *name) {
                *width = None;
                self.list.remeasure_items(ix..ix + 1);
            }
        }
        cx.emit(EditorEvent::Measured);
        cx.notify();
    }

    /// Forgets the pictures that no block near the screen has; all of them, without a window.
    fn release_pictures(&mut self, mut window: Option<&mut Window>, cx: &mut App) {
        if self.loaded.is_empty() {
            return;
        }
        let shown: HashSet<&Name> = self
            .blocks
            .iter()
            .filter(|_| window.is_some())
            .filter_map(|block| block.flow.as_ref())
            .flat_map(|(_, flow)| flow.pictures.iter().map(|picture| &picture.name))
            .collect();
        let gone = |name: &Name, _: &mut pictures::Origin| !shown.contains(name);
        for (_, resource) in self.loaded.extract_if(gone) {
            pictures::release(&resource, window.as_deref_mut(), cx);
        }
    }

    fn paint_pictures(
        &mut self,
        flow: &Flow,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let visible = window.content_mask().bounds;
        for picture in &flow.pictures {
            let PlacedPicture { bounds, name, .. } = picture;
            let bounds = *bounds + origin;
            if !bounds.intersects(&visible) {
                continue;
            }
            let resource = match self.loaded.get(name) {
                Some(resource) => resource.clone(),
                None => {
                    let resource = match name {
                        Name::Formula(formula) => pictures::Origin::Formula(formula.clone()),
                        // One that will come.
                        Name::Picture(address) if address.is_empty() => continue,
                        Name::Picture(_) => {
                            let Some(found) = self.picture_source(&picture.node) else {
                                if self.find_picture.is_some() && !self.sizes.contains_key(name) {
                                    let (view, name) = (cx.entity(), name.clone());
                                    let nothing = Err(SharedString::default());
                                    cx.defer(move |cx| {
                                        view.update(cx, |this, cx| {
                                            this.picture_loaded(&name, nothing, cx)
                                        });
                                    });
                                }
                                continue;
                            };
                            pictures::Origin::Picture(found)
                        }
                    };
                    pictures::hold(&resource, cx);
                    self.loaded.insert(name.clone(), resource.clone());
                    resource
                }
            };
            let Some(picture) = window.use_asset::<Picture>(&resource, cx) else {
                continue;
            };
            let extent = picture.as_ref().map(|picture| picture.extent);
            let extent = extent.map_err(Clone::clone);
            if self.sizes.get(name) != Some(&extent) {
                let name = name.clone();
                // Not while a frame is being drawn.
                let view = cx.entity();
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| this.picture_loaded(&name, extent, cx));
                });
                continue;
            }
            let Ok(picture) = picture else {
                continue;
            };
            if matches!(name, Name::Formula(_)) {
                // Not between two pixels, or it would not be sharp.
                let bounds =
                    Bounds::new(bounds.origin.map(|at| window.pixel_snap(at)), bounds.size);
                let corners = gpui::Corners::default();
                let _ = window.paint_image(bounds, bounds, corners, picture.image, 0, false);
                continue;
            }
            let corners = gpui::Corners::all(PICTURE_RADIUS);
            // A picture that is enlarged takes, at its edges, a little of the one that is beside it
            // on the graphics card: that line stays out.
            let scale = window.scale_factor();
            let on_screen = |side: Pixels| (side * scale).round() / scale;
            let bounds = Bounds::from_corners(
                bounds.origin.map(on_screen),
                bounds.bottom_right().map(on_screen),
            );
            let point = bounds.size.width * scale / picture.image.size(0).width.0.max(1) as f32;
            let edge = (point / 2. - px(0.5)).ceil().clamp(px(0.), px(2.)) / scale;
            let mask = ContentMask {
                bounds: bounds.inset(edge),
            };
            window.with_content_mask(Some(mask), |window| {
                // If there is no room for it on the graphics card, the frame stays empty.
                let _ = window.paint_image(bounds, bounds, corners, picture.image, 0, false);
            });
        }
    }

    /// The language of the document, for who reads it aloud: a tag such as `it` or `en-GB`.
    pub fn set_language(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        self.language = language;
        cx.notify();
    }

    fn now(&self, cx: &App) -> u64 {
        cx.background_executor()
            .now()
            .duration_since(self.clock)
            .as_millis() as u64
    }

    fn doc(&self) -> &Node {
        self.editor.state().doc()
    }

    // Keeping the blocks as the document is

    /// Goes to the blocks of the document as it is now. Those that did not change are kept.
    fn sync(&mut self) {
        let doc = self.editor.state().doc().clone();
        let new = doc.content().nodes();
        let old = &self.blocks;
        let same = |(a, b): &(&Block, &Node)| a.node.is_same(b);
        let first = old.iter().zip(new).take_while(same).count();
        let room = old.len().min(new.len()) - first;
        let last = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(room)
            .take_while(same)
            .count();
        let (old_end, new_end) = (old.len() - last, new.len() - last);
        if first < old_end || first < new_end {
            let mut before = self
                .blocks
                .splice(first..old_end, [])
                .collect::<Vec<_>>()
                .into_iter();
            let last_block = &mut self.last_block;
            let changed = new[first..new_end].iter().map(|node| {
                let old = before.next();
                Block {
                    code: None,
                    lit: None,
                    id: old.as_ref().map(|b| b.id).unwrap_or_else(|| {
                        *last_block += 1;
                        *last_block
                    }),
                    node: node.clone(),
                    // The old layout still has the texts that did not change.
                    flow: old.and_then(|b| b.flow).map(|(_, flow)| (None, flow)),
                    reading: None,
                }
            });
            let changed: Vec<_> = changed.collect();
            self.blocks.splice(first..first, changed);
            if let Some(code) = &mut self.code {
                code.changed(first..old_end, new_end);
            }
            // The list keeps its place only if the blocks that changed are still there.
            let kept = first + (old_end - first).min(new_end - first);
            self.list.remeasure_items(first..kept);
            if old_end != new_end {
                self.list.splice(kept..old_end, new_end - kept);
                self.placed.retain(|ix, _| *ix < kept);
            }
            // The space above a block depends on the one before.
            if let Some(next) = self.blocks.get_mut(new_end) {
                if let Some((width, _)) = &mut next.flow {
                    *width = None;
                }
                self.list.remeasure_items(new_end..new_end + 1);
            } else if new_end > 0 {
                // The space below the document is of the last one.
                self.list.remeasure_items(new_end - 1..new_end);
            }
        }
        let mut pos = 0;
        self.starts.clear();
        self.starts.extend(new.iter().map(|node| {
            pos += node.size();
            pos - node.size()
        }));
    }

    /// The block that contains a position.
    fn block_of(&self, pos: usize) -> usize {
        self.starts.partition_point(|start| *start <= pos).max(1) - 1
    }

    /// The width of the lines at the top and at the left of each cell.
    #[cfg(test)]
    pub(crate) fn cell_lines(&self) -> Vec<(Pixels, Pixels)> {
        let flows = self.blocks.iter().filter_map(|block| block.flow.as_ref());
        let cells = |quad: &crate::flow::Quad| (quad.border_width.top, quad.border_width.left);
        flows
            .flat_map(|(_, flow)| flow.quads.iter().map(cells))
            .collect()
    }

    /// Where the lines of the texts that are not of the document are, and how wide they can be.
    #[cfg(test)]
    pub(crate) fn label_lines(&self) -> Vec<(Pixels, Pixels, Pixels)> {
        let flows = self.blocks.iter().filter_map(|block| block.flow.as_ref());
        let labels = flows.flat_map(|(_, flow)| flow.texts.iter().filter(|text| text.label));
        labels
            .flat_map(|label| {
                let lines = label.text.paragraph.lines.iter();
                lines.map(|line| (line.from(), line.to(), label.width))
            })
            .collect()
    }

    /// The layout of a block.
    fn flow(&mut self, ix: usize, width: Pixels, window: &Window) -> Rc<Flow> {
        let above = ix.checked_sub(1).map(|ix| self.blocks[ix].node.clone());
        let block = &mut self.blocks[ix];
        if let Some((made_for, flow)) = &block.flow
            && *made_for == Some(width)
        {
            return flow.clone();
        }
        let old = block.flow.take().map(|(_, flow)| flow);
        let tokens = block.code.as_ref().map(|(tokens, _)| tokens);
        let base = self.starts[ix];
        let formulas = Formulas {
            open: self.formulas.open.and_then(|open| open.checked_sub(base)),
            ..self.formulas
        };
        let flow = lay_out(
            (&block.node, tokens),
            above.as_ref(),
            width,
            &self.style,
            (&self.sizes, formulas),
            old.as_deref(),
            window,
        );
        let flow = Rc::new(flow);
        block.flow = Some((Some(width), flow.clone()));
        flow
    }

    /// The text of a block that contains a position, given from the start of the block.
    fn text_at(flow: &Flow, pos: usize) -> Option<&PlacedText> {
        let mut texts = flow.texts.iter().filter(|text| !text.label);
        texts.find(|text| text.start <= pos && pos <= text.start + text.size())
    }

    /// Where the cursor is drawn for a position, from the origin of its block.
    fn caret(
        &mut self,
        pos: usize,
        upstream: bool,
        window: &Window,
    ) -> Option<(usize, Bounds<Pixels>)> {
        let ix = self.block_of(pos);
        let flow = self.flow(ix, self.width, window);
        let pos = pos - self.starts[ix];
        let text = Self::text_at(&flow, pos)?;
        let byte = text.text.inline.byte(pos - text.start);
        Some((
            ix,
            text.text.paragraph.caret(Caret { byte, upstream }) + text.at,
        ))
    }

    // Changing the document and the selection

    /// Runs a command on the document. False if it had nothing to do.
    pub fn run(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        command: impl FnOnce(&mut Transaction) -> Done,
    ) -> bool {
        let now = self.now(cx);
        self.edit(window, cx, |editor| editor.run(now, command))
    }

    /// The same, for what needs the whole editor. It also gets the time of now, for the history.
    pub fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Editor, u64) -> Done,
    ) -> bool {
        let now = self.now(cx);
        self.edit(window, cx, |editor| change(editor, now))
    }

    /// Where the link goes that the cursor is in, or that all the selected text is of.
    pub fn link(&self) -> Option<String> {
        commands::link(&self.editor.state().transaction()).ok()?
    }

    /// If the user is selecting with the mouse now.
    pub fn is_selecting(&self) -> bool {
        self.drag.is_some() || self.carried.is_some() || self.gripped.is_some()
    }

    /// Where the selected text starts and ends in the window, each one only if it is on the screen.
    pub fn selected_ends(&mut self, window: &Window) -> [Option<Bounds<Pixels>>; 2] {
        let ranges = self.editor.state().selection().ranges(self.doc());
        let from = ranges.iter().map(|range| range.0).min();
        let to = ranges.iter().map(|range| range.1).max();
        let shown = self.list.viewport_bounds();
        [(from, Bias::After), (to, Bias::Before)].map(|(pos, side)| {
            // The ends of a cell, or of the whole document, are not in the text.
            let near = Selection::near(&self.doc().resolve(pos?).ok()?, side);
            let (first, last) = near.range(self.doc());
            let (pos, upstream) = match side {
                Bias::After => (first, false),
                Bias::Before => (last, from < to),
            };
            self.position_bounds(pos, upstream, window)
                .filter(|end| end.bottom() > shown.top() && end.top() < shown.bottom())
        })
    }

    /// The table that a point of the window is in, or that the cursor is in.
    pub fn table_place(&self, at: Option<Point<Pixels>>) -> Option<TablePlace> {
        if let Some(at) = at {
            let (ix, origin, flow) = self.block_at(at.y)?;
            let under = flow
                .parts
                .iter()
                .filter(|part| part.part == Part::Cell && part.bounds.contains(&(at - origin)));
            // The smallest is the innermost.
            let cell = under.min_by(|a, b| a.bounds.size.height.cmp(&b.bounds.size.height))?;
            return self.cell_place(self.starts[ix] + cell.pos);
        }
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let around = self.doc().resolve(head).ok()?;
        let is_cell = |depth: &usize| {
            matches!(
                around.node(*depth).kind(),
                NodeType::TableCell | NodeType::TableHeader
            )
        };
        let own = (1..=around.depth())
            .rev()
            .find(is_cell)
            .map(|depth| around.before(depth));
        // Cells that are selected have the position in the row.
        self.cell_place(own.unwrap_or(head))
    }

    /// The table with the cell that is at a position of the document.
    pub fn cell_place(&self, pos: usize) -> Option<TablePlace> {
        let place = self.doc().resolve(pos).ok()?;
        let is_table = |depth: &usize| place.node(*depth).kind() == &NodeType::Table;
        let depth = (1..=place.depth()).rev().find(is_table)?;
        let inside = place.before(depth)..place.after(depth);
        let ix = self.block_of(pos);
        let (origin, flow) = self.placed.get(&ix)?;
        let base = self.starts[ix];
        let cells = || flow.parts.iter().filter(|part| part.part == Part::Cell);
        let cell = cells().find(|part| base + part.pos == pos)?.bounds;
        let all = cells().filter(|part| inside.contains(&(base + part.pos)));
        let table = all
            .map(|part| part.bounds)
            .reduce(|all, cell| all.union(&cell))?;
        let view = self.list.viewport_bounds();
        Some(TablePlace {
            table: table + *origin,
            cell: cell + *origin,
            pos,
            view,
        })
    }

    /// Puts the cursor in the cell that is at a position, unless it is there.
    pub fn enter_cell(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let is_in = self
            .doc()
            .node_at(pos)
            .is_some_and(|cell| (pos..pos + cell.size()).contains(&head));
        if !is_in && let Ok(at) = self.doc().resolve(pos + 1) {
            self.select(Selection::near(&at, Bias::After), window, cx);
            self.reveal = false;
        }
    }

    /// If the mouse is over the document.
    pub fn is_pointed(&self) -> bool {
        self.is_over
    }

    /// Brings the cursor to a point of the window, unless what is there is selected: a menu is about
    /// what it opens on.
    pub fn point_at(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (pos, wanted) = match self.part_at(at) {
            Some((pos, Part::Leaf)) => (pos, Selection::Node(pos)),
            _ => match self.hit(at) {
                Some((pos, _)) => (pos, Selection::cursor(pos)),
                None => return,
            },
        };
        let ranges = self.editor.state().selection().ranges(self.doc());
        // A node is after the position that it has.
        let is_node = usize::from(matches!(wanted, Selection::Node(_)));
        let is_selected =
            |(from, to): &(usize, usize)| from < to && *from <= pos && pos + is_node <= *to;
        if !ranges.iter().any(is_selected) {
            self.select(wanted, window, cx);
        }
    }

    /// If the user can change the document.
    pub fn can_write(&self) -> bool {
        self.read_only.is_none()
    }

    /// Puts `doc` in place of the whole document. It is one thing to undo, apart from what was typed
    /// just before.
    pub fn replace_document(
        &mut self,
        doc: &Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (now, content) = (self.now(cx), Slice::closed(doc.content().clone()));
        self.edit(window, cx, |editor| {
            editor.close_group();
            let done = editor.run(now, |tr| {
                let size = tr.doc().content().size();
                tr.replace(0, size, &content).map(|()| true)
            });
            editor.close_group();
            done
        })
    }

    /// Shows `doc`, changed elsewhere: see [`Editor::follow`]. It tells nobody, or two views of the
    /// same document would answer each other for ever.
    pub fn follow(&mut self, doc: &Node, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.doc().clone();
        if self.editor.follow(doc).unwrap_or(false) {
            self.move_places(&before);
            self.marked = None;
            self.sync();
            window.notify_text_input_changed(&self.focus);
            window.notify_text_selection_changed(&self.focus);
            cx.notify();
        }
    }

    // What comes later

    /// Keeps a place: the selection, or the one that is the nearest to a point of the window. None if
    /// the point is not on this document, or if nothing but text can be there.
    pub fn keep_place(&mut self, at: Option<Point<Pixels>>) -> Option<Place> {
        if self.editor.is_plain() || self.read_only.is_some() {
            return None;
        }
        let (from, to) = match at {
            Some(at) if !self.list.viewport_bounds().contains(&at) => return None,
            Some(at) => {
                let (pos, _) = self.hit(at)?;
                (pos, pos)
            }
            None => self.editor.state().selection().range(self.doc()),
        };
        self.last_place += 1;
        let place = Place(self.last_place);
        self.places.push((place, from, to));
        Some(place)
    }

    /// The picture that is selected: its position, itself, and how much of its column it takes, in hundredths, if it is on the screen.
    pub fn selected_picture(&self) -> Option<(usize, Node, Option<f64>)> {
        let Selection::Node(pos) = self.editor.state().selection() else {
            return None;
        };
        let node = self.doc().node_at(pos)?;
        let found = node.kind() == &NodeType::Image;
        // One that is not near the screen has only what is written in it.
        let share = match node.attrs().get("width") {
            Some(Value::Number(width)) => Some(*width),
            _ => self.placed_picture(pos).map(|(bounds, column)| {
                (f64::from(bounds.size.width.as_f32()) / f64::from(column.as_f32()) * 100.).round()
            }),
        };
        found.then(|| (pos, node.clone(), share))
    }

    /// Where the picture that is selected is in the window, and what can be seen of the document.
    pub fn selected_picture_place(&self) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
        let (pos, ..) = self.selected_picture()?;
        let (bounds, _) = self.placed_picture(pos)?;
        Some((bounds, self.list.viewport_bounds()))
    }

    /// Where the picture at a position is in the window, and how wide is its column.
    pub(crate) fn placed_picture(&self, pos: usize) -> Option<(Bounds<Pixels>, Pixels)> {
        let ix = self
            .starts
            .partition_point(|start| *start <= pos)
            .checked_sub(1)?;
        let (origin, flow) = self.placed.get(&ix)?;
        let inside = pos - self.starts[ix];
        let picture = flow.pictures.iter().find(|p| p.pos == inside)?;
        Some((picture.bounds + *origin, picture.column))
    }

    /// The edge of the selected picture that is at a point.
    fn edge_at(&self, at: Point<Pixels>) -> Option<Sizing> {
        if !self.can_write() {
            return None;
        }
        let Selection::Node(pos) = self.editor.state().selection() else {
            return None;
        };
        let _ = self
            .doc()
            .node_at(pos)
            .filter(|node| node.kind() == &NodeType::Image)?;
        let (bounds, column) = self.placed_picture(pos)?;
        if at.y < bounds.top() || at.y > bounds.bottom() {
            return None;
        }
        // From just out of the picture to the end of the handle, that is inside.
        let near = |from_edge: Pixels| (-EDGE..=SIDE_INSET + SIDE.width).contains(&from_edge);
        let side = if near(bounds.right() - at.x) {
            1.
        } else if near(at.x - bounds.left()) {
            -1.
        } else {
            return None;
        };
        Some(Sizing {
            pos,
            from: (at.x, side),
            width: (bounds.size.width, column),
            to: None,
        })
    }

    /// Changes some attributes of the picture that a place was kept for: another can be there by now, and then it does nothing.
    pub fn change_picture(
        &mut self,
        place: Place,
        attrs: &Attrs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let kept = self.places.iter().position(|(kept, ..)| *kept == place);
        let Some((_, from, to)) = kept.map(|ix| self.places.remove(ix)) else {
            return false;
        };
        from < to && self.run(window, cx, |tr| commands::change_picture(tr, from, attrs))
    }

    /// Puts some pictures, by their attributes, in the place that was kept for them. Without any, the
    /// place is forgotten.
    pub fn insert_pictures(
        &mut self,
        place: Place,
        pictures: &[Attrs],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let kept = self.places.iter().position(|(kept, ..)| *kept == place);
        let Some((_, from, to)) = kept.map(|ix| self.places.remove(ix)) else {
            return false;
        };
        self.finish_composition(window, cx);
        self.run(window, cx, |tr| {
            commands::insert_pictures(tr, from, to, pictures)
        })
    }

    /// The document changed: what comes after the change moves with its text.
    fn move_places(&mut self, before: &Node) {
        if self.places.is_empty() {
            return;
        }
        let (old, new) = (before.content(), self.editor.state().doc().content());
        let Some(start) = old.diff_start(new, 0) else {
            return;
        };
        let ends = (old.size(), new.size());
        let (old_end, new_end) = old.diff_end(new, ends.0, ends.1).unwrap_or(ends);
        // The same letters can count from both sides.
        let overlap = start.saturating_sub(old_end.min(new_end));
        let (old_end, new_end) = (old_end + overlap, new_end + overlap);
        let moved = |pos: usize| {
            if pos <= start {
                pos
            } else if pos >= old_end {
                pos - old_end + new_end
            } else {
                start
            }
        };
        for (_, from, to) in &mut self.places {
            (*from, *to) = (moved(*from), moved(*to));
        }
    }

    /// Does something to the document, if it can be changed.
    fn edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Editor) -> Done,
    ) -> bool {
        self.read_only.is_none() && self.apply(window, cx, change)
    }

    /// Does something, and shows what changed. An error leaves all as it was.
    fn apply(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Editor) -> Done,
    ) -> bool {
        let before = self.editor.state().clone();
        let done = change(&mut self.editor).unwrap_or(false);
        let after = self.editor.state();
        let changed = !after.doc().is_same(before.doc());
        if changed {
            self.move_places(before.doc());
            // The picture that the mouse was making wider can be another one now.
            self.sizing = None;
            // What was being composed is no longer where it was.
            self.marked = None;
            self.sync();
            window.notify_text_input_changed(&self.focus);
            cx.emit(EditorEvent::Changed);
        }
        if changed || self.editor.state().selection() != before.selection() {
            self.writes = changed;
            self.upstream = false;
            self.goal = None;
            self.reveal = true;
            window.notify_text_selection_changed(&self.focus);
            cx.emit(EditorEvent::Selected);
            self.open_formula();
        }
        if self.focus.is_focused(window) {
            self.blink(cx);
        }
        cx.notify();
        done
    }

    /// Shows the source of the block with a formula that the cursor is in, and draws again the one of
    /// before.
    fn open_formula(&mut self) {
        let selection = self.editor.state().selection();
        let (from, to) = selection.range(self.doc());
        let around = self.doc().resolve(from).ok().filter(|at| {
            matches!(selection, Selection::Text { .. })
                && self.read_only.is_none()
                && matches!(
                    at.parent().kind(),
                    NodeType::MathBlock | NodeType::MermaidDiagram
                )
                && to <= at.end(at.depth())
        });
        let open = around.map(|at| at.before(at.depth()));
        if open == self.formulas.open {
            return;
        }
        self.formulas.open = open;
        let now = open.map(|open| self.block_of(open));
        for (ix, block) in self.blocks.iter_mut().enumerate() {
            let was_open = block.flow.as_ref().is_some_and(|(_, flow)| flow.open);
            if was_open || now == Some(ix) {
                if let Some((width, _)) = &mut block.flow {
                    *width = None;
                }
                self.list.remeasure_items(ix..ix + 1);
            }
        }
    }

    /// Shows where a search found something: the places, in order, and which one it is at.
    pub fn set_found(
        &mut self,
        found: Vec<(usize, usize)>,
        current: usize,
        cx: &mut Context<Self>,
    ) {
        (self.found, self.current) = (found, current);
        cx.notify();
    }

    /// Puts the cursor at the start of a line, counting from 1, and shows it.
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(
            Selection::cursor(self.doc().position_of_line(line)),
            window,
            cx,
        );
    }

    /// Selects.
    pub fn select(&mut self, selection: Selection, window: &mut Window, cx: &mut Context<Self>) {
        self.apply(window, cx, |editor| editor.select(selection).map(|()| true));
    }

    /// Keeps the cursor on for a while, then makes it blink.
    /// The first block that is shown, and where.
    #[cfg(test)]
    pub(crate) fn shown(&self) -> (usize, Bounds<Pixels>) {
        let list = &self.list;
        (list.logical_scroll_top().item_ix, list.viewport_bounds())
    }

    #[cfg(test)]
    pub(crate) fn is_flashing(&self) -> bool {
        self.flash.is_some()
    }

    /// From the number of a note to the note, or back: it goes in the middle of what is shown, and is
    /// lit for a while. The cursor stays where it is.
    fn other_end(&mut self, pos: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(from) = self.doc().node_at(pos) else {
            return;
        };
        let (Some(id), kind) = (from.attrs().get("id"), from.kind()) else {
            return;
        };
        let mut found = None;
        self.doc().descendants(|node, at| {
            let is_note = matches!(
                node.kind(),
                NodeType::FootnoteRef | NodeType::FootnoteContent
            );
            if is_note && node.kind() != kind && node.attrs().get("id") == Some(id) {
                found = found.or(Some(at));
            }
            found.is_none()
        });
        let Some(pos) = found else { return };
        // The note has its text one step inside.
        let inside = pos + usize::from(kind == &NodeType::FootnoteRef);
        if let Some((block, caret)) = self.caret(inside, false, window) {
            let view = self.list.viewport_bounds().size.height;
            let above = if block == 0 {
                self.around.0
            } else {
                Pixels::ZERO
            };
            let place = (view - caret.size.height) / 2.;
            self.scroll_block_to(block, caret.top() + above - place, window);
        }
        self.reveal = false;
        let task = cx.spawn(async move |this, cx| {
            let start = cx.background_executor().now();
            loop {
                cx.background_executor().timer(FLASH_STEP).await;
                let gone = cx.background_executor().now() - start;
                let left = 1. - gone.as_secs_f32() / FLASH.as_secs_f32();
                let still = this.update(cx, |this, cx| {
                    if left <= 0. {
                        this.flash = None;
                    } else if let Some(flash) = &mut this.flash {
                        // It goes away fast at first, and slowly at the end.
                        flash.strength = left * left;
                    }
                    cx.notify();
                });
                if still.is_err() || left <= 0. {
                    break;
                }
            }
        });
        self.flash = Some(Flash {
            pos,
            strength: 1.,
            _task: task,
        });
        cx.notify();
    }

    fn blink(&mut self, cx: &mut Context<Self>) {
        self.cursor_on = true;
        self.blink = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let still = this.update(cx, |this, cx| {
                    this.cursor_on = !this.cursor_on;
                    cx.notify();
                });
                if still.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn press(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = self.now(cx);
        self.edit(window, cx, |editor| editor.press(key, now))
    }

    /// Deletes up to a step from the cursor, or what is selected.
    fn delete_step(
        &mut self,
        forward: bool,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.editor.state().selection();
        let to = match selection.cursor_pos() {
            Some(pos) => motion::inside(self.doc(), pos, forward, step)
                .ok()
                .flatten()
                .map(|to| (pos, to)),
            None => None,
        };
        // A shortcut that was just converted goes back, and the edges of the blocks are joined.
        let key = if forward { Key::Delete } else { Key::Backspace };
        if (step == Step::Character || to.is_none()) && self.press(key, window, cx) {
            return;
        }
        if let Some((a, b)) = to {
            self.delete(a.min(b), a.max(b), window, cx);
        }
    }

    fn delete(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if from < to {
            self.run(window, cx, |tr| tr.delete(from, to).map(|_| true));
        }
    }

    fn mark(&mut self, kind: MarkType, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |tr| {
            commands::toggle_mark(tr, &kind, &Attrs::new())
        });
    }

    // Moving the cursor

    fn horizontal(
        &mut self,
        forward: bool,
        step: Step,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.editor.state().selection();
        if let Ok(Some(to)) = motion::horizontal(self.doc(), selection, forward, step, extend) {
            self.select(to, window, cx);
        }
    }

    /// Selects from the anchor to a position, or puts the cursor there.
    fn go(&mut self, head: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (anchor, _) = self.editor.state().selection().anchor_head(self.doc());
        let anchor = if extend { anchor } else { head };
        self.select(Selection::Text { anchor, head }, window, cx);
    }

    fn vertical(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.editor.state().selection();
        if selection == Selection::All && !extend {
            return self.go_to_document_edge(down, false, window, cx);
        }
        let (_, head) = selection.anchor_head(self.doc());
        if let Selection::Cells { head, .. } = selection {
            let side = if down { Bias::After } else { Bias::Before };
            if extend {
                self.run(window, cx, |tr| {
                    commands::extend_cells(tr, Axis::Vertical, side)
                });
            } else if let Ok(cell) = self.doc().resolve(head) {
                self.select(Selection::near(&cell, side), window, cx);
            }
            return;
        }
        let from = match selection {
            Selection::Node(pos) => self
                .starts
                .get(self.block_of(pos))
                .map(|_| (self.block_of(pos), None)),
            _ => self
                .caret(head, self.upstream, window)
                .map(|(ix, bounds)| (ix, Some(bounds))),
        };
        let Some((start, caret)) = from else { return };
        let x = match (self.goal, caret) {
            (Some(x), _) => x,
            (None, Some(caret)) => caret.left(),
            (None, None) => Pixels::ZERO,
        };
        let mut ix = start;
        loop {
            let flow = self.flow(ix, self.width, window);
            let base = self.starts[ix];
            let limit = caret.filter(|_| ix == start);
            if (ix != start || caret.is_some())
                && let Some((pos, upstream)) = nearest_line(&flow, limit, x, down)
            {
                self.go(base + pos, extend, window, cx);
                self.upstream = upstream;
                self.goal = Some(x);
                return;
            }
            if ix != start
                && flow.texts.iter().all(|t| t.label)
                && !extend
                && let Some(leaf) = flow.parts.iter().find(|p| p.part == Part::Leaf)
            {
                self.select(Selection::Node(base + leaf.pos), window, cx);
                self.goal = Some(x);
                return;
            }
            let next = if down { ix + 1 } else { ix.wrapping_sub(1) };
            if next >= self.blocks.len() {
                break;
            }
            ix = next;
        }
        // There is nothing above or below: to the start or the end, like the system does.
        let doc = self.doc();
        let edge = if down {
            Selection::at_end(doc)
        } else {
            Selection::at_start(doc)
        };
        if let Selection::Text { head, .. } = edge {
            self.go(head, extend, window, cx);
            self.goal = Some(x);
        }
    }

    fn line_edge(&mut self, end: bool, window: &Window) -> Option<(usize, bool)> {
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let ix = self.block_of(head);
        let flow = self.flow(ix, self.width, window);
        let base = self.starts[ix];
        let text = Self::text_at(&flow, head - base)?;
        let (inline, paragraph) = (&text.text.inline, &text.text.paragraph);
        let byte = inline.byte(head - base - text.start);
        let line = &paragraph.lines[paragraph.line_of(Caret {
            byte,
            upstream: self.upstream,
        })];
        let to = if end {
            line.bytes.end
        } else {
            line.bytes.start
        };
        Some((base + text.start + inline.unit(to), end))
    }

    fn go_to_line_edge(
        &mut self,
        end: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.state().selection() == Selection::All && !extend {
            self.go_to_document_edge(end, false, window, cx);
        } else if let Some((pos, upstream)) = self.line_edge(end, window) {
            self.go(pos, extend, window, cx);
            self.upstream = upstream;
        }
    }

    fn go_to_document_edge(
        &mut self,
        end: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = self.doc();
        let edge = if end {
            Selection::at_end(doc)
        } else {
            Selection::at_start(doc)
        };
        match edge {
            Selection::Text { head, .. } => self.go(head, extend, window, cx),
            other => self.select(other, window, cx),
        }
    }

    // Mouse

    /// The block drawn at a height, or the nearest.
    fn block_at(&self, y: Pixels) -> Option<(usize, Point<Pixels>, Rc<Flow>)> {
        let far = |origin: &Point<Pixels>, flow: &Flow| {
            (origin.y - y)
                .max(y - origin.y - flow.height)
                .max(Pixels::ZERO)
        };
        let nearest = self
            .placed
            .iter()
            .min_by(|(_, (a, f)), (_, (b, g))| far(a, f).cmp(&far(b, g)));
        nearest.map(|(ix, (origin, flow))| (*ix, *origin, flow.clone()))
    }

    /// Gives each block a grip, that is there when the mouse is near: it moves the block. Its sign asks for
    /// the menu with what the block can become.
    pub fn set_grips(&mut self, grips: Option<PaintSign>, cx: &mut Context<Self>) {
        if self.grips.is_some() != grips.is_some() {
            self.grips = grips;
            cx.notify();
        }
    }

    /// The handle for the mouse at a point. It goes along the block with the mouse: to take it one only goes left.
    fn handle_at(&self, at: Point<Pixels>) -> Option<Handle> {
        let can = self.grips.is_some() && self.can_write() && !self.editor.is_plain();
        let view = self.list.viewport_bounds();
        if !can || !self.is_over || !view.contains(&at) {
            return None;
        }
        let (ix, origin, flow) = self.block_at(at.y)?;
        // The text of the notes has its own place, and a line has nothing to hold.
        let node = &self.blocks.get(ix)?.node;
        if matches!(
            node.kind(),
            NodeType::FootnoteContent | NodeType::HorizontalRule
        ) {
            return None;
        }
        let left = (origin.x - HANDLE_AWAY).max(view.left() + px(2.));
        if at.x < left {
            return None;
        }
        let slack = px(4.);
        let (first, last) = (
            origin.y - slack,
            origin.y + flow.height + slack - HANDLE.height,
        );
        let top = if last < first {
            origin.y + (flow.height - HANDLE.height) / 2.
        } else {
            (at.y - HANDLE.height / 2.).clamp(first, last)
        };
        Some(Handle::at(ix, point(left, top)))
    }

    /// Where the grip that is drawn is.
    pub fn grip_center(&self) -> Option<Point<Pixels>> {
        self.handle.map(|handle| handle.grip.center())
    }

    /// Where the sign of the block is, beside its grip.
    pub fn sign_center(&self) -> Option<Point<Pixels>> {
        self.handle.map(|handle| handle.sign.center())
    }

    /// The block that something left at a height goes before, and where the line that shows it is.
    fn drop_at(&self, y: Pixels) -> Option<(usize, Pixels)> {
        let mut placed: Vec<_> = self.placed.iter().collect();
        placed.sort_by_key(|(ix, _)| **ix);
        let before = placed
            .iter()
            .find(|(_, (origin, flow))| y <= origin.y + flow.height / 2.);
        match before {
            Some((ix, (origin, _))) => Some((**ix, origin.y)),
            None => {
                let (ix, (origin, flow)) = placed.last()?;
                Some((**ix + 1, origin.y + flow.height))
            }
        }
    }

    fn index_of(&self, id: u64) -> Option<usize> {
        self.blocks.iter().position(|block| block.id == id)
    }

    /// Moves the block that has the cursor one place up or down.
    fn move_block(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let from = self.block_of(head);
        let to = if down {
            Some(from + 2)
        } else {
            from.checked_sub(1)
        };
        let done =
            to.is_some_and(|to| self.run(window, cx, |tr| commands::move_block(tr, from, to)));
        let now = if down { from + 2 } else { from };
        cx.emit(EditorEvent::BlockMoved(
            done.then_some((now, self.blocks.len())),
        ));
    }

    /// What goes over the blocks: the grip, or where the block that the mouse is taking would go.
    fn paint_grip(&mut self, window: &mut Window, cx: &mut App) {
        let colors = self.style.colors.clone();
        if let Some(gripped) = self.gripped {
            self.handle = None;
            let Some(from) = self.index_of(gripped.id).filter(|_| gripped.to.is_some()) else {
                return;
            };
            if let Some((origin, flow)) = self.placed.get(&from) {
                // What is taken goes with the mouse.
                let top = window.mouse_position().y - flow.height / 2.;
                let own = Bounds::new(point(origin.x, top), size(self.width, flow.height));
                window.paint_quad(fill(own, colors.surface.opacity(0.5)).corner_radii(px(4.)));
            }
            let line = self.drop_at(window.mouse_position().y);
            let left = self.placed.values().next().map(|(origin, _)| origin.x);
            if let (Some((_, y)), Some(left)) = (line, left) {
                let line = Bounds::new(point(left, y - px(1.5)), size(self.width, px(3.)));
                window
                    .paint_quad(fill(line.dilate(px(1.)), colors.background).corner_radii(px(2.5)));
                window.paint_quad(fill(line, colors.accent).corner_radii(px(1.5)));
            }
            return;
        }
        self.handle = self.handle_at(window.mouse_position());
        if self.drag.is_some() || self.carried.is_some() || self.sizing.is_some() {
            return;
        }
        let Some((handle, paint)) = self.handle.zip(self.grips) else {
            return;
        };
        let part = handle.part(window.mouse_position());
        let mut lit = |area, strength| {
            window.paint_quad(fill(area, colors.text.opacity(strength)).corner_radii(px(4.)));
        };
        match part {
            Some(HandlePart::Sign) => lit(handle.sign, 0.05),
            Some(HandlePart::Grip) => lit(handle.grip, 0.04),
            None => {}
        }
        let ink = if part == Some(HandlePart::Sign) {
            colors.text
        } else {
            colors.muted
        };
        if let Some(block) = self.blocks.get(handle.ix) {
            paint(&block.node, handle.sign, ink, window, cx);
        }
        let dot = px(7. / 3.);
        for (column, row) in (0..6).map(|ix| (ix % 2, ix / 2)) {
            let away = point(
                px(3.5) * (column as f32 - 0.5),
                px(49. / 12.) * (row as f32 - 1.),
            );
            let dot = Bounds::new(
                handle.grip.center() + away - point(dot / 2., dot / 2.),
                size(dot, dot),
            );
            window.paint_quad(fill(dot, colors.muted).corner_radii(dot.size.width / 2.));
        }
    }

    /// The place for the cursor that is the nearest to a point of the window.
    fn hit(&self, at: Point<Pixels>) -> Option<(usize, bool)> {
        let (ix, origin, flow) = self.block_at(at.y)?;
        let at = at - origin;
        let away = |text: &PlacedText| {
            let b = text.bounds();
            let y = (b.top() - at.y).max(at.y - b.bottom()).max(Pixels::ZERO);
            let x = (b.left() - at.x).max(at.x - b.right()).max(Pixels::ZERO);
            (y, x)
        };
        let texts = flow.texts.iter().filter(|t| !t.label);
        let text = texts.min_by(|a, b| {
            let ((ay, ax), (by, bx)) = (away(a), away(b));
            ay.cmp(&by).then(ax.cmp(&bx))
        })?;
        let caret = text.text.paragraph.hit(at - text.at);
        let pos = self.starts.get(ix)? + text.start + text.text.inline.unit(caret.byte);
        Some((pos, caret.upstream))
    }

    /// The part that is drawn at a point: a leaf, the box of a task or the number of a note.
    fn part_at(&self, at: Point<Pixels>) -> Option<(usize, Part)> {
        let (ix, origin, flow) = self.block_at(at.y)?;
        let part = flow
            .parts
            .iter()
            .find(|p| p.part.takes_clicks() && p.bounds.contains(&(at - origin)))?;
        Some((self.starts.get(ix)? + part.pos, part.part.clone()))
    }

    /// The block of code at a point, and if its button is there.
    fn copy_at(&self, at: Point<Pixels>) -> Option<(usize, bool)> {
        let (ix, origin, flow) = self.block_at(at.y)?;
        let is_here =
            |part: &&Placed| part.part == Part::Code && (part.bounds + origin).contains(&at);
        let code = flow.parts.iter().find(is_here)?;
        let pos = self.starts.get(ix)? + code.pos;
        Some((pos, copy_button(code.bounds + origin).contains(&at)))
    }

    /// Where the blocks of code that are drawn are.
    #[cfg(test)]
    pub(crate) fn code_places(&self) -> Vec<Bounds<Pixels>> {
        let all = self.placed.values().flat_map(|(origin, flow)| {
            let code = flow.parts.iter().filter(|part| part.part == Part::Code);
            code.map(|part| part.bounds + *origin)
        });
        all.collect()
    }

    fn copy_code(&mut self, pos: usize, cx: &mut Context<Self>) {
        let Some(code) = self.doc().node_at(pos) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(code.text_content()));
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        });
        self.copied = Some((pos, task));
        cx.emit(EditorEvent::CodeCopied);
        cx.notify();
    }

    /// The button that copies the code of a block, if the mouse is there.
    fn paint_copy(
        &self,
        flow: &Flow,
        base: usize,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &App,
    ) {
        let Some((pos, on_it)) = self.on_code else {
            return;
        };
        let is_it = |part: &&Placed| part.part == Part::Code && base + part.pos == pos;
        let Some(code) = flow.parts.iter().find(is_it) else {
            return;
        };
        let colors = &self.style.colors;
        let button = copy_button(code.bounds + origin);
        let (back, ink) = if on_it {
            (colors.surface, colors.text)
        } else {
            (colors.background, colors.muted)
        };
        window.paint_quad(quad(
            button,
            px(6.),
            back,
            px(1.),
            colors.border,
            gpui::BorderStyle::Solid,
        ));
        let is_done = self
            .copied
            .as_ref()
            .is_some_and(|(copied, _)| *copied == pos);
        let icon = if is_done { Icon::Done } else { Icon::Copy };
        let (name, source) = icon.source();
        let place = Bounds::centered_at(button.center(), size(px(14.), px(14.)));
        let still = gpui::TransformationMatrix::unit();
        let _ = window.paint_svg(place, name.into(), Some(source), still, ink, cx);
    }

    /// The formula of a line of text that is drawn at a point.
    fn formula_at(&self, at: Point<Pixels>) -> Option<usize> {
        let (ix, origin, flow) = self.block_at(at.y)?;
        let formula = flow.pictures.iter().find(|picture| {
            matches!(&picture.name, Name::Formula(formula) if formula.kind == FormulaKind::Inline)
                && !picture.waits
                && picture.bounds.contains(&(at - origin))
        })?;
        Some(self.starts.get(ix)? + formula.pos)
    }

    /// The part of the window that something in a line of text takes, if it is on the screen.
    pub fn atom_bounds(&mut self, pos: usize, window: &Window) -> Option<Bounds<Pixels>> {
        let start = self.position_bounds(pos, false, window)?;
        let end = self.position_bounds(pos + self.doc().node_at(pos)?.size(), true, window)?;
        let shown = self.list.viewport_bounds();
        let all = Bounds::from_corners(start.origin, end.bottom_right().max(&start.bottom_right()));
        all.intersects(&shown).then_some(all)
    }

    /// The link at a position.
    fn link_at(&self, pos: usize) -> Option<String> {
        let node = self.doc().node_at(pos)?;
        let link = node.marks().iter().find(|m| m.kind() == &MarkType::Link)?;
        match link.attrs().get("href") {
            Some(Value::String(href)) => Some(href.clone()),
            _ => None,
        }
    }

    /// The menu is about the block that has the cursor.
    fn ask_block_menu(
        &mut self,
        ix: usize,
        place: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        if self.block_of(head) != ix
            && let Ok(at) = self.doc().resolve(self.starts[ix])
        {
            self.select(Selection::near(&at, Bias::After), window, cx);
            self.reveal = false;
        }
        cx.emit(EditorEvent::BlockMenu(place));
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.escaped = false;
        window.focus(&self.focus, cx);
        self.finish_composition(window, cx);
        if let Some((handle, part)) = self
            .handle
            .and_then(|handle| Some((handle, handle.part(ev.position)?)))
        {
            if part == HandlePart::Sign {
                self.ask_block_menu(handle.ix, handle.sign, window, cx);
                return;
            }
            self.gripped = self.blocks.get(handle.ix).map(|block| Gripped {
                id: block.id,
                from: ev.position.y,
                to: None,
            });
            return;
        }
        if let Some(sizing) = self.edge_at(ev.position) {
            self.sizing = Some(sizing);
            return;
        }
        if let Some((pos, _)) = self.copy_at(ev.position).filter(|(_, on_it)| *on_it) {
            self.copy_code(pos, cx);
            return;
        }
        match self.part_at(ev.position) {
            Some((pos, Part::Check(done))) => {
                self.run(window, cx, |tr| {
                    tr.set_node_attribute(pos, "checked", Value::Bool(!done))
                        .map(|_| true)
                });
                // The cursor stays where it is, maybe far from here.
                self.reveal = false;
                return;
            }
            Some((pos, Part::Variable)) => {
                if ev.click_count == 2 && self.can_write() {
                    cx.emit(EditorEvent::Variable(pos));
                } else {
                    self.select(Selection::Node(pos), window, cx);
                }
                return;
            }
            Some((pos, part)) if part.is_link() && ev.click_count == 1 => {
                self.other_end(pos, window, cx);
                return;
            }
            Some((pos, Part::Leaf)) => {
                self.select(Selection::Node(pos), window, cx);
                return;
            }
            _ => {}
        }
        if ev.click_count == 1
            && !ev.modifiers.shift
            && self.can_write()
            && let Some(pos) = self.formula_at(ev.position)
        {
            cx.emit(EditorEvent::Formula(pos));
            return;
        }
        let Some((pos, upstream)) = self.hit(ev.position) else {
            return;
        };
        if ev.modifiers.secondary(cx)
            && let Some(href) = self.link_at(pos)
        {
            cx.emit(EditorEvent::OpenLink(href));
            return;
        }
        if ev.click_count == 1
            && !ev.modifiers.shift
            && self.read_only.is_none()
            && matches!(self.editor.state().selection(), Selection::Text { .. })
        {
            let (from, to) = self.editor.state().selection().range(self.doc());
            if from < pos && pos < to {
                self.carried = Some(Carried {
                    from: (ev.position, pos),
                    to: None,
                });
                return;
            }
        }
        let selection = match ev.click_count {
            _ if ev.modifiers.shift => {
                let (anchor, _) = self.editor.state().selection().anchor_head(self.doc());
                motion::drag(self.doc(), anchor, pos)
            }
            0 | 1 => Ok(Selection::cursor(pos)),
            2 => motion::word(self.doc(), pos),
            _ => self.doc().resolve(pos).map(|here| {
                let depth = here.depth();
                Selection::Text {
                    anchor: here.start(depth),
                    head: here.end(depth),
                }
            }),
        };
        let Ok(selection) = selection else { return };
        let (from, to) = match selection {
            Selection::Text { anchor, head } if !ev.modifiers.shift => (anchor, head),
            _ => {
                let (anchor, _) = selection.anchor_head(self.doc());
                (anchor, anchor)
            }
        };
        self.drag = Some(Drag {
            from,
            to,
            clicks: ev.click_count,
        });
        self.select(selection, window, cx);
        self.upstream = upstream && ev.click_count == 1;
        self.reveal = false;
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let on_click = self
            .typewriter
            .is_some_and(|typewriter| typewriter.on_click);
        if let Some(Sizing {
            pos, to: Some(to), ..
        }) = self.sizing.take()
        {
            let mut attrs = Attrs::new();
            attrs.insert("width", Value::Number(to));
            attrs.insert("widthPreset", Value::Null);
            self.run(window, cx, |tr| commands::change_picture(tr, pos, &attrs));
            self.reveal = false;
            cx.notify();
        }
        if let Some(gripped) = self.gripped.take()
            && let Some(from) = self.index_of(gripped.id)
        {
            match gripped.to {
                Some(to) => {
                    self.run(window, cx, |tr| commands::move_block(tr, from, to));
                }
                None => {
                    let place = Bounds::new(ev.position, gpui::Size::default());
                    self.ask_block_menu(from, place, window, cx);
                }
            }
            self.reveal = false;
            cx.notify();
        }
        if let Some(carried) = self.carried.take() {
            let copy = if cfg!(target_os = "macos") {
                ev.modifiers.alt
            } else {
                ev.modifiers.control
            };
            match carried.to {
                Some(to) => {
                    self.run(window, cx, |tr| commands::move_text(tr, to, copy));
                    self.reveal = false;
                }
                // It was only a click.
                None => {
                    self.select(Selection::cursor(carried.from.1), window, cx);
                    self.reveal = on_click;
                }
            }
            cx.notify();
        }
        if self.drag.take().is_some() {
            self.reveal |= on_click;
            cx.notify();
        }
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = ev.pressed_button == Some(MouseButton::Left);
        if let Some(sizing) = self.sizing.as_mut().filter(|_| pressed) {
            // It stays in the middle: both edges go.
            let wide = sizing.width.0 + (ev.position.x - sizing.from.0) * sizing.from.1 * 2.;
            let share = f64::from(wide.as_f32()) / f64::from(sizing.width.1.as_f32()) * 100.;
            sizing.to = Some(share.round().clamp(PICTURE_SHARES.0, PICTURE_SHARES.1));
            cx.notify();
            return;
        }
        if let Some(gripped) = self.gripped.filter(|_| pressed) {
            if gripped.to.is_some() || (ev.position.y - gripped.from).abs() > px(4.) {
                let to = self.drop_at(ev.position.y).map(|(to, _)| to);
                self.gripped = Some(Gripped { to, ..gripped });
                cx.notify();
            }
            return;
        }
        if !pressed {
            self.is_over = true;
            let now = self.handle_at(ev.position);
            let on_handle = now.and_then(|handle| handle.part(ev.position));
            if on_handle != self.on_handle || now != self.handle {
                self.on_handle = on_handle;
                cx.notify();
            }
        }
        let link = match pressed {
            true => None,
            false => self.link_under(ev.position, window),
        };
        if link != self.over_link {
            self.over_link = link;
            cx.notify();
            cx.emit(EditorEvent::LinkHovered);
        }
        let code = self.copy_at(ev.position).filter(|_| !pressed);
        if code != self.on_code {
            self.on_code = code;
            cx.notify();
        }
        let part = self.part_at(ev.position).filter(|_| !pressed);
        let on_link = part.is_some_and(|(_, part)| part.is_link());
        if on_link != self.on_link {
            self.on_link = on_link;
            cx.notify();
        }
        let on_edge = !pressed && self.edge_at(ev.position).is_some();
        if on_edge != self.on_edge {
            self.on_edge = on_edge;
            cx.notify();
        }
        if ev.pressed_button == Some(MouseButton::Left)
            && let Some(carried) = self.carried
        {
            let gone = ev.position - carried.from.0;
            if (carried.to.is_some() || gone.x.abs().max(gone.y.abs()) > px(4.))
                && let Some((to, _)) = self.hit(ev.position)
            {
                self.carried = Some(Carried {
                    to: Some(to),
                    ..carried
                });
                cx.notify();
            }
            return;
        }
        let Some(drag) = self
            .drag
            .filter(|_| ev.pressed_button == Some(MouseButton::Left))
        else {
            return;
        };
        let Some((pos, upstream)) = self.hit(ev.position) else {
            return;
        };
        // After a double click the selection grows by words.
        let unit = match drag.clicks {
            2 => motion::word(self.doc(), pos)
                .map(|s| s.range(self.doc()))
                .unwrap_or((pos, pos)),
            _ => (pos, pos),
        };
        let (anchor, head) = if pos < drag.from {
            (drag.to, unit.0)
        } else {
            (drag.from, unit.1.max(drag.to))
        };
        let Ok(selection) = motion::drag(self.doc(), anchor, head) else {
            return;
        };
        if selection != self.editor.state().selection() {
            self.select(selection, window, cx);
            self.upstream = upstream;
        }
    }

    // Clipboard

    pub(crate) fn has_selection(&self) -> bool {
        let state = self.editor.state();
        !state.selection().is_empty(state.doc())
    }

    /// What is selected, as a piece of the document and as a plain text.
    fn selected_slice(&self) -> Option<(Slice, String)> {
        let state = self.editor.state();
        if !self.has_selection() {
            return None;
        }
        let slice = state.selection().content(state.doc()).ok()?;
        if self.editor.is_plain() {
            let text = lettera_doc::plain::text(&slice.content);
            return Some((slice, text));
        }
        let text = match commands::selected_texts(&state.transaction()) {
            Ok(Some(rows)) => rows
                .iter()
                .map(|row| row.join("\t"))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => {
                let content = &slice.content;
                let mut text = String::new();
                for (ix, node) in content.iter().enumerate() {
                    if ix > 0 && node.is_block() {
                        text.push_str("\n\n");
                    }
                    match node.text() {
                        Some(own) => text.push_str(own),
                        None if node.is_leaf() => text.push_str(&crate::inline::leaf_text(node)),
                        None => text.push_str(&node.text_with_leaves(
                            0,
                            node.content().size(),
                            "\n",
                            &crate::inline::leaf_text,
                        )),
                    }
                }
                text
            }
        };
        Some((slice, text))
    }

    /// What is selected, for another program.
    pub(crate) fn selected_rich(&self) -> Option<Rich> {
        let (slice, text) = self.selected_slice()?;
        let plain = self.editor.is_plain();
        Some(Rich {
            text,
            rtf: (!plain).then(|| crate::clipboard::to_rtf(&slice)).flatten(),
            html: (!plain)
                .then(|| crate::clipboard::to_html(&slice))
                .flatten(),
        })
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((slice, text)) = self.selected_slice() else {
            return false;
        };
        let metadata = crate::clipboard::to_metadata(&slice).filter(|_| !self.editor.is_plain());
        #[cfg(not(target_os = "macos"))]
        if let Some(metadata) = &metadata
            && let Some(rich) = self.selected_rich()
            && crate::exchange::copy(&rich, metadata)
        {
            return true;
        }
        let item = match metadata {
            Some(metadata) => ClipboardItem::new_string_with_metadata(text, metadata),
            None => ClipboardItem::new_string(text),
        };
        cx.write_to_clipboard(item);
        #[cfg(target_os = "macos")]
        if let Some(rich) = self.selected_rich() {
            crate::macos::add_to_clipboard(&rich);
        }
        true
    }

    /// Puts what comes from another program in place of the selection. False if it was nothing.
    pub(crate) fn paste_rich(
        &mut self,
        rich: &Rich,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.finish_composition(window, cx);
        if self.editor.is_plain() {
            return !rich.text.is_empty() && self.paste_plain(&rich.text, window, cx);
        }
        // A table of another program has its own way.
        if rich.html.is_none() && self.fill_cells(&rich.text, window, cx) {
            return true;
        }
        // In the code there is no format.
        let code = |(from, _): (lettera_doc::ResolvedPos, _)| from.parent().def().code;
        let ends = self.editor.state().selection().ends(self.doc());
        let slice = if ends.is_ok_and(code) {
            None
        } else {
            crate::clipboard::from_rich(rich)
        };
        if let Some(slice) = slice {
            return self.paste_slice(&slice, origin, window, cx);
        }
        let text = rich.text.replace("\r\n", "\n").replace('\r', "\n");
        !text.is_empty() && self.paste_text(&text, origin, window, cx)
    }

    /// Puts in the selected cells a text that has a line for each row, and a tab between two cells.
    fn fill_cells(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.editor.state().selection(), Selection::Cells { .. }) {
            return false;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let row = |line: &str| line.split('\t').map(str::to_owned).collect();
        let rows: Vec<Vec<String>> = text.split('\n').map(row).collect();
        !text.is_empty() && self.run(window, cx, |tr| commands::set_selected_texts(tr, &rows))
    }

    fn paste_item(
        &mut self,
        item: ClipboardItem,
        plain: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_composition(window, cx);
        if self.editor.is_plain() {
            if let Some(text) = item.text() {
                self.paste_plain(&text, window, cx);
            }
            return;
        }
        if plain {
            if let Some(text) = item.text()
                && !self.fill_cells(&text, window, cx)
            {
                self.run(window, cx, |tr| commands::insert_plain_text(tr, &text));
            }
            return;
        }
        let ours = item
            .metadata()
            .and_then(|m| crate::clipboard::from_metadata(m));
        if let Some(slice) = ours {
            self.paste_slice(&slice, Origin::Ours, window, cx);
            return;
        }
        // Some programs copy a drawing of their text too: the text is better.
        let words = item.text().is_some_and(|text| !text.trim().is_empty());
        let pictures = item.entries().iter().filter_map(|entry| match entry {
            ClipboardEntry::Image(image) if !words => Some(vec![NewPicture::Memory(image.clone())]),
            ClipboardEntry::ExternalPaths(files) => Some(
                files
                    .paths()
                    .iter()
                    .filter(|file| pictures::is_picture(file))
                    .map(|file| NewPicture::File(file.clone()))
                    .collect(),
            ),
            _ => None,
        });
        let pictures: Vec<_> = pictures.flatten().collect();
        if !pictures.is_empty() {
            if let Some(place) = self.keep_place(None) {
                cx.emit(EditorEvent::Pictures(pictures, place));
            }
            return;
        }
        #[cfg(target_os = "macos")]
        if let Some(rich) = crate::macos::clipboard() {
            self.paste_rich(&rich, Origin::Elsewhere, window, cx);
            return;
        }
        #[cfg(not(target_os = "macos"))]
        let html = match crate::exchange::paste() {
            Some((_, Some(ours))) if let Some(slice) = crate::clipboard::from_metadata(&ours) => {
                self.paste_slice(&slice, Origin::Ours, window, cx);
                return;
            }
            found => found.map(|(html, _)| html),
        };
        #[cfg(target_os = "macos")]
        let html = None;
        if item.text().is_some() || html.is_some() {
            let rich = Rich {
                text: item.text().unwrap_or_default(),
                html,
                rtf: None,
            };
            self.paste_rich(&rich, Origin::Elsewhere, window, cx);
        }
    }

    fn is_one_line(&self) -> bool {
        self.field.as_ref().is_some_and(|field| !field.is_area)
    }

    /// If the keys that go from a line to another are for this editor. In a field of one line they
    /// are not, and go to what is around it.
    fn has_lines(&self, cx: &mut Context<Self>) -> bool {
        if self.is_one_line() {
            cx.propagate();
        }
        !self.is_one_line()
    }

    /// If Tab is for this editor. In a field it goes to the next one.
    fn has_tabs(&self, cx: &mut Context<Self>) -> bool {
        if self.field.is_some() {
            cx.propagate();
        }
        self.field.is_none()
    }

    fn paste_plain(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.is_one_line() {
            text = text.trim_end_matches('\n').replace('\n', " ");
        }
        self.run(window, cx, |tr| lettera_doc::plain::insert(tr, &text))
    }

    /// A command that gives a format: a plain text has none.
    fn format(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        command: impl FnOnce(&mut Transaction) -> Done,
    ) {
        if !self.editor.is_plain() {
            self.run(window, cx, command);
        }
    }

    fn paste_slice(
        &mut self,
        slice: &Slice,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.run(window, cx, |tr| {
            match origin {
                Origin::Service => tr.replace_selection(slice)?,
                _ => {
                    commands::paste(tr, slice, origin == Origin::Elsewhere)?;
                }
            }
            Ok(lettera_model::validate(&tr.doc().to_model()).is_ok())
        })
    }

    fn paste_text(
        &mut self,
        text: &str,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Ok((from, _)) = self.editor.state().selection().ends(self.doc()) else {
            return false;
        };
        let slice = Some(())
            .filter(|()| !from.parent().def().code)
            .and_then(|()| crate::clipboard::from_text(text, &from.marks()));
        match slice {
            Some(slice) => self.paste_slice(&slice, origin, window, cx),
            None => self.run(window, cx, |tr| tr.insert_text(text).map(|()| true)),
        }
    }

    // Input methods

    /// Puts a text in place of a range, of the text being composed, or of the selection.
    fn input(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        compose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only.is_some() {
            return;
        }
        let now = self.now(cx);
        let marked = self.marked.take();
        let range = range.or(marked.as_ref().map(|m| m.range.clone()));
        let end = self.doc().content().size();
        let range = range.map(|r| r.start.min(end)..r.end.min(end).max(r.start.min(end)));
        if !compose && marked.is_none() {
            // Written with the keyboard.
            let selected = self.editor.state().selection().range(self.doc());
            let here = range.as_ref().is_none_or(|r| (r.start, r.end) == selected);
            if let Some(at) = (text == "/" && here)
                .then(|| self.slash_menu(window))
                .flatten()
            {
                cx.emit(EditorEvent::Slash(at));
                return;
            }
            if text == " " && here && self.expand_snippet(" ", window, cx) {
                return;
            }
            self.edit(window, cx, |editor| {
                if let Some(range) = range.filter(|r| {
                    (r.start, r.end) != editor.state().selection().range(editor.state().doc())
                }) {
                    editor.select(Selection::Text {
                        anchor: range.start,
                        head: range.end,
                    })?;
                }
                editor.type_text(text, now).map(|()| true)
            });
            return;
        }
        let id = marked.map_or(self.compositions + 1, |m| m.id);
        self.compositions = self.compositions.max(id);
        let mut start = None;
        self.edit(window, cx, |editor| {
            let mut tr = editor.state().transaction();
            let selection = tr.selection();
            start = range.as_ref().map(|r| r.start);
            let (from, to) = range.map_or(selection.range(tr.doc()), |r| (r.start, r.end));
            if matches!(selection, Selection::Text { .. }) {
                tr.insert_text_at(text, from, to)?;
            } else {
                tr.insert_text(text)?;
            }
            editor.apply_composed(&tr, Recording::Normal, now, Some(id))?;
            let (_, after) = editor.state().selection().range(editor.state().doc());
            start = start.or(after.checked_sub(text.encode_utf16().count()));
            if !compose {
                editor.end_composition(now)?;
            }
            Ok(true)
        });
        if let Some(start) = start.filter(|_| compose && !text.is_empty()) {
            let range = start..start + text.encode_utf16().count();
            self.marked = Some(Marked { range, id });
        }
    }

    /// If there is the abbreviation of a snippet before the cursor, puts the snippet, and then a
    /// text, in its place.
    fn expand_snippet(&mut self, then: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let snippets = self.snippets.clone();
        self.run(window, cx, |tr| {
            let triggers: Vec<&str> = snippets.iter().map(|s| s.trigger.as_str()).collect();
            let Some(found) = commands::trigger_before_cursor(tr, &triggers)? else {
                return Ok(false);
            };
            let snippet = &snippets[found];
            let (_, to) = tr.selection().range(tr.doc());
            let from = to - snippet.trigger.encode_utf16().count();
            if tr.doc().resolve(to)?.parent().def().code {
                tr.insert_text_at(&format!("{}{then}", snippet.text), from, to)?;
                return Ok(true);
            }
            commands::insert_blocks(tr, from, to, snippet.content.content(), then)
        })
    }

    fn finish_composition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            let now = self.now(cx);
            self.edit(window, cx, |editor| editor.end_composition(now));
        }
    }

    /// Leaves out the frame of the selected picture, for who draws something over it.
    pub fn cover_picture(&mut self, is_covered: bool, cx: &mut Context<Self>) {
        self.is_picture_covered = is_covered;
        cx.notify();
    }

    /// Sets what is said where there is no text.
    pub fn set_hints(&mut self, hints: Hints) {
        self.hints = hints;
    }

    /// What is said in the block of the cursor, that is empty.
    pub(crate) fn hint(&self) -> Option<&SharedString> {
        if self.read_only.is_some() || self.editor.is_plain() {
            return None;
        }
        let doc = self.doc();
        let is_only = |block: &Node| block.is_textblock() && block.content().is_empty();
        let hint = if doc.child_count() == 1 && doc.child(0).is_some_and(is_only) {
            &self.hints.document
        } else {
            match commands::block_to_leave(self.editor.state())? {
                NodeType::Callout => &self.hints.callout,
                _ => &self.hints.quote,
            }
        };
        Some(hint).filter(|hint| !hint.is_empty())
    }

    /// Where the link under the mouse is.
    pub fn link_place(&mut self, window: &Window) -> Option<Bounds<Pixels>> {
        let (from, to) = self.over_link?;
        self.range_bounds(from, to, window)
    }

    /// What a field is for.
    pub fn label(&self) -> Option<SharedString> {
        self.field.as_ref().map(|field| field.label.clone())
    }

    /// If the mouse is on a link.
    pub fn is_on_link(&self) -> bool {
        self.over_link.is_some()
    }

    /// The link that the mouse is on, from its start to its end.
    fn link_under(&mut self, at: Point<Pixels>, window: &Window) -> Option<(usize, usize)> {
        let (pos, _) = self.hit(at)?;
        // At its end the mouse is still on it.
        let href = self
            .link_at(pos)
            .or_else(|| self.link_at(pos.checked_sub(1)?))?;
        let block = self.doc().resolve(pos).ok()?;
        let (start, parent) = (block.start(block.depth()), block.parent().clone());
        let is_it = |node: &Node| {
            let mut links = node.marks().iter().filter(|m| m.kind() == &MarkType::Link);
            links.any(|link| link.attrs().get("href") == Some(&Value::String(href.clone())))
        };
        let (mut at_node, mut range) = (start, None);
        for node in parent.content().iter() {
            let end = at_node + node.size();
            if is_it(node) {
                let (from, _) = range.unwrap_or((at_node, end));
                range = Some((from, end));
            } else if range.is_some_and(|(_, end)| end >= pos) {
                break;
            } else {
                range = None;
            }
            at_node = end;
        }
        let (from, to) = range?;
        let place = self.range_bounds(from, to, window)?;
        place.contains(&at).then_some((from, to))
    }

    fn range_bounds(&mut self, from: usize, to: usize, window: &Window) -> Option<Bounds<Pixels>> {
        let start = self.position_bounds(from, false, window)?;
        let end = self.position_bounds(to, true, window)?;
        let (left, right) = if end.top() > start.top() {
            // It goes on in another line: as wide as the text.
            let (ix, _) = self.caret(from, false, window)?;
            let (origin, _) = self.placed.get(&ix)?;
            (origin.x, origin.x + self.width)
        } else {
            (start.left(), end.right())
        };
        Some(Bounds::from_corners(
            point(left, start.top()),
            point(right, end.bottom()),
        ))
    }

    /// The rectangle of a position in the window, if it is drawn.
    fn position_bounds(
        &mut self,
        pos: usize,
        upstream: bool,
        window: &Window,
    ) -> Option<Bounds<Pixels>> {
        let (ix, bounds) = self.caret(pos, upstream, window)?;
        let (origin, _) = self.placed.get(&ix)?;
        Some(bounds + *origin)
    }

    /// The height of a block in the list, with the space that is only around the first one.
    fn block_height(&mut self, ix: usize, window: &Window) -> Pixels {
        let top = if ix == 0 { self.around.0 } else { Pixels::ZERO };
        self.flow(ix, self.width, window).height + top
    }

    /// Scrolls as little as needed for the cursor to be seen. It works out the places by itself,
    /// because the block of the cursor could be one that is not drawn yet.
    fn reveal_cursor(&mut self, window: &Window) {
        let view = self.list.viewport_bounds().size.height;
        if self.width == Pixels::ZERO || view == Pixels::ZERO || !std::mem::take(&mut self.reveal) {
            return;
        }
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let Some((block, caret)) = self.caret(head, self.upstream, window) else {
            return;
        };
        let above = if block == 0 {
            self.around.0
        } else {
            Pixels::ZERO
        };
        let (top, bottom) = (caret.top() + above, caret.bottom() + above);
        let margin = (self.style.size * 2.)
            .min((view - caret.size.height) / 2.)
            .max(Pixels::ZERO);
        let scroll = self.list.logical_scroll_top();
        // How far the cursor is from the top of what is shown, up to where it cannot be seen.
        let mut y = (block >= scroll.item_ix).then_some(-scroll.offset_in_item);
        for ix in scroll.item_ix..block {
            y = y.map(|y| y + self.block_height(ix, window));
            if y.is_some_and(|y| y > view) {
                break;
            }
        }
        let place = match y {
            _ if let Some(Typewriter { position, .. }) = self.typewriter => view * position,
            Some(y) if y + top >= margin && y + bottom <= view - margin => return,
            Some(y) if y + top >= margin => view - margin - caret.size.height,
            _ => margin,
        };
        self.scroll_block_to(block, top - place, window);
    }

    /// Puts at the top what is at some distance from the start of a block, above it if negative.
    fn scroll_block_to(&mut self, mut item_ix: usize, mut offset: Pixels, window: &Window) {
        while offset < Pixels::ZERO && item_ix > 0 {
            item_ix -= 1;
            offset += self.block_height(item_ix, window);
        }
        self.list.scroll_to(gpui::ListOffset {
            item_ix,
            offset_in_item: offset.max(Pixels::ZERO),
        });
    }

    // Screen readers

    /// The runs of a block, as it is laid out now if it is on the screen.
    pub(crate) fn reading(&mut self, ix: usize) -> Rc<Reading> {
        let flow = self.placed.get(&ix).map(|(_, flow)| flow.clone());
        let block = &mut self.blocks[ix];
        if let Some((from, reading)) = &block.reading {
            let same = match (from, &flow) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if same {
                return reading.clone();
            }
        }
        let reading = Rc::new(Reading::new(&block.node, flow.as_deref(), &self.style));
        block.reading = Some((flow, reading.clone()));
        reading
    }

    #[cfg(test)]
    pub(crate) fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// The document and the selection for a screen reader.
    pub(crate) fn speak(&mut self, scale: f32) -> Spoken {
        let mut nodes = Vec::with_capacity(self.blocks.len());
        for ix in 0..self.blocks.len() {
            let reading = self.reading(ix);
            let origin = self.placed.get(&ix).map(|(origin, _)| *origin);
            let id = self.blocks[ix].id;
            let runs = reading.nodes(origin, scale, self.language.as_deref());
            nodes.extend(
                runs.enumerate()
                    .map(|(run, node)| ((id, run), reading.goes_on(run), node)),
            );
        }
        let (anchor, head) = self.editor.state().selection().anchor_head(self.doc());
        let selection = [anchor, head].map(|pos| {
            let ix = self.block_of(pos);
            let (run, characters) = self.reading(ix).place(pos - self.starts[ix]);
            ((self.blocks[ix].id, run), characters)
        });
        Spoken {
            nodes,
            selection,
            language: self.language.clone(),
            ids: self.spoken.clone(),
        }
    }

    /// The part of what is said to the screen reader that is on the screen.
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn on_screen(&self, spoken: &Spoken, scale: f32) -> Range<usize> {
        let shown = self.list.viewport_bounds();
        let [top, bottom] = [shown.top(), shown.bottom()].map(|y| f64::from(f32::from(y) * scale));
        spoken.visible(top, bottom)
    }

    /// The position of something that a screen reader names.
    fn spoken_position(&mut self, at: &accesskit::TextPosition) -> Option<usize> {
        let (id, run) = {
            let ids = self.spoken.borrow();
            ids.iter().find(|(node, _)| *node == at.node)?.1
        };
        let ix = self.blocks.iter().position(|block| block.id == id)?;
        let pos = self.reading(ix).position((run, at.character_index))?;
        Some(self.starts[ix] + pos)
    }

    fn select_spoken(
        &mut self,
        selection: &accesskit::TextSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchor = self.spoken_position(&selection.anchor);
        let head = self.spoken_position(&selection.focus);
        if let (Some(anchor), Some(head)) = (anchor, head)
            && let (Ok(from), Ok(to)) = (self.doc().resolve(anchor), self.doc().resolve(head))
        {
            self.select(Selection::between(&from, &to), window, cx);
        }
    }

    /// After a frame: the layouts of the blocks that were not drawn are not kept.
    fn forget_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(first), Some(last)) = (self.placed.keys().min(), self.placed.keys().max()) else {
            return;
        };
        let near = first.saturating_sub(40)..last + 40;
        for (ix, block) in self.blocks.iter_mut().enumerate() {
            if !near.contains(&ix) {
                block.flow = None;
                // The one made from the layout would keep it.
                if matches!(block.reading, Some((Some(_), _))) {
                    block.reading = None;
                }
            }
        }
        self.release_pictures(Some(window), cx);
    }

    fn paint_block(
        &mut self,
        ix: usize,
        origin: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flow = self.flow(ix, self.width, window);
        self.placed.insert(ix, (origin, flow.clone()));
        self.paint_pictures(&flow, origin, window, cx);
        let visible = window.content_mask().bounds;
        let lit = self.lit(ix);
        let opacity = self.fade.as_ref().map_or(1., |fade| fade.opacity);
        let colors = &self.style.colors;
        let state = self.editor.state();
        let base = self.starts[ix];
        for q in &flow.quads {
            let bounds = q.bounds + origin;
            if !bounds.intersects(&visible) {
                continue;
            }
            if let Some(icon) = q.icon {
                let (name, source) = icon.source();
                let still = gpui::TransformationMatrix::unit();
                // Without it there are still the words.
                let _ = window.paint_svg(bounds, name.into(), Some(source), still, q.border, cx);
            } else {
                let style = if q.dashed {
                    gpui::BorderStyle::Dashed
                } else {
                    gpui::BorderStyle::Solid
                };
                window.paint_quad(quad(
                    bounds,
                    q.radius,
                    q.fill,
                    q.border_width,
                    q.border,
                    style,
                ));
            }
        }
        let selection = state.selection();
        let ranges = selection.ranges(state.doc());
        // After the last text there is nothing that a selection goes on to.
        let last = Selection::at_end(state.doc())
            .ends(state.doc())
            .map_or(usize::MAX, |(_, to)| to.pos());
        let picked = match selection {
            Selection::Node(pos) if self.can_write() => flow
                .pictures
                .iter()
                .find(|p| matches!(p.name, Name::Picture(_)) && base + p.pos == pos),
            _ => None,
        };
        for part in &flow.parts {
            let range = (base + part.pos, base + part.pos + part.size);
            let selected = match part.part {
                // A picture that is selected has a frame.
                Part::Leaf if picked.is_some_and(|p| p.pos == part.pos) => false,
                Part::Leaf => ranges.iter().any(|(a, b)| *a <= range.0 && range.1 <= *b),
                Part::Cell => {
                    matches!(selection, Selection::Cells { .. })
                        && ranges.iter().any(|(a, _)| *a == range.0 + 1)
                }
                Part::Check(_)
                | Part::Citation
                | Part::Number
                | Part::Note
                | Part::Code
                | Part::Variable => false,
            };
            if let Some(flash) = &self.flash
                && flash.pos == base + part.pos
                && matches!(part.part, Part::Citation | Part::Note)
            {
                let light = colors.accent.opacity(0.2 * flash.strength);
                window.paint_quad(fill(part.bounds + origin, light).corner_radii(px(2.)));
            }
            if selected {
                window.paint_quad(fill(part.bounds + origin, colors.selection));
            }
            if part.part == Part::Check(true) {
                paint_tick(
                    part.bounds.dilate(-AROUND_CHECK) + origin,
                    colors.background,
                    window,
                );
            }
        }
        if let Some(picture) = picked.filter(|_| !self.is_picture_covered) {
            let mut bounds = picture.bounds + origin;
            // While it is being taken it is only a frame: the text goes to its place at the end.
            if let Some(to) = self.sizing.and_then(|sizing| sizing.to) {
                let wide = picture.column * (to as f32 / 100.);
                let high = bounds.size.height * (wide / bounds.size.width.max(px(1.)));
                let left = bounds.center().x - wide / 2.;
                bounds = Bounds::new(point(left, bounds.top()), size(wide, high));
            }
            let ring = gpui::outline(
                bounds.dilate(px(2.)),
                colors.accent,
                gpui::BorderStyle::Solid,
            );
            window.paint_quad(
                ring.corner_radii(PICTURE_RADIUS + px(2.))
                    .border_widths(px(2.)),
            );
            let inset = SIDE_INSET + SIDE.width / 2.;
            let color = colors.accent.opacity(if self.on_edge { 1. } else { 0.7 });
            for x in [bounds.left() + inset, bounds.right() - inset] {
                let handle = size(SIDE.width, SIDE.height.min(bounds.size.height));
                let handle = Bounds::centered_at(point(x, bounds.center().y), handle);
                window.paint_quad(fill(handle, color).corner_radii(SIDE.width / 2.));
            }
        }
        let mut waits = false;
        for text in &flow.texts {
            let at = origin + text.at;
            let bounds = text.bounds() + origin;
            if !bounds.intersects(&visible) {
                continue;
            }
            let (inline, paragraph) = (&text.text.inline, &text.text.paragraph);
            paragraph.paint_background(inline, at, window);
            if !text.label {
                let (start, end) = (base + text.start, base + text.start + text.size());
                let bytes = |from: usize, to: usize| {
                    inline.byte(from.max(start) - start)..inline.byte(to.min(end) - start)
                };
                let first = self.found.partition_point(|(_, to)| *to <= start);
                for (ix, (from, to)) in self
                    .found
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take_while(|(_, f)| f.0 < end)
                {
                    let here = ix == self.current;
                    for rect in paragraph.rects(&bytes(*from, *to), text.width, false) {
                        window.paint_quad(fill(
                            rect + at,
                            if here { colors.current } else { colors.found },
                        ));
                        if here {
                            // Not only another colour.
                            let line = Bounds::new(
                                rect.bottom_left() - point(px(0.), px(2.)),
                                size(rect.size.width, px(2.)),
                            );
                            window.paint_quad(fill(line + at, colors.text));
                        }
                    }
                }
                // A field that is left has all of it selected, for who comes back.
                let is_left = self.field.is_some() && !self.focus.is_focused(window);
                if !is_left && !matches!(selection, Selection::Cells { .. }) {
                    for (from, to) in ranges
                        .iter()
                        .filter(|(a, b)| a < b && *a <= end && *b >= start)
                    {
                        for rect in
                            paragraph.rects(&bytes(*from, *to), text.width, *to > end && end < last)
                        {
                            window.paint_quad(fill(rect + at, colors.selection));
                        }
                    }
                }
                if let Some(marked) = self
                    .marked
                    .as_ref()
                    .filter(|m| m.range.start <= end && m.range.end >= start)
                {
                    for rect in paragraph.rects(
                        &bytes(marked.range.start, marked.range.end),
                        text.width,
                        false,
                    ) {
                        let line = Bounds::new(
                            point(rect.left(), rect.bottom() - rect.size.height * 0.18),
                            size(rect.size.width, px(1.)),
                        );
                        window.paint_quad(fill(line + at, colors.text));
                    }
                }
            }
            if let Some(lit) = &lit {
                // A picture has no colour to change: what is behind it goes over it.
                let veil = colors.background.opacity(1. - opacity);
                let inside = text.start..text.start + text.size() + 1;
                let formulas = flow.pictures.iter().filter(|picture| {
                    matches!(picture.name, Name::Formula(_))
                        && !picture.waits
                        && !text.label
                        && inside.contains(&picture.pos.max(text.start))
                        && !lit.iter().any(|lit| lit.contains(&picture.pos))
                });
                for formula in formulas {
                    window.paint_quad(fill(formula.bounds + origin, veil));
                }
            }
            let fade = lit.as_ref().map(|lit| {
                let start = text.start;
                let parts = lit
                    .iter()
                    .filter(|r| !text.label && r.end > start && r.start < start + text.size())
                    .map(|r| {
                        inline.byte(r.start.max(start) - start)
                            ..inline.byte(r.end.min(start + text.size()) - start)
                    });
                (parts.collect(), opacity)
            });
            paragraph.paint(inline, at, fade.as_ref(), window);
            let (start, end) = (base + text.start, base + text.start + text.size());
            let over = self.over_link.filter(|_| !text.label);
            if let Some((from, to)) = over.filter(|(from, to)| *from < end && *to > start) {
                // Under the mouse a link is fainter: what is behind it goes over it.
                let bytes = inline.byte(from.max(start) - start)..inline.byte(to.min(end) - start);
                for rect in paragraph.rects(&bytes, text.width, false) {
                    window.paint_quad(fill(rect + at, colors.background.opacity(0.2)));
                }
            }
            let Some(spelling) = self.spelling.as_ref().filter(|_| !text.label) else {
                continue;
            };
            if !text.text.is_checked(spelling) && Instant::now() > self.checks_until {
                if !waits {
                    waits = true;
                    cx.on_next_frame(window, |_, _, cx| cx.notify());
                }
                continue;
            }
            let wrong = text.text.wrong(spelling, &self.style);
            let cursor = selection.cursor_pos().filter(|_| self.writes);
            let start = base + text.start;
            let cursor = cursor
                .filter(|pos| (start..=start + text.size()).contains(pos))
                .map(|pos| inline.byte(pos - start));
            for word in wrong.iter() {
                if cursor.is_some_and(|at| word.start <= at && at <= word.end) {
                    continue;
                }
                let line = gpui::UnderlineStyle {
                    thickness: px(1.),
                    color: Some(colors.wrong.opacity(opacity)),
                    wavy: true,
                };
                for rect in paragraph.rects(word, text.width, false) {
                    let under = rect.bottom_left() - point(px(0.), rect.size.height * 0.16);
                    window.paint_underline(under + at, rect.size.width, &line);
                }
            }
        }
        if let Some(cursor) = selection.cursor_pos()
            && self.block_of(cursor) == ix
            && let Some(hint) = self.hint()
            && let Some(text) = Self::text_at(&flow, cursor - base)
        {
            let mut look = Look::text(&self.style);
            look.font.style = gpui::FontStyle::Italic;
            let run = TextRun {
                len: hint.len(),
                font: look.font,
                color: colors.muted,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let hint = hint.replace('\n', " ");
            let shape = window
                .text_system()
                .shape_line(hint.into(), look.size, &[run], None);
            let height = text.text.paragraph.height;
            let _ = shape.paint(origin + text.at, height, TextAlign::Left, None, window, cx);
        }
        let carried_to = self.carried.and_then(|carried| carried.to);
        if let Some(cursor) = carried_to.or(selection.cursor_pos())
            && (self.cursor_on || carried_to.is_some())
            && self.read_only.is_none()
            && self.focus.is_focused(window)
            && cursor >= base
            && cursor <= base + self.blocks[ix].node.size()
            && let Some(text) = Self::text_at(&flow, cursor - base)
        {
            let byte = text.text.inline.byte(cursor - base - text.start);
            let caret = text.text.paragraph.caret(Caret {
                byte,
                upstream: self.upstream,
            }) + origin
                + text.at;
            let trim = caret.size.height * 0.14;
            let caret = Bounds::from_corners(
                point(caret.left() - px(1.), caret.top() + trim),
                point(caret.left() + px(1.), caret.bottom() - trim),
            );
            window.paint_quad(fill(caret, colors.cursor));
        }
        self.paint_copy(&flow, base, origin, window, cx);
    }
}

/// Some content that takes the place of an abbreviation.
#[derive(Debug, Clone)]
pub struct Snippet {
    /// What to write to have it.
    pub trigger: String,
    /// The source, that goes as it is in a block of code.
    pub text: String,
    /// The same as a document.
    pub content: Node,
}

/// The line of a block that is the nearest below or above a cursor, or the first one of the block.
fn nearest_line(
    flow: &Flow,
    caret: Option<Bounds<Pixels>>,
    x: Pixels,
    down: bool,
) -> Option<(usize, bool)> {
    let mut best: Option<(Pixels, Pixels, usize, Caret)> = None;
    for text in flow.texts.iter().filter(|t| !t.label) {
        // A cell or a column goes on below itself, whatever is beside it.
        let (left, right) = text.column;
        let aside = (left - x).max(x - right).max(Pixels::ZERO);
        for (ix, line) in text.text.paragraph.lines.iter().enumerate() {
            let (top, bottom) = (text.at.y + line.top, text.at.y + line.bottom());
            let middle = (top + bottom) / 2.;
            let beyond = caret.is_none_or(|c| {
                if down {
                    middle > c.bottom()
                } else {
                    middle < c.top()
                }
            });
            let far = if down { top } else { -bottom };
            let better = best
                .as_ref()
                .is_none_or(|(a, f, ..)| (aside, far) < (*a, *f));
            if beyond && better {
                let caret = text.text.paragraph.closest(ix, x - text.at.x);
                best = Some((
                    aside,
                    far,
                    text.start + text.text.inline.unit(caret.byte),
                    caret,
                ));
            }
        }
    }
    best.map(|(_, _, pos, caret)| (pos, caret.upstream))
}

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let end = self.doc().content().size();
        let range = range.start.min(end)..range.end.min(end);
        actual.replace(range.clone());
        Some(motion::flat_text(self.doc(), range.start, range.end))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.editor.state().selection();
        let (from, to) = selection.range(self.doc());
        let (anchor, head) = selection.anchor_head(self.doc());
        Some(UTF16Selection {
            range: from..to,
            reversed: head < anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = self.doc();
        let end = doc.content().size();
        let ends = (
            doc.resolve(range.start.min(end)),
            doc.resolve(range.end.min(end)),
        );
        if let (Ok(from), Ok(to)) = ends {
            self.select(Selection::between(&from, &to), window, cx);
        }
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.doc().content().size())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|m| m.range.clone())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_composition(window, cx);
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_item(item, false, window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input(range, text, false, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input(range, text, true, window, cx);
        if let (Some(marked), Some(selected)) = (self.marked.clone(), selected) {
            let at = |unit: usize| (marked.range.start + unit).min(marked.range.end);
            let selection = Selection::Text {
                anchor: at(selected.start),
                head: at(selected.end),
            };
            if selection != self.editor.state().selection() {
                self.select(selection, window, cx);
            }
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let from = self.position_bounds(range.start, false, window)?;
        let to = self
            .position_bounds(range.end, true, window)
            .filter(|to| to.top() == from.top());
        let right = to
            .map_or(from.left(), |to| to.left())
            .max(from.left() + px(1.));
        Some(Bounds::from_corners(
            from.origin,
            point(right, from.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.hit(at).map(|(pos, _)| pos)
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Makes a listener for each action.
macro_rules! listen {
    ($element:expr, $cx:expr, $($action:ident => |$this:ident, $window:ident, $c:ident| $body:expr;)*) => {
        $element$(.on_action($cx.listener(|$this: &mut Self, _: &$action, $window, $c| {
            $body;
        })))*
    };
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.color(window, cx);
        self.checks_until = Instant::now() + COLORING;
        self.make_space(window);
        self.reveal_cursor(window);
        // When a frame is asked for a screen reader, the places are those of the last one.
        let spoken = window
            .is_a11y_active()
            .then(|| self.speak(window.scale_factor()));
        let view = cx.entity();
        let (selected, replaced) = (view.clone(), view.clone());
        let (first, last) = (view.clone(), view.clone());
        let style = self.style.clone();
        let around = self.around;
        let root = div()
            .id("document")
            .size_full()
            .bg(style.colors.background)
            .key_context("LetteraEditor")
            .track_focus(&self.focus)
            .role(match (&self.field, &self.read_only) {
                (Some(_), _) if self.is_one_line() => accesskit::Role::TextInput,
                (Some(_), _) => accesskit::Role::MultilineTextInput,
                (_, Some(_)) => accesskit::Role::Document,
                (_, None) => accesskit::Role::MultilineTextInput,
            })
            .when_some(
                self.read_only.clone().or(self.name.clone()),
                |root, label| root.aria_label(label),
            )
            .when_some(self.field.clone(), |root, field| {
                root.aria_label(field.label)
                    .aria_placeholder(field.placeholder)
            })
            .when_some(spoken, |root, spoken| {
                #[cfg(target_os = "macos")]
                let id = {
                    let id = format!("document-{}", cx.entity_id());
                    crate::macos::set_visible(&id, self.on_screen(&spoken, window.scale_factor()));
                    cx.on_next_frame(window, |_, window, _| crate::macos::teach(window));
                    id
                };
                root.a11y_synthetic_children(move |builder| {
                    #[cfg(target_os = "macos")]
                    builder.parent_node().set_author_id(id);
                    spoken.push(builder)
                })
            })
            .on_a11y_action(
                accesskit::Action::SetTextSelection,
                move |data, window, cx| {
                    if let Some(accesskit::ActionData::SetTextSelection(selection)) = data {
                        selected.update(cx, |this, cx| this.select_spoken(selection, window, cx));
                    }
                },
            )
            .on_a11y_action(
                accesskit::Action::ReplaceSelectedText,
                move |data, window, cx| {
                    if let Some(accesskit::ActionData::Value(text)) = data {
                        replaced.update(cx, |this, cx| this.input(None, text, false, window, cx));
                    }
                },
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over && this.over_link.take().is_some() {
                    cx.notify();
                    cx.emit(EditorEvent::LinkHovered);
                }
                if !*over && this.on_code.take().is_some() {
                    cx.notify();
                }
                if this.is_over != *over {
                    (this.is_over, this.on_handle) = (*over, None);
                    cx.notify();
                }
            }))
            .cursor(if self.gripped.is_some() {
                CursorStyle::ClosedHand
            } else if let Some(part) = self.on_handle {
                match part {
                    HandlePart::Sign => CursorStyle::PointingHand,
                    HandlePart::Grip => CursorStyle::OpenHand,
                }
            } else if self.on_edge || self.sizing.is_some() {
                CursorStyle::ResizeLeftRight
            } else if self.on_link || self.on_code.is_some_and(|(_, on_it)| on_it) {
                CursorStyle::PointingHand
            } else {
                CursorStyle::IBeam
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, _| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        (this.escaped, this.carried, this.sizing) = (true, None, None);
                        this.gripped = None;
                    }
                    "tab" => {}
                    _ => this.escaped = false,
                }
            }))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    // Away from the document there is no place for it.
                    if this.drag.take().is_some()
                        | this.carried.take().is_some()
                        | this.gripped.take().is_some()
                        | this.sizing.take().is_some()
                    {
                        cx.notify();
                    }
                }),
            );
        let root = listen!(root, cx,
            Backspace => |this, w, cx| this.delete_step(false, Step::Character, w, cx);
            Delete => |this, w, cx| this.delete_step(true, Step::Character, w, cx);
            DeleteWordLeft => |this, w, cx| this.delete_step(false, Step::Word, w, cx);
            DeleteWordRight => |this, w, cx| this.delete_step(true, Step::Word, w, cx);
            DeleteToLineStart => |this, w, cx| {
                let cursor = this.editor.state().selection().cursor_pos();
                match (cursor, this.line_edge(false, w)) {
                    (Some(pos), Some((start, _))) if start < pos => this.delete(start, pos, w, cx),
                    _ => this.delete_step(false, Step::Character, w, cx),
                }
            };
            Enter => |this, w, cx| if this.is_one_line() {
                cx.emit(EditorEvent::Submitted);
            } else {
                this.press(Key::Enter, w, cx);
            };
            LineBreak => |this, w, cx| if this.has_lines(cx) {
                this.press(Key::ShiftEnter, w, cx);
            };
            LeaveBlock => |this, w, cx| if this.field.is_some() {
                cx.emit(EditorEvent::Submitted);
            } else if let Some(href) = this.link() {
                cx.emit(EditorEvent::OpenLink(href));
            } else {
                this.press(Key::ModEnter, w, cx);
            };
            Tab => |this, w, cx| if std::mem::take(&mut this.escaped) {
                cx.propagate();
            } else {
                if this.has_tabs(cx) && !this.expand_snippet("", w, cx) {
                    this.press(Key::Tab, w, cx);
                }
            };
            BackTab => |this, w, cx| if std::mem::take(&mut this.escaped) {
                cx.propagate();
            } else if this.has_tabs(cx) {
                this.press(Key::ShiftTab, w, cx);
            };
            Left => |this, w, cx| this.horizontal(false, Step::Character, false, w, cx);
            Right => |this, w, cx| this.horizontal(true, Step::Character, false, w, cx);
            SelectLeft => |this, w, cx| this.horizontal(false, Step::Character, true, w, cx);
            SelectRight => |this, w, cx| this.horizontal(true, Step::Character, true, w, cx);
            WordLeft => |this, w, cx| this.horizontal(false, Step::Word, false, w, cx);
            WordRight => |this, w, cx| this.horizontal(true, Step::Word, false, w, cx);
            SelectWordLeft => |this, w, cx| this.horizontal(false, Step::Word, true, w, cx);
            SelectWordRight => |this, w, cx| this.horizontal(true, Step::Word, true, w, cx);
            Up => |this, w, cx| if this.has_lines(cx) {
                this.vertical(false, false, w, cx);
            };
            Down => |this, w, cx| if this.has_lines(cx) {
                this.vertical(true, false, w, cx);
            };
            SelectUp => |this, w, cx| this.vertical(false, true, w, cx);
            SelectDown => |this, w, cx| this.vertical(true, true, w, cx);
            LineStart => |this, w, cx| this.go_to_line_edge(false, false, w, cx);
            LineEnd => |this, w, cx| this.go_to_line_edge(true, false, w, cx);
            SelectLineStart => |this, w, cx| this.go_to_line_edge(false, true, w, cx);
            SelectLineEnd => |this, w, cx| this.go_to_line_edge(true, true, w, cx);
            DocumentStart => |this, w, cx| this.go_to_document_edge(false, false, w, cx);
            DocumentEnd => |this, w, cx| this.go_to_document_edge(true, false, w, cx);
            SelectDocumentStart => |this, w, cx| this.go_to_document_edge(false, true, w, cx);
            SelectDocumentEnd => |this, w, cx| this.go_to_document_edge(true, true, w, cx);
            SelectAll => |this, w, cx| this.select(Selection::All, w, cx);
            Undo => |this, w, cx| {
                let now = this.now(cx);
                this.edit(w, cx, |editor| editor.undo(now))
            };
            Redo => |this, w, cx| {
                let now = this.now(cx);
                this.edit(w, cx, |editor| editor.redo(now))
            };
            Copy => |this, _w, cx| this.copy_selection(cx);
            Cut => |this, w, cx| {
                if this.copy_selection(cx) {
                    this.run(w, cx, commands::delete_selection);
                }
            };
            Paste => |this, w, cx| {
                if let Some(item) = cx.read_from_clipboard() {
                    this.paste_item(item, false, w, cx);
                }
            };
            PasteText => |this, w, cx| {
                if let Some(item) = cx.read_from_clipboard() {
                    this.paste_item(item, true, w, cx);
                }
            };
        );
        // A plain text has no format: its menus are off.
        let root = if self.editor.is_plain() {
            root
        } else {
            let root = root.on_action(cx.listener(|this, of: &CalloutOfType, window, cx| {
                this.format(window, cx, |tr| commands::set_callout_type(tr, of.0));
            }));
            listen!(root, cx,
                Bold => |this, w, cx| this.mark(MarkType::Bold, w, cx);
                Italic => |this, w, cx| this.mark(MarkType::Italic, w, cx);
                Underline => |this, w, cx| this.mark(MarkType::Underline, w, cx);
                Strike => |this, w, cx| this.mark(MarkType::Strike, w, cx);
                Code => |this, w, cx| this.mark(MarkType::Code, w, cx);
                Highlight => |this, w, cx| this.mark(MarkType::Highlight, w, cx);
                Superscript => |this, w, cx| this.mark(MarkType::Superscript, w, cx);
                Subscript => |this, w, cx| this.mark(MarkType::Subscript, w, cx);
                ClearFormatting => |this, w, cx| this.format(w, cx, commands::clear_formatting);
                Paragraph => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::Paragraph));
                Heading1 => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::Heading(1)));
                Heading2 => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::Heading(2)));
                Heading3 => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::Heading(3)));
                BulletList => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::BulletList));
                OrderedList => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::OrderedList));
                TaskList => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::TaskList));
                Quote => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::Blockquote));
                CodeBlock => |this, w, cx| this.format(w, cx, |tr| commands::toggle_block(tr, commands::BlockType::CodeBlock));
                Callout => |this, w, cx| this.format(w, cx, |tr| commands::toggle_callout(tr, "info"));
                HorizontalRule => |this, w, cx| this.format(w, cx, commands::insert_rule);
                AlignLeft => |this, w, cx| this.format(w, cx, |tr| commands::set_text_align(tr, "left"));
                AlignCenter => |this, w, cx| this.format(w, cx, |tr| commands::set_text_align(tr, "center"));
                AlignRight => |this, w, cx| this.format(w, cx, |tr| commands::set_text_align(tr, "right"));
                Justify => |this, w, cx| this.format(w, cx, |tr| commands::set_text_align(tr, "justify"));
                Duplicate => |this, w, cx| this.format(w, cx, commands::duplicate_selection);
                MoveBlockUp => |this, w, cx| if this.can_write() { this.move_block(false, w, cx) };
                MoveBlockDown => |this, w, cx| if this.can_write() { this.move_block(true, w, cx) };
            )
        };
        // The first is drawn before the blocks, and the last after them.
        let before = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let focus = first.update(cx, |this, _| {
                    this.placed.clear();
                    this.focus.clone()
                });
                window.handle_input(&focus, ElementInputHandler::new(bounds, first.clone()), cx);
            },
        );
        let after = canvas(
            |_, _, _| (),
            move |_, (), window, cx| {
                last.update(cx, |this, cx| {
                    this.paint_grip(window, cx);
                    this.forget_hidden(window, cx);
                });
            },
        );
        let empty = self.doc().content().size() == 2;
        let placeholder = self.field.as_ref().filter(|_| empty).map(|field| {
            div()
                .absolute()
                .top(around.0)
                .left(style.side)
                .font_family(style.font.clone())
                .text_size(style.size)
                .line_height(style.size * style.line_height)
                .text_color(style.colors.muted)
                .child(field.placeholder.clone())
        });
        let count = self.blocks.len();
        let numbers = (self.editor.is_plain() && self.field.is_none()).then(|| {
            let digits = count.to_string().len().max(2);
            let height = style.size * style.line_height;
            let width = style.size * 0.62 * digits as f32 + px(16.);
            (style.font.clone(), style.size, height, width)
        });
        // The line of the cursor.
        let (_, head) = self.editor.state().selection().anchor_head(self.doc());
        let current = self.block_of(head);
        let (ink, muted) = (style.colors.text, style.colors.muted);
        let style_side = style.side;
        let blocks = list(self.list.clone(), move |ix, _, cx| {
            let faded = view.read(cx).faded(ix);
            let block = BlockElement {
                view: view.clone(),
                ix,
            };
            // The number of a line.
            let is_current = numbers.is_some() && ix == current;
            let number = numbers.as_ref().map(|(font, size, height, width)| {
                div()
                    .debug_selector(|| format!("line {}", ix + 1))
                    .flex_none()
                    .w(*width)
                    .pr(px(16.))
                    .flex()
                    .justify_end()
                    .font_family(font.clone())
                    .text_size(*size)
                    .line_height(*height)
                    .text_color(if is_current { ink } else { muted })
                    .child((ix + 1).to_string())
            });
            let side = || {
                div()
                    .flex_none()
                    .w(gpui::relative(style.side_share))
                    .max_w(style.side)
            };
            let band = numbers.as_ref().filter(|_| is_current).map(|(.., width)| {
                div()
                    .debug_selector(|| "current line".to_owned())
                    .absolute()
                    .top(if ix == 0 { around.0 } else { px(0.) })
                    .bottom(if ix + 1 == count { around.1 } else { px(0.) })
                    .left(style_side + *width - px(6.))
                    .right_0()
                    .bg(ink.opacity(0.04))
            });
            div()
                .relative()
                .w_full()
                .flex()
                .justify_center()
                .children(band)
                .child(side())
                .when_some(faded, |d, opacity| d.opacity(opacity))
                .when(ix == 0, |d| d.pt(around.0))
                .when(ix + 1 == count, |d| d.pb(around.1))
                .children(number)
                .child(div().flex_1().min_w_0().max_w(style.measure).child(block))
                .child(side())
                .into_any_element()
        });
        root.child(before.absolute().size_full())
            .children(placeholder)
            .child(blocks.size_full())
            .child(after.absolute().size_0())
    }
}

/// A block of the document in the list.
struct BlockElement {
    view: Entity<EditorView>,
    ix: usize,
}

impl Element for BlockElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let (view, ix) = (self.view.clone(), self.ix);
        let mut style = gpui::Style::default();
        style.size.width = gpui::relative(1.).into();
        let layout = window.request_measured_layout(style, move |known, available, window, cx| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let width = width.unwrap_or(px(600.));
            let flow = view.update(cx, |view, _| view.flow(ix, width, window));
            size(width, flow.height)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        cx: &mut App,
    ) {
        self.view
            .update(cx, |view, _| view.width = bounds.size.width);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.view.update(cx, |view, cx| {
            view.paint_block(self.ix, bounds.origin, window, cx)
        });
    }
}
