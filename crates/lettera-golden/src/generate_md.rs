//! A generator of random documents, valid for the schema, for the oracle of Markdown writing
//! (`bin/oracle_md.rs`). With the same seed it gives the same documents.
//!
//! It covers all the nodes of the schema (except `footnoteRenumber`, which has no `renderHTML`),
//! all the marks and their allowed combinations, and "nasty" text: characters that Markdown or
//! turndown treat in a special way, whitespace of every kind, tabs, newlines, emoji, HTML, empty
//! strings.

use lettera_model::{validate, Mark, MarkType, Node, NodeType, Value};

/// SplitMix64: small, fast, and the same on every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A number in `0..n`.
    pub fn up_to(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
    /// True one time in `n`.
    pub fn one_in(&mut self, n: usize) -> bool {
        self.up_to(n) == 0
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.up_to(items.len())]
    }
}

const WORDS: &[&str] = &[
    "casa",
    "Giulia",
    "lago",
    "è",
    "perché",
    "più",
    "x",
    "a",
    "b",
    "uno",
    "due",
    "foo",
    "bar",
    "il",
    "la",
    "di",
    "e",
    "che",
    "città",
    "ÈÉÀ",
    "naïve",
    "Zoë",
    "日本語",
    "Привет",
    "emoji",
    "ünï",
    "re",
    "m",
    "n",
    "q",
];

/// Fragments that Markdown, turndown or the HTML parser treat in a special way.
const SPECIAL: &[&str] = &[
    "*",
    "**",
    "_",
    "__",
    "`",
    "``",
    "```",
    "\\",
    "\\\\",
    "[",
    "]",
    "[]",
    "()",
    "(",
    ")",
    "#",
    "# ",
    "## ",
    "####### ",
    ">",
    "> ",
    "-",
    "- ",
    "+",
    "+ ",
    "=",
    "==",
    "===",
    "~",
    "~~",
    "~~~",
    "|",
    "||",
    "1.",
    "1. ",
    "12. ",
    "2) ",
    "***",
    "---",
    "* * *",
    "<",
    ">",
    "&",
    "&amp;",
    "&lt;",
    "&#9;",
    "&nbsp;",
    "<b>",
    "</p>",
    "<script>x</script>",
    "<!-- c -->",
    "<!-- img:{\"a\":1} -->",
    "$",
    "$$",
    "$x$",
    "{{",
    "}}",
    "{{k}}",
    "[^1]",
    "[^1]: n",
    "![a](b)",
    "[a](b)",
    "::: layout-row",
    ":::",
    "\"",
    "'",
    "<u>",
    "</u>",
    "^",
    "~x~",
    "==x==",
    "\u{ab}",
    "\u{bb}",
    "<https://x.org>",
    "http://a.b/c_d_e",
    "a_b_c",
    "2*3*4",
    "\\*",
    "&#x41;",
    "\"quoted\"",
];

/// Spaces and the like.
const SPACES: &[&str] = &[
    " ",
    "  ",
    "   ",
    " ",
    " ",
    "\t",
    "\t\t",
    " \t ",
    "\u{a0}",
    "\u{a0}\u{a0}",
    " \u{a0}",
    "\u{a0} ",
    "\u{2003}",
    "\u{3000}",
    "\u{feff}",
    "\u{85}",
    "\u{2028}",
    "\u{2029}",
    "\u{200b}",
    "\n",
    "\n\n",
    " \n",
    "\n ",
    "\r\n",
    "\r",
    "\u{b}",
    "\u{c}",
    "\u{1}",
    "\0",
    "\u{7f}",
];

const EMOJI: &[&str] = &[
    "😀",
    "👨\u{200d}👩\u{200d}👧",
    "🇮🇹",
    "é",
    "e\u{301}",
    "𝒳",
    "🙂\u{fe0f}",
    "❤\u{fe0f}",
];

/// A piece of nasty text.
pub fn nasty_text(r: &mut Rng, length: usize) -> String {
    let mut s = String::new();
    let pieces = 1 + r.up_to(length.max(1));
    for _ in 0..pieces {
        match r.up_to(12) {
            0..=4 => s.push_str(r.pick(WORDS)),
            5 | 6 => s.push_str(r.pick(SPECIAL)),
            7 | 8 => s.push_str(r.pick(SPACES)),
            9 => s.push_str(r.pick(EMOJI)),
            10 => s.push(' '),
            _ => {
                let c = char::from_u32(0x20 + r.up_to(0x5f) as u32).unwrap_or('x');
                s.push(c);
            }
        }
        if r.one_in(3) {
            s.push(' ');
        }
    }
    s
}

