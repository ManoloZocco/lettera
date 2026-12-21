//! Two Markdown generators for the oracle of reading (`bin/oracle_read.rs`). With the same
//! seed they give the same documents.
//!
//! - [`from_write`]: the Markdown that `markdown::write` writes for the documents of `generate_md`,
//!   that is what the app reads back after a save;
//! - [`from_fragments`]: the Markdown as a person or another editor writes it: it combines
//!   fragments of every construct (crooked lists, tables stuck together, raw HTML, CRLF, tabs,
//!   emoji, nested emphasis, footnotes, `:::`, callouts inside callouts), nests them in
//!   blockquotes and lists, and sometimes mangles them with one character more or less. The
//!   second finds more defects: it must be kept rich.
//!
//! They do not cover: spoken language (long, regular text; that is why the golden novel exists),
//! nesting beyond a few levels (the depth limit has a test of its own), text with lone
//! surrogates (a `&str` cannot hold them), sophisticated raw HTML (attributes with strange
//! quotes, `<svg>`) beyond the few cases listed.

use crate::generate_md::{document, Rng};

/// The Markdown of a document of `generate_md`, without frontmatter.
pub fn from_write(seed: u64, index: u64) -> String {
    let (doc, _) = document(seed, index);
    lettera_formats::markdown::write(&doc, None).unwrap_or_default()
}

const WORDS: &[&str] = &[
    "casa", "Giulia", "lago", "è", "più", "x", "a", "b", "uno", "due", "foo", "bar", "il", "la", "di", "e", "che",
    "città", "naïve", "日本語", "Привет", "שלום", "مرحبا", "ünï", "re", "m", "n", "q", "2024", "3,14", "caffè",
    "don't", "l'amore", "foo_bar", "snake_case_name", "a.b", "e.g.", "x2", "É", "ß", "ǅ", "İ", "ſ", "K",
];

const EMOJI: &[&str] = &["😀", "👨\u{200d}👩\u{200d}👧", "🇮🇹", "é", "e\u{301}", "𝒳", "🙂\u{fe0f}", "❤\u{fe0f}", "🎉", "®", "™", "€", "£", "©"];

