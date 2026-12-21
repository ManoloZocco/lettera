//! Un generatore di documenti casuali, validi per lo schema, per l'oracolo della scrittura del
//! Markdown (`bin/oracolo_md.rs`). Con lo stesso seme dà gli stessi documenti.
//!
//! Copre tutti i nodi dello schema (tranne `footnoteRenumber`, che non ha un `renderHTML`), tutti i
//! mark e le loro combinazioni ammesse, e un testo «cattivo»: caratteri che Markdown o turndown
//! trattano in modo speciale, spazi di ogni tipo, tabulazioni, a capo, emoji, HTML, vuoti.

use lettera_model::{valida, Mark, MarkType, Node, NodeType, Valore};

/// SplitMix64: piccolo, veloce, e lo stesso su ogni macchina.
pub struct Rng(u64);

impl Rng {
    pub fn nuovo(seme: u64) -> Self {
        Rng(seme)
    }
    pub fn prossimo(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Un numero in `0..n`.
    pub fn fino_a(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.prossimo() % n as u64) as usize
        }
    }
    /// Vero una volta su `n`.
    pub fn una_su(&mut self, n: usize) -> bool {
        self.fino_a(n) == 0
    }
    pub fn scegli<T: Copy>(&mut self, voci: &[T]) -> T {
        voci[self.fino_a(voci.len())]
    }
}

