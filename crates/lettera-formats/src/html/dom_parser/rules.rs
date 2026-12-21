//! The parse rules of the editor, in the order `DOMParser.fromSchema(schema)` tries them (the
//! schema's rules sorted by priority, a rule of a mark before one of a node). This table is
//! written by hand; a test checks that it gives the same lines as the editor, which
//! `bun run html:tables` lists in `generated.rs`.
//!
//! Only the fields that the editor's rules use exist here: `ignore`, `skip`, `closeParent`,
//! `namespace` and `context` are not in any rule. A test checks that too, by comparing the lines.

use std::sync::OnceLock;

use super::tiptap::{GetContent, StyleGetAttrs, TagGetAttrs};

/// `preserveWhitespace`: `true` or `"full"` (`false` is not used).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Whitespace {
    Preserve,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Matcher {
    /// A CSS selector: a tag name, with at most one attribute test.
    Tag(&'static str),
    /// A style property, with a value as `property=value` if it only matches that.
    Style(&'static str),
}

/// The node type or the mark type that a rule makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Node(&'static str),
    Mark(&'static str),
    /// A style rule that removes the marks of a type (`clearMark`) instead of adding one.
    Clears(&'static str),
}

/// Where the content of the node is, if not in the element itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContentElement {
    /// A selector, for `querySelector`.
    Selector(&'static str),
    /// `element.querySelector("div") ?? element`, as the task item of TipTap does.
    DivOrSelf,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Rule {
    pub(super) matcher: Matcher,
    pub(super) target: Target,
    /// Only the test that compares the table with the list of ProseMirror reads it: the order of
    /// the rules already holds the priorities.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) priority: Option<u32>,
    /// `consuming !== false`.
    pub(super) consuming: bool,
    pub(super) attrs: Option<(&'static str, i64)>,
    pub(super) preserve_whitespace: Option<Whitespace>,
    /// The `getAttrs` of the extension, besides the one TipTap adds to every tag rule.
    pub(super) get_attrs: Option<TagGetAttrs>,
    pub(super) style_get_attrs: Option<StyleGetAttrs>,
    pub(super) content_element: Option<ContentElement>,
    pub(super) get_content: Option<GetContent>,
}

impl Rule {
    const NONE: Rule = Rule {
        matcher: Matcher::Tag(""),
        target: Target::Node(""),
        priority: None,
        consuming: true,
        attrs: None,
        preserve_whitespace: None,
        get_attrs: None,
        style_get_attrs: None,
        content_element: None,
        get_content: None,
    };
}

/// A test on an attribute: `[name]`, `[name="value"]` or `[name*="value"]`.
#[derive(Clone, Debug)]
pub(super) struct AttrTest {
    pub(super) name: String,
    pub(super) test: AttrOp,
}

#[derive(Clone, Debug)]
pub(super) enum AttrOp {
    Exists,
    Equals(String),
    Contains(String),
}

/// A parsed tag selector.
#[derive(Clone, Debug)]
pub(super) struct Selector {
    pub(super) name: String,
    pub(super) attr: Option<AttrTest>,
}

impl Selector {
    fn parse(raw: &str) -> Result<Selector, String> {
        let bad = || format!("unsupported selector: {raw}");
        let Some(open) = raw.find('[') else {
            return Ok(Selector { name: raw.to_owned(), attr: None });
        };
        let inner = raw[open + 1..].strip_suffix(']').ok_or_else(bad)?;
        let name = raw[..open].to_owned();
        let attr = match inner.find('=') {
            None => AttrTest { name: inner.to_owned(), test: AttrOp::Exists },
            Some(eq) => {
                let (attr_name, contains) = match inner[..eq].strip_suffix('*') {
                    Some(n) => (n, true),
                    None => (&inner[..eq], false),
                };
                let value = &inner[eq + 1..];
                let quote = value.chars().next().filter(|q| *q == '"' || *q == '\'').ok_or_else(bad)?;
                let value = value.strip_prefix(quote).and_then(|v| v.strip_suffix(quote)).ok_or_else(bad)?;
                let test = if contains { AttrOp::Contains(value.to_owned()) } else { AttrOp::Equals(value.to_owned()) };
                AttrTest { name: attr_name.to_owned(), test }
            }
        };
        Ok(Selector { name, attr: Some(attr) })
    }
}

/// A rule with its selector parsed.
#[derive(Debug)]
pub(super) struct Prepared {
    pub(super) rule: Rule,
    pub(super) selector: Option<Selector>,
    /// The attributes of the node or mark type of a tag rule, which TipTap reads from the element.
    pub(super) attr_names: Vec<&'static str>,
}

/// The rules, ready to use: the selectors parsed, and the names of the properties that the style
/// rules mention (`matchedStyles`).
#[derive(Debug)]
pub(super) struct Parser {
    pub(super) rules: Vec<Prepared>,
    /// The indexes of the tag rules and the style rules, in order.
    pub(super) tags: Vec<usize>,
    pub(super) styles: Vec<usize>,
    pub(super) matched_styles: Vec<&'static str>,
}

pub(super) fn parser() -> Result<&'static Parser, String> {
    static PARSER: OnceLock<Result<Parser, String>> = OnceLock::new();
    PARSER.get_or_init(Parser::build).as_ref().map_err(Clone::clone)
}

impl Parser {
    fn build() -> Result<Parser, String> {
        let schema = lettera_model::schema();
        let mut parser = Parser { rules: Vec::new(), tags: Vec::new(), styles: Vec::new(), matched_styles: Vec::new() };
        for (i, rule) in TABLE.iter().enumerate() {
            let selector = match rule.matcher {
                Matcher::Tag(raw) => {
                    parser.tags.push(i);
                    Some(Selector::parse(raw)?)
                }
                Matcher::Style(raw) => {
                    parser.styles.push(i);
                    let prop = raw.split('=').next().unwrap_or(raw);
                    if !parser.matched_styles.contains(&prop) {
                        parser.matched_styles.push(prop);
                    }
                    None
                }
            };
            let attrs = match (rule.matcher, rule.target) {
                (Matcher::Tag(_), Target::Node(name)) => schema.nodes().iter().find(|d| d.name == name).map(|d| d.attrs),
                (Matcher::Tag(_), Target::Mark(name)) => schema.marks().iter().find(|d| d.name == name).map(|d| d.attrs),
                _ => None,
            };
            let attr_names = attrs.unwrap_or_default().iter().map(|a| a.name).collect();
            parser.rules.push(Prepared { rule: *rule, selector, attr_names });
        }
        Ok(parser)
    }
}

/// The rule as a line of text, as `describeRule` of `scripts/oracolo/html.tables.ts` writes it.
#[cfg(test)]
pub(super) fn describe(rule: &Rule) -> String {
    let mut parts: Vec<String> = Vec::new();
    match rule.matcher {
        Matcher::Tag(t) => parts.push(format!("tag={t}")),
        Matcher::Style(s) => parts.push(format!("style={s}")),
    }
    if let Some(p) = rule.priority {
        parts.push(format!("priority={p}"));
    }
    if !rule.consuming {
        parts.push("consuming=false".to_owned());
    }
    match rule.target {
        Target::Node(n) => parts.push(format!("node={n}")),
        Target::Mark(m) => parts.push(format!("mark={m}")),
        Target::Clears(_) => {}
    }
    if let Some((k, v)) = rule.attrs {
        parts.push(format!("attrs={{\"{k}\":{v}}}"));
    }
    match rule.preserve_whitespace {
        Some(Whitespace::Preserve) => parts.push("preserveWhitespace=true".to_owned()),
        Some(Whitespace::Full) => parts.push("preserveWhitespace=full".to_owned()),
        None => {}
    }
    match rule.content_element {
        Some(ContentElement::Selector(s)) => parts.push(format!("contentElement={s}")),
        Some(ContentElement::DivOrSelf) => parts.push("contentElement=fn".to_owned()),
        None => {}
    }
    // TipTap gives every tag rule a `getAttrs`; a style rule has one only if the extension wrote it.
    if matches!(rule.matcher, Matcher::Tag(_)) || rule.style_get_attrs.is_some() {
        parts.push("getAttrs=fn".to_owned());
    }
    if rule.get_content.is_some() {
        parts.push("getContent=fn".to_owned());
    }
    if matches!(rule.target, Target::Clears(_)) {
        parts.push("clearMark=fn".to_owned());
    }
    parts.join(";")
}

/// The rules.
pub(super) static TABLE: &[Rule] = &[
    Rule {
        matcher: Matcher::Tag("sup[data-footnote-ref]"),
        target: Target::Node("footnoteRef"),
        priority: Some(100),
        get_attrs: Some(TagGetAttrs::FootnoteRef),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("p[style*=\"pre-wrap\"]"),
        target: Target::Node("paragraph"),
        priority: Some(51),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h1[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 1)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h2[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 2)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h3[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 3)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h4[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 4)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h5[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 5)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h6[style*=\"pre-wrap\"]"),
        target: Target::Node("heading"),
        priority: Some(51),
        attrs: Some(("level", 6)),
        preserve_whitespace: Some(Whitespace::Preserve),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("ul[data-type=\"taskList\"]"),
        target: Target::Node("taskList"),
        priority: Some(51),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("li[data-type=\"taskItem\"]"),
        target: Target::Node("taskItem"),
        priority: Some(51),
        content_element: Some(ContentElement::DivOrSelf),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("a[href]"),
        target: Target::Mark("link"),
        get_attrs: Some(TagGetAttrs::LinkHref),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("mark"),
        target: Target::Mark("highlight"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("span"),
        target: Target::Mark("textStyle"),
        consuming: false,
        get_attrs: Some(TagGetAttrs::SpanStyle),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("strong"),
        target: Target::Mark("bold"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("b"),
        target: Target::Mark("bold"),
        get_attrs: Some(TagGetAttrs::BoldTag),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("font-weight=400"),
        target: Target::Clears("bold"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("font-weight"),
        target: Target::Mark("bold"),
        style_get_attrs: Some(StyleGetAttrs::Bold),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("code"),
        target: Target::Mark("code"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("em"),
        target: Target::Mark("italic"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("i"),
        target: Target::Mark("italic"),
        get_attrs: Some(TagGetAttrs::ItalicTag),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("font-style=normal"),
        target: Target::Clears("italic"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("font-style=italic"),
        target: Target::Mark("italic"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("s"),
        target: Target::Mark("strike"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("del"),
        target: Target::Mark("strike"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("strike"),
        target: Target::Mark("strike"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("text-decoration"),
        target: Target::Mark("strike"),
        consuming: false,
        style_get_attrs: Some(StyleGetAttrs::Strike),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("u"),
        target: Target::Mark("underline"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("text-decoration"),
        target: Target::Mark("underline"),
        consuming: false,
        style_get_attrs: Some(StyleGetAttrs::Underline),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("sup"),
        target: Target::Mark("superscript"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("vertical-align"),
        target: Target::Mark("superscript"),
        style_get_attrs: Some(StyleGetAttrs::Superscript),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("sub"),
        target: Target::Mark("subscript"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Style("vertical-align"),
        target: Target::Mark("subscript"),
        style_get_attrs: Some(StyleGetAttrs::Subscript),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("p"),
        target: Target::Node("paragraph"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("blockquote"),
        target: Target::Node("blockquote"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("ul"),
        target: Target::Node("bulletList"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("br"),
        target: Target::Node("hardBreak"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h1"),
        target: Target::Node("heading"),
        attrs: Some(("level", 1)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h2"),
        target: Target::Node("heading"),
        attrs: Some(("level", 2)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h3"),
        target: Target::Node("heading"),
        attrs: Some(("level", 3)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h4"),
        target: Target::Node("heading"),
        attrs: Some(("level", 4)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h5"),
        target: Target::Node("heading"),
        attrs: Some(("level", 5)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("h6"),
        target: Target::Node("heading"),
        attrs: Some(("level", 6)),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("hr"),
        target: Target::Node("horizontalRule"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("li"),
        target: Target::Node("listItem"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("ol"),
        target: Target::Node("orderedList"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("img[src]"),
        target: Target::Node("image"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("table"),
        target: Target::Node("table"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("tr"),
        target: Target::Node("tableRow"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("td"),
        target: Target::Node("tableCell"),
        get_attrs: Some(TagGetAttrs::EmptyCell),
        get_content: Some(GetContent::EmptyCell("tableCell")),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("td"),
        target: Target::Node("tableCell"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("th"),
        target: Target::Node("tableHeader"),
        get_attrs: Some(TagGetAttrs::EmptyCell),
        get_content: Some(GetContent::EmptyCell("tableHeader")),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("th"),
        target: Target::Node("tableHeader"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("pre"),
        target: Target::Node("codeBlock"),
        preserve_whitespace: Some(Whitespace::Full),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-type='math-block']"),
        target: Target::Node("mathBlock"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("span[data-type='math-inline']"),
        target: Target::Node("mathInline"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-type='mermaid-diagram']"),
        target: Target::Node("mermaidDiagram"),
        preserve_whitespace: Some(Whitespace::Full),
        get_content: Some(GetContent::Mermaid),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-type='callout']"),
        target: Target::Node("callout"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-footnote-content]"),
        target: Target::Node("footnoteContent"),
        get_attrs: Some(TagGetAttrs::FootnoteContent),
        content_element: Some(ContentElement::Selector(".lettera-footnote-text")),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("span[data-type=\"variable\"]"),
        target: Target::Node("variable"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-type='layout-row']"),
        target: Target::Node("layoutRow"),
        ..Rule::NONE
    },
    Rule {
        matcher: Matcher::Tag("div[data-type='layout-column']"),
        target: Target::Node("layoutColumn"),
        ..Rule::NONE
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::generated::PARSE_DOM_RULES;

    #[test]
    fn the_table_is_the_one_of_the_editor() {
        let ours: Vec<String> = TABLE.iter().map(describe).collect();
        let editor: Vec<String> = PARSE_DOM_RULES.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(ours, editor, "run `bun run html:tables` after a change to the extensions, then update the table");
    }

    #[test]
    fn every_rule_is_usable() {
        let parser = parser().expect("the rules build");
        assert_eq!(parser.rules.len(), TABLE.len());
        assert!(parser.rules.iter().filter(|p| matches!(p.rule.matcher, Matcher::Tag(_))).all(|p| p.selector.is_some()));
        assert_eq!(parser.matched_styles, ["font-weight", "font-style", "text-decoration", "vertical-align"]);
        // `normalizeLists`: the parser moves nested lists only if no list can hold itself directly.
        let types = super::super::content::types();
        for name in ["bulletList", "orderedList", "taskList"] {
            let list = types.index_of_name(name).expect("a list");
            assert!(types.match_type(types.nodes[list].content_match, list).is_none(), "{name}");
        }
    }
}