const INLINE: &[&str] = &[
    "*a*", "_a_", "**a**", "__a__", "***a***", "___a___", "*a **b** c*", "**a *b* c**", "*a _b_ c*", "_a *b* c_",
    "a*b*c", "a_b_c", "snake_case_name", "*a_b*", "**a*b**", "*a", "a*", "**a", "a**", "_a", "a_", "* a *", "** a **",
    "*a*b*", "**a**b**", "*a**", "**a*", "a * b * c", "2 * 3 * 4", "__init__", "_a_b_", "*(a)*", "*\"a\"*", "(*a*)",
    "~~del~~", "~del~", "~~a~b~~", "~a", "a~", "~~", "~", "~x~", "~~x~~", "~~ x ~~", "^sup^", "^a b^", "^^", "^",
    "==hl==", "==a b==", "====", "==", "a==b==c", "==*a*==", "==`c`==",
    "`code`", "``co`de``", "` a `", "`  a  `", "`", "``", "`a", "a`", "```", "`a``b`", "` `", "`\na`",
    "[l](u)", "[l](<u v>)", "[l](u \"t\")", "[l](u 't')", "[l](u (t))", "[l]( u )", "[l](a(b)c)", "[l](a(b)", "[l]()",
    "[l](<>)", "[l](<a)", "[l](a>)", "[l](<a\\>)", "[l](a\\)b)", "[*a*](u)", "[a [b] c](u)", "[a][r]", "[a][]", "[a]",
    "[r]", "[R]", "[ r ]", "[b*][r]", "[b**][r]", "[b_][r]", "[b~~][r]", "[b*][]", "[r*]", "[*r*]", "[l](javascript:alert(1))", "[l](http://a.b/c d)", "[l](u \"a \\\" b\")", "[l](u\n\"t\")",
    "![i](u)", "![i](u \"t\")", "![*i*](u)", "![i][r]", "![i]", "![](u)", "![a](<b c>)", "[![i](u)](v)", "![[x]](u)",
    "<http://a.b>", "<a@b.cc>", "<mailto:a@b.cc>", "<x>", "<>", "< a>", "http://x.y/z_(w)", "https://a.b/c?d=e&f=g.", "www.a.b",
    "www.a.b/c_d_e", "a@b.cc", "(http://a.b)", "http://a.b/c)", "http://a.b,", "x.y@z.it", "a@b", "user_name@host.com",
    "<b>x</b>", "<a href=\"x\">y</a>", "<a href=\"x\">[l](u)</a>", "<code>*a*</code>", "<span style=\"a:b\">s</span>",
    "<br>", "<br/>", "<!-- c -->", "<!-- img:{\"width\":50} -->", "<u>u</u>", "<kbd>K</kbd>", "<script>x</script>", "<pre>p</pre>", "<img src=\"a\">",
    "<", ">", "<<", "<a", "<a b='c'>", "</a>", "</b >", "<?php x ?>", "<![CDATA[x]]>", "<!DOCTYPE html>", "<a\nb>",
    "&amp;", "&#35;", "&#x41;", "&copy;", "&unknown;", "&", "&&", "& ", "&#99999999;", "&;", "&a", "&#;", "&nbsp;",
    "\\*", "\\\\", "\\[", "\\]", "\\`", "\\<", "\\&", "\\😀", "\\a", "\\", "\\_", "\\~", "\\|", "\\#",
    "$x$", "$x+y$", "$a$b$", "$ x $", "$5 e $6", "costa 5$ oggi e 10$ domani", "$", "$$", "$$x$$", "\\$x\\$", "$x\\$", "$a\nb$",
    "{{k}}", "{{ k }}", "{{}}", "{{a b}}", "{{a-b_c}}", "{k}", "{{k}", "{{{k}}}",
    "[^1]", "[^a-b]", "[^1][^2]", "[^]", "[^ 1]", "[^1]:", "x[^1]y", "[^1](u)",
    "  \n", "\\\n", "   \n", " \n", "\t",
    "«a»", "¿*a*?", "¡_a_!", "“*a*”", "*a*。", "「*a*」", "*日本*語", "日*本*語", "𝒳*a*", "*a*𝒳",
];

const LINE_STARTS: &[&str] = &[
    "", "", "", "", "", "- ", "* ", "+ ", "1. ", "2) ", "10. ", "123456789. ", "1234567890. ", "0. ", "-", "*", "+", "1.", "- [ ] ", "- [x] ",
    "- [X] ", "* [ ] ", "1. [ ] ", "- [] ", "- [ ]x", "- [  ] ", "> ", ">", "> > ", "# ", "## ", "### ", "#### ", "##### ", "###### ", "####### ", "#",
    "#\t", "    ", "\t", "  ", "   ", " ", "     ", "\u{a0}", "    - ", "  - ", "   - ", "- - ", "> - ", "> 1. ", "- > ", "1. > ", "- # ", "```",
    "~~~", "````", "``` js", "```mermaid", "```mermaid ", "``` mermaid x", "```js title", "~~~~ ruby", "    ```", "  ```", "|", "| ", ":::", "::: layout-row",
    "::: layout-column", "::: layout-column {width=\"50%\"}", "$$", "> [!note]", "> [!NOTE] Titolo", "> [!tip]", "> [!foo]", "> [!warning] a *b*", "[^1]: ",
    "[^a]: ", "[r]: ", "[r]: http://a.b ", "<div>", "</div>", "<!--", "-->", "<pre>", "</pre>", "<table>", "<details>", "<p>", "<b>", "<hr>", "<?x", "<br>",
];

