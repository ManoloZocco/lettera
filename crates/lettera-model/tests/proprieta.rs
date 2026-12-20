//! Proprietà dell'andata e ritorno su alberi generati a caso.

#![allow(clippy::unwrap_used)]

use lettera_model::{a_json, da_json, Attrs, Mark, MarkType, Node, NodeType, Valore};
use proptest::collection::vec;
use proptest::prelude::*;

/// Un numero finito: interi (anche grandi), decimali e f64 qualsiasi.
fn numero() -> impl Strategy<Value = f64> {
    prop_oneof![
        (-1_000_000i64..1_000_000).prop_map(|n| n as f64),
        (-1_000_000i64..1_000_000, 0u32..8).prop_map(|(n, e)| n as f64 / 10f64.powi(e as i32)),
        any::<f64>().prop_filter("finito", |x| x.is_finite()),
    ]
}

/// Una mappa con chiavi tutte diverse, anche con caratteri strani.
fn mappa(valori: impl Strategy<Value = Valore>) -> impl Strategy<Value = Attrs> {
    vec((".{0,8}", valori), 0..5).prop_map(|voci| {
        let mut attrs = Attrs::new();
        for (k, v) in voci {
            attrs.insert(k, v);
        }
        attrs
    })
}

fn valore() -> impl Strategy<Value = Valore> {
    let foglia = prop_oneof![
        Just(Valore::Null),
        any::<bool>().prop_map(Valore::Bool),
        numero().prop_map(Valore::Numero),
        ".{0,12}".prop_map(Valore::Testo),
    ];
    foglia.prop_recursive(3, 16, 4, |dentro| {
        prop_oneof![
            vec(dentro.clone(), 0..4).prop_map(Valore::Lista),
            mappa(dentro).prop_map(Valore::Oggetto),
        ]
    })
}

fn tipo_nodo() -> impl Strategy<Value = NodeType> {
    prop_oneof![
        Just(NodeType::Doc),
        Just(NodeType::Paragraph),
        Just(NodeType::Text),
        Just(NodeType::Heading),
        Just(NodeType::Table),
        Just(NodeType::Image),
        "[a-zA-Z]{1,10}".prop_map(|s| NodeType::da_nome(&s)),
    ]
}

fn tipo_mark() -> impl Strategy<Value = MarkType> {
    prop_oneof![
        Just(MarkType::Bold),
        Just(MarkType::Link),
        Just(MarkType::Highlight),
        "[a-zA-Z]{1,10}".prop_map(|s| MarkType::da_nome(&s)),
    ]
}

fn mark() -> impl Strategy<Value = Mark> {
    (tipo_mark(), mappa(valore())).prop_map(|(kind, attrs)| Mark { kind, attrs })
}

fn nodo() -> impl Strategy<Value = Node> {
    let foglia = (
        tipo_nodo(),
        mappa(valore()),
        vec(mark(), 0..3),
        proptest::option::of(".{0,20}"),
    )
        .prop_map(|(kind, attrs, marks, text)| Node {
            kind,
            attrs,
            content: Vec::new(),
            marks,
            text,
        });
    foglia.prop_recursive(4, 64, 6, |dentro| {
        (
            tipo_nodo(),
            mappa(valore()),
            vec(dentro, 0..6),
            vec(mark(), 0..2),
            proptest::option::of(".{0,20}"),
        )
            .prop_map(|(kind, attrs, content, marks, text)| Node {
                kind,
                attrs,
                content,
                marks,
                text,
            })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn da_json_e_a_json_sono_inverse(albero in nodo()) {
        let testo = a_json(&albero);
        prop_assert_eq!(da_json(&testo), Ok(albero));
    }

    #[test]
    fn a_json_e_un_punto_fisso(albero in nodo()) {
        let testo = a_json(&albero);
        prop_assert_eq!(a_json(&da_json(&testo).unwrap()), testo);
    }

    #[test]
    fn il_testo_scritto_e_json_valido_con_le_stesse_chiavi(albero in nodo()) {
        // Un parser indipendente legge quello che scriviamo, e un oggetto ha sempre `type`.
        let letto: serde_json::Value = serde_json::from_str(&a_json(&albero)).unwrap();
        prop_assert_eq!(letto["type"].as_str(), Some(albero.kind.nome()));
    }
}
