//! The rules that turn an element into Markdown: the turndown 7.2.5 default ones the app uses,
//! and those of `src/lib/markdown.ts` (`turndown.addRule`). Each rule is a function named after
//! the original rule; the comment says where the original is.
//!
//! They are searched in turndown's order: the rules added last come first (`Rules.add` does
//! `unshift`), then the default ones in the order they are written.

use lettera_model::{js_number, json_string};

use crate::js;
use super::tree::{Id, Tag, Tree, NONE};
use super::turndown::{resolve_marks, starts_html, trim_newlines, Converter, Side, LINK_ESCAPE, LINK_START};

/// Which rule applies to an element. The order of the variants is the search order.
#[derive(Clone, Copy, PartialEq, Debug)]
enum RuleKind {
    BlankReplacement,
    ImageWithMetadata,
    TableSection,
    GfmTable,
    Underline,
    Subscript,
    Superscript,
    FootnoteContent,
    FootnoteRef,
    MathInline,
    MathBlock,
    MermaidDiagram,
    Callout,
    LayoutColumn,
    LayoutRow,
    Highlight,
    Strikethrough,
    Variable,
    TaskListItem,
    Paragraph,
    LineBreak,
    Heading,
    Blockquote,
    List,
    ListItem,
    FencedCodeBlock,
    HorizontalRule,
    InlineLink,
    Emphasis,
    Strong,
    Code,
    DefaultReplacement,
}

impl RuleKind {
    /// Returns true if the rule reads its `content` (the children's Markdown). The others do not
    /// use it: turndown computes it anyway, with no side effects, and here the work is saved.
    fn uses_content(self) -> bool {
        !matches!(
            self,
            RuleKind::BlankReplacement
                | RuleKind::ImageWithMetadata
                | RuleKind::TableSection
                | RuleKind::GfmTable
                | RuleKind::FootnoteContent
                | RuleKind::FootnoteRef
                | RuleKind::MathInline
                | RuleKind::MathBlock
                | RuleKind::MermaidDiagram
                | RuleKind::Variable
                | RuleKind::HorizontalRule
                | RuleKind::FencedCodeBlock
        )
    }
}

impl Converter {
    /// The parent as turndown sees it: the root of this conversion is not an element.
    fn visible_parent(&self, id: Id) -> Option<Id> {
        let g = self.tree.parent(id);
        (g != NONE && g != self.root).then_some(g)
    }

    fn has_data_type(&self, id: Id, value: &str) -> bool {
        self.tree.attr(id, "data-type") == Some(value)
    }

    /// `Rules.forNode` (turndown.browser.es.js:229).
    fn rule_for(&self, id: Id) -> RuleKind {
        let Some(tag) = self.tree.tag(id) else {
            return RuleKind::DefaultReplacement;
        };
        if self.is_blank(id) {
            return RuleKind::BlankReplacement;
        }
        let a = &self.tree;
        match tag {
            Tag::Img => RuleKind::ImageWithMetadata,
            Tag::Tbody | Tag::Tr | Tag::Th | Tag::Td => RuleKind::TableSection,
            Tag::Table => RuleKind::GfmTable,
            Tag::U => RuleKind::Underline,
            Tag::Sub => RuleKind::Subscript,
            Tag::Sup if a.attr(id, "data-footnote-ref").is_none() => RuleKind::Superscript,
            Tag::Div if a.attr(id, "data-footnote-content").is_some() => RuleKind::FootnoteContent,
            Tag::Sup => RuleKind::FootnoteRef,
            Tag::Span if self.has_data_type(id, "math-inline") => RuleKind::MathInline,
            Tag::Div if self.has_data_type(id, "math-block") => RuleKind::MathBlock,
            Tag::Div if self.has_data_type(id, "mermaid-diagram") => RuleKind::MermaidDiagram,
            Tag::Div if self.has_data_type(id, "callout") => RuleKind::Callout,
            Tag::Div if self.has_data_type(id, "layout-column") => RuleKind::LayoutColumn,
            Tag::Div if self.has_data_type(id, "layout-row") => RuleKind::LayoutRow,
            Tag::Mark => RuleKind::Highlight,
            Tag::S => RuleKind::Strikethrough,
            Tag::Span if self.has_data_type(id, "variable") => RuleKind::Variable,
            Tag::Li
                if self
                    .visible_parent(id)
                    .is_some_and(|g| self.has_data_type(g, "taskList")) =>
            {
                RuleKind::TaskListItem
            }
            Tag::P => RuleKind::Paragraph,
            Tag::Br => RuleKind::LineBreak,
            Tag::H(_) => RuleKind::Heading,
            Tag::Blockquote => RuleKind::Blockquote,
            Tag::Ul | Tag::Ol => RuleKind::List,
            Tag::Li => RuleKind::ListItem,
            Tag::Pre if a.tag(a.first_child(id)) == Some(Tag::Code) => RuleKind::FencedCodeBlock,
            Tag::Hr => RuleKind::HorizontalRule,
            Tag::A if a.attr(id, "href").is_some_and(|h| !h.is_empty()) => RuleKind::InlineLink,
            Tag::Em => RuleKind::Emphasis,
            Tag::Strong => RuleKind::Strong,
            Tag::Code if !self.is_code_block(id) => RuleKind::Code,
            _ => RuleKind::DefaultReplacement,
        }
    }

