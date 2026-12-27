//! A block of the document laid out, with all that it contains.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, Corners, Edges, FontStyle, FontWeight, Hsla, Pixels, Point, TextRun, Window, point, px,
    size,
};
use lettera_doc::{Node, Rect, TableMap};
use lettera_model::{NodeType, Value};

use crate::formula::{Formula, FormulaKind};
use crate::inline::{Inline, Item, Look, parse_color};
use crate::layout::{Align, Caret, Paragraph, Shape};
use crate::pictures::{Extent, Name, Sizes};
use crate::spelling::Spelling;
use crate::style::{Style, callout, heading};
use crate::syntax::{self, Tokens};

/// The text of a block, laid out.
#[derive(Debug)]
pub(crate) struct Text {
    node: Node,
    shape: Shape,
    pub inline: Inline,
    pub paragraph: Paragraph,
    painted: Painted,
    /// The words that are wrong, for the spelling that was asked.
    wrong: RefCell<Option<(u64, Wrong)>>,
}

/// The bytes of the words that are wrong.
type Wrong = Rc<[Range<usize>]>;

impl Text {
    /// If the spelling was already asked about it.
    pub fn is_checked(&self, spelling: &Spelling) -> bool {
        matches!(&*self.wrong.borrow(), Some((id, _)) if *id == spelling.id())
    }

    /// The words that are wrong. Code has none, nor what is not text.
    pub fn wrong(&self, spelling: &Spelling, style: &Style) -> Wrong {
        if let Some((id, wrong)) = &*self.wrong.borrow()
            && *id == spelling.id()
        {
            return wrong.clone();
        }
        let is_source = matches!(
            self.node.kind(),
            NodeType::CodeBlock | NodeType::MathBlock | NodeType::MermaidDiagram
        );
        let mut wrong = if is_source {
            Vec::new()
        } else {
            spelling.check(&self.inline.text)
        };
        wrong.retain(|word| {
            let mut items = self.inline.items.iter();
            !items.any(|item| {
                (item.atom || item.look.font.family == style.code_font)
                    && item.bytes.start < word.end
                    && word.start < item.bytes.end
            })
        });
        let wrong: Wrong = wrong.into();
        *self.wrong.borrow_mut() = Some((spelling.id(), wrong.clone()));
        wrong
    }
}

/// Where the colours of the words come from.
#[derive(Debug, Clone, PartialEq)]
enum Painted {
    Not,
    /// The language of the block.
    Block,
    /// The lines above, too.
    Line(Tokens),
}

/// A text in its place.
#[derive(Debug, Clone)]
pub(crate) struct PlacedText {
    pub at: Point<Pixels>,
    pub width: Pixels,
    /// The sides of the cell or of the column that it is in.
    pub column: (Pixels, Pixels),
    /// Where its content starts, from the start of the block.
    pub start: usize,
    /// Text that is not of the document, such as the number of an item.
    pub label: bool,
    pub text: Rc<Text>,
}

impl PlacedText {
    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(self.at, size(self.width, self.text.paragraph.height))
    }

    pub fn size(&self) -> usize {
        self.text.node.content().size()
    }

    /// Is it the text of this block, as it is now?
    pub fn shows(&self, block: &Node) -> bool {
        self.text.node.is_same(block)
    }
}

/// A rectangle to draw.
#[derive(Debug, Clone)]
pub(crate) struct Quad {
    pub bounds: Bounds<Pixels>,
    pub fill: Hsla,
    pub border: Hsla,
    pub border_width: Edges<Pixels>,
    pub radius: Corners<Pixels>,
    pub dashed: bool,
    /// What is drawn in it, with the colour of the border.
    pub icon: Option<Icon>,
}

/// A drawing in the place of a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Icon {
    /// For a picture that is still to be chosen.
    Picture,
    /// For one that cannot be shown.
    Missing,
    /// To copy the code of a block.
    Copy,
    /// It was copied.
    Done,
}

impl Icon {
    /// Its name and its source.
    pub fn source(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Picture => ("editor/image", include_bytes!("icons/image.svg")),
            Self::Missing => ("editor/image-off", include_bytes!("icons/image-off.svg")),
            Self::Copy => ("editor/copy", include_bytes!("icons/copy.svg")),
            Self::Done => ("editor/check", include_bytes!("icons/check.svg")),
        }
    }
}

/// What something that is not text does.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Part {
    /// A node without text, that is selected as a whole.
    Leaf,
    /// A cell of a table.
    Cell,
    /// The box of a task.
    Check(bool),
    /// A block of code, that has a button to copy it.
    Code,
    /// A variable, in the text.
    Variable,
    /// The number of a note, in the text.
    Citation,
    /// The number at the start of a note: its position is the one of the note.
    Number,
    /// The whole note.
    Note,
}

impl Part {
    /// If a click is for it, and not for the text that it has inside.
    pub fn takes_clicks(&self) -> bool {
        !matches!(self, Self::Cell | Self::Note | Self::Code)
    }

    /// If the mouse becomes a hand over it.
    pub fn is_link(&self) -> bool {
        matches!(self, Self::Citation | Self::Number | Self::Variable)
    }
}

/// How far from the box of a task a click still takes it.
pub(crate) const AROUND_CHECK: Pixels = px(3.);

/// A node in its place.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub bounds: Bounds<Pixels>,
    /// The position of the node, from the start of the block.
    pub pos: usize,
    pub size: usize,
    pub part: Part,
}

/// A block laid out.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pub height: Pixels,
    pub texts: Vec<PlacedText>,
    pub parts: Vec<Placed>,
    pub quads: Vec<Quad>,
    /// The pictures.
    pub pictures: Vec<PlacedPicture>,
    /// There is a formula that shows its source, because the cursor is in it.
    pub open: bool,
    /// There is some code, and the grammars to colour it are not ready.
    pub uncolored: bool,
}

/// How many things of each kind there are.
type Drawn = [usize; 4];

impl Flow {
    fn drawn(&self) -> Drawn {
        [
            self.texts.len(),
            self.parts.len(),
            self.quads.len(),
            self.pictures.len(),
        ]
    }