const SPECIAL_LINES: &[&str] = &[
    "---", "***", "___", "- - -", "* * *", "_ _ _", "--", "==", "===", "-", "=", "- ", "  ---", "    ---", "---  ", "***a", "-a", "--- a",
    "|a|b|", "|---|---|", "| a | b |", "| --- | :---: |", "|:-:|--:|", "a|b", "---|---", ":--|--:", "|", "||", "| a |", "|a|b|c|", "| \\| | x |",
    "a | b\n--|--\nc | d", "> a", ">a", "> ", ">", ">>", "> > a", "$$", "$$\nx\n$$", "$$\n\\frac{a}{b}\n$$", "$$x$$", ":::", "::: layout-row\na\n:::",
    "::: layout-row\n::: layout-column\na\n:::\n::: layout-column {width=\"30%\"}\nb\n:::\n:::", "::: layout-row\na", ":::\n:::", ":::  layout-row",
    "[^1]: nota", "[^1]: nota\n    continua", "[^1]: a\n[^2]: b", "[^x]: ", "[r]: http://a.b", "[r]: <http://a.b> \"t\"", "[r]: http://a.b 't'",
    "[r]: http://a.b (t)", "[R]: /u", "[r]:\n  /u\n  \"t\"", "[a b]: /u", "[a\\]b]: /u", "[]: /u", "[r]: <a b>",
    "> [!note]\n> a", "> [!note] T\n> a\n>\n> b", "> [!tip]\n> - a\n> - b", "> [!warning]\n> ```\n> c\n> ```", "> [!note]\n> > [!tip]\n> > x",
    "> [!info]", "> [!info]x", "> [!NOTE]", "> [!note]\n>", ">[!note]", "> [!note]\n\n> x", "> [!success] \n> a",
    "```", "```\n```", "```\ncode\n```", "```js\nlet a = 1;\n```", "~~~\na\n~~~", "````\n```\n````", "```\na", "``` a`b\nc\n```",
    "```mermaid\nA-->B\n```", "   ```\n   a\n    b\n   ```", "```  js  \nx\n```", "```&amp;\nx\n```", "```\\*\nx\n```", "```\n\n\n```",
    "    a", "    a\n\n    b", "\ta", " \ta", "    a\n  b", "    <b>", "\t- a",
    "<div>\na\n</div>", "<div>a</div>", "<div>\n\n*a*\n\n</div>", "<!-- a\nb -->", "<!-- a -->\nb", "<pre>\n*a*\n</pre>", "<script>\nx\n</script>",
    "<table><tr><td>a</td></tr></table>", "<table>\n<tr>\n<td>a</td>\n</tr>\n</table>", "<details><summary>s</summary>\nx\n</details>", "<p>a</p>", "<hr>",
    "<a href=\"x\">y</a>", "<img src=\"a\">", "<b>x</b>\ny", "<style>a{}</style>", "<textarea>\nx\n</textarea>", "<?php\nx\n?>", "<![CDATA[\nx\n]]>", "<!DOCTYPE html>",
    "- [ ] a\n- [x] b", "- [ ] a\n\n- [x] b", "- [ ]\n- [x]", "1. [ ] a\n2. [x] b", "- a\n- [ ] b", "- [ ] a\n  - [x] b", "- [ ] *a*\n- [x] [l](u)",
    "- a\n- b\n- c", "- a\n\n- b", "- a\n\n\n- b", "- a\n  b", "- a\n\n  b", "- a\n    b", "- a\n b", "-  a", "-   a", "-    a", "-     a", "-\ta", "- \ta",
    "1. a\n2. b", "1. a\n1. b", "3. a\n4. b", "0. a", "1) a\n2) b", "1. a\n   - b\n   - c", "- a\n  1. b\n  2. c", "- a\n   - b", "- a\n    - b", "- a\n  - b\n    - c\n      - d",
    "* a\n+ b\n- c", "- a\n* b", "1. a\n- b", "- a\n1. b", "-\n  a", "- \n  a", "-\n\n  a", "- a\n- \n- c", "- ```\n  c\n  ```", "- # h", "- > q", "- a\n  > q", "-     c",
    "- a\n\n      code", "1.  a\n\n    b", "10. a\n    b", "- a\n---", "- a\n***", "- - a", "1. 1. a", "- a\n    ```\n    x\n    ```", "- a\n\t- b", "-\ta\n\t-\tb",
    "- a\n  ```\n  x\n  ```\n- b", "- a\n<div>\n", "- a\n# h", "- a\n> q", "- a\n```\nx\n```", "- a\n|a|b|\n|-|-|", "- a\n  b\n- c\n\n\nd",
    "> a\nb", "> a\n\nb", "> a\n> b", "> - a\n> - b", "> # h\n> t", "> ```\n> c\n> ```", "> a\n---", "> a\n===", "> a\n> ===", "> > a\nb", "> a\n> > b\nc", "> - a\nb", "> 1. a\n> 2. b\nc",
    "# h", "#h", "# h #", "# h \\#", "# h#", "## h ##  ", "# *a*", "#", "# ", "# \\", "######## h", "# h\nt", "# h\n===", "h\n===", "h\n---", "h\n===\nt", "h\ni\n---", "h\n- a", "h\n    ---",
    "Foo\n===", "Foo\n= =", "Foo\n  ===", "Foo\n    ===", "Foo\n= \n", "\n===", "---\n===", "a\n---\nb", "a\n\n---\n\nb",
    "a  \nb", "a\\\nb", "a\nb", "a \nb", "a\n b", "a\n\n\n\nb", "a\n \nb", "a\n\t\nb", "a\n\u{a0}\nb", "a\r\nb", "a\rb", "a\r\n\r\nb", "a\u{2028}b", "a\u{85}b", "\u{feff}a", "a\u{b}b", "a\u{c}b", "a\0b",
    "---\ntitle: x\n---\n\ntesto", "---\na: b\n---", "---\n---", "---\na: b", "\n---\na: b\n---\n", "a\n---\nb: c\n---",
    "[a]\n\n[a]: /u", "[a]: /u\n[a]: /v\n\n[a]", "[a]: /u\nb", "a\n[r]: /u", "a\n\n[r]: /u\n\n[r]", "[r]: /u\n\n[r][]", "[^1]\n\n[^1]: a", "x[^1] y[^2]\n\n[^2]: b\n[^1]: a", "[^1]: a *b*\n[^1]: c",
    "a\n[^1]: n\nb", "[^1]:   n", "[^1]:n", "[^1]: n\n\n    p", "[^1]:\tn",
    "*a*\n\n**b**", "*\ta*", "* a", "** a**", "a**", "***", "****", "* * *\n- - -", "_a_\n_b_", "**a\nb**", "*a\n\nb*", "*a\n*b*", "**a *b* c**", "**a*b*c**", "*a**b**c*",
];