    /// The filter of `rules.code`: a `<code>` alone inside a `<pre>` is a code block.
    fn is_code_block(&self, id: Id) -> bool {
        let a = &self.tree;
        let has_siblings = a.prev_sibling(id) != NONE || a.next_sibling(id) != NONE;
        self.visible_parent(id)
            .is_some_and(|g| a.tag(g) == Some(Tag::Pre))
            && !has_siblings
    }

    /// `replacementForNode` (turndown.browser.es.js:668).
    pub(super) fn replacement_for_node(&mut self, id: Id) -> String {
        let rule = self.rule_for(id);
        let mut content = if rule.uses_content() {
            self.process(id)
        } else {
            String::new()
        };
        let (leading, trailing) = self.flanking_whitespace(id);
        if !leading.is_empty() || !trailing.is_empty() {
            content = js::trim(&content).to_owned();
        }
        let body = self.apply(rule, &content, id);
        if leading.is_empty() && trailing.is_empty() {
            return body;
        }
        format!("{leading}{body}{trailing}")
    }

    fn apply(&mut self, rule: RuleKind, content: &str, id: Id) -> String {
        match rule {
            RuleKind::BlankReplacement => self.blank_replacement(id),
            RuleKind::ImageWithMetadata => self.image_with_metadata(id),
            RuleKind::TableSection => String::new(),
            RuleKind::GfmTable => self.gfm_table(id),
            RuleKind::Underline => format!("<u>{content}</u>"),
            RuleKind::Subscript => self.script(content, id, "~", "sub"),
            RuleKind::Superscript => self.script(content, id, "^", "sup"),
            RuleKind::FootnoteContent => self.footnote_content(id),
            RuleKind::FootnoteRef => self.footnote_ref(id),
            RuleKind::MathInline => format!("${}$", js::trim(&self.tree.text_content(id))),
            RuleKind::MathBlock => self.math_block(id),
            RuleKind::MermaidDiagram => self.mermaid_diagram(id),
            RuleKind::Callout => self.callout(content, id),
            RuleKind::LayoutColumn => self.layout_column(content, id),
            RuleKind::LayoutRow => format!("\n::: layout-row\n{}\n:::\n\n", js::trim(content)),
            RuleKind::Highlight if content.contains('=') => format!("<mark>{content}</mark>"),
            RuleKind::Highlight => format!("=={content}=="),
            RuleKind::Strikethrough if content.contains('~') || self.touches_tilde(id) => format!("<del>{content}</del>"),
            RuleKind::Strikethrough => self.delimited(content, id, "~~", "del"),
            RuleKind::Variable => {
                format!("{{{{{}}}}}", self.tree.attr(id, "data-key").unwrap_or(""))
            }
            RuleKind::TaskListItem => self.task_list_item(content, id),
            RuleKind::Paragraph => format!("\n\n{content}\n\n"),
            RuleKind::LineBreak => "  \n".to_owned(),
            RuleKind::Heading => self.heading(content, id),
            RuleKind::Blockquote => blockquote(content),
            RuleKind::List => self.list(content, id),
            RuleKind::ListItem => self.list_item(content, id),
            RuleKind::FencedCodeBlock => self.fenced_code_block(id),
            RuleKind::HorizontalRule => "\n\n---\n\n".to_owned(),
            RuleKind::InlineLink => self.inline_link(content, id),
            RuleKind::Emphasis => self.delimited(content, id, "*", "em"),
            RuleKind::Strong => self.delimited(content, id, "**", "strong"),
            RuleKind::Code => code(content),
            RuleKind::DefaultReplacement => self.default_replacement(content, id),
        }
    }