const PAROLE: &[&str] = &[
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

/// Frammenti che Markdown, turndown o il parser HTML trattano in modo speciale.
const SPECIALI: &[&str] = &[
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

/// Spazi e simili.
const SPAZI: &[&str] = &[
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

/// Un pezzo di testo cattivo.
pub fn testo_cattivo(r: &mut Rng, lunghezza: usize) -> String {
    let mut s = String::new();
    let pezzi = 1 + r.fino_a(lunghezza.max(1));
    for _ in 0..pezzi {
        match r.fino_a(12) {
            0..=4 => s.push_str(r.scegli(PAROLE)),
            5 | 6 => s.push_str(r.scegli(SPECIALI)),
            7 | 8 => s.push_str(r.scegli(SPAZI)),
            9 => s.push_str(r.scegli(EMOJI)),
            10 => s.push(' '),
            _ => {
                let c = char::from_u32(0x20 + r.fino_a(0x5f) as u32).unwrap_or('x');
                s.push(c);
            }
        }
        if r.una_su(3) {
            s.push(' ');
        }
    }
    s
}

/// Un testo che non può essere vuoto (un nodo `text` non lo ammette).
fn testo_pieno(r: &mut Rng, lunghezza: usize) -> String {
    let s = testo_cattivo(r, lunghezza);
    if s.is_empty() {
        "x".to_owned()
    } else {
        s
    }
}

fn t(s: &str) -> Valore {
    Valore::Testo(s.to_owned())
}

fn n(x: f64) -> Valore {
    Valore::Numero(x)
}

/// Un nodo con tutti gli attributi ai default e poi quelli dati.
fn nodo(kind: NodeType, impostati: Vec<(&str, Valore)>, content: Vec<Node>) -> Node {
    let mut nodo = Node::nuovo(kind);
    for (k, v) in impostati {
        nodo.attrs.insert(k, v);
    }
    nodo.content = content;
    nodo
}

fn testo_con_mark(testo: String, marks: Vec<Mark>) -> Node {
    let mut nodo = Node::testo(testo);
    nodo.marks = marks;
    nodo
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

const TITOLI: &[&str] = &[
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
    let mut m = Mark::nuovo(MarkType::Link);
    let href = if r.una_su(12) {
        Valore::Null
    } else {
        t(r.scegli(HREF))
    };
    m.attrs.insert("href", href);
    if r.una_su(3) {
        let titolo = if r.una_su(4) {
            Valore::Null
        } else {
            t(r.scegli(TITOLI))
        };
        m.attrs.insert("title", titolo);
    }
    m
}

fn mark_di_tipo(r: &mut Rng, tipo: &MarkType) -> Mark {
    match tipo {
        MarkType::Link => mark_link(r),
        MarkType::Highlight => {
            let mut m = Mark::nuovo(MarkType::Highlight);
            match r.fino_a(4) {
                0 => m.attrs.insert("color", t("")),
                1 => m.attrs.insert("color", t("#ffeb3b")),
                _ => None,
            };
            m
        }
        MarkType::TextStyle => {
            let mut m = Mark::nuovo(MarkType::TextStyle);
            if r.una_su(2) {
                m.attrs.insert("color", t("#ff0000"));
            }
            m
        }
        altro => Mark::nuovo(altro.clone()),
    }
}

/// Un insieme di mark ammessi insieme, nell'ordine dello schema.
fn marks_a_caso(r: &mut Rng) -> Vec<Mark> {
    let def = lettera_model::schema().marks();
    let probabilita = [0usize, 0, 2, 3, 4, 5][r.fino_a(6)];
    let mut scelti: Vec<usize> = Vec::new();
    for (i, d) in def.iter().enumerate() {
        if probabilita == 0 || !r.una_su(probabilita) {
            continue;
        }
        let compatibile = scelti.iter().all(|&j| {
            let altro = &def[j];
            !d.esclude.contains(&altro.tipo) && !altro.esclude.contains(&d.tipo)
        });
        if compatibile {
            scelti.push(i);
        }
    }
    scelti
        .into_iter()
        .map(|i| mark_di_tipo(r, &def[i].tipo))
        .collect()
}

fn indice_nota(r: &mut Rng) -> Valore {
    match r.fino_a(10) {
        0 => n(0.0),
        1 => n(-1.0),
        2 => n(10.0),
        3 => n(1.5),
        4 => n(1e21),
        _ => n((1 + r.fino_a(4)) as f64),
    }
}

fn chiave_variabile(r: &mut Rng) -> Valore {
    match r.fino_a(10) {
        0 => Valore::Null,
        1 => t(""),
        2 => t("a b"),
        3 => t("a\"b"),
        4 => t("a>b"),
        5 => t("a&b"),
        6 => t(" x "),
        7 => t("{{x}}"),
        8 => t("a\tb"),
        _ => t(r.scegli(&["autore", "titolo", "k", "data"])),
    }
}

/// Il contenuto in linea di un paragrafo, un titolo o una nota.
fn inline(r: &mut Rng, profondita_testo: usize) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    let pezzi = [0usize, 1, 1, 2, 3, 4, 6][r.fino_a(7)];
    for _ in 0..pezzi {
        let marks_su_atomo = |r: &mut Rng| {
            if r.una_su(6) {
                marks_a_caso(r)
            } else {
                Vec::new()
            }
        };
        let nuovo = match r.fino_a(20) {
            0 => {
                let mut x = Node::nuovo(NodeType::HardBreak);
                x.marks = marks_su_atomo(r);
                x
            }
            1 => {
                let mut x = nodo(NodeType::MathInline, vec![], Vec::new());
                if !r.una_su(5) {
                    x.content.push(Node::testo(testo_pieno(r, 3)));
                }
                x
            }
            2 => {
                let mut x = nodo(
                    NodeType::FootnoteRef,
                    vec![("id", t("fn-a")), ("index", indice_nota(r))],
                    Vec::new(),
                );
                x.marks = marks_su_atomo(r);
                x
            }
            3 | 4 => {
                let mut x = nodo(
                    NodeType::Variable,
                    vec![("key", chiave_variabile(r))],
                    Vec::new(),
                );
                x.marks = marks_su_atomo(r);
                x
            }
            _ => testo_con_mark(testo_pieno(r, profondita_testo), marks_a_caso(r)),
        };
        // L'editor fonde i testi vicini con gli stessi mark.
        if let (Some(ultimo), true) = (v.last_mut(), nuovo.kind == NodeType::Text) {
            if ultimo.kind == NodeType::Text && ultimo.marks == nuovo.marks {
                if let (Some(a), Some(b)) = (ultimo.text.as_mut(), nuovo.text.as_ref()) {
                    a.push_str(b);
                }
                continue;
            }
        }
        v.push(nuovo);
    }
    v
}

fn allineamento(r: &mut Rng) -> Valore {
    match r.fino_a(8) {
        0 => t("center"),
        1 => t("right"),
        2 => t(""),
        _ => Valore::Null,
    }
}

fn paragrafo(r: &mut Rng) -> Node {
    nodo(
        NodeType::Paragraph,
        vec![("textAlign", allineamento(r))],
        inline(r, 5),
    )
}

/// Il testo di un blocco di codice, di una formula o di un diagramma: a righe, a volte con
/// recinti di apici a inizio riga.
fn testo_multiriga(r: &mut Rng) -> Vec<Node> {
    let righe = r.fino_a(5);
    let mut s = String::new();
    for i in 0..righe {
        if i > 0 {
            s.push('\n');
        }
        match r.fino_a(8) {
            0 => s.push_str(r.scegli(&["```", "````", "``` js", "`````x", " ```", "``"])),
            1 => s.push_str(r.scegli(&["", " ", "\t"])),
            _ => s.push_str(&testo_cattivo(r, 3)),
        }
    }
    if r.una_su(4) {
        s.push('\n');
    }
    if r.una_su(6) {
        s.insert(0, '\n');
    }
    if s.is_empty() {
        Vec::new()
    } else {
        vec![Node::testo(s)]
    }
}

fn titolo_immagine(r: &mut Rng) -> Valore {
    match r.fino_a(5) {
        0 => t(""),
        1 => t("titolo \"x\""),
        2 => Valore::Null,
        _ => t(&testo_pieno(r, 2)),
    }
}

fn immagine(r: &mut Rng) -> Node {
    let src = match r.fino_a(8) {
        0 => Valore::Null,
        1 => t(""),
        2 => t("data:image/png;base64,AAAA"),
        3 => t("localfile://localhost/x/a b.png"),
        4 => t("https://x.org/a(b).png"),
        _ => t("img/a.png"),
    };
    let mut x = nodo(NodeType::Image, vec![("src", src)], Vec::new());
    if r.una_su(2) {
        x.attrs.insert(
            "alt",
            if r.una_su(5) {
                t("")
            } else {
                t(&testo_cattivo(r, 3))
            },
        );
    }
    x.attrs.insert("title", titolo_immagine(r));
    if r.una_su(2) {
        x.attrs.insert(
            "relativeSrc",
            if r.una_su(6) {
                t("")
            } else {
                t(r.scegli(&["a.png", "img/b c.png", "x(y).png", "../z.png"]))
            },
        );
    }
    if r.una_su(3) {
        x.attrs.insert(
            "width",
            n(r.scegli(&[50.0, 0.0, 12.5, 100.0, 150.0, 1e21, 0.0000001])),
        );
    }
    if r.una_su(4) {
        x.attrs
            .insert("widthPreset", t(r.scegli(&["wide", "full", ""])));
    }
    if r.una_su(3) {
        x.attrs.insert(
            "caption",
            t(r.scegli(&[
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
    if r.una_su(4) {
        x.attrs.insert("placeholder", Valore::Bool(true));
        if r.una_su(2) {
            x.attrs.insert("phWidth", n(r.scegli(&[400.0, 0.0, 33.5])));
        }
        if r.una_su(2) {
            x.attrs.insert("phHeight", n(r.scegli(&[200.0, 0.0])));
        }
    }
    x
}

fn lista_di_voci(r: &mut Rng, profondita: usize, tipo_voce: NodeType, checked: bool) -> Vec<Node> {
    let voci = 1 + r.fino_a(3);
    (0..voci)
        .map(|_| {
            let mut figli = vec![paragrafo(r)];
            if r.una_su(3) {
                let quanti = 1 + r.fino_a(2);
                figli.extend(blocchi(r, profondita + 1, quanti));
            }
            let impostati = if checked {
                vec![("checked", Valore::Bool(r.una_su(2)))]
            } else {
                vec![]
            };
            nodo(tipo_voce.clone(), impostati, figli)
        })
        .collect()
}

fn cella(r: &mut Rng, profondita: usize, intestazione: bool) -> Node {
    let mut figli = vec![paragrafo(r)];
    if r.una_su(6) {
        figli.extend(blocchi(r, profondita + 1, 1));
    }
    let kind = if intestazione {
        NodeType::TableHeader
    } else {
        NodeType::TableCell
    };
    let mut c = nodo(kind, vec![], figli);
    if r.una_su(6) {
        c.attrs.insert("colspan", n(2.0));
    }
    c
}

fn tabella(r: &mut Rng, profondita: usize) -> Node {
    let righe = 1 + r.fino_a(4);
    let colonne = 1 + r.fino_a(4);
    let con_intestazione = r.una_su(2);
    let mut v = Vec::new();
    for i in 0..righe {
        let celle: Vec<Node> = (0..(if r.una_su(8) {
            r.fino_a(colonne + 1)
        } else {
            colonne
        }))
            .map(|j| {
                let th = (con_intestazione && i == 0)
                    || r.una_su(15)
                    || (i == 0 && j == 0 && r.una_su(10));
                cella(r, profondita, th)
            })
            .collect();
        v.push(nodo(NodeType::TableRow, vec![], celle));
    }
    nodo(NodeType::Table, vec![], v)
}

fn blocco(r: &mut Rng, profondita: usize) -> Node {
    let profondo = profondita >= 3;
    let scelta = if profondo { r.fino_a(6) } else { r.fino_a(40) };
    match scelta {
        0..=5 => paragrafo(r),
        6..=8 => {
            let livello = match r.fino_a(14) {
                0 => 0.0,
                1 => 7.0,
                _ => (1 + r.fino_a(6)) as f64,
            };
            nodo(
                NodeType::Heading,
                vec![("textAlign", allineamento(r)), ("level", n(livello))],
                inline(r, 4),
            )
        }
        9 | 10 => {
            let quanti = 1 + r.fino_a(3);
            nodo(
                NodeType::Blockquote,
                vec![],
                blocchi(r, profondita + 1, quanti),
            )
        }
        11 | 12 => nodo(
            NodeType::BulletList,
            vec![],
            lista_di_voci(r, profondita, NodeType::ListItem, false),
        ),
        13 | 14 => {
            let start = match r.fino_a(6) {
                0 => n(5.0),
                1 => n(0.0),
                2 => n(-2.0),
                3 => n(2.5),
                _ => n(1.0),
            };
            nodo(
                NodeType::OrderedList,
                vec![("start", start)],
                lista_di_voci(r, profondita, NodeType::ListItem, false),
            )
        }
        15 | 16 => nodo(
            NodeType::TaskList,
            vec![],
            lista_di_voci(r, profondita, NodeType::TaskItem, true),
        ),
        17 | 18 => {
            let lingua = match r.fino_a(6) {
                0 => t(""),
                1 => t("a b"),
                2 => t("language-x"),
                3 => t("c++"),
                4 => Valore::Null,
                _ => t(r.scegli(&["js", "rust", "python", "mermaid"])),
            };
            nodo(
                NodeType::CodeBlock,
                vec![("language", lingua)],
                testo_multiriga(r),
            )
        }
        19 => nodo(NodeType::HorizontalRule, vec![], Vec::new()),
        20 | 21 => immagine(r),
        22 | 23 => tabella(r, profondita),
        24 | 25 => nodo(NodeType::MathBlock, vec![], testo_multiriga(r)),
        26 => nodo(NodeType::MermaidDiagram, vec![], testo_multiriga(r)),
        27..=29 => {
            let tipo = match r.fino_a(12) {
                0 => t(""),
                1 => Valore::Null,
                2 => t("strano"),
                _ => t(r.scegli(&[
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
                let quanti = 1 + r.fino_a(2);
                nodo(
                    NodeType::Callout,
                    vec![("type", tipo)],
                    blocchi(r, profondita + 1, quanti),
                )
            }
        }
        30 | 31 => nodo(
            NodeType::FootnoteContent,
            vec![("id", t("fn-a")), ("index", indice_nota(r))],
            inline(r, 4),
        ),
        32..=34 => {
            let colonne = 1 + r.fino_a(3);
            let figli = (0..colonne).map(|_| colonna(r, profondita)).collect();
            nodo(NodeType::LayoutRow, vec![], figli)
        }
        35 => colonna(r, profondita),
        _ => paragrafo(r),
    }
}

fn colonna(r: &mut Rng, profondita: usize) -> Node {
    let larghezza = match r.fino_a(8) {
        0 => t(""),
        1 => Valore::Null,
        2 => t("a\"b"),
        _ => t(r.scegli(&["50%", "30%", "70%"])),
    };
    let quanti = 1 + r.fino_a(2);
    nodo(
        NodeType::LayoutColumn,
        vec![("width", larghezza)],
        blocchi(r, profondita + 1, quanti),
    )
}

fn blocchi(r: &mut Rng, profondita: usize, quanti: usize) -> Vec<Node> {
    (0..quanti.max(1)).map(|_| blocco(r, profondita)).collect()
}

/// Il frontmatter di un documento: quasi sempre nessuno.
fn frontmatter(r: &mut Rng) -> Option<String> {
    match r.fino_a(30) {
        0 => Some("---\ntitle: x\n---".to_owned()),
        1 => Some(String::new()),
        _ => None,
    }
}

/// Un documento valido per lo schema, e il suo frontmatter, dal seme e dal numero d'ordine.
pub fn documento(seme: u64, indice: u64) -> (Node, Option<String>) {
    let mut r = Rng::nuovo(seme ^ indice.wrapping_mul(0xA24B_AED4_963E_E407));
    r.prossimo();
    let quanti = 1 + r.fino_a(5);
    let doc = nodo(NodeType::Doc, vec![], blocchi(&mut r, 0, quanti));
    debug_assert!(
        valida(&doc).is_ok(),
        "documento non valido: {:?}",
        valida(&doc)
    );
    let fm = frontmatter(&mut r);
    (doc, fm)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn i_documenti_sono_validi_e_non_cambiano_con_lo_stesso_seme() {
        for i in 0..2000 {
            let (a, fa) = documento(7, i);
            let (b, fb) = documento(7, i);
            assert_eq!(a, b);
            assert_eq!(fa, fb);
            assert!(
                valida(&a).is_ok(),
                "documento {i} non valido: {:?}",
                valida(&a)
            );
        }
    }

    #[test]
    fn i_documenti_toccano_tutti_i_nodi_e_tutti_i_mark() {
        use std::collections::BTreeSet;
        fn raccogli(n: &Node, nodi: &mut BTreeSet<String>, marks: &mut BTreeSet<String>) {
            nodi.insert(format!("{:?}", n.kind));
            for m in &n.marks {
                marks.insert(format!("{:?}", m.kind));
            }
            for f in &n.content {
                raccogli(f, nodi, marks);
            }
        }
        let (mut nodi, mut marks) = (BTreeSet::new(), BTreeSet::new());
        for i in 0..2000 {
            raccogli(&documento(1, i).0, &mut nodi, &mut marks);
        }
        let schema = lettera_model::schema();
        let attesi_nodi = schema
            .nodi()
            .iter()
            .filter(|d| format!("{:?}", d.tipo) != "FootnoteRenumber")
            .count();
        assert_eq!(nodi.len(), attesi_nodi, "nodi: {nodi:?}");
        assert_eq!(marks.len(), schema.marks().len(), "mark: {marks:?}");
    }
}