/// A text that cannot be empty (a `text` node does not allow it).
fn non_empty_text(r: &mut Rng, length: usize) -> String {
    let s = nasty_text(r, length);
    if s.is_empty() {
        "x".to_owned()
    } else {
        s
    }
}

fn t(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn n(x: f64) -> Value {
    Value::Number(x)
}

/// A node with all the attributes at their defaults and then the given ones.
fn node(kind: NodeType, attrs: Vec<(&str, Value)>, content: Vec<Node>) -> Node {
    let mut node = Node::new(kind);
    for (k, v) in attrs {
        node.attrs.insert(k, v);
    }
    node.content = content;
    node
}

fn text_with_marks(text: String, marks: Vec<Mark>) -> Node {
    let mut node = Node::text(text);
    node.marks = marks;
    node
}

const HREF: &[&str] = &[
    "https://example.com/a?b=c&d=e",
    "https://example.com",
    "mailto:a@b.it",
    "javascript:alert(1)",
    "JavaScript:alert(1)",
    "j4va:x",
    " https://sp.ace",
    "",
    "a b",
    "x(y)z",
    "<u>",
    "foo\"bar",
    "#ancora",
    "/relativo/percorso",
    "../su",
    "HTTP://X.IT",
    "data:text/html,x",
    "tel:+39 0577",
    "ftp://f.t",
    "http://a.b/(c)",
    "a\nb",
    "\u{a0}",
    "x<y>z",
    "`code`",
    "[x]",
    "_a_*b*",
];

const TITLES: &[&str] = &[
    "",
    "titolo",
    "a \"b\" c",
    "a\n  b",
    "a\n\n\nb",
    "x]y",
    "con (parentesi)",
    "\\",
    "\u{2028}x",
    " lead",
    "t\tab",
];

fn mark_link(r: &mut Rng) -> Mark {
    let mut m = Mark::new(MarkType::Link);
    let href = if r.one_in(12) {
        Value::Null
    } else {
        t(r.pick(HREF))
    };
    m.attrs.insert("href", href);
    if r.one_in(3) {
        let title = if r.one_in(4) {
            Value::Null
        } else {
            t(r.pick(TITLES))
        };
        m.attrs.insert("title", title);
    }
    m
}

fn mark_of_kind(r: &mut Rng, kind: &MarkType) -> Mark {
    match kind {
        MarkType::Link => mark_link(r),
        MarkType::Highlight => {
            let mut m = Mark::new(MarkType::Highlight);
            match r.up_to(4) {
                0 => m.attrs.insert("color", t("")),
                1 => m.attrs.insert("color", t("#ffeb3b")),
                _ => None,
            };
            m
        }
        MarkType::TextStyle => {
            let mut m = Mark::new(MarkType::TextStyle);
            if r.one_in(2) {
                m.attrs.insert("color", t("#ff0000"));
            }
            m
        }
        other => Mark::new(other.clone()),
    }
}

/// A set of marks allowed together, in the order of the schema.
fn random_marks(r: &mut Rng) -> Vec<Mark> {
    let def = lettera_model::schema().marks();
    let probability = [0usize, 0, 2, 3, 4, 5][r.up_to(6)];
    let mut chosen: Vec<usize> = Vec::new();
    for (i, d) in def.iter().enumerate() {
        if probability == 0 || !r.one_in(probability) {
            continue;
        }
        let compatible = chosen.iter().all(|&j| {
            let other = &def[j];
            !d.excludes.contains(&other.kind) && !other.excludes.contains(&d.kind)
        });
        if compatible {
            chosen.push(i);
        }
    }
    chosen
        .into_iter()
        .map(|i| mark_of_kind(r, &def[i].kind))
        .collect()
}

fn footnote_index(r: &mut Rng) -> Value {
    match r.up_to(10) {
        0 => n(0.0),
        1 => n(-1.0),
        2 => n(10.0),
        3 => n(1.5),
        4 => n(1e21),
        _ => n((1 + r.up_to(4)) as f64),
    }
}

fn variable_key(r: &mut Rng) -> Value {
    match r.up_to(10) {
        0 => Value::Null,
        1 => t(""),
        2 => t("a b"),
        3 => t("a\"b"),
        4 => t("a>b"),
        5 => t("a&b"),
        6 => t(" x "),
        7 => t("{{x}}"),
        8 => t("a\tb"),
        _ => t(r.pick(&["autore", "titolo", "k", "data"])),
    }
}

/// The inline content of a paragraph, a heading or a footnote.
fn inline(r: &mut Rng, text_length: usize) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    let pieces = [0usize, 1, 1, 2, 3, 4, 6][r.up_to(7)];
    for _ in 0..pieces {
        let marks_on_atom = |r: &mut Rng| {
            if r.one_in(6) {
                random_marks(r)
            } else {
                Vec::new()
            }
        };
        let new_node = match r.up_to(20) {
            0 => {
                let mut x = Node::new(NodeType::HardBreak);
                x.marks = marks_on_atom(r);
                x
            }
            1 => {
                let mut x = node(NodeType::MathInline, vec![], Vec::new());
                if !r.one_in(5) {
                    x.content.push(Node::text(non_empty_text(r, 3)));
                }
                x
            }
            2 => {
                let mut x = node(
                    NodeType::FootnoteRef,
                    vec![("id", t("fn-a")), ("index", footnote_index(r))],
                    Vec::new(),
                );
                x.marks = marks_on_atom(r);
                x
            }
            3 | 4 => {
                let mut x = node(
                    NodeType::Variable,
                    vec![("key", variable_key(r))],
                    Vec::new(),
                );
                x.marks = marks_on_atom(r);
                x
            }
            _ => text_with_marks(non_empty_text(r, text_length), random_marks(r)),
        };
        // The editor merges adjacent texts with the same marks.
        if let (Some(last), true) = (v.last_mut(), new_node.kind == NodeType::Text) {
            if last.kind == NodeType::Text && last.marks == new_node.marks {
                if let (Some(a), Some(b)) = (last.text.as_mut(), new_node.text.as_ref()) {
                    a.push_str(b);
                }
                continue;
            }
        }
        v.push(new_node);
    }
    v
}

