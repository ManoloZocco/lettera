//! Casi piccoli e scelti a mano, con il Markdown atteso preso dal TypeScript di oggi (`htmlToMarkdown`
//! e `composeMarkdownFile`, lanciati con `bun run oracolo:md`), difetti compresi. Ogni funzione è un
//! comportamento che la matrice di parità (`specs/parity-matrix.toml`) nomina.

#![allow(clippy::unwrap_used)]

use lettera_formats::markdown::scrivi;
use lettera_model::da_json;

fn md(doc: &str) -> String {
    scrivi(&da_json(doc).unwrap(), None).unwrap()
}

#[test]
fn escape_inizio_riga() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"# titolo * _ ` [x] 1. a"}]}]}"##
        ),
        "\\# titolo \\* \\_ \\` \\[x\\] 1. a"
    );
}

#[test]
fn grassetto_con_spazi() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"text","text":" b ","marks":[{"type":"bold"}]},{"type":"text","text":" c"}]}]}"##
        ),
        "a **b** c"
    );
}

#[test]
fn marks_annidati() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"x","marks":[{"type":"bold"},{"type":"italic"},{"type":"strike"}]},{"type":"text","text":"y","marks":[{"type":"italic"}]},{"type":"text","text":"z","marks":[{"type":"bold"}]}]}]}"##
        ),
        "***~~x~~****y***z**"
    );
}

#[test]
fn codice_in_linea_spazi() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a  b\n c","marks":[{"type":"code"}]}]}]}"##
        ),
        "`a b c`"
    );
}

#[test]
fn link_con_titolo() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"v","marks":[{"type":"link","attrs":{"href":"https://a.b/c d","title":"t \"x\""}}]}]}]}"##
        ),
        "[v](<https://a.b/c d> \"t \\\"x\\\"\")"
    );
}

#[test]
fn link_javascript() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"v","marks":[{"type":"link","attrs":{"href":"javascript:alert(1)"}}]}]}]}"##
        ),
        "v"
    );
}

#[test]
fn codice_vuoto_sparisce() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"codeBlock","attrs":{"language":"js"}},{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}"##
        ),
        "a\n\nb"
    );
}

#[test]
fn recinto_nel_codice() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"codeBlock","content":[{"type":"text","text":"a\n```\nb"}]}]}"##
        ),
        "````\na\n```\nb\n````"
    );
}

#[test]
fn tabulazioni() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\tb"}]},{"type":"codeBlock","content":[{"type":"text","text":"\tx\ty"}]}]}"##
        ),
        "a\tb\n\n```\n\tx\ty\n```"
    );
}

#[test]
fn a_capo_forzato() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a"},{"type":"hardBreak"},{"type":"text","text":"b"}]}]}"##
        ),
        "a  \nb"
    );
}

#[test]
fn lista_numerata_da_5() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"orderedList","attrs":{"start":5},"content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]}]},{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}]}]}"##
        ),
        "5.  a\n    \n6.  b"
    );
}

#[test]
fn attivita() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"taskList","content":[{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"fatto"}]}]},{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"da fare"}]}]}]}]}"##
        ),
        "- [x] fatto\n- [ ] da fare"
    );
}

#[test]
fn immagini_attaccate() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"image","attrs":{"src":"a.png"}},{"type":"image","attrs":{"src":"b.png","alt":"B","title":"T"}}]}"##
        ),
        "![](a.png)![B](b.png \"T\")"
    );
}

#[test]
fn tabella_unita() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableHeader","attrs":{"colspan":2},"content":[{"type":"paragraph","content":[{"type":"text","text":"H"}]}]}]},{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"a|b"}]}]},{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"c"}]}]}]}]}]}"##
        ),
        "| H    |     |\n| ---- | --- |\n| a\\|b | c   |"
    );
}

#[test]
fn variabile_senza_chiave() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"variable"},{"type":"text","text":" b"},{"type":"variable","attrs":{"key":"nome"}}]}]}"##
        ),
        "a {{}} b{{nome}}"
    );
}

#[test]
fn nota_a_pie() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"t"},{"type":"footnoteRef","attrs":{"id":"fn-1","index":1}}]},{"type":"footnoteContent","attrs":{"id":"fn-1","index":1},"content":[{"type":"text","text":"nota ","marks":[{"type":"italic"}]},{"type":"text","text":"x"}]}]}"##
        ),
        "t[^1]\n\n[^1]: *nota* x"
    );
}

#[test]
fn formula() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"mathInline","content":[{"type":"text","text":"x^2"}]}]},{"type":"mathBlock","content":[{"type":"text","text":"\\frac{a}{b}"}]}]}"##
        ),
        "a $x^2$\n\n$$\n\\frac{a}{b}\n$$"
    );
}