    // --- turndown: options and default rules ---

    /// `blankReplacement` of `src/lib/markdown.ts:22` (the turndown options).
    fn blank_replacement(&self, id: Id) -> String {
        let a = &self.tree;
        if a.tag(id) == Some(Tag::Span) && self.has_data_type(id, "variable") {
            return format!("{{{{{}}}}}", a.attr(id, "data-key").unwrap_or(""));
        }
        if a.tag(id).is_some_and(|t| t.is_block()) {
            "\n\n".to_owned()
        } else {
            String::new()
        }
    }

    /// `defaultReplacement` (turndown.browser.es.js:540).
    fn default_replacement(&self, content: &str, id: Id) -> String {
        if self.tree.tag(id).is_some_and(|t| t.is_block()) {
            format!("\n\n{content}\n\n")
        } else {
            content.to_owned()
        }
    }

    /// `heading` (`markdown.ts`): a heading is one line, and marked drops the `#` that end it.
    fn heading(&self, content: &str, id: Id) -> String {
        let level = match self.tree.tag(id) {
            Some(Tag::H(n)) => n as usize,
            _ => 1,
        };
        let mut line = content.replace("  \n", "<br>");
        // `/(^|\s)(#+)$/`
        let before = line.trim_end_matches('#').len();
        if before < line.len() && line[..before].chars().next_back().is_none_or(js::is_space) {
            line.insert(before, '\\');
        }
        format!("\n\n{} {line}\n\n", "#".repeat(level))
    }

    /// `rules.list` (turndown.browser.es.js:96).
    fn list(&self, content: &str, id: Id) -> String {
        let a = &self.tree;
        if let Some(g) = self.visible_parent(id) {
            if a.tag(g) == Some(Tag::Li) && last_element_child(self, g) == id {
                return format!("\n{content}");
            }
        }
        format!("\n\n{content}\n\n")
    }

    /// `rules.listItem` (turndown.browser.es.js:105), with `bulletListMarker: "-"`.
    fn list_item(&self, content: &str, id: Id) -> String {
        let a = &self.tree;
        let mut prefix = "-   ".to_owned();
        if let Some(g) = self.visible_parent(id) {
            if a.tag(g) == Some(Tag::Ol) {
                let start = a.attr(g, "start").filter(|s| !s.is_empty());
                let index = a
                    .children(g)
                    .take_while(|&f| f != id)
                    .filter(|&f| a.tag(f).is_some())
                    .count();
                let number = match start {
                    Some(s) => js::string_to_number(s) + index as f64,
                    None => (index + 1) as f64,
                };
                prefix = format!("{}.  ", js::number_to_string(number));
            }
        }
        let is_paragraph = content.ends_with('\n');
        let mut c = trim_newlines(content).to_owned();
        if is_paragraph {
            c.push('\n');
        }
        let indent = format!("\n{}", " ".repeat(js::length(&prefix)));
        let c = c.replace('\n', &indent);
        let tail = if a.next_sibling(id) != NONE { "\n" } else { "" };
        format!("{prefix}{c}{tail}")
    }

    /// `rules.fencedCodeBlock` (turndown.browser.es.js:123), with `codeBlockStyle: "fenced"`.
    fn fenced_code_block(&self, id: Id) -> String {
        let a = &self.tree;
        let code = a.first_child(id);
        let class = a.attr(code, "class").unwrap_or("");
        let language = language_from_class(class);
        let text = a.text_content(code);
        // `^```{3,}` with the `gm` flags: the backtick runs at line start. The fence grows to one
        // more than the longest.
        let chars: Vec<char> = text.chars().collect();
        let mut size = 3;
        let mut at_line_start = true;
        let mut i = 0;
        while i < chars.len() {
            if at_line_start {
                let n = chars[i..].iter().take_while(|&&c| c == '`').count();
                if n >= 3 && n >= size {
                    size = n + 1;
                }
                if n > 0 {
                    i += n;
                    at_line_start = false;
                    continue;
                }
            }
            at_line_start = js::is_line_terminator(chars[i]);
            i += 1;
        }
        let fence = "`".repeat(size);
        let body = text.strip_suffix('\n').unwrap_or(&text);
        format!("\n\n{fence}{language}\n{body}\n{fence}\n\n")
    }

