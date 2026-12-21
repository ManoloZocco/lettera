//! Due generatori di Markdown per l'oracolo della lettura (`bin/oracolo_leggi.rs`). Con lo stesso
//! seme danno gli stessi documenti.
//!
//! - [`da_scrivi`]: il Markdown che scrive `markdown::scrivi` sui documenti di `genera_md`, cioè
//!   quello che l'app rilegge dopo un salvataggio;
//! - [`da_frammenti`]: il Markdown come lo scrive una persona o un altro editor: combina
//!   frammenti di ogni costrutto (elenchi storti, tabelle attaccate, HTML grezzo, CRLF,
//!   tabulazioni, emoji, enfasi annidate, note, `:::`, callout dentro callout), li annida in
//!   citazioni ed elenchi, e a volte li storpia con un carattere in più o in meno. Il secondo
//!   trova più difetti: va tenuto ricco.
//!
//! Non coprono: la lingua parlata (testo lungo e regolare, per questo c'è il romanzo del golden),
//! gli annidamenti oltre qualche livello (il limite di profondità ha un test suo), il testo
//! con mezzi surrogati (un `&str` non può averli), l'HTML grezzo sofisticato (attributi con
//! virgolette strane, `<svg>`) oltre ai pochi casi elencati.

use crate::genera_md::{documento, Rng};

/// Il Markdown di un documento di `genera_md`, senza frontmatter.
pub fn da_scrivi(seme: u64, indice: u64) -> String {
    let (doc, _) = documento(seme, indice);
    lettera_formats::markdown::scrivi(&doc, None).unwrap_or_default()
}