    /// Moves down what was drawn between two moments.
    fn lower(&mut self, from: Drawn, to: Drawn, by: Pixels) {
        if by <= Pixels::ZERO {
            return;
        }
        let down = point(Pixels::ZERO, by);
        for text in &mut self.texts[from[0]..to[0]] {
            text.at += down;
        }
        for part in &mut self.parts[from[1]..to[1]] {
            part.bounds.origin += down;
        }
        for quad in &mut self.quads[from[2]..to[2]] {
            quad.bounds.origin += down;
        }
        for picture in &mut self.pictures[from[3]..to[3]] {
            picture.bounds.origin += down;
        }
    }
}

/// The colour of the lines of a table when nobody chose one.
const BORDER: &str = "#d0d0d0";

/// A picture in its place.
#[derive(Debug)]
pub(crate) struct PlacedPicture {
    pub bounds: Bounds<Pixels>,
    pub name: Name,
    /// It is not there yet, and maybe never will be: the bounds only say when it is needed.
    pub waits: bool,
    pub node: Node,
    /// The position of the node, from the start of the block.
    pub pos: usize,
    /// How wide is what it stays in: its width is a part of this.
    pub column: Pixels,
}

/// The corners of a picture.
pub(crate) const PICTURE_RADIUS: Pixels = px(8.);

/// What a block takes from what is around it.
#[derive(Debug, Clone)]
struct Around {
    look: Look,
    align: Align,
    line_height: f32,
    /// How many lists it is in.
    depth: usize,
    /// The paragraph with the mark that opens a quote, and how wide it is.
    opens: Option<(usize, Pixels)>,
    /// It is in an item of a list or in a cell, where the paragraphs are close.
    tight: Option<Pixels>,
}

/// The space that a block wants above and below. Between two blocks there is the larger one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Margins(Pixels, Pixels);

pub(crate) struct Builder<'a> {
    style: &'a Style,
    sizes: &'a Sizes,
    /// The pictures of the last time.
    old_pictures: &'a [PlacedPicture],
    window: &'a Window,
    /// The texts of the last time, to be used again if they did not change.
    old: &'a [PlacedText],
    next_old: usize,
    column: (Pixels, Pixels),
    /// The colours of the block, if it is a line of code.
    tokens: Option<&'a Tokens>,
    formulas: Formulas,
    flow: Flow,
}

/// How to show the formulas of a block.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Formulas {
    /// They are drawn, and not only their source.
    pub drawn: bool,
    /// The diagrams are always under their source.
    pub split: bool,
    /// The one that is being written, from the start of the block.
    pub open: Option<usize>,
}

fn number(node: &Node, name: &str) -> Option<f32> {
    match node.attrs().get(name)? {
        Value::Number(n) => Some(*n as f32),
        Value::String(text) => text.trim_end_matches("px").parse().ok(),
        _ => None,
    }
}

/// A part of the width, in hundredths: `30%`, or only `30`.
fn percent(node: &Node, name: &str) -> Option<f32> {
    let share = match node.attrs().get(name)? {
        Value::String(text) => text.trim().trim_end_matches('%').parse().ok(),
        _ => number(node, name),
    };
    share.filter(|share| *share > 0.)
}

fn string<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attrs().get(name)? {
        Value::String(text) if !text.is_empty() => Some(text),
        _ => None,
    }
}

fn align(name: Option<&str>) -> Option<Align> {
    match name? {
        "left" => Some(Align::Left),
        "center" => Some(Align::Center),
        "right" => Some(Align::Right),
        "justify" => Some(Align::Justify),
        _ => None,
    }
}

/// Lays out a block, that has its colours if it is a line of code. `previous` is the one before it
/// in the document.
pub(crate) fn lay_out(
    (node, tokens): (&Node, Option<&Tokens>),
    previous: Option<&Node>,
    width: Pixels,
    style: &Style,
    (sizes, formulas): (&Sizes, Formulas),
    old: Option<&Flow>,
    window: &Window,
) -> Flow {
    let mut builder = Builder {
        style,
        sizes,
        window,
        old: old.map_or(&[], |flow| &flow.texts),
        old_pictures: old.map_or(&[], |flow| &flow.pictures),
        next_old: 0,
        column: (px(0.), width),
        tokens,
        formulas,
        flow: Flow::default(),
    };
    let around = Around {
        look: Look::text(style),
        align: style.align,
        line_height: style.line_height,
        depth: 0,
        opens: None,
        tight: None,
    };
    let top = match previous {
        Some(previous) => builder.gap(previous, node, &around),
        // The space above a heading is there even if nothing is above it.
        None if style.airy && node.kind() == &NodeType::Heading => {
            window.pixel_snap(builder.margins(node, &around).0)
        }
        None => Pixels::ZERO,
    };
    let bottom = builder.block(node, previous, 0, point(px(0.), top), width, &around);
    builder.flow.height = bottom;
    builder.flow
}