    /// `rules.inlineLink` (turndown.browser.es.js:145), with `linkStyle: "inlined"`, and the marks of `markdown.ts`.
    fn inline_link(&self, content: &str, id: Id) -> String {
        let a = &self.tree;
        let href = escape_link_destination(a.attr(id, "href").unwrap_or(""));
        let title = escape_link_title(&clean_attribute(a.attr(id, "title").unwrap_or("")));
        let title_part = if title.is_empty() {
            String::new()
        } else {
            format!(" \"{title}\"")
        };
        let content = content.replace(LINK_ESCAPE, "\\").replace(LINK_START, "");
        format!("{LINK_START}[{content}]({href}{title_part})")
    }

    // --- the rules of `src/lib/markdown.ts` ---

    /// `node.nodeName === "SPAN"` without a `data-type`: it leaves no trace in the text.
    fn is_plain_span(&self, id: Id) -> bool {
        self.tree.tag(id) == Some(Tag::Span) && self.tree.attr(id, "data-type").is_none()
    }

    fn is_asterisks(&self, id: Id) -> bool {
        matches!(self.tree.tag(id), Some(Tag::Strong | Tag::Em))
    }

    /// `hasPlainEdge`: whether the text of a node begins (or ends) with a letter, a digit or a space, which turndown
    /// moves outside.
    fn has_plain_edge(&self, id: Id, side: Side) -> bool {
        let a = &self.tree;
        let mut child = if side == Side::Left { a.first_child(id) } else { a.last_child(id) };
        while child != NONE {
            if !a.is_text(child) {
                let is_run = self.is_asterisks(child) && self.needs_no_tag(child);
                return (is_run || self.is_plain_span(child)) && self.has_plain_edge(child, side);
            }
            let mut chars = a.data(child).chars();
            if let Some(c) = if side == Side::Left { chars.next() } else { chars.next_back() } {
                return c.is_alphanumeric() || js::is_space(c);
            }
            child = if side == Side::Left { a.next_sibling(child) } else { a.prev_sibling(child) };
        }
        false
    }

    /// `hasOpenSide`: whether what is written before (or after) a node lets a delimiter open (or close) next to
    /// punctuation.
    fn has_open_side(&self, id: Id, side: Side) -> bool {
        let a = &self.tree;
        let next = |n: Id| if side == Side::Left { a.prev_sibling(n) } else { a.next_sibling(n) };
        let mut from = id;
        loop {
            let mut beside = next(from);
            while beside != NONE && a.is_text(beside) && a.data(beside).is_empty() {
                beside = next(beside);
            }
            while beside != NONE && self.is_plain_span(beside) {
                beside = if side == Side::Left { a.last_child(beside) } else { a.first_child(beside) };
            }
            if beside != NONE {
                if !a.is_text(beside) {
                    return !a.tag(beside).is_some_and(is_inline);
                }
                let mut chars = a.data(beside).chars();
                let c = if side == Side::Left { chars.next_back() } else { chars.next() };
                return c.is_some_and(|c| {
                    js::is_space(c)
                        || (c.is_ascii_punctuation() && !matches!(c, '_' | '|' | '~'))
                        || matches!(c, '|' | '«' | '»' | '“' | '”' | '‘' | '’' | '–' | '—' | '…')
                });
            }
            let Some(parent) = self.visible_parent(from).filter(|&p| a.tag(p).is_some_and(is_inline)) else {
                return true;
            };
            let same_run = self.is_asterisks(parent) && self.is_asterisks(id);
            if !same_run && !self.is_plain_span(parent) {
                return matches!(a.tag(parent), Some(Tag::A | Tag::U | Tag::Mark));
            }
            from = parent;
        }
    }

    /// `isMixedRun`: italic inside bold, or bold inside italic, that touches the text beside it: marked pairs the
    /// asterisks of `**a*b****c*` the wrong way.
    fn is_mixed_run(&self, id: Id) -> bool {
        if !self.is_asterisks(id) || !self.visible_parent(id).is_some_and(|p| self.is_asterisks(p)) {
            return false;
        }
        let (before, after) = (self.tree.prev_sibling(id), self.tree.next_sibling(id));
        (before != NONE && !self.tree.text_content(before).ends_with(js::is_space))
            || (after != NONE && !self.tree.text_content(after).starts_with(js::is_space))
    }

    /// `needsNoTag`: whether Markdown sees the delimiters of a node.
    fn needs_no_tag(&self, id: Id) -> bool {
        !self.is_mixed_run(id)
            && [Side::Left, Side::Right].iter().all(|&side| self.has_plain_edge(id, side) || self.has_open_side(id, side))
    }

