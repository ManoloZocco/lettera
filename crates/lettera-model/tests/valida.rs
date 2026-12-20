//! `da_json` e `valida` davanti a JSON e alberi sbagliati.

#![allow(clippy::unwrap_used)]

use lettera_model::{
    da_json, valida, Attrs, Errore, Mark, MarkType, Motivo, Node, NodeType, Valore,
};

fn invalido(nodo: &Node) -> (String, Motivo) {
    match valida(nodo) {
        Err(Errore::Invalido { percorso, motivo }) => (percorso, motivo),
        altro => panic!("atteso un documento non valido, trovato {altro:?}"),
    }
}

fn con_figli(kind: NodeType, figli: Vec<Node>) -> Node {
    Node {
        content: figli,
        ..Node::nuovo(kind)
    }
}

fn paragrafo(testo: &str) -> Node {
    con_figli(NodeType::Paragraph, vec![Node::testo(testo)])
}

fn con_mark(mut nodo: Node, marks: &[MarkType]) -> Node {
    nodo.marks = marks.iter().cloned().map(Mark::nuovo).collect();
    nodo
}

#[test]
fn un_documento_semplice_e_valido() {
    let doc = con_figli(NodeType::Doc, vec![paragrafo("Ciao")]);
    assert_eq!(valida(&doc), Ok(()));
}

#[test]
fn il_documento_vuoto_non_e_valido() {
    // `doc` vuole almeno un blocco (`block+`), come in ProseMirror.
    let (percorso, motivo) = invalido(&Node::nuovo(NodeType::Doc));
    assert_eq!(percorso, "");
    assert_eq!(
        motivo,
        Motivo::ContenutoIncompleto {
            espressione: "block+".into()
        }
    );
}

