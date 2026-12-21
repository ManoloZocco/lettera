//! The content of a paragraph: runs of text with their formatting (`Inline`), and the nodes that they become.

use std::rc::Rc;

use lettera_model::{Mark, MarkType, Node, NodeType, Value};

/// The character formatting that the document keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Style {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) strike: bool,
    pub(crate) underline: bool,
    pub(crate) superscript: bool,
    pub(crate) subscript: bool,
    pub(crate) highlight: bool,
}

impl Style {
    /// What the two styles have in common.
    fn both(self, other: Style) -> Style {
        Style {
            bold: self.bold && other.bold,
            italic: self.italic && other.italic,
            strike: self.strike && other.strike,
            underline: self.underline && other.underline,
            superscript: self.superscript && other.superscript,
            subscript: self.subscript && other.subscript,
            highlight: self.highlight && other.highlight,
        }
    }
}

/// A piece of the content of a paragraph.
#[derive(Debug, Clone)]
pub(crate) enum Inline {
    /// Text with its formatting; `href` is the address of the link that it is in, if any.
    Text { text: String, style: Style, href: Option<Rc<str>> },
    /// A picture: the `image` node, which is a block of its own in the document.
    Image(Node),
    /// The reference to a footnote, by its number from 1.
    NoteRef(usize),
    LineBreak,
}

impl Inline {
    pub(crate) fn plain(text: &str) -> Inline {
        Inline::Text { text: text.to_owned(), style: Style::default(), href: None }
    }
}

/// Takes out the control characters and the invisible ones that only matter to layout: soft hyphens
/// and zero-width spaces go away, and a line break is one space (a CRLF pair is one break). U+200C and
/// U+200D stay: they matter in Arabic, Indic scripts and emoji sequences.
pub(crate) fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{ad}' | '\u{200b}' | '\u{feff}' => {}
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' => out.push(' '),
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Adds a run of text. A line separator (U+2028, which is what TextEdit writes for a `<br>`) is a line
/// break. The underline of a link is not kept: word processors underline every link, so it is what a link
/// looks like and not formatting of its author.
pub(crate) fn push_text(out: &mut Vec<Inline>, text: &str, mut style: Style, href: Option<&Rc<str>>) {
    style.underline &= href.is_none();
    for (i, part) in text.split('\u{2028}').enumerate() {
        if i > 0 {
            out.push(Inline::LineBreak);
        }
        if !part.is_empty() {
            out.push(Inline::Text { text: part.to_owned(), style, href: href.cloned() });
        }
    }
}

/// True if nothing visible would come of these: only spaces and line breaks.
pub(crate) fn inlines_are_empty(inlines: &[Inline]) -> bool {
    inlines.iter().all(|i| match i {
        Inline::Text { text, .. } => text.trim().is_empty(),
        Inline::LineBreak => true,
        Inline::Image(_) | Inline::NoteRef(_) => false,
    })
}

/// The text of the content, with a newline for each line break and nothing for the rest.
pub(crate) fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::LineBreak => out.push('\n'),
            Inline::Image(_) | Inline::NoteRef(_) => {}
        }
    }
    out
}

/// Takes from each run the emphasis that `base` already carries: a heading style gives its own
/// bold, and the bold of `## **Title**` would not be the author's.
pub(crate) fn rebase_emphasis(inlines: &mut [Inline], base: Style) {
    if base.bold || base.italic || base.strike {
        for inline in inlines {
            if let Inline::Text { style, .. } = inline {
                style.bold &= !base.bold;
                style.italic &= !base.italic;
                style.strike &= !base.strike;
            }
        }
    }
}

/// The id and index of a footnote, in the same form as when the document is read from Markdown.
pub(crate) fn footnote_attrs(node: &mut Node, number: usize) {
    node.attrs.insert("id", Value::String(format!("fn-loaded-{number}")));
    node.attrs.insert("index", Value::Number(number as f64));
}

/// The marks of a run: the formatting and the link, in the order of the schema.
type Marks = (Style, Option<Rc<str>>);

fn common(a: &Marks, b: &Marks) -> Marks {
    let href = match (&a.1, &b.1) {
        (Some(x), Some(y)) if x == y => Some(Rc::clone(x)),
        _ => None,
    };
    (a.0.both(b.0), href)
}