    /// `delimited`: the content between two delimiters or, where Markdown would not see them as such, between two
    /// tags. A delimiter next to punctuation has to have a space or punctuation on its other side too.
    fn delimited(&self, content: &str, id: Id, delimiter: &str, tag: &str) -> String {
        if js::trim(content).is_empty() {
            return String::new();
        }
        if self.needs_no_tag(id) {
            format!("{delimiter}{content}{delimiter}")
        } else {
            format!("<{tag}>{content}</{tag}>")
        }
    }

    /// `touchesTilde`: whether a `~` would come right before or after a node, and make its delimiters longer.
    fn touches_tilde(&self, id: Id) -> bool {
        let is_tilde = |beside: Id, side: Side| {
            beside != NONE
                && if !self.tree.is_text(beside) {
                    matches!(self.tree.tag(beside), Some(Tag::S | Tag::Sub))
                } else if side == Side::Left {
                    self.tree.data(beside).ends_with('~')
                } else {
                    self.tree.data(beside).starts_with('~')
                }
        };
        is_tilde(self.tree.prev_sibling(id), Side::Left) || is_tilde(self.tree.next_sibling(id), Side::Right)
    }

    /// `script`: `^2^` and `~2~` hold one word, taken as it is: anything else needs the tag.
    fn script(&self, content: &str, id: Id, delimiter: &str, tag: &str) -> String {
        let plain = !content.contains(|c| js::is_space(c) || matches!(c, '^' | '~')) && content == self.tree.text_content(id)
            && !(delimiter == "~" && self.touches_tilde(id));
        if plain {
            format!("{delimiter}{content}{delimiter}")
        } else {
            format!("<{tag}>{content}</{tag}>")
        }
    }

    /// `taskListItem` (`markdown.ts:36`).
    fn task_list_item(&self, content: &str, id: Id) -> String {
        let a = &self.tree;
        let checkbox = a.find(id, &|a, d| {
            a.tag(d) == Some(Tag::Input) && a.attr(d, "type") == Some("checkbox")
        });
        let checked = checkbox.is_some_and(|c| a.attr(c, "checked").is_some());
        let prefix = if checked { "- [x] " } else { "- [ ] " };
        // `content.trim().replace(/\n(?=.)/g, "\n  ")`: the dot does not see line terminators.
        let c = js::trim(content);
        let mut out = String::with_capacity(prefix.len() + c.len() + 8);
        out.push_str(prefix);
        let mut it = c.chars().peekable();
        while let Some(ch) = it.next() {
            out.push(ch);
            if ch == '\n' && it.peek().is_some_and(|&n| !js::is_line_terminator(n)) {
                out.push_str("  ");
            }
        }
        out.push('\n');
        out
    }

    /// `layoutColumn` (`markdown.ts:90`).
    fn layout_column(&self, content: &str, id: Id) -> String {
        let width = self.tree.attr(id, "data-width").filter(|w| !w.is_empty());
        let attribute = width.map_or(String::new(), |w| format!(" {{width=\"{w}\"}}"));
        format!(
            "\n::: layout-column{attribute}\n{}\n:::\n\n",
            js::trim(content)
        )
    }