#[test]
fn un_tipo_sconosciuto_si_legge_ma_non_si_valida() {
    let doc = da_json(r#"{"type":"doc","content":[{"type":"sezione"}]}"#).unwrap();
    assert_eq!(doc.content[0].kind, NodeType::Altro("sezione".into()));
    let (percorso, motivo) = invalido(&doc);
    assert_eq!(percorso, "/content/0");
    assert_eq!(motivo, Motivo::TipoNodoSconosciuto("sezione".into()));
}

#[test]
fn figli_che_non_possono_stare_li() {
    let doc = con_figli(
        NodeType::Doc,
        vec![con_figli(NodeType::BulletList, vec![paragrafo("x")])],
    );
    let (percorso, motivo) = invalido(&doc);
    assert_eq!(percorso, "/content/0");
    assert_eq!(
        motivo,
        Motivo::FiglioNonAmmesso {
            indice: 0,
            tipo: "paragraph".into()
        }
    );
}

#[test]
fn un_elemento_di_elenco_comincia_con_un_paragrafo() {
    let titolo = con_figli(NodeType::Heading, vec![Node::testo("T")]);
    let voce = con_figli(NodeType::ListItem, vec![titolo]);
    let doc = con_figli(
        NodeType::Doc,
        vec![con_figli(NodeType::BulletList, vec![voce])],
    );
    let (percorso, motivo) = invalido(&doc);
    assert_eq!(percorso, "/content/0/content/0");
    assert_eq!(
        motivo,
        Motivo::FiglioNonAmmesso {
            indice: 0,
            tipo: "heading".into()
        }
    );
}

#[test]
fn una_tabella_senza_righe_e_incompleta() {
    let doc = con_figli(NodeType::Doc, vec![Node::nuovo(NodeType::Table)]);
    let (percorso, motivo) = invalido(&doc);
    assert_eq!(percorso, "/content/0");
    assert_eq!(
        motivo,
        Motivo::ContenutoIncompleto {
            espressione: "tableRow+".into()
        }
    );
}

#[test]
fn testo_vuoto_o_fuori_posto() {
    let vuoto = con_figli(
        NodeType::Doc,
        vec![con_figli(NodeType::Paragraph, vec![Node::testo("")])],
    );
    assert_eq!(
        invalido(&vuoto),
        ("/content/0/content/0".into(), Motivo::TestoVuoto)
    );

    let mut senza_testo = Node::nuovo(NodeType::Text);
    senza_testo.text = None;
    let doc = con_figli(
        NodeType::Doc,
        vec![con_figli(NodeType::Paragraph, vec![senza_testo])],
    );
    assert_eq!(invalido(&doc).1, Motivo::TestoNonCoerente);

    let mut con_testo = Node::nuovo(NodeType::Paragraph);
    con_testo.text = Some("x".into());
    let doc = con_figli(NodeType::Doc, vec![con_testo]);
    assert_eq!(invalido(&doc).1, Motivo::TestoNonCoerente);
}

#[test]
fn attributi_sconosciuti() {
    let mut p = paragrafo("x");
    p.attrs.insert("colore", Valore::Null);
    let doc = con_figli(NodeType::Doc, vec![p]);
    assert_eq!(
        invalido(&doc).1,
        Motivo::AttributoSconosciuto {
            su: "paragraph".into(),
            attributo: "colore".into()
        }
    );
}

#[test]
fn un_attributo_assente_va_bene() {
    // Nessun default inventato: un attributo che manca resta assente, e ProseMirror lo riempie.
    let mut p = con_figli(NodeType::Paragraph, vec![Node::testo("x")]);
    p.attrs = Attrs::new();
    assert_eq!(valida(&con_figli(NodeType::Doc, vec![p])), Ok(()));
}

#[test]
fn mark_ammessi_incompatibili_e_nell_ordine() {
    let in_paragrafo = |marks: &[MarkType]| {
        let t = con_mark(Node::testo("x"), marks);
        con_figli(NodeType::Doc, vec![con_figli(NodeType::Paragraph, vec![t])])
    };
    // L'ordine dello schema: link, highlight, textStyle, bold, code, italic, ...
    assert_eq!(
        valida(&in_paragrafo(&[
            MarkType::Link,
            MarkType::Bold,
            MarkType::Italic
        ])),
        Ok(())
    );

    assert_eq!(
        invalido(&in_paragrafo(&[MarkType::Italic, MarkType::Bold])).1,
        Motivo::MarkFuoriOrdine("italic".into(), "bold".into())
    );
    assert_eq!(
        invalido(&in_paragrafo(&[MarkType::Bold, MarkType::Bold])).1,
        Motivo::MarkIncompatibili("bold".into(), "bold".into())
    );
    // Il codice esclude gli altri mark di formattazione.
    assert_eq!(
        invalido(&in_paragrafo(&[MarkType::Bold, MarkType::Code])).1,
        Motivo::MarkIncompatibili("bold".into(), "code".into())
    );
    assert_eq!(
        invalido(&in_paragrafo(&[MarkType::Altro("sfondo".into())])).1,
        Motivo::TipoMarkSconosciuto("sfondo".into())
    );
}

#[test]
fn i_mark_stanno_solo_dove_il_genitore_li_ammette() {
    // In un blocco di codice non ci sono mark.
    let codice = con_figli(
        NodeType::CodeBlock,
        vec![con_mark(Node::testo("x = 1"), &[MarkType::Bold])],
    );
    let doc = con_figli(NodeType::Doc, vec![codice]);
    let (percorso, motivo) = invalido(&doc);
    assert_eq!(percorso, "/content/0/content/0");
    assert_eq!(motivo, Motivo::MarkNonAmmesso("bold".into()));

    // E non ci sono su un blocco dentro un altro blocco.
    let citazione = con_figli(
        NodeType::Blockquote,
        vec![con_mark(paragrafo("x"), &[MarkType::Bold])],
    );
    let doc = con_figli(NodeType::Doc, vec![citazione]);
    assert_eq!(invalido(&doc).1, Motivo::MarkNonAmmesso("bold".into()));
}

#[test]
fn json_sbagliato() {
    let errore = |testo: &str| match da_json(testo) {
        Err(Errore::Json { messaggio, .. }) => messaggio,
        altro => panic!("atteso un errore di JSON per {testo:?}, trovato {altro:?}"),
    };
    assert!(errore("").contains("EOF"));
    assert!(errore("[]").contains("un nodo"));
    assert!(errore(r#"{"attrs":{}}"#).contains("type"));
    assert!(errore(r#"{"type":"doc","extra":1}"#).contains("extra"));
    assert!(errore(r#"{"type":"doc","type":"doc"}"#).contains("type"));
    assert!(errore(r#"{"type":"doc","attrs":{"a":1,"a":2}}"#).contains("duplicata"));
    assert!(errore(r#"{"type":"doc"} x"#).contains("trailing"));
    assert!(errore(r#"{"type":"doc","content":[{"type":1}]}"#).contains("string"));
}

#[test]
fn il_json_non_canonico_si_porta_alla_forma_canonica() {
    // `attrs` e `content` vuoti, o un numero scritto «1.0», non sopravvivono: JSON.stringify
    // non li scriverebbe.
    let doc = da_json(r#"{"type":"doc","attrs":{},"content":[],"marks":[]}"#).unwrap();
    assert_eq!(lettera_model::a_json(&doc), "{\n  \"type\": \"doc\"\n}");
}

#[test]
fn gli_errori_si_leggono() {
    let doc = con_figli(
        NodeType::Doc,
        vec![con_figli(NodeType::BulletList, vec![paragrafo("x")])],
    );
    let messaggio = valida(&doc).unwrap_err().to_string();
    assert_eq!(
        messaggio,
        "documento non valido in /content/0: il figlio 0 («paragraph») non può stare qui"
    );
}

#[test]
fn l_ordine_delle_chiavi_degli_attributi_sopravvive() {
    let testo = r#"{"type":"x","attrs":{"z":1,"a":2,"m":{"y":true,"b":[null,"s"]}}}"#;
    let doc = da_json(testo).unwrap();
    let chiavi: Vec<&str> = doc.attrs.chiavi().collect();
    assert_eq!(chiavi, ["z", "a", "m"]);
    let scritto = lettera_model::a_json(&doc);
    let posizioni: Vec<usize> = ["\"z\"", "\"a\"", "\"m\"", "\"y\"", "\"b\""]
        .iter()
        .map(|k| scritto.find(k).unwrap())
        .collect();
    assert!(posizioni.windows(2).all(|w| w[0] < w[1]), "{scritto}");
}