fn word(r: &mut Rng) -> String {
    match r.up_to(14) {
        0 => r.pick(EMOJI).to_owned(),
        1 => r.pick(INLINE).to_owned(),
        _ => r.pick(WORDS).to_owned(),
    }
}

/// A line of text: words, inline fragments and some emoji next to the emphasis.
fn text_line(r: &mut Rng) -> String {
    let mut s = String::new();
    for i in 0..(1 + r.up_to(7)) {
        if i > 0 {
            s.push_str(match r.up_to(12) {
                0 => "",
                1 => "  ",
                2 => "\t",
                _ => " ",
            });
        }
        s.push_str(&word(r));
    }
    s
}

fn newline(r: &mut Rng) -> &'static str {
    match r.up_to(40) {
        0 => "\r\n",
        1 => "\n\n",
        2 => "\n \n",
        3 => "\n\n\n",
        4 => "\n\t\n",
        5 => "\r",
        _ => "\n",
    }
}

/// A block: a line of text with a start, a fixed fragment, or lines of text of a list or a
/// blockquote.
fn block(r: &mut Rng) -> String {
    match r.up_to(10) {
        0..=2 => format!("{}{}", r.pick(LINE_STARTS), text_line(r)),
        3..=5 => r.pick(SPECIAL_LINES).to_owned(),
        6 => {
            // a list or a blockquote of several lines, with an indent
            let start = r.pick(LINE_STARTS);
            let mut s = String::new();
            for i in 0..(1 + r.up_to(4)) {
                if i > 0 {
                    s.push_str(newline(r));
                }
                let indent = r.pick(&["", "", "  ", "   ", "    ", "\t", " ", "      "]);
                s.push_str(&format!("{indent}{start}{}", text_line(r)));
            }
            s
        }
        7 => {
            // a paragraph of lines separated by newlines
            let mut s = String::new();
            for i in 0..(1 + r.up_to(4)) {
                if i > 0 {
                    s.push('\n');
                }
                s.push_str(&text_line(r));
            }
            s
        }
        8 => {
            // a block of special lines put one after the other
            let mut s = String::new();
            for i in 0..(2 + r.up_to(4)) {
                if i > 0 {
                    s.push('\n');
                }
                s.push_str(r.pick(SPECIAL_LINES));
            }
            s
        }
        _ => {
            // a table
            let columns = 1 + r.up_to(4);
            let line = |r: &mut Rng, n: usize| {
                let cells: Vec<String> = (0..n).map(|_| word(r)).collect();
                match r.up_to(4) {
                    0 => cells.join(" | "),
                    1 => format!("|{}|", cells.join("|")),
                    _ => format!("| {} |", cells.join(" | ")),
                }
            };
            let alignments = ["---", ":--", "--:", ":-:", "-", ":-", " --- ", "----"];
            let sep: Vec<&str> = (0..columns + r.up_to(2)).map(|_| r.pick(&alignments)).collect();
            let sep = match r.up_to(3) {
                0 => sep.join("|"),
                _ => format!("|{}|", sep.join("|")),
            };
            let mut s = line(r, columns);
            s.push('\n');
            s.push_str(&sep);
            for _ in 0..r.up_to(4) {
                s.push('\n');
                let n = columns + r.up_to(3) - r.up_to(2).min(columns.saturating_sub(1));
                s.push_str(&line(r, n));
            }
            s
        }
    }
}