    /// `callout` (`markdown.ts:116`).
    fn callout(&self, content: &str, id: Id) -> String {
        let kind = self
            .tree
            .attr(id, "data-callout-type")
            .filter(|t| !t.is_empty())
            .unwrap_or("info");
        let body = js::trim(content)
            .split('\n')
            .map(|line| {
                if line.is_empty() {
                    ">".to_owned()
                } else {
                    format!("> {line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n> [!{kind}]\n{body}\n\n")
    }

    /// `mermaidDiagram` (`markdown.ts:134`): the raw text of the diagram.
    fn mermaid_diagram(&self, id: Id) -> String {
        let a = &self.tree;
        let source = a
            .find(id, &|a, d| a.tag(d) == Some(Tag::Code))
            .unwrap_or(id);
        format!(
            "\n```mermaid\n{}\n```\n\n",
            js::trim(&a.text_content(source))
        )
    }

    /// `mathBlock` (`markdown.ts:151`): the raw text of the formula.
    fn math_block(&self, id: Id) -> String {
        let a = &self.tree;
        let source = a
            .find(id, &|a, d| a.tag(d) == Some(Tag::Code))
            .unwrap_or(id);
        format!("\n$$\n{}\n$$\n\n", js::trim(&a.text_content(source)))
    }

    /// `footnoteRef` (`markdown.ts:178`).
    fn footnote_ref(&self, id: Id) -> String {
        let text = self.tree.text_content(id);
        format!("[^{}]", if text.is_empty() { "1" } else { &text })
    }

    /// `footnoteContent` (`markdown.ts:192`): the footnote body goes through turndown again.
    fn footnote_content(&mut self, id: Id) -> String {
        let a = &self.tree;
        let with_class = |class: &'static str| {
            a.find(id, &move |a, d| {
                a.attr(d, "class")
                    .is_some_and(|c| c.split_ascii_whitespace().any(|t| t == class))
            })
        };
        let back = with_class("lettera-footnote-back");
        let text_el = with_class("lettera-footnote-text");
        // `backRef?.textContent?.replace(/\.\s*$/, "").trim() || "1"`
        let index = back.map(|d| {
            let t = a.text_content(d);
            let without_spaces = t.trim_end_matches(js::is_space);
            let without_dot = without_spaces.strip_suffix('.').unwrap_or(&t);
            js::trim(without_dot).to_owned()
        });
        let index = index
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| "1".to_owned());
        let text = match text_el {
            Some(t) => js::trim(&self.convert_children(t)).to_owned(),
            None => js::trim(&self.process(id)).to_owned(),
        };
        format!("\n[^{index}]: {text}\n")
    }

    /// The nearest element around a node with a tag.
    fn closest(&self, id: Id, tag: Tag) -> Option<Id> {
        let mut parent = self.tree.parent(id);
        while parent != NONE && self.tree.tag(parent) != Some(tag) {
            parent = self.tree.parent(parent);
        }
        (parent != NONE).then_some(parent)
    }

    /// The rows of a table, or the cells of a row, without those of the tables inside it.
    fn own(&self, id: Id, tag: Tag, wanted: &dyn Fn(&Tree, Id) -> bool) -> Vec<Id> {
        let mut found = self.tree.descendants(id);
        found.retain(|&d| wanted(&self.tree, d) && self.closest(d, tag) == Some(id));
        found
    }

    /// `gfmTable` (`markdown.ts:228`): the whole table in a single rule.
    fn gfm_table(&mut self, id: Id) -> String {
        let is_cell = |tree: &Tree, d: Id| matches!(tree.tag(d), Some(Tag::Th | Tag::Td));
        // Not the rows of a table inside a cell: they would be written twice.
        let rows = self.own(id, Tag::Table, &|tree, d| tree.tag(d) == Some(Tag::Tr));
        let nested = self.closest(id, Tag::Table).is_some();
        if rows.is_empty() {
            return String::new();
        }
        let mut matrix: Vec<Vec<String>> = Vec::with_capacity(rows.len());
        for &row in &rows {
            let cells = self.own(row, Tag::Tr, &is_cell);
            let mut r = Vec::with_capacity(cells.len());
            for c in cells {
                // A cell is one line: its line breaks and paragraphs become <br>. Not around a block, whose own
                // syntax needs lines that a cell has not.
                let has_block = self
                    .tree
                    .has_descendant(c, &|a, d| matches!(a.tag(d), Some(Tag::Pre | Tag::Div)));
                let md = resolve_marks(self.convert_children(c));
                let line = if has_block { md.replace('\n', " ") } else { join_lines(&md, "<br>") };
                // A vertical bar would break the cell and shift the rest of the row.
                let line = js::trim(&line);
                r.push(if nested { line.to_owned() } else { line.replace('|', "\\|") });
            }
            matrix.push(r);
        }
        // GFM has no tables in a cell: this one is a line of text for each row.
        if nested {
            let rows: Vec<String> = matrix.iter().map(|row| row.join(" | ")).collect();
            return format!("\n\n{}\n\n", rows.join("\n\n"));
        }
        let columns = matrix.iter().map(Vec::len).max().unwrap_or(0);
        for row in &mut matrix {
            while row.len() < columns {
                row.push(String::new());
            }
        }
        let widths: Vec<usize> = (0..columns)
            .map(|c| {
                matrix
                    .iter()
                    .map(|r| js::length(r.get(c).map_or("", String::as_str)))
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let format_row = |row: &[String]| {
            let cells: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(i, cell)| {
                    let mut s = cell.clone();
                    for _ in js::length(cell)..widths[i] {
                        s.push(' ');
                    }
                    s
                })
                .collect();
            format!("| {} |", cells.join(" | "))
        };
        let separator = format!(
            "| {} |",
            widths
                .iter()
                .map(|&w| "-".repeat(w))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let first_row = self
            .tree
            .descendants(rows[0])
            .into_iter()
            .find(|&d| matches!(self.tree.tag(d), Some(Tag::Th | Tag::Td)));
        let has_header = first_row.is_some_and(|c| self.tree.tag(c) == Some(Tag::Th));
        let mut lines: Vec<String> = Vec::with_capacity(matrix.len() + 2);
        if has_header {
            lines.push(format_row(&matrix[0]));
            lines.push(separator);
            for row in &matrix[1..] {
                lines.push(format_row(row));
            }
        } else {
            lines.push(format_row(&vec![String::new(); columns]));
            lines.push(separator);
            for row in &matrix {
                lines.push(format_row(row));
            }
        }
        format!("\n\n{}\n\n", lines.join("\n"))
    }

    /// `imageWithMetadata` (`markdown.ts:277`): the image with its attributes in a JSON comment.
    fn image_with_metadata(&self, id: Id) -> String {
        let a = &self.tree;
        let non_empty = |name: &str| a.attr(id, name).filter(|v| !v.is_empty());
        let src = non_empty("data-relative-src")
            .or_else(|| non_empty("src"))
            .unwrap_or("");
        let src = image_address(&escape_entities(src));
        let alt = escape_entities(&image_alt(&join_lines(non_empty("alt").unwrap_or(""), " ")));
        let img = match non_empty("title") {
            Some(title) => {
                let title = escape_entities(&join_lines(title, " ").replace('\\', "\\\\").replace('"', "\\\""));
                format!("![{alt}]({src} \"{title}\")")
            }
            None => format!("![{alt}]({src})"),
        };
        let number = |s: &str| js_number(js::string_to_number(s));
        let mut meta: Vec<String> = Vec::new();
        if let Some(w) = non_empty("data-width") {
            meta.push(format!("\"width\":{}", number(w)));
        }
        if let Some(p) = non_empty("data-width-preset") {
            meta.push(format!("\"widthPreset\":{}", json_string(p)));
        }
        if let Some(c) = non_empty("data-caption") {
            meta.push(format!("\"caption\":{}", json_string(c)));
        }
        if a.attr(id, "data-placeholder") == Some("true") {
            meta.push("\"placeholder\":true".to_owned());
            if let Some(w) = non_empty("data-ph-width") {
                meta.push(format!("\"phWidth\":{}", number(w)));
            }
            if let Some(h) = non_empty("data-ph-height") {
                meta.push(format!("\"phHeight\":{}", number(h)));
            }
        }
        if meta.is_empty() {
            return img;
        }
        // A caption with "-->" would end the comment there.
        format!("{img}<!-- img:{{{}}} -->", meta.join(",").replace('>', "\\u003e"))
    }
}

/// `INLINE` of `markdown.ts`: the elements inside a line of text.
fn is_inline(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::Strong | Tag::Em | Tag::S | Tag::U | Tag::A | Tag::Mark | Tag::Sup | Tag::Sub | Tag::Code | Tag::Span
    )
}

/// `text.replace(/\s*\n\s*/g, separator)`.
fn join_lines(text: &str, separator: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(newline) = rest.find('\n') {
        out.push_str(rest[..newline].trim_end_matches(js::is_space));
        out.push_str(separator);
        rest = rest[newline..].trim_start_matches(js::is_space);
    }
    out.push_str(rest);
    out
}

/// `escapeEntities`: in the address and in the texts of an image marked reads the entities even after a backslash.
fn escape_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        out.push(c);
        if c == '&' && starts_html(c, &text[i + 1..]) {
            out.push_str("amp;");
        }
    }
    out
}