fn alignment(r: &mut Rng) -> Value {
    match r.up_to(8) {
        0 => t("center"),
        1 => t("right"),
        2 => t(""),
        _ => Value::Null,
    }
}

fn paragraph(r: &mut Rng) -> Node {
    node(
        NodeType::Paragraph,
        vec![("textAlign", alignment(r))],
        inline(r, 5),
    )
}

/// The text of a code block, a formula or a diagram: in lines, sometimes with fences of
/// backticks at the start of a line.
fn multiline_text(r: &mut Rng) -> Vec<Node> {
    let lines = r.up_to(5);
    let mut s = String::new();
    for i in 0..lines {
        if i > 0 {
            s.push('\n');
        }
        match r.up_to(8) {
            0 => s.push_str(r.pick(&["```", "````", "``` js", "`````x", " ```", "``"])),
            1 => s.push_str(r.pick(&["", " ", "\t"])),
            _ => s.push_str(&nasty_text(r, 3)),
        }
    }
    if r.one_in(4) {
        s.push('\n');
    }
    if r.one_in(6) {
        s.insert(0, '\n');
    }
    if s.is_empty() {
        Vec::new()
    } else {
        vec![Node::text(s)]
    }
}

fn image_title(r: &mut Rng) -> Value {
    match r.up_to(5) {
        0 => t(""),
        1 => t("titolo \"x\""),
        2 => Value::Null,
        _ => t(&non_empty_text(r, 2)),
    }
}