#[derive(Clone)]
enum Piece {
    Text(String, Marks),
    Break,
    Note(usize),
}

/// The inline nodes of a run of content, with the spaces as the editor keeps them: no spaces at the
/// ends of the run or around a line break, one space for a run of them, and the space between two
/// runs of different formatting outside the marks that they do not both have (what Markdown does
/// with `**a **b`, so the document is the same after it is saved and opened).
pub(crate) fn inline_nodes(inlines: Vec<Inline>) -> Vec<Node> {
    let pieces = move_edge_spaces(collapse(inlines));
    let mut nodes: Vec<Node> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match piece {
            Piece::Text(text, (style, href)) => {
                let mut n = Node::text(text);
                n.marks = marks(style, href.as_deref());
                nodes.push(n);
            }
            Piece::Break => nodes.push(Node::new(NodeType::HardBreak)),
            Piece::Note(number) => {
                let mut n = Node::new(NodeType::FootnoteRef);
                footnote_attrs(&mut n, number);
                nodes.push(n);
            }
        }
    }
    nodes
}

/// One space for a run of them, none at the start or end of the content or around a line break.
fn collapse(inlines: Vec<Inline>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    // True where a space would be redundant: at the start, after a space, after a line break.
    let mut after_space = true;
    for inline in inlines {
        match inline {
            Inline::Text { text, style, href } => {
                let mut s = String::with_capacity(text.len());
                for c in text.chars() {
                    if c == ' ' {
                        if !after_space {
                            s.push(' ');
                        }
                        after_space = true;
                    } else {
                        s.push(c);
                        after_space = false;
                    }
                }
                if !s.is_empty() {
                    out.push(Piece::Text(s, (style, href)));
                }
            }
            Inline::LineBreak => {
                trim_end(&mut out);
                if !out.is_empty() {
                    out.push(Piece::Break);
                }
                after_space = true;
            }
            Inline::NoteRef(number) => {
                out.push(Piece::Note(number));
                after_space = false;
            }
            // The callers take the pictures out before.
            Inline::Image(_) => {}
        }
    }
    trim_end(&mut out);
    while matches!(out.last(), Some(Piece::Break)) {
        out.pop();
        trim_end(&mut out);
    }
    out
}

/// Takes the space at the end of the last piece of text.
fn trim_end(out: &mut Vec<Piece>) {
    if let Some(Piece::Text(text, _)) = out.last_mut() {
        if text.ends_with(' ') {
            text.pop();
            if text.is_empty() {
                out.pop();
            }
        }
    }
}

/// Splits the spaces at the edges of each text from it, gives each the marks that it has in common
/// with the text on its other side, and joins neighbours that have the same marks.
fn move_edge_spaces(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::with_capacity(pieces.len());
    let marks_of = |p: Option<&Piece>| -> Marks {
        match p {
            Some(Piece::Text(_, m)) => m.clone(),
            _ => (Style::default(), None),
        }
    };
    for (i, piece) in pieces.iter().enumerate() {
        let Piece::Text(text, own) = piece else {
            push_piece(&mut out, piece.clone());
            continue;
        };
        let prev = marks_of(i.checked_sub(1).and_then(|p| pieces.get(p)));
        let next = marks_of(pieces.get(i + 1));
        if text == " " {
            push_piece(&mut out, Piece::Text(" ".to_owned(), common(&prev, &next)));
            continue;
        }
        let core = text.trim_matches(' ');
        if text.starts_with(' ') {
            push_piece(&mut out, Piece::Text(" ".to_owned(), common(own, &prev)));
        }
        push_piece(&mut out, Piece::Text(core.to_owned(), own.clone()));
        if text.ends_with(' ') {
            push_piece(&mut out, Piece::Text(" ".to_owned(), common(own, &next)));
        }
    }
    out
}

/// Adds a piece, joining it to the text before it if the marks are the same.
fn push_piece(out: &mut Vec<Piece>, piece: Piece) {
    if let (Piece::Text(text, marks), Some(Piece::Text(last, last_marks))) = (&piece, out.last_mut()) {
        if marks == last_marks {
            last.push_str(text);
            return;
        }
    }
    out.push(piece);
}