/// The description of an image, with the escapes that it needs.
fn image_alt(alt: &str) -> String {
    let mut out = String::with_capacity(alt.len());
    for (i, c) in alt.char_indices() {
        let after = &alt[i + c.len_utf8()..];
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '~' | '$' | '^')
            || (c == '=' && after.starts_with('='))
            || (c == '{' && after.starts_with('{'))
            || (c == '<' && starts_html(c, after))
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `imageAddress` (`markdown.ts`): an address with spaces goes between angle brackets, and so does one with parentheses
/// that do not match.
fn image_address(src: &str) -> String {
    let mut open = 0i64;
    let mut matched = true;
    for c in src.chars() {
        match c {
            '(' => open += 1,
            ')' => {
                open -= 1;
                matched &= open >= 0;
            }
            _ => {}
        }
    }
    if matched && open == 0 && !src.contains(|c| js::is_space(c) || matches!(c, '<' | '>')) {
        return src.to_owned();
    }
    let encoded = src.replace('<', "%3C").replace('>', "%3E").replace('\r', "%0D").replace('\n', "%0A");
    format!("<{encoded}>")
}

/// `rules.blockquote` (turndown.browser.es.js:86): `trimNewlines(content).replace(/^/gm, '> ')`.
fn blockquote(content: &str) -> String {
    let c = trim_newlines(content);
    let mut out = String::with_capacity(c.len() + 16);
    out.push_str("\n\n> ");
    for ch in c.chars() {
        out.push(ch);
        if js::is_line_terminator(ch) {
            out.push_str("> ");
        }
    }
    out.push_str("\n\n");
    out
}

/// `rules.code` (turndown.browser.es.js:180).
fn code(content: &str) -> String {
    if content.is_empty() {
        return String::new();
    }
    // `content.replace(/\r?\n|\r/g, ' ')`
    let mut c = String::with_capacity(content.len());
    let mut it = content.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                c.push(' ');
            }
            '\n' => c.push(' '),
            ch => c.push(ch),
        }
    }
    let padding = if extra_space(&c) { " " } else { "" };
    // The shortest backtick run that does not appear, on its own, in the text.
    let mut runs = Vec::new();
    let mut current = 0usize;
    for ch in c.chars().chain(std::iter::once('\0')) {
        if ch == '`' {
            current += 1;
        } else {
            if current > 0 {
                runs.push(current);
            }
            current = 0;
        }
    }
    let mut length = 1;
    while runs.contains(&length) {
        length += 1;
    }
    let d = "`".repeat(length);
    format!("{d}{padding}{c}{padding}{d}")
}