impl Builder<'_> {
    fn margins(&self, node: &Node, around: &Around) -> Margins {
        let em = self.style.size;
        let same = |value: Pixels| Margins(value, value);
        match node.kind() {
            NodeType::Paragraph => match around.tight {
                Some(_) => Margins::default(),
                None => Margins(Pixels::ZERO, em * self.style.paragraph_gap),
            },
            NodeType::Heading => {
                let heading = heading(number(node, "level").unwrap_or(1.) as u32);
                match around.tight {
                    Some(gap) => same(gap),
                    None => Margins(
                        em * heading.above,
                        em * heading.below * self.style.heading_gap,
                    ),
                }
            }
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList
                if around.depth > 0 =>
            {
                Margins(em * 0.667 * self.style.list_gap, Pixels::ZERO)
            }
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList => {
                same(em * 0.667 * self.style.list_gap)
            }
            NodeType::HorizontalRule => same(em * 1.778),
            NodeType::Blockquote => same(em * 1.667),
            NodeType::FootnoteContent => Margins(em * 0.222, Pixels::ZERO),
            NodeType::LayoutRow | NodeType::Image => same(em * 0.889),
            _ => same(em * 1.333),
        }
    }

    fn gap(&self, above: &Node, below: &Node, around: &Around) -> Pixels {
        let (a, b) = (self.margins(above, around), self.margins(below, around));
        let paragraphs = [above, below]
            .iter()
            .all(|n| n.kind() == &NodeType::Paragraph);
        let gap = a.1.max(b.0);
        // On whole pixels, or the heights of many blocks would not add up to what is drawn.
        self.window
            .pixel_snap(gap.max(around.tight.filter(|_| paragraphs).unwrap_or_default()))
    }

    /// Lays out the children of a node one below the other. Gives the bottom.
    fn children(
        &mut self,
        node: &Node,
        mut pos: usize,
        mut at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let mut previous = None;
        for child in node.content().iter() {
            if let Some(previous) = previous {
                at.y += self.gap(previous, child, around);
            }
            at.y = self.block(child, previous, pos, at, width, around);
            pos += child.size();
            previous = Some(child);
        }
        at.y
    }

    fn text(
        &mut self,
        node: &Node,
        start: usize,
        at: Point<Pixels>,
        shape: Shape,
        label: bool,
    ) -> Pixels {
        let language = string(node, "language").filter(|_| node.kind() == &NodeType::CodeBlock);
        let painted = match (language, self.tokens) {
            (Some(_), _) if !syntax::is_ready() => {
                self.flow.uncolored = true;
                Painted::Not
            }
            (Some(_), _) => Painted::Block,
            (None, Some(tokens)) => Painted::Line(tokens.clone()),
            (None, None) => Painted::Not,
        };
        let left = &self.old[self.next_old.min(self.old.len())..];
        let known = left.iter().position(|old| {
            old.text.node.is_same(node)
                && old.text.shape == shape
                && old.text.painted == painted
                && old.text.inline.formulas.iter().all(|(item, formula)| {
                    let known = self.extent(formula, shape.width);
                    old.text.inline.items[*item].drawn == known.and_then(Result::ok)
                })
        });
        let text = match known {
            Some(ix) => {
                self.next_old += ix + 1;
                left[ix].text.clone()
            }
            None => {
                let draw = |source: &str, look: &Look| {
                    let formula = self.formula(source, FormulaKind::Inline, look)?;
                    let extent = self.extent(&formula, shape.width);
                    Some((formula, extent.and_then(Result::ok)))
                };
                let mut inline = Inline::drawn(node, &shape.base, self.style, &draw);
                let tokens = match &painted {
                    Painted::Not => None,
                    Painted::Line(tokens) => Some(tokens.clone()),
                    Painted::Block => {
                        language.map(|language| syntax::block(language, &inline.text))
                    }
                };
                if let Some(tokens) = tokens.filter(|tokens| !tokens.is_empty()) {
                    inline = inline.colored(&tokens, self.style);
                }
                Rc::new(self.make(node.clone(), inline, shape, painted))
            }
        };
        let mut inner = 0;
        for child in node.content().iter() {
            let part = match child.kind() {
                NodeType::FootnoteRef => Some(Part::Citation),
                NodeType::Variable => Some(Part::Variable),
                _ => None,
            };
            if let Some(part) = part {
                let caret = |unit, upstream| {
                    let byte = text.inline.byte(unit);
                    text.paragraph.caret(Caret { byte, upstream })
                };
                let (from, to) = (caret(inner, false), caret(inner + child.size(), true));
                self.flow.parts.push(Placed {
                    bounds: Bounds::from_corners(from.origin, to.bottom_right()) + at,
                    pos: start + inner,
                    size: child.size(),
                    part,
                });
            }
            inner += child.size();
        }
        self.place(text, start, at, label)
    }

    /// The formula or the diagram of a block, unless only its source is to be seen.
    fn closed(&mut self, node: &Node, pos: usize, around: &Around) -> Option<Formula> {
        let kind = match node.kind() {
            NodeType::MathBlock => FormulaKind::Block,
            NodeType::MermaidDiagram => FormulaKind::Diagram,
            _ => return None,
        };
        if self.formulas.open == Some(pos) {
            self.flow.open = true;
            if !self.is_split(node) {
                return None;
            }
        }
        // A diagram has colours of its own, for a light or a dark page.
        let look = match kind {
            FormulaKind::Diagram => &Look::text(self.style),
            _ => &around.look,
        };
        self.formula(&node.text_content(), kind, look)
    }

    /// If a block shows both its source and its drawing.
    fn is_split(&self, node: &Node) -> bool {
        self.formulas.split && node.kind() == &NodeType::MermaidDiagram
    }

    /// The size of a formula in a column, or what is wrong with it, when who draws it has finished.
    fn extent(
        &self,
        formula: &Formula,
        width: Pixels,
    ) -> Option<Result<Extent, gpui::SharedString>> {
        let known = self.sizes.get(&Name::Formula(formula.clone()))?;
        Some(known.clone().map(|extent| extent.within(width)))
    }

    /// The diagram that a block showed before.
    fn last_drawing(&self, pos: usize, width: Pixels) -> Option<(Formula, Extent)> {
        self.old_pictures
            .iter()
            .find_map(|picture| match &picture.name {
                Name::Formula(formula)
                    if picture.pos == pos && formula.kind == FormulaKind::Diagram =>
                {
                    Some((formula.clone(), self.extent(formula, width)?.ok()?))
                }
                _ => None,
            })
    }

    /// A formula with a look.
    fn formula(&self, source: &str, kind: FormulaKind, look: &Look) -> Option<Formula> {
        if !self.formulas.drawn || source.trim().is_empty() {
            return None;
        }
        let scale = self.window.scale_factor();
        Some(Formula::new(source, kind, (look.size, look.color), scale))
    }

    fn make(&self, node: Node, inline: Inline, shape: Shape, painted: Painted) -> Text {
        let paragraph = Paragraph::new(&inline, &shape, self.window);
        Text {
            node,
            shape,
            inline,
            paragraph,
            painted,
            wrong: RefCell::default(),
        }
    }

    fn place(&mut self, text: Rc<Text>, start: usize, at: Point<Pixels>, label: bool) -> Pixels {
        let bottom = at.y + text.paragraph.height;
        let width = text.shape.width;
        for (item, formula) in &text.inline.formulas {
            let item_ = &text.inline.items[*item];
            let place = item_.drawn.zip(text.paragraph.origin_of(*item));
            let bounds = match place {
                Some((extent, origin)) => {
                    let top = origin - point(Pixels::ZERO, extent.baseline);
                    Bounds::new(at + top, extent.size)
                }
                // It is to be drawn when this is on the screen.
                None => Bounds::new(at, size(width, text.paragraph.height)),
            };
            self.flow.pictures.push(PlacedPicture {
                bounds,
                name: Name::Formula(formula.clone()),
                waits: place.is_none(),
                node: text.node.clone(),
                pos: start + item_.units.start,
                column: width,
            });
        }
        self.flow.texts.push(PlacedText {
            at,
            width,
            column: self.column,
            start,
            label,
            text,
        });
        bottom
    }

    /// A text that is not of the document.
    fn label(&mut self, text: String, at: Point<Pixels>, shape: Shape) -> Pixels {
        let Some(node) = Node::new_text(text, Vec::new()) else {
            return at.y;
        };
        let content = node.text().unwrap_or_default().to_owned();
        let item = Item {
            bytes: 0..content.len(),
            units: 0..0,
            look: shape.base.clone(),
            atom: false,
            drawn: None,
        };
        let inline = Inline {
            text: content.into(),
            items: vec![item],
            formulas: Vec::new(),
        };
        let text = Rc::new(self.make(node, inline, shape, Painted::Not));
        self.place(text, 0, at, true)
    }

    fn quad(&mut self, bounds: Bounds<Pixels>, fill: Hsla) -> usize {
        self.flow.quads.push(Quad {
            bounds,
            fill,
            border: gpui::transparent_black(),
            border_width: Edges::default(),
            radius: Corners::default(),
            dashed: false,
            icon: None,
        });
        self.flow.quads.len() - 1
    }

    /// Lays out a block. `pos` is its position. Gives its bottom.
    fn block(
        &mut self,
        node: &Node,
        previous: Option<&Node>,
        pos: usize,
        at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let em = self.style.size;
        let colors = &self.style.colors;
        let own_align = align(string(node, "textAlign")).unwrap_or(around.align);
        let shape = |look: Look| Shape {
            width,
            align: own_align,
            line_height: around.line_height,
            indent: Pixels::ZERO,
            base: look,
        };
        let formula = self.closed(node, pos, around);
        match node.kind() {
            NodeType::Paragraph => {
                let mut shape = shape(around.look.clone());
                let follows = previous.is_some_and(|p| p.kind() == &NodeType::Paragraph);
                if follows && around.tight.is_none() {
                    shape.indent = em * self.style.first_indent;
                }
                if let Some((_, wide)) = around.opens.filter(|(open, _)| *open == pos) {
                    shape.indent = wide;
                }
                self.text(node, pos + 1, at, shape, false)
            }
            NodeType::Heading => {
                let level = number(node, "level").unwrap_or(1.) as u32;
                let mut look = around.look.clone();
                let heading = heading(level);
                look.size = em * heading.size;
                look.font.weight = heading.weight;
                if level > 5 {
                    look.color = colors.muted;
                }
                let shape = Shape {
                    line_height: heading.line_height,
                    ..shape(look)
                };
                self.text(node, pos + 1, at, shape, false)
            }
            NodeType::FootnoteContent => {
                let line = Bounds::new(at, size(width, px(1.)));
                self.quad(line, colors.border);
                let mut look = around.look.clone();
                look.size = em * 0.778;
                look.color = colors.muted;
                let mut shape = Shape {
                    line_height: 1.6,
                    ..shape(look)
                };
                let top = at.y + em * 0.45;
                let index = number(node, "index").unwrap_or(0.);
                let mut number = shape.clone();
                number.align = Align::Left;
                number.base.color = colors.accent;
                number.base.font.weight = gpui::FontWeight::SEMIBOLD;
                let mark = format!("{index}. ");
                let wide = self.measure(&mark, &number.base);
                let high = self.label(mark, point(at.x, top), number) - top;
                let mut part = |bounds, part| {
                    self.flow.parts.push(Placed {
                        bounds,
                        pos,
                        size: node.size(),
                        part,
                    });
                };
                part(
                    Bounds::new(point(at.x, top), size(wide, high)),
                    Part::Number,
                );
                // The text starts beside the number, and goes on under it.
                shape.indent = wide + em * 0.222;
                let bottom = self.text(node, pos + 1, point(at.x, top), shape, false) + em * 0.45;
                let all = Bounds::new(at, size(width, bottom - at.y));
                self.flow.parts.push(Placed {
                    bounds: all,
                    pos,
                    size: node.size(),
                    part: Part::Note,
                });
                bottom
            }
            NodeType::MathBlock | NodeType::MermaidDiagram
                if !self.is_split(node)
                    && let Some(formula) = &formula
                    && let Some(Ok(extent)) = self.extent(formula, width) =>
            {
                let mut shape = shape(around.look.clone());
                (shape.align, shape.line_height) = (Align::Center, 1.);
                let inline = Inline::formula(node, &shape.base, formula.clone(), extent);
                let text = Rc::new(self.make(node.clone(), inline, shape, Painted::Not));
                self.place(text, pos + 1, at, false)
            }
            NodeType::CodeBlock | NodeType::MathBlock | NodeType::MermaidDiagram => {
                let (x, y) = (em * 1.111 + px(1.), em * 0.889 + px(1.));
                let quad = self.quad(Bounds::new(at, size(width, px(0.))), colors.surface);
                let mut code = Shape {
                    line_height: 1.6,
                    align: Align::Left,
                    ..shape(Look::code(self.style))
                };
                code.width = (width - x * 2.).max(em);
                let bottom = self.text(node, pos + 1, at + point(x, y), code, false) + y;
                let quad = &mut self.flow.quads[quad];
                quad.bounds.size.height = bottom - at.y;
                quad.border = colors.border;
                quad.border_width = Edges::all(px(1.));
                quad.radius = Corners::all(px(8.));
                let bounds = quad.bounds;
                if node.kind() == &NodeType::CodeBlock {
                    self.flow.parts.push(Placed {
                        bounds,
                        pos,
                        size: node.size(),
                        part: Part::Code,
                    });
                }
                let Some(formula) = formula else {
                    return bottom;
                };
                let known = self.extent(&formula, width);
                let last = match &known {
                    Some(Ok(extent)) => Some((formula.clone(), *extent)),
                    // It stays until the next one is there, or the text under it would jump.
                    _ if self.is_split(node) => self.last_drawing(pos, width),
                    _ => None,
                };
                let mut draw = |formula, bounds, waits| {
                    self.flow.pictures.push(PlacedPicture {
                        bounds,
                        name: Name::Formula(formula),
                        waits,
                        node: node.clone(),
                        pos,
                        column: width,
                    });
                };
                if !matches!(known, Some(Ok(_))) {
                    // It will be drawn when it is on the screen.
                    draw(formula.clone(), bounds, true);
                }
                if let Some((last, extent)) = last {
                    let left = at.x + (width - extent.size.width) / 2.;
                    let bounds = Bounds::new(point(left, bottom + y), extent.size);
                    draw(last, bounds, false);
                    return bounds.bottom() + y;
                }
                match known {
                    Some(Err(wrong)) if formula.kind == FormulaKind::Diagram => {
                        let mut shape = shape(Look::text(self.style));
                        shape.base.size = em * 0.85;
                        shape.base.color = colors.muted;
                        self.label(wrong.to_string(), point(at.x, bottom + y / 2.), shape)
                    }
                    _ => bottom,
                }
            }
            NodeType::Blockquote => {
                let bar = self.quad(Bounds::new(at, size(px(3.), px(0.))), colors.border);
                let mut inner = around.clone();
                inner.look.color = colors.muted;
                inner.look.font.style = FontStyle::Italic;
                inner.look.font.weight = FontWeight::MEDIUM;
                inner.tight = None;
                let indent = em * 0.889 + px(3.);
                let (first, last) = quoted(node, pos + 1);
                let mark = |text: &str| {
                    let shape = Shape {
                        width: px(0.),
                        align: Align::Left,
                        ..shape(inner.look.clone())
                    };
                    (text.to_owned(), shape)
                };
                let (open, close) = (mark("“"), mark("”"));
                let wide = self.measure(&open.0, &inner.look);
                inner.opens = first.map(|first| (first, wide));
                let bottom = self.children(
                    node,
                    pos + 1,
                    at + point(indent, px(0.)),
                    width - indent,
                    &inner,
                );
                // Around the first and the last paragraph, as a browser does.
                let find = |flow: &Flow, start: usize| {
                    let text = flow
                        .texts
                        .iter()
                        .find(|t| !t.label && t.start == start + 1)?;
                    let lines = &text.text.paragraph.lines;
                    let (from, to) = (lines.first()?, lines.last()?);
                    Some((
                        text.at + point(from.ends().0 - wide, from.top),
                        text.at + point(to.ends().1, to.top),
                    ))
                };
                if let Some((place, _)) = first.and_then(|first| find(&self.flow, first)) {
                    self.label(open.0, place, open.1);
                }
                if let Some((_, place)) = last.and_then(|last| find(&self.flow, last)) {
                    self.label(close.0, place, close.1);
                }
                self.flow.quads[bar].bounds.size.height = bottom - at.y;
                bottom
            }
            NodeType::Callout => {
                let color = callout(string(node, "type").unwrap_or("info"));
                let back = self.quad(Bounds::new(at, size(width, px(0.))), color.opacity(0.08));
                let (x, y) = (em * 1.111, em * 0.889);
                let inner = Around {
                    tight: None,
                    ..around.clone()
                };
                let bottom = self.children(
                    node,
                    pos + 1,
                    at + point(x + px(4.), y),
                    width - x * 2. - px(4.),
                    &inner,
                ) + y;
                // The space after the last item of a list stays inside.
                let is_list = |node: &Node| {
                    matches!(
                        node.kind(),
                        NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList
                    )
                };
                let after = node.content().last().filter(|last| is_list(last));
                let bottom = bottom + after.map_or(px(0.), |_| em * 0.222 * self.style.item_gap);
                let back = &mut self.flow.quads[back];
                back.radius = Corners::all(px(8.));
                back.border = color;
                back.border_width.left = px(4.);
                back.bounds.size.height = bottom - at.y;
                bottom
            }
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList => {
                self.list(node, pos, at, width, around)
            }
            NodeType::Table => self.table(node, pos, at, width, around),
            NodeType::LayoutRow => self.columns(node, pos, at, width, around),
            NodeType::HorizontalRule => {
                // The line is thin: a little space around it makes it easy to take.
                let bounds = Bounds::new(at - point(px(0.), px(6.)), size(width, px(13.)));
                self.quad(Bounds::new(at, size(width, px(1.))), colors.border);
                self.leaf(node, pos, bounds);
                at.y + px(1.)
            }
            NodeType::Image => self.image(node, pos, at, width, around),
            // A node without content, or one that this version does not know how to show.
            _ if node.is_leaf() => at.y,
            _ => self.children(node, pos + 1, at, width, around),
        }
    }

    /// How wide a short text is, on one line.
    fn measure(&self, text: &str, look: &Look) -> Pixels {
        let run = TextRun {
            len: text.len(),
            font: look.font.clone(),
            color: look.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let system = self.window.text_system();
        system.layout_line(text, look.size, &[run], None).width
    }

    fn leaf(&mut self, node: &Node, pos: usize, bounds: Bounds<Pixels>) {
        self.flow.parts.push(Placed {
            bounds,
            pos,
            size: node.size(),
            part: Part::Leaf,
        });
    }

    fn image(
        &mut self,
        node: &Node,
        pos: usize,
        at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let em = self.style.size;
        let known = string(node, "src")
            .and_then(|src| self.sizes.get(&Name::Picture(src.to_owned().into())));
        let own = known.and_then(|known| known.as_ref().ok());
        let own = own.map(|own| own.size);
        // The one that keeps the place of another has no address, and there is nothing to draw.
        let placeholder = node.attrs().get("placeholder") == Some(&Value::Bool(true));
        let missing = !placeholder && matches!(known, Some(Err(_)));
        let mut look = around.look.clone();
        look.color = self.style.colors.muted;
        look.size = em * 0.667;
        // The width that someone chose is in hundredths of the column.
        let wide = match (string(node, "widthPreset"), number(node, "width")) {
            (Some("full"), _) => width,
            (Some("wide"), _) => width * 1.2,
            (_, Some(share)) => width * (share / 100.),
            _ if missing => self.measure(&self.style.missing, &look).ceil().min(width),
            _ => {
                let natural = number(node, "phWidth").map(px).or(own.map(|own| own.width));
                natural.unwrap_or(width).min(width)
            }
        };
        // As high as the picture is, or as it will be: until it is there, like a film.
        let ratio = |w: Option<f32>, h: Option<f32>| Some(h? / w.filter(|w| *w > 0.)?);
        let ratio = own
            .map(|own| own.height / own.width)
            .or(ratio(number(node, "phWidth"), number(node, "phHeight")))
            .unwrap_or(9. / 16.);
        let high = if missing { px(120.) } else { wide * ratio };
        let bounds = Bounds::new(at + point((width - wide) / 2., px(0.)), size(wide, high));
        self.leaf(node, pos, bounds);
        let src = string(node, "src").filter(|_| !placeholder);
        self.flow.pictures.push(PlacedPicture {
            bounds,
            waits: src.is_none(),
            name: Name::Picture(src.unwrap_or_default().to_owned().into()),
            node: node.clone(),
            pos,
            column: width,
        });
        let mut shape = Shape {
            width: wide,
            align: Align::Center,
            line_height: 4. / 3.,
            indent: Pixels::ZERO,
            base: look,
        };
        if own.is_none() {
            let colors = &self.style.colors;
            let (surface, border) = (colors.surface, colors.border);
            let alt = string(node, "alt").map(str::to_owned);
            let back = self.quad(bounds, surface);
            let quad = &mut self.flow.quads[back];
            quad.radius = Corners::all(PICTURE_RADIUS);
            let (icon, said) = if placeholder {
                quad.radius = Corners::all(px(12.));
                quad.fill = surface.opacity(0.4);
                (quad.border, quad.border_width) = (border, Edges::all(px(2.)));
                quad.dashed = true;
                let size = number(node, "phWidth").zip(number(node, "phHeight"));
                let size = size.map(|(w, h)| format!("{w} × {h}"));
                let said = size.into_iter().chain(alt).collect();
                (Some((Icon::Picture, px(32.))), said)
            } else if missing {
                quad.radius = Corners::all(px(12.));
                let said = vec![self.style.missing.to_string()];
                (Some((Icon::Missing, px(40.))), said)
            } else {
                (None, alt.into_iter().collect::<Vec<_>>())
            };
            self.stand_in(bounds, icon, said, &shape);
        }
        match string(node, "caption") {
            Some(caption) => {
                shape.width = width;
                shape.line_height = 1.43;
                shape.base.size = em * 0.778;
                let below = point(at.x, bounds.bottom() + px(8.));
                self.label(caption.to_owned(), below, shape)
            }
            None => bounds.bottom(),
        }
    }

    /// What there is in the place of a picture: a drawing and some words, one below the other in the
    /// middle.
    fn stand_in(
        &mut self,
        bounds: Bounds<Pixels>,
        icon: Option<(Icon, Pixels)>,
        said: Vec<String>,
        shape: &Shape,
    ) {
        let (gap, from) = (px(8.), self.flow.texts.len());
        let mut y = bounds.top();
        if let Some((icon, side)) = icon {
            let left = bounds.center().x - side / 2.;
            let place = Bounds::new(point(left, y), size(side, side));
            let quad = self.quad(place, gpui::transparent_black());
            let quad = &mut self.flow.quads[quad];
            (quad.icon, quad.border) = (Some(icon), shape.base.color);
            y += side + gap;
        }
        for text in said {
            y = self.label(text, point(bounds.left(), y), shape.clone()) + gap;
        }
        // Now that their height is known, they go in the middle.
        let down = (bounds.size.height - (y - gap - bounds.top())) / 2.;
        for text in &mut self.flow.texts[from..] {
            text.at.y += down;
        }
        if icon.is_some()
            && let Some(quad) = self.flow.quads.last_mut()
        {
            quad.bounds.origin.y += down;
        }
    }

    fn list(
        &mut self,
        list: &Node,
        pos: usize,
        at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let em = self.style.size;
        let colors = &self.style.colors;
        let mut inner = around.clone();
        inner.depth += 1;
        inner.tight = Some(em * 0.444);
        let task = list.kind() == &NodeType::TaskList;
        let indent = em * if task { 2.222 } else { 1.778 };
        let start = number(list, "start").unwrap_or(1.) as i64;
        let mut item_pos = pos + 1;
        let mut y = at.y;
        for (ix, item) in list.content().iter().enumerate() {
            if ix > 0 {
                y += em * 0.222 * self.style.item_gap;
            }
            if task {
                let done = item.attrs().get("checked") == Some(&Value::Bool(true));
                let side = em * 1.333;
                let bounds = Bounds::new(point(at.x + em * 0.444, y), size(side, side));
                let quad = self.quad(
                    bounds,
                    if done {
                        colors.accent
                    } else {
                        gpui::transparent_black()
                    },
                );
                let quad = &mut self.flow.quads[quad];
                quad.border = if done { colors.accent } else { colors.muted };
                quad.border_width = Edges::all(px(1.5));
                quad.radius = Corners::all(px(4.));
                self.flow.parts.push(Placed {
                    bounds: bounds.dilate(AROUND_CHECK),
                    pos: item_pos,
                    size: item.size(),
                    part: Part::Check(done),
                });
            } else {
                let ordered = list.kind() == &NodeType::OrderedList;
                if !ordered {
                    self.bullet(point(at.x + indent - em * 0.444, y), around);
                }
                let marker = if ordered {
                    marker(start + ix as i64, string(list, "type"))
                } else {
                    "•".to_owned()
                };
                let gap = em * 0.7;
                let room = indent + em * 2.;
                let shape = Shape {
                    width: room - gap,
                    align: Align::Right,
                    line_height: around.line_height,
                    indent: Pixels::ZERO,
                    base: Look {
                        // The point is drawn: this is for who listens.
                        color: if ordered {
                            colors.muted
                        } else {
                            gpui::transparent_black()
                        },
                        ..around.look.clone()
                    },
                };
                self.label(marker, point(at.x + indent - room, y), shape);
            }
            y = self.children(
                item,
                item_pos + 1,
                point(at.x + indent, y),
                width - indent,
                &inner,
            );
            item_pos += item.size();
        }
        y
    }

    /// The point of an item, that ends before `at`: as large and as far as a browser makes it.
    fn bullet(&mut self, at: Point<Pixels>, around: &Around) {
        let em = self.style.size;
        let system = self.window.text_system();
        let font = system.resolve_font(&around.look.font);
        let (ascent, descent) = (system.ascent(font, em), system.descent(font, em).abs());
        let baseline = at.y + (em * around.line_height - ascent - descent) / 2. + ascent;
        let part = ascent * (2. / 3.);
        let side = (part / 2.).round();
        let place = point(at.x - part - px(8.), baseline - ascent / 2.);
        let quad = self.quad(
            Bounds::new(place.map(|side| side.round()), size(side, side)),
            self.style.colors.muted,
        );
        let quad = &mut self.flow.quads[quad];
        quad.radius = Corners::all(side / 2.);
    }

    fn columns(
        &mut self,
        row: &Node,
        pos: usize,
        at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let gap = self.style.size * 1.333;
        let count = row.child_count().max(1) as f32;
        let shares: Vec<_> = row
            .content()
            .iter()
            .map(|c| percent(c, "width").unwrap_or(100. / count))
            .collect();
        let total: f32 = shares.iter().sum();
        let room = (width - gap * (count - 1.)).max(px(1.));
        // They shrink to leave room for the space between them, but do not grow to fill the row.
        let room = room.min(width * (total / 100.));
        let (mut x, mut inner, mut bottom) = (at.x, pos + 1, at.y);
        for (column, share) in row.content().iter().zip(shares) {
            let wide = room * (share / total);
            let outer = std::mem::replace(&mut self.column, (x, x + wide));
            // What is outside of the first and of the last block stays in the column.
            let edge = |node: Option<&Node>| node.map(|n| self.margins(n, around));
            let content = column.content();
            let above = edge(content.first()).unwrap_or_default().0;
            let below = edge(content.last()).unwrap_or_default().1;
            let top = point(x, at.y + above);
            let end = self.children(column, inner + 1, top, wide, around);
            bottom = bottom.max(end + below);
            self.column = outer;
            x += wide + gap;
            inner += column.size();
        }
        bottom
    }

    fn table(
        &mut self,
        table: &Node,
        pos: usize,
        at: Point<Pixels>,
        width: Pixels,
        around: &Around,
    ) -> Pixels {
        let em = self.style.size;
        let map = TableMap::new(table);
        if map.width == 0 || map.height == 0 {
            return at.y;
        }
        // What a table has without anyone choosing it follows the theme.
        let border = string(table, "borderColor")
            .filter(|color| *color != BORDER)
            .and_then(parse_color)
            .unwrap_or(self.style.colors.border);
        let line = px(number(table, "borderWidth").unwrap_or(1.).clamp(0., 8.));
        let (sides, tops) = match string(table, "borderStyle") {
            Some("none") => (Pixels::ZERO, Pixels::ZERO),
            Some("horizontal") => (Pixels::ZERO, line),
            _ => (line, line),
        };
        let lift = match string(table, "valign") {
            Some("middle") => 0.5,
            Some("bottom") => 1.,
            _ => 0.,
        };
        let padding = px(number(table, "padding").unwrap_or(8.)) + line / 2.;
        let xs = column_edges(table, &map, width - sides);
        let mut inner = around.clone();
        inner.tight = Some(em * 0.311);
        inner.look.size = em * 0.889;
        let em = inner.look.size;
        inner.line_height = number(table, "lineHeight").unwrap_or(1.4);
        inner.align = align(string(table, "align")).unwrap_or(Align::Left);
        // The bottom of each row, as tall as what is in it.
        let mut ys = vec![at.y];
        let mut open: Vec<(usize, usize, Pixels)> = Vec::new();
        let mut boxes = Vec::new();
        let mut row_start = 0;
        let mut cells = Vec::new();
        for row in table.content().iter() {
            let mut cell_start = row_start + 1;
            for cell in row.content().iter() {
                cells.push((cell_start, cell));
                cell_start += cell.size();
            }
            row_start += row.size();
        }
        let mut cells = cells.into_iter().peekable();
        for row in 0..map.height {
            let top = ys[row];
            let mut bottom = top + padding * 2. + em * inner.line_height;
            for column in 0..map.width {
                let cell = map.cells[row * map.width + column];
                // The cells begin in the same order in the map and in the document.
                let Some((_, node)) = cells.next_if(|(pos, _)| *pos == cell) else {
                    continue;
                };
                let same = |row: usize, column: usize| {
                    column < map.width && map.cells.get(row * map.width + column) == Some(&cell)
                };
                let rect = Rect {
                    left: column,
                    top: row,
                    right: (column..).take_while(|c| same(row, *c)).count() + column,
                    bottom: (row..).take_while(|r| same(*r, column)).count() + row,
                };
                let mut own = inner.clone();
                own.align = align(string(node, "align")).unwrap_or(own.align);
                let header = node.kind() == &NodeType::TableHeader;
                if header {
                    own.look.font.weight = FontWeight::SEMIBOLD;
                }
                let color = string(node, "backgroundColor").and_then(|color| match color {
                    // The one of today's app.
                    "var(--secondary)" => Some(self.style.colors.surface),
                    color => parse_color(color),
                });
                let fill = color.or(header.then_some(self.style.colors.surface));
                let quad = self.quad(Bounds::default(), fill.unwrap_or(gpui::transparent_black()));
                let (left, right) = (at.x + xs[rect.left], at.x + xs[rect.right]);
                let start = pos + 1 + cell;
                let outer = std::mem::replace(&mut self.column, (left, right));
                let before = self.flow.drawn();
                let end = self.children(
                    node,
                    start + 1,
                    point(left, top) + point(padding, padding),
                    (right - left - padding * 2.).max(em),
                    &own,
                ) + padding;
                self.column = outer;
                let inside = (before, self.flow.drawn(), end);
                boxes.push((quad, rect, start, node.size(), inside));
                if rect.bottom == row + 1 {
                    bottom = bottom.max(end);
                } else {
                    open.push((rect.bottom, rect.left, end));
                }
            }
            for (last, _, end) in &open {
                if *last == row + 1 {
                    bottom = bottom.max(*end);
                }
            }
            ys.push(self.window.pixel_snap(bottom));
        }
        for (quad, rect, start, size, (from, to, end)) in boxes {
            self.flow.lower(from, to, (ys[rect.bottom] - end) * lift);
            let bounds = Bounds::from_corners(
                // After the line of the cell before, or the fill would cover it.
                point(
                    at.x + xs[rect.left] + if rect.left == 0 { px(0.) } else { sides },
                    ys[rect.top] + if rect.top == 0 { px(0.) } else { tops },
                ),
                // They have a line in common, or those between two cells would be double.
                point(at.x + xs[rect.right] + sides, ys[rect.bottom] + tops),
            );
            let quad = &mut self.flow.quads[quad];
            quad.bounds = bounds;
            quad.border = border;
            // Those that see through would be darker where two of them are one over the other.
            let (first, top) = (rect.left == 0, rect.top == 0);
            let (last, bottom) = (rect.right == map.width, rect.bottom == map.height);
            quad.border_width = Edges {
                top: if top { tops } else { Pixels::ZERO },
                right: sides,
                bottom: tops,
                left: if first { sides } else { Pixels::ZERO },
            };
            let round = |is_corner: bool| {
                if is_corner && sides > Pixels::ZERO {
                    px(10.)
                } else {
                    Pixels::ZERO
                }
            };
            quad.radius = Corners {
                top_left: round(first && top),
                top_right: round(last && top),
                bottom_right: round(last && bottom),
                bottom_left: round(first && bottom),
            };
            self.flow.parts.push(Placed {
                bounds,
                pos: start,
                size,
                part: Part::Cell,
            });
        }
        ys[map.height]
    }
}