const PAROLE: &[&str] = &[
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

const INIZI_RIGA: &[&str] = &[
    "", "", "", "", "", "- ", "* ", "+ ", "1. ", "2) ", "10. ", "123456789. ", "1234567890. ", "0. ", "-", "*", "+", "1.", "- [ ] ", "- [x] ",
    "- [X] ", "* [ ] ", "1. [ ] ", "- [] ", "- [ ]x", "- [  ] ", "> ", ">", "> > ", "# ", "## ", "### ", "#### ", "##### ", "###### ", "####### ", "#",
    "#\t", "    ", "\t", "  ", "   ", " ", "     ", "\u{a0}", "    - ", "  - ", "   - ", "- - ", "> - ", "> 1. ", "- > ", "1. > ", "- # ", "```",
    "~~~", "````", "``` js", "```mermaid", "```mermaid ", "``` mermaid x", "```js title", "~~~~ ruby", "    ```", "  ```", "|", "| ", ":::", "::: layout-row",
    "::: layout-column", "::: layout-column {width=\"50%\"}", "$$", "> [!note]", "> [!NOTE] Titolo", "> [!tip]", "> [!foo]", "> [!warning] a *b*", "[^1]: ",
    "[^a]: ", "[r]: ", "[r]: http://a.b ", "<div>", "</div>", "<!--", "-->", "<pre>", "</pre>", "<table>", "<details>", "<p>", "<b>", "<hr>", "<?x", "<br>",
];

const RIGHE_SPECIALI: &[&str] = &[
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

fn parola(r: &mut Rng) -> String {
    match r.fino_a(14) {
        0 => r.scegli(EMOJI).to_owned(),
        1 => r.scegli(INLINE).to_owned(),
        _ => r.scegli(PAROLE).to_owned(),
    }
}

/// Una riga di testo: parole, inline e qualche emoji accanto alle enfasi.
fn riga_di_testo(r: &mut Rng) -> String {
    let mut s = String::new();
    for i in 0..(1 + r.fino_a(7)) {
        if i > 0 {
            s.push_str(match r.fino_a(12) {
                0 => "",
                1 => "  ",
                2 => "\t",
                _ => " ",
            });
        }
        s.push_str(&parola(r));
    }
    s
}

fn a_capo(r: &mut Rng) -> &'static str {
    match r.fino_a(40) {
        0 => "\r\n",
        1 => "\n\n",
        2 => "\n \n",
        3 => "\n\n\n",
        4 => "\n\t\n",
        5 => "\r",
        _ => "\n",
    }
}

/// Un blocco: una riga di testo con un inizio, un frammento fisso, o righe di testo di un
/// elenco o di una citazione.
fn blocco(r: &mut Rng) -> String {
    match r.fino_a(10) {
        0..=2 => format!("{}{}", r.scegli(INIZI_RIGA), riga_di_testo(r)),
        3..=5 => r.scegli(RIGHE_SPECIALI).to_owned(),
        6 => {
            // un elenco o una citazione di più righe, con un rientro
            let inizio = r.scegli(INIZI_RIGA);
            let mut s = String::new();
            for i in 0..(1 + r.fino_a(4)) {
                if i > 0 {
                    s.push_str(a_capo(r));
                }
                let rientro = r.scegli(&["", "", "  ", "   ", "    ", "\t", " ", "      "]);
                s.push_str(&format!("{rientro}{inizio}{}", riga_di_testo(r)));
            }
            s
        }
        7 => {
            // un paragrafo di righe a capo
            let mut s = String::new();
            for i in 0..(1 + r.fino_a(4)) {
                if i > 0 {
                    s.push('\n');
                }
                s.push_str(&riga_di_testo(r));
            }
            s
        }
        8 => {
            // un blocco di righe speciali messe una dopo l'altra
            let mut s = String::new();
            for i in 0..(2 + r.fino_a(4)) {
                if i > 0 {
                    s.push('\n');
                }
                s.push_str(r.scegli(RIGHE_SPECIALI));
            }
            s
        }
        _ => {
            // una tabella
            let colonne = 1 + r.fino_a(4);
            let riga = |r: &mut Rng, n: usize| {
                let celle: Vec<String> = (0..n).map(|_| parola(r)).collect();
                match r.fino_a(4) {
                    0 => celle.join(" | "),
                    1 => format!("|{}|", celle.join("|")),
                    _ => format!("| {} |", celle.join(" | ")),
                }
            };
            let allineamenti = ["---", ":--", "--:", ":-:", "-", ":-", " --- ", "----"];
            let sep: Vec<&str> = (0..colonne + r.fino_a(2)).map(|_| r.scegli(&allineamenti)).collect();
            let sep = match r.fino_a(3) {
                0 => sep.join("|"),
                _ => format!("|{}|", sep.join("|")),
            };
            let mut s = riga(r, colonne);
            s.push('\n');
            s.push_str(&sep);
            for _ in 0..r.fino_a(4) {
                s.push('\n');
                let n = colonne + r.fino_a(3) - r.fino_a(2).min(colonne.saturating_sub(1));
                s.push_str(&riga(r, n));
            }
            s
        }
    }
}

/// Mette un prefisso a ogni riga (annidare in una citazione o in un elenco).
fn prefissa(blocco: &str, primo: &str, altri: &str) -> String {
    blocco
        .split('\n')
        .enumerate()
        .map(|(i, riga)| format!("{}{riga}", if i == 0 { primo } else { altri }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn annida(r: &mut Rng, b: String) -> String {
    match r.fino_a(14) {
        0 => prefissa(&b, "> ", "> "),
        1 => prefissa(&b, "> ", ">"),
        2 => prefissa(&b, "> ", ""), // continuazione pigra
        3 => prefissa(&b, "- ", "  "),
        4 => prefissa(&b, "1. ", "   "),
        5 => prefissa(&b, "- ", "    "),
        6 => prefissa(&b, "* ", " "),
        7 => prefissa(&b, "- [ ] ", "  "),
        8 => prefissa(&b, "> > ", "> > "),
        9 => prefissa(&b, "    ", "    "),
        10 => prefissa(&b, "> [!note]\n> ", "> "),
        11 => format!("::: layout-row\n::: layout-column\n{b}\n:::\n:::"),
        _ => b,
    }
}

/// Un piccolo guasto: un carattere speciale in più, o uno in meno.
fn storpia(r: &mut Rng, mut s: String) -> String {
    for _ in 0..r.fino_a(3) {
        let caratteri: Vec<char> = s.chars().collect();
        if caratteri.is_empty() {
            break;
        }
        let i = r.fino_a(caratteri.len());
        let speciali = ['*', '_', '`', '[', ']', '(', ')', '<', '>', '!', '\\', '|', '#', '-', ' ', '\n', '\t', '~', '=', '$', ':', '{', '}', '^', '&', '"', '\'', '+'];
        if r.una_su(2) {
            s = caratteri[..i].iter().collect::<String>() + &speciali[r.fino_a(speciali.len())].to_string() + &caratteri[i..].iter().collect::<String>();
        } else {
            s = caratteri[..i].iter().collect::<String>() + &caratteri[i + 1..].iter().collect::<String>();
        }
    }
    s
}

/// Un documento: blocchi annidati e storpiati, separati in vari modi.
pub fn da_frammenti(seme: u64, indice: u64) -> String {
    let mut r = Rng::nuovo(seme.wrapping_add(0x51ED_27A5) ^ indice.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    r.prossimo();
    let mut s = String::new();
    let quanti = 1 + r.fino_a(10);
    for i in 0..quanti {
        if i > 0 {
            s.push_str(a_capo(&mut r));
            if r.una_su(5) {
                s.push_str(r.scegli(&["\n", "\n\n", "  \n", "\t\n"]));
            }
        }
        let b = blocco(&mut r);
        let b = if r.una_su(3) { annida(&mut r, b) } else { b };
        let b = if r.una_su(8) { annida(&mut r, b) } else { b };
        let b = if r.una_su(4) { storpia(&mut r, b) } else { b };
        s.push_str(&b);
    }
    // Una definizione di riferimento, per `[a][r]` e per la maschera dei collegamenti in `inline`.
    if r.una_su(4) {
        if r.una_su(2) {
            let riga = r.scegli(&["*a [b*][r] c*", "**a [b**][r] c**", "_a [b_][r] c_", "~~a [b~~][r] c~~", "x [a][r] y [b][R]", "[r] e [r][] e ![r]"]);
            s = format!("{riga}\n\n{s}");
        }
        s.push_str(r.scegli(&["\n\n[r]: /u", "\n[r]: <u v> \"t\"", "\n\n[R]: http://a.b 'x'", "\n\n   [r]:\n   /u\n"]));
    }
    if r.una_su(6) {
        s.push('\n');
    }
    if r.una_su(30) {
        s = s.replace('\n', "\r\n");
    }
    s
}

/// Righe prese a caso da un piccolo vocabolario: mette alla prova l'ordine di prova dei tokenizer.
pub fn da_righe(seme: u64, indice: u64) -> String {
    let mut r = Rng::nuovo(seme.wrapping_add(0xB105_F00D) ^ indice.wrapping_mul(0xD1B5_4A32_D192_ED03));
    r.prossimo();
    let righe = 1 + r.fino_a(14);
    (0..righe)
        .map(|_| match r.fino_a(5) {
            0 => r.scegli(RIGHE_SPECIALI).to_owned(),
            1 => String::new(),
            _ => format!("{}{}", r.scegli(INIZI_RIGA), if r.una_su(3) { String::new() } else { riga_di_testo(&mut r) }),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Casi scritti a mano, uno per ogni angolo che il porting ha dovuto imitare (il seme non conta:
/// `indice` sceglie il caso, e oltre l'ultimo si ricomincia). Si congelano insieme agli altri.
pub const SPECIALI: &[&str] = &[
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

/// Un caso scritto a mano, scelto da `indice`.
pub fn da_speciali(indice: u64) -> String {
    SPECIALI[usize::try_from(indice).unwrap_or(0) % SPECIALI.len()].to_owned()
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn gli_stessi_semi_danno_gli_stessi_documenti() {
        for i in 0..200 {
            assert_eq!(da_frammenti(3, i), da_frammenti(3, i));
            assert_eq!(da_righe(3, i), da_righe(3, i));
            assert_eq!(da_scrivi(3, i), da_scrivi(3, i));
        }
    }

    #[test]
    fn i_documenti_non_sono_tutti_uguali() {
        let v: std::collections::BTreeSet<String> = (0..200).map(|i| da_frammenti(1, i)).collect();
        assert!(v.len() > 190);
    }
}
