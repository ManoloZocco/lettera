//! Markdown that something else escaped by mistake, as the exports of some chats: `\#\# Title \*\*bold\*\*`, often
//! all on one line. The same results as `src/lib/markdown-repair.ts`.

use std::ops::Range;

use lettera_model::{MarkType, Node, NodeType};

use crate::js::{is_space, trim};

/// Where nothing is changed: code, and math with commands. Their backslashes and their `#` are what they seem. A `$` in
/// a text is math only if there is a backslash before the next one, or `$5 and $10` would be too.
fn protected(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    // Without a closing one from here on, there is none later either.
    let mut fences = [("```", true), ("~~~", true), ("$$", true)];
    let mut at = 0;
    while at < bytes.len() {
        let mut end = None;
        for (fence, is_closed) in &mut fences {
            if end.is_none() && *is_closed && text[at..].starts_with(*fence) {
                end = text[at + fence.len()..].find(*fence).map(|length| at + fence.len() * 2 + length);
                *is_closed = end.is_some();
            }
        }
        let sign = bytes[at];
        if end.is_none() && matches!(sign, b'`' | b'$') {
            let length = bytes[at + 1..].iter().position(|&b| b == sign || b == b'\n').filter(|l| bytes[at + 1 + l] == sign);
            let inside = length.map(|length| &bytes[at + 1..at + 1 + length]);
            let is_region = inside.is_some_and(|inside| sign == b'`' || inside.contains(&b'\\'));
            end = length.filter(|_| is_region).map(|length| at + length + 2);
        }
        if let Some(end) = end {
            found.push(at..end);
            at = end;
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

/// Puts `separator` in place of the spaces before each thing that `length_of` finds, unless it starts its line.
fn split_before(text: &str, separator: &str, length_of: impl Fn(&str) -> Option<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut at) = (0, 0);
    while let Some(length) = text[at..].find(' ') {
        let spaces = at + length;
        let end = spaces + text[spaces..].bytes().take_while(|&b| b == b' ').count();
        at = end;
        // What is before can be a space too.
        let has_text = spaces > copied && !text[..spaces].ends_with('\n');
        let keep = if has_text { spaces } else { spaces + 1 };
        if keep == end {
            continue;
        }
        if let Some(length) = length_of(&text[end..]) {
            out.push_str(&text[copied..keep]);
            out.push_str(separator);
            out.push_str(&text[end..end + length]);
            (copied, at) = (end + length, end + length);
        }
    }
    out + &text[copied..]
}

fn heading(text: &str) -> Option<usize> {
    let signs = text.bytes().take_while(|&b| b == b'#').count();
    ((1..=6).contains(&signs) && text[signs..].starts_with(' ')).then_some(signs + 1)
}

/// `[^1]:`. Without the colon it is a reference, which stays where it is.
fn footnote(text: &str) -> Option<usize> {
    let name = text.strip_prefix("[^")?;
    let length = name.find(|c| c == ']' || is_space(c)).filter(|length| *length > 0)?;
    name[length..].starts_with("]:").then_some(length + 4)
}

fn is_delimiter(cell: &str) -> bool {
    let cell = trim(cell);
    let cell = cell.strip_prefix(':').unwrap_or(cell);
    let cell = cell.strip_suffix(':').unwrap_or(cell);
    !cell.is_empty() && cell.bytes().all(|b| b == b'-')
}

/// Makes the rows of a table that is all on one line. `| |` is both the end of a row and an empty cell: how many columns
/// there are says which. If the count is not right the line stays as it is.
fn table(line: &str) -> Option<String> {
    let (first, last) = (line.find('|')?, line.rfind('|')?);
    let cells: Vec<&str> = line.get(first + 1..last)?.split('|').collect();
    let columns = cells.split(|cell| !is_delimiter(cell)).map(<[_]>::len).max().filter(|columns| *columns > 0)?;
    // Between two rows there is one more, that is empty.
    if !(cells.len() + 1).is_multiple_of(columns + 1) {
        return None;
    }
    let mut rows = Vec::new();
    for row in cells.chunks(columns + 1) {
        if row.get(columns).is_some_and(|between| !trim(between).is_empty()) {
            return None;
        }
        rows.push(format!("|{}|", row[..columns].join("|")));
    }
    let before = &line[..first];
    let before = if trim(before).is_empty() { before.to_owned() } else { format!("{}\n\n", before.trim_end_matches(is_space)) };
    Some(format!("{before}{}{}", rows.join("\n"), &line[last + 1..]))
}

fn repair_part(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // Also many in a row: each is before a sign, the last one before the sign that matters.
        if c != '\\' || !chars.peek().is_some_and(char::is_ascii_punctuation) {
            plain.push(c);
        }
    }
    let text = plain.replace(" *** ", "\n\n---\n\n");
    let text = split_before(&text, "\n\n", heading);
    let text = split_before(&text, "\n", footnote);
    let mut out = String::with_capacity(text.len());
    for (ix, line) in text.split('\n').enumerate() {
        if ix > 0 {
            out.push('\n');
        }
        match table(line) {
            Some(table) => out.push_str(&table),
            None => out.push_str(line),
        }
    }
    // At most one empty line.
    let mut lines = 0;
    out.retain(|c| {
        lines = if c == '\n' { lines + 1 } else { 0 };
        lines <= 2
    });
    out
}

/// The text without the escapes that are not wanted, and with its titles, tables and notes on their own lines.
pub fn repair(text: &str) -> String {
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for region in protected(text) {
        out.push_str(&repair_part(&text[at..region.start]));
        out.push_str(&text[region.clone()]);
        at = region.end;
    }
    out.push_str(&repair_part(&text[at..]));
    trim(&out).to_owned()
}

/// How many titles, lists, tables and formats a document has.
fn structure(node: &Node) -> usize {
    let is_block = matches!(
        node.kind,
        NodeType::Heading
            | NodeType::BulletList
            | NodeType::OrderedList
            | NodeType::TaskList
            | NodeType::Table
            | NodeType::Blockquote
            | NodeType::Callout
            | NodeType::HorizontalRule
            | NodeType::CodeBlock
            | NodeType::Image
    );
    let is_format = |kind: &MarkType| {
        matches!(kind, MarkType::Bold | MarkType::Italic | MarkType::Strike | MarkType::Link | MarkType::Code)
    };
    let marks = node.marks.iter().filter(|mark| is_format(&mark.kind)).count();
    usize::from(is_block) + marks + node.content.iter().map(structure).sum::<usize>()
}

/// If a text seems escaped by mistake, and [`repair`] would help. The escapes alone say nothing, because a good file has
/// them for each `[`, `]`, `_` and `*` that is only a sign: here there is more structure without them.
pub fn is_escaped(text: &str) -> bool {
    const FEW: usize = 5;
    let mut regions = protected(text).into_iter().peekable();
    let signs = text.as_bytes().windows(2).enumerate().filter(|(at, pair)| {
        while regions.next_if(|region| region.end <= *at).is_some() {}
        pair[0] == b'\\' && b"#*[]_`|~".contains(&pair[1]) && !regions.peek().is_some_and(|region| region.contains(at))
    });
    if signs.take(FEW).count() < FEW {
        return false;
    }
    let count = |text: &str| super::read(text, None).map(|doc| structure(&doc));
    matches!((count(text), count(&repair(text))), (Ok(before), Ok(after)) if after >= before + 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_escaped_by_mistake_is_found() {
        for (text, found) in [
            (r"\# Titolo \*\*bold\*\* \[link\]", true),
            (r"\#\# Introduzione Testo con \*\*grassetto\*\* e \*corsivo\*. \#\# Dati \| a \| b \| \| --- \| --- \| \| 1 \| 2 \|", true),
            ("# Titolo\n\nTesto normale con **bold**.", false),
            (
                "$$\\begin{bmatrix} a \\\\ b \\end{bmatrix}$$\n\nInline $x\\_1 + y\\_2$ e $z\\_3$ con $a\\#b$ e $c\\#d$.\n\nAncora $p\\_i$, $q\\_j$ e `\\_underscore\\_`.",
                false,
            ),
            (
                "# La Tragedia\n\nHardin \\[1968\\] scrive \\[p. 1244\\] che \\[N.d.T.\\] la *carrying capacity* \\[sic\\] \\[...\\].\n\nVedi snake\\_case, file\\_name e nota \\[1\\], \\[2\\].",
                false,
            ),
            (r"Moltiplica 2 \* 3 \* 4 \* 5 \* 6 \* 7 e ottieni il prodotto.", false),
        ] {
            assert_eq!(is_escaped(text), found, "{text}");
        }
    }

    #[test]
    fn a_text_gets_its_structure_back() {
        for (text, wanted) in [
            (r"\#\# Titolo con \*\*bold\*\*", "## Titolo con **bold**"),
            (r"\\\\\[a\\\]", "[a]"),
            ("Fine paragrafo. ## Nuova sezione", "Fine paragrafo.\n\n## Nuova sezione"),
            ("a ####### b ## c ## d", "a ####### b\n\n## c\n\n## d"),
            ("| a | b | | --- | --- | | 1 | 2 |", "| a | b |\n| --- | --- |\n| 1 | 2 |"),
            ("Dati | a | b | | --- | --- | | 1 | 2 |", "Dati\n\n| a | b |\n| --- | --- |\n| 1 | 2 |"),
            ("| a | b | c | | --- | --- | --- | | 1 | | 3 |", "| a | b | c |\n| --- | --- | --- |\n| 1 | | 3 |"),
            ("| a | b | | --- | --- | | 1 |", "| a | b | | --- | --- | | 1 |"),
            ("a | b", "a | b"),
            ("Testo finale. [^1]: Prima nota [^2]: Seconda nota", "Testo finale.\n[^1]: Prima nota\n[^2]: Seconda nota"),
            ("Come detto [^1] nel testo.", "Come detto [^1] nel testo."),
            ("Prima *** Dopo", "Prima\n\n---\n\nDopo"),
            ("uno\n\n\n\n\ndue", "uno\n\ndue"),
        ] {
            assert_eq!(repair(text), wanted, "{text}");
        }
    }

    #[test]
    fn code_and_math_stay_as_they_are() {
        for text in [
            "```python\nx = 1  # commento\n```",
            "Usa `\\d+` per le cifre.",
            "Testo. ```js\nconst re = /a\\.b/;\nconst p = \"C:\\\\dir\";\n```",
            "Formula: $$\\begin{bmatrix} a \\\\ b \\end{bmatrix}$$ fine.",
            "e $a\\_b$ qui",
        ] {
            assert_eq!(repair(text), text);
        }
        assert_eq!(repair(r"costa 5 \$ o 10"), "costa 5 $ o 10");
        // Never closed, and there are many: it takes no longer.
        let open = "``` ~~~ $$ $\\a ".repeat(20_000);
        assert!(!repair(&open).is_empty() && !repair(&" ".repeat(200_000)).contains(' '));
    }
}