/// Where the first and the last paragraph of a quote are, if there is something in them.
fn quoted(quote: &Node, mut pos: usize) -> (Option<usize>, Option<usize>) {
    let mut paragraphs = Vec::new();
    for child in quote.content().iter() {
        if child.kind() == &NodeType::Paragraph {
            paragraphs.push((child.content().size() > 0).then_some(pos));
        }
        pos += child.size();
    }
    (
        paragraphs.first().copied().flatten(),
        paragraphs.last().copied().flatten(),
    )
}

/// The left side of each column, and the right one of the last.
fn column_edges(table: &Node, map: &TableMap, width: Pixels) -> Vec<Pixels> {
    let mut wanted: Vec<Option<f32>> = vec![None; map.width];
    for column in 0..map.width {
        let cell = map.cells[column];
        let (Some(node), Some(rect)) = (table.node_at(cell), map.find(cell)) else {
            continue;
        };
        if let Some(Value::Array(widths)) = node.attrs().get("colwidth")
            && let Some(Value::Number(w)) = widths.get(column - rect.left)
            && *w > 0.
        {
            wanted[column] = Some(*w as f32);
        }
    }
    let known: f32 = wanted.iter().flatten().sum();
    let free = wanted.iter().filter(|w| w.is_none()).count();
    let rest = if free > 0 {
        ((f32::from(width) - known) / free as f32).max(80.)
    } else {
        0.
    };
    let widths: Vec<_> = wanted.iter().map(|w| w.unwrap_or(rest)).collect();
    // A table wider than the text is made narrower: there is no scrolling to the side yet.
    let scale =
        (f32::from(width) / widths.iter().sum::<f32>()).min(if free > 0 { f32::MAX } else { 1. });
    let mut edges = vec![px(0.)];
    let mut x = 0.;
    for w in widths {
        x += w * scale;
        edges.push(px(x));
    }
    edges
}