/// The marks in the order of the schema (link first).
fn marks(style: Style, href: Option<&str>) -> Vec<Mark> {
    let mut out = Vec::new();
    if let Some(href) = href {
        let mut link = Mark::new(MarkType::Link);
        link.attrs.insert("href", Value::String(href.to_owned()));
        out.push(link);
    }
    for (on, kind) in [
        (style.highlight, MarkType::Highlight),
        (style.bold, MarkType::Bold),
        (style.italic, MarkType::Italic),
        (style.strike, MarkType::Strike),
        (style.underline, MarkType::Underline),
        (style.superscript, MarkType::Superscript),
        (style.subscript, MarkType::Subscript),
    ] {
        if on {
            out.push(Mark::new(kind));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str, bold: bool) -> Inline {
        Inline::Text { text: t.to_owned(), style: Style { bold, ..Style::default() }, href: None }
    }

    /// `text` for plain, `*text*` for bold, `_` for a line break, `#n` for a note.
    fn show(nodes: &[Node]) -> String {
        let mut out = String::new();
        for n in nodes {
            match n.kind {
                NodeType::Text => {
                    let t = n.text.clone().unwrap_or_default();
                    if n.marks.iter().any(|m| m.kind == MarkType::Bold) {
                        out.push_str(&format!("*{t}*"));
                    } else {
                        out.push_str(&t);
                    }
                }
                NodeType::HardBreak => out.push('_'),
                _ => out.push('#'),
            }
        }
        out
    }

    #[test]
    fn joiners_are_kept_and_layout_invisibles_go() {
        assert_eq!(clean_text("می\u{200c}خواهم"), "می\u{200c}خواهم");
        assert_eq!(clean_text("👨\u{200d}👩"), "👨\u{200d}👩");
        assert_eq!(clean_text("a\u{ad}b\u{200b}c\u{feff}d\u{a0}e"), "abcd\u{a0}e");
    }

    #[test]
    fn line_breaks_are_one_space_and_tabs_stay() {
        assert_eq!(clean_text("a\r\nb\rc\nd\te\u{1}f"), "a b c d\tef");
    }

    #[test]
    fn spaces_are_collapsed_and_trimmed() {
        let nodes = inline_nodes(vec![text("  a  ", false), text(" b ", false), Inline::LineBreak, text(" c ", false)]);
        assert_eq!(show(&nodes), "a b_c");
    }

    #[test]
    fn the_space_at_the_edge_of_bold_text_goes_outside_it() {
        let nodes = inline_nodes(vec![text("a ", false), text(" b ", true), text(" c", false)]);
        assert_eq!(show(&nodes), "a *b* c");
        let nodes = inline_nodes(vec![text("a", false), text(" b", true), text("c", false)]);
        assert_eq!(show(&nodes), "a *b*c");
    }

    #[test]
    fn a_space_between_two_runs_with_different_marks_is_plain() {
        let underlined = Inline::Text { text: "y".into(), style: Style { underline: true, ..Style::default() }, href: None };
        let nodes = inline_nodes(vec![text("x ", true), underlined]);
        assert_eq!(show(&nodes), "*x* y");
        // The marks: the space has none, because bold and underline have nothing in common.
        assert!(nodes[1].marks.is_empty());
    }

    #[test]
    fn line_breaks_at_the_ends_are_dropped() {
        let nodes = inline_nodes(vec![Inline::LineBreak, text("a", false), Inline::LineBreak, Inline::LineBreak]);
        assert_eq!(show(&nodes), "a");
    }

    #[test]
    fn marks_come_in_the_order_of_the_schema() {
        let href: Rc<str> = Rc::from("https://e.org");
        let style = Style { underline: true, bold: true, subscript: true, ..Style::default() };
        let nodes = inline_nodes(vec![Inline::Text { text: "x".into(), style, href: Some(href) }]);
        let kinds: Vec<_> = nodes[0].marks.iter().map(|m| m.kind.name().to_owned()).collect();
        assert_eq!(kinds, ["link", "bold", "underline", "subscript"]);
    }
}