/// `/^`|^ .*?[^ ].* $|`$/.test(content)`: the dot does not cross line terminators.
fn extra_space(c: &str) -> bool {
    if c.starts_with('`') || c.ends_with('`') {
        return true;
    }
    let chars: Vec<char> = c.chars().collect();
    if chars.len() < 3 || chars[0] != ' ' || chars[chars.len() - 1] != ' ' {
        return false;
    }
    let middle = &chars[1..chars.len() - 1];
    let line_terminators = middle
        .iter()
        .filter(|&&ch| js::is_line_terminator(ch))
        .count();
    match line_terminators {
        0 => middle.iter().any(|&ch| ch != ' '),
        1 => true,
        _ => false,
    }
}

/// `className.match(/language-(\S+)/)`.
fn language_from_class(class: &str) -> &str {
    let mut from = 0;
    while let Some(p) = class[from..].find("language-") {
        let start = from + p + "language-".len();
        let end = class[start..]
            .find(js::is_space)
            .map_or(class.len(), |f| start + f);
        if end > start {
            return &class[start..end];
        }
        from += p + 1;
    }
    ""
}

/// `escapeLinkDestination` (turndown.browser.es.js:218).
fn escape_link_destination(destination: &str) -> String {
    let mut s = String::with_capacity(destination.len() + 4);
    for c in destination.chars() {
        if matches!(c, '<' | '>' | '(' | ')') {
            s.push('\\');
        }
        s.push(c);
    }
    if s.contains(' ') {
        format!("<{s}>")
    } else {
        s
    }
}

/// `escapeLinkTitle` (turndown.browser.es.js:222).
fn escape_link_title(title: &str) -> String {
    title.replace('"', "\\\"")
}

/// `cleanAttribute` (turndown.browser.es.js:214): `attribute.replace(/(\n+\s*)+/g, '\n')`.
fn clean_attribute(attribute: &str) -> String {
    let mut s = String::with_capacity(attribute.len());
    let mut it = attribute.chars().peekable();
    while let Some(c) = it.next() {
        s.push(c);
        if c == '\n' {
            while it.peek().is_some_and(|&n| js::is_space(n)) {
                it.next();
            }
        }
    }
    s
}

/// The last child that is an element (`lastElementChild`).
fn last_element_child(c: &Converter, id: Id) -> Id {
    let a = &c.tree;
    let mut f = a.last_child(id);
    while f != NONE && a.is_text(f) {
        f = a.prev_sibling(f);
    }
    f
}