#[test]
fn callout_e_colonne() {
    assert_eq!(
        md(r##"{"type":"doc","content":[{"type":"callout","attrs":{"type":"warning"},"content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]}]},{"type":"layoutRow","content":[{"type":"layoutColumn","attrs":{"width":"30%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"c1"}]}]},{"type":"layoutColumn","content":[{"type":"paragraph","content":[{"type":"text","text":"c2"}]}]}]}]}"##),
        "> [!warning]\n> a\n\n::: layout-row\n::: layout-column {width=\"30%\"}\nc1\n:::\n\n::: layout-column {width=\"50%\"}\nc2\n:::\n:::"
    );
}

#[test]
fn titolo_livello_fuori() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"heading","attrs":{"level":9},"content":[{"type":"text","text":"x"}]},{"type":"horizontalRule"}]}"##
        ),
        "# x\n\n---"
    );
}

#[test]
fn mermaid() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"mermaidDiagram","content":[{"type":"text","text":"graph TD\nA-->B"}]}]}"##
        ),
        "```mermaid\ngraph TD\nA-->B\n```"
    );
}

#[test]
fn citazione_annidata() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}]}]}"##
        ),
        "> a\n> \n> > b"
    );
}

#[test]
fn sottolineato_evidenziato() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"underline"}]},{"type":"text","text":"b","marks":[{"type":"highlight","attrs":{"color":"#ff0"}}]},{"type":"text","text":"c","marks":[{"type":"superscript"}]},{"type":"text","text":"d","marks":[{"type":"subscript"}]}]}]}"##
        ),
        "<u>a</u>==b==^c^~d~"
    );
}

#[test]
fn variabile_in_una_frase() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Ciao "},{"type":"variable","attrs":{"key":"nome"}},{"type":"text","text":", come stai?"}]}]}"##
        ),
        "Ciao {{nome}}, come stai?"
    );
}

#[test]
fn colonne_al_40_e_al_60() {
    assert_eq!(
        md(r##"{"type":"doc","content":[{"type":"layoutRow","content":[{"type":"layoutColumn","attrs":{"width":"40%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Col A"}]}]},{"type":"layoutColumn","attrs":{"width":"60%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Col B"}]}]}]}]}"##),
        "::: layout-row\n::: layout-column {width=\"40%\"}\nCol A\n:::\n\n::: layout-column {width=\"60%\"}\nCol B\n:::\n:::"
    );
}

#[test]
fn immagine_segnaposto() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"image","attrs":{"src":"","alt":"","placeholder":true,"phWidth":800,"phHeight":450}}]}"##
        ),
        "![]()<!-- img:{\"placeholder\":true,\"phWidth\":800,\"phHeight\":450} -->"
    );
}

#[test]
fn tab_tra_due_parole() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\tb"}]},{"type":"paragraph","content":[{"type":"text","text":"a\t\tb"}]}]}"##
        ),
        "a\tb\n\na\t\tb"
    );
}

#[test]
fn tab_a_inizio_riga() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"\trientro"}]}]}"##
        ),
        "&#9;rientro"
    );
}

#[test]
fn tab_a_fine_riga() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"fine\t"}]}]}"##
        ),
        "fine&#9;"
    );
}

#[test]
fn tab_accanto_a_uno_spazio() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a \tb"}]}]}"##
        ),
        "a &#9;b"
    );
}

#[test]
fn tab_in_una_voce_di_elenco() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"voce\ttre"}]}]}]}]}"##
        ),
        "-   voce&#9;tre"
    );
}

#[test]
fn tab_in_un_blocco_di_codice() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"codeBlock","content":[{"type":"text","text":"if x:\n\treturn"}]}]}"##
        ),
        "```\nif x:\n\treturn\n```"
    );
}

#[test]
fn tab_nel_codice_in_linea() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"usa "},{"type":"text","text":"a \tx","marks":[{"type":"code"}]}]}]}"##
        ),
        "usa `a \tx`"
    );
}

#[test]
fn formula_a_blocco_su_piu_righe() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"mathBlock","content":[{"type":"text","text":"\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}"}]}]}"##
        ),
        "$$\n\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}\n$$"
    );
}

#[test]
fn barra_verticale_in_una_cella() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"A"}]}]},{"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"B"}]}]}]},{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"uno | due"}]}]},{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"tre"}]}]}]}]}]}"##
        ),
        "| A          | B   |\n| ---------- | --- |\n| uno \\| due | tre |"
    );
}

#[test]
fn variabile_unico_contenuto_di_un_mark() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"In grassetto: "},{"type":"variable","attrs":{"key":"titolo"},"marks":[{"type":"bold"}]},{"type":"text","text":"."}]}]}"##
        ),
        "In grassetto: **{{titolo}}**."
    );
}

#[test]
fn attivita_annidate() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"taskList","content":[{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Principale"}]},{"type":"taskList","content":[{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"Figlia"}]},{"type":"taskList","content":[{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Nipote"}]}]}]}]}]}]},{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"Seconda"}]}]}]}]}"##
        ),
        "- [ ] Principale\n\n  - [x] Figlia\n\n    - [ ] Nipote\n- [x] Seconda"
    );
}

#[test]
fn callout_con_titolo_in_grassetto() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"callout","attrs":{"type":"tip"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Consiglio","marks":[{"type":"bold"}]}]},{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"uno"}]}]},{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"due"}]}]}]}]}]}"##
        ),
        "> [!tip]\n> **Consiglio**\n>\n> -   uno\n>     \n> -   due"
    );
}