fn image(r: &mut Rng) -> Node {
    let src = match r.up_to(8) {
        0 => Value::Null,
        1 => t(""),
        2 => t("data:image/png;base64,AAAA"),
        3 => t("localfile://localhost/x/a b.png"),
        4 => t("https://x.org/a(b).png"),
        _ => t("img/a.png"),
    };
    let mut x = node(NodeType::Image, vec![("src", src)], Vec::new());
    if r.one_in(2) {
        x.attrs.insert(
            "alt",
            if r.one_in(5) {
                t("")
            } else {
                t(&nasty_text(r, 3))
            },
        );
    }
    x.attrs.insert("title", image_title(r));
    if r.one_in(2) {
        x.attrs.insert(
            "relativeSrc",
            if r.one_in(6) {
                t("")
            } else {
                t(r.pick(&["a.png", "img/b c.png", "x(y).png", "../z.png"]))
            },
        );
    }
    if r.one_in(3) {
        x.attrs.insert(
            "width",
            n(r.pick(&[50.0, 0.0, 12.5, 100.0, 150.0, 1e21, 0.0000001])),
        );
    }
    if r.one_in(4) {
        x.attrs
            .insert("widthPreset", t(r.pick(&["wide", "full", ""])));
    }
    if r.one_in(3) {
        x.attrs.insert(
            "caption",
            t(r.pick(&[
                "Didascalia",
                "con \"virgolette\"",
                "a\nb",
                "\\",
                "\u{2028}",
                "",
                "é\u{1}x",
                "😀",
            ])),
        );
    }
    if r.one_in(4) {
        x.attrs.insert("placeholder", Value::Bool(true));
        if r.one_in(2) {
            x.attrs.insert("phWidth", n(r.pick(&[400.0, 0.0, 33.5])));
        }
        if r.one_in(2) {
            x.attrs.insert("phHeight", n(r.pick(&[200.0, 0.0])));
        }
    }
    x
}

fn item_list(r: &mut Rng, depth: usize, item_kind: NodeType, checked: bool) -> Vec<Node> {
    let items = 1 + r.up_to(3);
    (0..items)
        .map(|_| {
            let mut children = vec![paragraph(r)];
            if r.one_in(3) {
                let count = 1 + r.up_to(2);
                children.extend(blocks(r, depth + 1, count));
            }
            let attrs = if checked {
                vec![("checked", Value::Bool(r.one_in(2)))]
            } else {
                vec![]
            };
            node(item_kind.clone(), attrs, children)
        })
        .collect()
}

fn cell(r: &mut Rng, depth: usize, header: bool) -> Node {
    let mut children = vec![paragraph(r)];
    if r.one_in(6) {
        children.extend(blocks(r, depth + 1, 1));
    }
    let kind = if header {
        NodeType::TableHeader
    } else {
        NodeType::TableCell
    };
    let mut c = node(kind, vec![], children);
    if r.one_in(6) {
        c.attrs.insert("colspan", n(2.0));
    }
    c
}

fn table(r: &mut Rng, depth: usize) -> Node {
    let rows = 1 + r.up_to(4);
    let columns = 1 + r.up_to(4);
    let with_header = r.one_in(2);
    let mut v = Vec::new();
    for i in 0..rows {
        let cells: Vec<Node> = (0..(if r.one_in(8) {
            r.up_to(columns + 1)
        } else {
            columns
        }))
            .map(|j| {
                let th = (with_header && i == 0)
                    || r.one_in(15)
                    || (i == 0 && j == 0 && r.one_in(10));
                cell(r, depth, th)
            })
            .collect();
        v.push(node(NodeType::TableRow, vec![], cells));
    }
    node(NodeType::Table, vec![], v)
}

fn block(r: &mut Rng, depth: usize) -> Node {
    let deep = depth >= 3;
    let choice = if deep { r.up_to(6) } else { r.up_to(40) };
    match choice {
        0..=5 => paragraph(r),
        6..=8 => {
            let level = match r.up_to(14) {
                0 => 0.0,
                1 => 7.0,
                _ => (1 + r.up_to(6)) as f64,
            };
            node(
                NodeType::Heading,
                vec![("textAlign", alignment(r)), ("level", n(level))],
                inline(r, 4),
            )
        }
        9 | 10 => {
            let count = 1 + r.up_to(3);
            node(
                NodeType::Blockquote,
                vec![],
                blocks(r, depth + 1, count),
            )
        }
        11 | 12 => node(
            NodeType::BulletList,
            vec![],
            item_list(r, depth, NodeType::ListItem, false),
        ),
        13 | 14 => {
            let start = match r.up_to(6) {
                0 => n(5.0),
                1 => n(0.0),
                2 => n(-2.0),
                3 => n(2.5),
                _ => n(1.0),
            };
            node(
                NodeType::OrderedList,
                vec![("start", start)],
                item_list(r, depth, NodeType::ListItem, false),
            )
        }
        15 | 16 => node(
            NodeType::TaskList,
            vec![],
            item_list(r, depth, NodeType::TaskItem, true),
        ),
        17 | 18 => {
            let language = match r.up_to(6) {
                0 => t(""),
                1 => t("a b"),
                2 => t("language-x"),
                3 => t("c++"),
                4 => Value::Null,
                _ => t(r.pick(&["js", "rust", "python", "mermaid"])),
            };
            node(
                NodeType::CodeBlock,
                vec![("language", language)],
                multiline_text(r),
            )
        }
        19 => node(NodeType::HorizontalRule, vec![], Vec::new()),
        20 | 21 => image(r),
        22 | 23 => table(r, depth),
        24 | 25 => node(NodeType::MathBlock, vec![], multiline_text(r)),
        26 => node(NodeType::MermaidDiagram, vec![], multiline_text(r)),
        27..=29 => {
            let kind = match r.up_to(12) {
                0 => t(""),
                1 => Value::Null,
                2 => t("strano"),
                _ => t(r.pick(&[
                    "note",
                    "info",
                    "tip",
                    "success",
                    "important",
                    "warning",
                    "caution",
                    "error",
                ])),
            };
            {
                let count = 1 + r.up_to(2);
                node(
                    NodeType::Callout,
                    vec![("type", kind)],
                    blocks(r, depth + 1, count),
                )
            }
        }
        30 | 31 => node(
            NodeType::FootnoteContent,
            vec![("id", t("fn-a")), ("index", footnote_index(r))],
            inline(r, 4),
        ),
        32..=34 => {
            let columns = 1 + r.up_to(3);
            let children = (0..columns).map(|_| column(r, depth)).collect();
            node(NodeType::LayoutRow, vec![], children)
        }
        35 => column(r, depth),
        _ => paragraph(r),
    }
}