/// The number of an item: `1.`, `a.`, `iv.`.
fn marker(number: i64, kind: Option<&str>) -> String {
    let lower = matches!(kind, Some("a" | "i"));
    let text = match kind {
        Some("a" | "A") if number > 0 => {
            let (mut n, mut text) = (number, String::new());
            while n > 0 {
                n -= 1;
                text.insert(0, char::from(b'A' + (n % 26) as u8));
                n /= 26;
            }
            text
        }
        Some("i" | "I") if (1..4000).contains(&number) => {
            const ROMAN: [(i64, &str); 13] = [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ];
            let mut n = number;
            let mut text = String::new();
            for (value, sign) in ROMAN {
                while n >= value {
                    text.push_str(sign);
                    n -= value;
                }
            }
            text
        }
        _ => number.to_string(),
    };
    format!("{}.", if lower { text.to_lowercase() } else { text })
}

#[cfg(test)]
mod tests {
    use super::marker;

    #[test]
    fn numbers_of_the_items() {
        assert_eq!(marker(3, None), "3.");
        assert_eq!(marker(28, Some("a")), "ab.");
        assert_eq!(marker(52, Some("A")), "AZ.");
        assert_eq!(marker(14, Some("i")), "xiv.");
        assert_eq!(marker(0, Some("I")), "0.");
    }
}
