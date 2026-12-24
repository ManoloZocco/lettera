//! What a text from another program becomes, with the cases of the app's own tests.
#![allow(clippy::unwrap_used)]

use lettera_doc::commands::{insert_plain_text, paste};
use lettera_doc::{Editor, Fragment, Mark, Node, Selection, Slice, State};
use lettera_model::{Attrs, MarkType, NodeType, Value};

fn node(kind: NodeType, content: Vec<Node>) -> Node {
    let def = lettera_doc::node_def(&kind).unwrap();
    Node::new(def, None, Fragment::from_nodes(content), Vec::new())
}

fn text(text: &str) -> Node {
    Node::new_text(text, Vec::new()).unwrap()
}

fn marked(content: &str, kind: MarkType, href: Option<&str>) -> Node {
    let mut attrs = Attrs::default();
    if let Some(href) = href {
        attrs.insert("href", Value::String(href.into()));
    }
    let mark = Mark::new(&kind, &attrs).unwrap();
    Node::new_text(content, vec![mark]).unwrap()
}

fn paragraph(content: Vec<Node>) -> Node {
    node(NodeType::Paragraph, content)
}

fn editor(content: Vec<Node>) -> Editor {
    Editor::new(State::new(node(NodeType::Doc, content)))
}

/// The document in short: `p(...)`, with the marks before the text.
fn short(node: &Node) -> String {
    if let Some(text) = node.text() {
        let mark = node.marks().first().map(|m| match m.attrs().get("href") {
            Some(Value::String(href)) => format!("{href}|"),
            _ => format!("{:?}|", m.kind()),
        });
        return mark.unwrap_or_default() + text;
    }
    let content: Vec<_> = node.content().iter().map(short).collect();
    let content = content.join("+");
    match node.kind() {
        NodeType::Doc => content,
        NodeType::Paragraph => format!("p({content})"),
        kind => format!("{kind:?}({content})"),
    }
}

fn pasted(editor: &mut Editor, slice: &Slice) -> String {
    editor.run(0, |tr| paste(tr, slice, true)).unwrap();
    let doc = editor.state().doc();
    lettera_model::validate(&doc.to_model()).unwrap();
    short(doc)
}

fn slice(content: Vec<Node>) -> Slice {
    Slice {
        content: Fragment::from_nodes(content),
        open_start: 1,
        open_end: 1,
    }
}

/// Pastes a line in an empty document.
fn line(source: &str) -> String {
    let mut editor = editor(vec![paragraph(vec![])]);
    pasted(&mut editor, &slice(vec![paragraph(vec![text(source)])]))
}

#[test]
fn formulas() {
    for (source, expected) in [
        (
            "riferimento a $CO_2$ nel testo",
            "p(riferimento a +MathInline(CO_2)+ nel testo)",
        ),
        (
            "Costa 5$ oggi e 10$ domani.",
            "p(Costa 5$ oggi e 10$ domani.)",
        ),
        (
            "suolo (\\Delta C_{CONV}) qui",
            "p(suolo +MathInline((\\Delta C_{CONV}))+ qui)",
        ),
        (
            "prima E = mc^2 dopo",
            "p(prima )+MathBlock(E = mc^2)+p( dopo)",
        ),
        ("a $$x$$ b", "p(a )+MathBlock(x)+p( b)"),
        ("E = mc^2", "MathBlock(E = mc^2)+p()"),
        (
            "$a$ e poi E = AD \\times FE",
            "p(MathInline(a)+ e poi )+MathBlock(E = AD \\times FE)+p()",
        ),
        (
            "apri nome_file_lungo.txt e IMG_2023.jpg",
            "p(apri nome_file_lungo.txt e IMG_2023.jpg)",
        ),
    ] {
        assert_eq!(line(source), expected, "{source}");
    }
}

#[test]
fn a_formula_in_the_middle_of_a_paragraph_and_in_a_list() {
    let mut e = editor(vec![paragraph(vec![text("unodue")])]);
    e.select(Selection::cursor(4)).unwrap();
    let equation = slice(vec![paragraph(vec![text("E = mc^2")])]);
    assert_eq!(
        pasted(&mut e, &equation),
        "p(uno)+MathBlock(E = mc^2)+p(due)"
    );

    let item = node(NodeType::ListItem, vec![paragraph(vec![text("E = mc^2")])]);
    let list = Slice::closed(node(NodeType::BulletList, vec![item]));
    let mut e = editor(vec![paragraph(vec![])]);
    assert_eq!(
        pasted(&mut e, &list),
        "BulletList(ListItem(p(MathInline(E = mc^2))))+p()"
    );
}