fn column(r: &mut Rng, depth: usize) -> Node {
    let width = match r.up_to(8) {
        0 => t(""),
        1 => Value::Null,
        2 => t("a\"b"),
        _ => t(r.pick(&["50%", "30%", "70%"])),
    };
    let count = 1 + r.up_to(2);
    node(
        NodeType::LayoutColumn,
        vec![("width", width)],
        blocks(r, depth + 1, count),
    )
}

fn blocks(r: &mut Rng, depth: usize, count: usize) -> Vec<Node> {
    (0..count.max(1)).map(|_| block(r, depth)).collect()
}

/// The frontmatter of a document: almost always none.
fn frontmatter(r: &mut Rng) -> Option<String> {
    match r.up_to(30) {
        0 => Some("---\ntitle: x\n---".to_owned()),
        1 => Some(String::new()),
        _ => None,
    }
}

/// A document valid for the schema, and its frontmatter, from the seed and the sequence number.
pub fn document(seed: u64, index: u64) -> (Node, Option<String>) {
    let mut r = Rng::new(seed ^ index.wrapping_mul(0xA24B_AED4_963E_E407));
    r.next_u64();
    let count = 1 + r.up_to(5);
    let doc = node(NodeType::Doc, vec![], blocks(&mut r, 0, count));
    debug_assert!(
        validate(&doc).is_ok(),
        "invalid document: {:?}",
        validate(&doc)
    );
    let fm = frontmatter(&mut r);
    (doc, fm)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn documents_are_valid_and_do_not_change_with_the_same_seed() {
        for i in 0..2000 {
            let (a, fa) = document(7, i);
            let (b, fb) = document(7, i);
            assert_eq!(a, b);
            assert_eq!(fa, fb);
            assert!(
                validate(&a).is_ok(),
                "invalid document {i}: {:?}",
                validate(&a)
            );
        }
    }

    #[test]
    fn documents_touch_every_node_and_every_mark() {
        use std::collections::BTreeSet;
        fn gather(n: &Node, nodes: &mut BTreeSet<String>, marks: &mut BTreeSet<String>) {
            nodes.insert(format!("{:?}", n.kind));
            for m in &n.marks {
                marks.insert(format!("{:?}", m.kind));
            }
            for f in &n.content {
                gather(f, nodes, marks);
            }
        }
        let (mut nodes, mut marks) = (BTreeSet::new(), BTreeSet::new());
        for i in 0..2000 {
            gather(&document(1, i).0, &mut nodes, &mut marks);
        }
        let schema = lettera_model::schema();
        let expected_nodes = schema
            .nodes()
            .iter()
            .filter(|d| format!("{:?}", d.kind) != "FootnoteRenumber")
            .count();
        assert_eq!(nodes.len(), expected_nodes, "nodes: {nodes:?}");
        assert_eq!(marks.len(), schema.marks().len(), "marks: {marks:?}");
    }
}