/// Puts a prefix on every line (to nest in a blockquote or a list).
fn prefix_lines(block: &str, first: &str, rest: &str) -> String {
    block
        .split('\n')
        .enumerate()
        .map(|(i, line)| format!("{}{line}", if i == 0 { first } else { rest }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn nest(r: &mut Rng, b: String) -> String {
    match r.up_to(14) {
        0 => prefix_lines(&b, "> ", "> "),
        1 => prefix_lines(&b, "> ", ">"),
        2 => prefix_lines(&b, "> ", ""), // lazy continuation
        3 => prefix_lines(&b, "- ", "  "),
        4 => prefix_lines(&b, "1. ", "   "),
        5 => prefix_lines(&b, "- ", "    "),
        6 => prefix_lines(&b, "* ", " "),
        7 => prefix_lines(&b, "- [ ] ", "  "),
        8 => prefix_lines(&b, "> > ", "> > "),
        9 => prefix_lines(&b, "    ", "    "),
        10 => prefix_lines(&b, "> [!note]\n> ", "> "),
        11 => format!("::: layout-row\n::: layout-column\n{b}\n:::\n:::"),
        _ => b,
    }
}

/// A small fault: one special character more, or one less.
fn mangle(r: &mut Rng, mut s: String) -> String {
    for _ in 0..r.up_to(3) {
        let chars: Vec<char> = s.chars().collect();
        if chars.is_empty() {
            break;
        }
        let i = r.up_to(chars.len());
        let specials = ['*', '_', '`', '[', ']', '(', ')', '<', '>', '!', '\\', '|', '#', '-', ' ', '\n', '\t', '~', '=', '$', ':', '{', '}', '^', '&', '"', '\'', '+'];
        if r.one_in(2) {
            s = chars[..i].iter().collect::<String>() + &specials[r.up_to(specials.len())].to_string() + &chars[i..].iter().collect::<String>();
        } else {
            s = chars[..i].iter().collect::<String>() + &chars[i + 1..].iter().collect::<String>();
        }
    }
    s
}

/// A document: nested and mangled blocks, separated in various ways.
pub fn from_fragments(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0x51ED_27A5) ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    r.next_u64();
    let mut s = String::new();
    let count = 1 + r.up_to(10);
    for i in 0..count {
        if i > 0 {
            s.push_str(newline(&mut r));
            if r.one_in(5) {
                s.push_str(r.pick(&["\n", "\n\n", "  \n", "\t\n"]));
            }
        }
        let b = block(&mut r);
        let b = if r.one_in(3) { nest(&mut r, b) } else { b };
        let b = if r.one_in(8) { nest(&mut r, b) } else { b };
        let b = if r.one_in(4) { mangle(&mut r, b) } else { b };
        s.push_str(&b);
    }
    // A reference definition, for `[a][r]` and for the link mask in `inline`.
    if r.one_in(4) {
        if r.one_in(2) {
            let line = r.pick(&["*a [b*][r] c*", "**a [b**][r] c**", "_a [b_][r] c_", "~~a [b~~][r] c~~", "x [a][r] y [b][R]", "[r] e [r][] e ![r]"]);
            s = format!("{line}\n\n{s}");
        }
        s.push_str(r.pick(&["\n\n[r]: /u", "\n[r]: <u v> \"t\"", "\n\n[R]: http://a.b 'x'", "\n\n   [r]:\n   /u\n"]));
    }
    if r.one_in(6) {
        s.push('\n');
    }
    if r.one_in(30) {
        s = s.replace('\n', "\r\n");
    }
    s
}

/// Lines taken at random from a small vocabulary: it tests the order in which the tokenizers try
/// their rules.
pub fn from_lines(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0xB105_F00D) ^ index.wrapping_mul(0xD1B5_4A32_D192_ED03));
    r.next_u64();
    let lines = 1 + r.up_to(14);
    (0..lines)
        .map(|_| match r.up_to(5) {
            0 => r.pick(SPECIAL_LINES).to_owned(),
            1 => String::new(),
            _ => format!("{}{}", r.pick(LINE_STARTS), if r.one_in(3) { String::new() } else { text_line(&mut r) }),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Hand-written cases, one for each corner the port had to imitate (the seed does not matter:
/// `index` picks the case, and after the last one it starts over). They are frozen together with
/// the others.
pub const SPECIAL: &[&str] = &[
    "",
    "\n",
    "   \n\t\n",
    "a\r\nb\r\n\r\nc\rd",
    "# Titolo\n\ntesto *enfasi* e **forte** e `codice` e [link](http://a.b \"t\") e ![img](a.png)",
    "- a\n- b\n  - c\n    - d\n\n1. uno\n2. due\n\n10) dieci",
    "- [ ] da fare\n- [x] fatto\n- [X] fatto\n  - [ ] sotto\n\n- [] no\n- [ ]no",
    "- a\n\n  b\n- c\n\n\n- d",
    "> citazione\n> segue\n>\n> > annidata\n\npoi",
    "> [!note] Titolo *x*\n> corpo\n> - elenco\n\n> [!warning]\n> w\n\n> [!tip]",
    "> [!NOTE]\n> maiuscolo\n\n> [!unknown] u\n> x",
    "::: layout-row\n::: layout-column {width=\"30\"}\nsinistra\n:::\n::: layout-column\ndestra\n:::\n:::",
    "::: layout-row\n::: layout-column\nsenza chiusura",
    ":::\n::: layout-column\nx\n:::",
    "testo[^1] e [^nota-due] poi [^1] ancora\n\n[^1]: la prima\ncontinua\n\n[^nota-due]: la seconda\n\n[^x]: orfana",
    "[^1]: prima la definizione\n\npoi il riferimento[^1]",
    "formula $a^2+b^2$ e $$\nE=mc^2\n$$ e costa 5$ e 10$ e $x\\$ y$",
    "==evidenziato== e ^alto^ e ~basso~ e ~~barrato~~ e {{variabile}} e {{ v }} e {{}}",
    "```js\nlet a = 1;\n```\n\n```mermaid\ngraph TD; A-->B;\n```\n\n```Mermaid\nx\n```\n\n~~~\nvirgole\n~~~\n\n````\n```\n````",
    "    codice indentato\n\n\tcon tab\n\ntesto",
    "| a | b |\n|---|:-:|\n| 1 | 2 |\n| 3 |\n\n| solo |\n|-|\n\na | b\n- | -\n1 | 2",
    "| a \\| b | c |\n|:--|--:|\n| `x|y` | **z** |",
    "titolo\n===\n\nsotto\n---\n\n***\n\n- - -\n\n___",
    "<div>\nblocco *html*\n</div>\n\n<!-- commento -->\n\n<pre>\n  a\n</pre>\n\n<span>in linea</span> testo",
    "[ref]: http://a.b \"Titolo\"\n\n[ref] e [Ref] e [altro][ref] e [x][] e [nope]\n\n[x]: /u",
    "a  \nb\\\nc\n\nd  ",
    "\\* \\_ \\` \\\\ \\😀 \\a \\<b\\> &amp; &copy; &unknown; &#35; &#x41; & &&",
    "http://a.b/c_(d) e www.x.it e a@b.cc e <http://x.y> e <a@b.cc> e (https://a.b/c).",
    "😀*a*😀 e 𝒳_b_𝒳 e *日本*語 e «*a*» e 👨\u{200d}👩\u{200d}👧**x**",
    "snake_case_name e __init__ e *a_b* e _a*b_ e **a*b** e ***a***",
    "ſ K İ ǅ SS ß ﬁ",
    "[l](<a b>) [l](a(b)c) [l](a\\)b) [l](u 't') [l](u (t)) [l](<>) [l]() [l](javascript:x)",
    "![a](b \"c\") ![a][r] ![a] ![](u)\n\n[r]: u",
    "<script>x</script> <style>y</style> <textarea>z</textarea> <svg><path/></svg>",
    "* a\n+ b\n- c\n\n1. a\n1) b",
    "1. a\n   - b\n     1. c\n\n2. d",
    "- a\n\t- b\n\t\t- c",
    "> - a\n>   b\n> - c\n>\n> ```\n> x\n> ```",
    "- ```\n  x\n  ```\n- > q\n- # h\n- | a |\n  |---|\n  | 1 |",
    "*a\n\nb*  **c\nd**  _e\n\nf_",
    "`a\nb` ``c`d`` ` e `",
    "a\u{2028}b\u{a0}c d\u{3000}e\u{feff}f",
    ">>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>> x",
    "- a\n - b\n  - c\n   - d\n    - e",
    "<!-- img:{\"width\":50} -->![i](a.png)\n\n![i](a.png)<!-- img:{\"align\":\"left\"} -->",
    "---\ntitolo: x\n---\n\ntesto",
    "[r]: /u\n\n*a [b*][r] c*\n\n**a [b**][r] c**\n\n_a [b_][r] c_",
    "*a `b*` c*\n\n*a <b*> c*\n\n*a [b*](u) c*\n\n_a [b_](u) c_\n\n*a \\* c*\n\n~~a `b~~` c~~",
];

/// A hand-written case, picked by `index`.
pub fn special(index: u64) -> String {
    SPECIAL[usize::try_from(index).unwrap_or(0) % SPECIAL.len()].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seeds_give_same_documents() {
        for i in 0..200 {
            assert_eq!(from_fragments(3, i), from_fragments(3, i));
            assert_eq!(from_lines(3, i), from_lines(3, i));
            assert_eq!(from_write(3, i), from_write(3, i));
        }
    }

    #[test]
    fn documents_are_not_all_equal() {
        let v: std::collections::BTreeSet<String> = (0..200).map(|i| from_fragments(1, i)).collect();
        assert!(v.len() > 190);
    }
}