#[test]
fn marks_and_addresses() {
    for (source, expected) in [
        (
            "un **gras** e `a_x` e _cor_",
            "p(un +Bold|gras+ e +Code|a_x+ e +Italic|cor)",
        ),
        (
            "__a__ ~~b~~ ==c== *d* 2*3*4",
            "p(Bold|a+ +Strike|b+ +Highlight|c+ +Italic|d+ 2*3*4)",
        ),
        (
            "vedi www.a.it/b_c ora",
            "p(vedi +http://www.a.it/b_c|www.a.it/b_c+ ora)",
        ),
        (
            "da 1.2.3.4 o localhost o file://a",
            "p(da 1.2.3.4 o localhost o file://a)",
        ),
    ] {
        assert_eq!(line(source), expected, "{source}");
    }
}

#[test]
fn what_has_a_format_keeps_it() {
    let mut e = editor(vec![paragraph(vec![])]);
    let page = "https://esempio.it/pagina?x=1";
    let content = vec![
        text("vai su "),
        marked("esempio.it", MarkType::Link, Some(page)),
        text(" o "),
        marked("a_x", MarkType::Code, None),
        text(" o b_y"),
    ];
    assert_eq!(
        pasted(&mut e, &slice(vec![paragraph(content)])),
        format!("p(vai su +{page}|esempio.it+ o +Code|a_x+ o +MathInline(b_y))")
    );
}

#[test]
fn an_address_on_the_selected_text_is_its_link() {
    let mut e = editor(vec![paragraph(vec![text("leggi qui")])]);
    e.select(Selection::Text {
        anchor: 7,
        head: 10,
    })
    .unwrap();
    let address = slice(vec![paragraph(vec![text("https://a.it/b")])]);
    assert_eq!(pasted(&mut e, &address), "p(leggi +https://a.it/b|qui)");
}

#[test]
fn addresses_become_links_while_writing() {
    let write = |texts: &[&str]| {
        let mut e = editor(vec![paragraph(vec![])]);
        for text in texts {
            e.type_text(text, 0).unwrap();
        }
        short(e.state().doc())
    };
    assert_eq!(write(&["a.it"]), "p(a.it)");
    assert_eq!(write(&["(a.it)", " "]), "p((+http://a.it|a.it+) )");
    assert_eq!(
        write(&["me@a.it", " ", "b"]),
        "p(mailto:me@a.it|me@a.it+ b)"
    );
    assert_eq!(write(&["file://a", " "]), "p(file://a )");

    let mut e = editor(vec![paragraph(vec![])]);
    e.type_text("a.it", 0).unwrap();
    e.press(lettera_doc::Key::Enter, 0).unwrap();
    assert_eq!(short(e.state().doc()), "p(http://a.it|a.it)+p()");
    e.undo(0).unwrap();
    assert_eq!(short(e.state().doc()), "p()");
    e.run(0, |tr| insert_plain_text(tr, "b.it c")).unwrap();
    assert_eq!(short(e.state().doc()), "p(b.it c)");
}

#[test]
fn a_whole_document_from_a_chat() {
    let source = r"Il calcolo delle emissioni (E) si basa sul prodotto tra il dato di attività e il fattore di emissione: E = AD \times FE

Metriche del Riscaldamento Globale: GWP e Lifetime

Per confrontare gas serra diversi, si utilizza il Global Warming Potential (GWP), calcolato in base al forzante radiativo (a_x) e al tempo di permanenza del gas in atmosfera (x(t)). L'evoluzione dei valori IPCC (fino all'AR6 del 2021) per un orizzonte temporale di 100 anni (GWP100) è essenziale per la conversione in CO2 equivalente (CO_{2}e):

Modellizzazione della decomposizione anaerobica in discarica tramite il modello di decadimento di primo ordine (IPCC Waste Model): DDOC_m = DDOC_m(0) \cdot e^{-kt} Il 2019 Refinement ha aggiornato i parametri per la frazione di carbonio organico degradabile (DOC_f).

Assorbimento Forestale (Metodo Gain-Loss): \Delta C_B = \Delta C_G - \Delta C_L Dove \Delta C_G (Guadagno) considera l'incremento di biomassa (G_{total}, I_v, BCEF_I, R, CF) e \Delta C_L (Perdita) considera incendi, tagli e disturbi.

Suoli e Land Use Change: Emissioni di N2O da fertilizzazione e variazioni di stock di carbonio dovute alla conversione del suolo (\Delta C_{CONVERSION}).";
    let lines = source.lines().filter(|line| !line.is_empty());
    let mut e = editor(vec![paragraph(vec![])]);
    let lines = lines.map(|line| paragraph(vec![text(line)])).collect();
    let result = pasted(&mut e, &slice(lines));
    let equations: Vec<_> = result.split("MathBlock(").skip(1).collect();
    let starts = [
        r"E = AD \times FE)",
        r"DDOC_m = DDOC_m(0) \cdot e^{-kt})",
        r"\Delta C_B = \Delta C_G - \Delta C_L)",
    ];
    assert_eq!(equations.len(), starts.len(), "{result}");
    for (equation, start) in equations.iter().zip(starts) {
        assert!(equation.starts_with(start), "{equation}");
    }
    assert!(result.contains("MathInline((CO_{2}e))"));
    assert!(result.contains(r"MathInline((\Delta C_{CONVERSION}).)"));
}
