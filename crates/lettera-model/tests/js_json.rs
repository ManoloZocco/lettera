//! La scrittura dei numeri e delle stringhe è quella di `JSON.stringify`: i casi in
//! `tests/dati/js-json.json` li ha scritti Bun (`scripts/modello/fixture-json.ts`).

#![allow(clippy::unwrap_used)]

use lettera_model::{a_json, da_json, Errore, Valore};

fn fixture() -> serde_json::Value {
    let testo = include_str!("dati/js-json.json");
    serde_json::from_str(testo).unwrap()
}

fn voci(fixture: &serde_json::Value, sezione: &str, a: &str, b: &str) -> Vec<(String, String)> {
    fixture[sezione]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v[a].as_str().unwrap().to_owned(),
                v[b].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn i_numeri_si_scrivono_come_javascript() {
    let casi = voci(&fixture(), "numeri", "ingresso", "atteso");
    assert!(casi.len() > 3000);
    for (ingresso, atteso) in &casi {
        let doc = da_json(&format!(r#"{{"type":"x","attrs":{{"n":{ingresso}}}}}"#)).unwrap();
        let scritto = a_json(&doc);
        let riga = format!("    \"n\": {atteso}\n");
        assert!(
            scritto.contains(&riga),
            "ingresso {ingresso}: atteso {atteso}, scritto {}",
            scritto.lines().nth(3).unwrap_or("")
        );
        // E quello che JavaScript scrive si rilegge identico: il ritorno non cambia niente.
        assert_eq!(
            a_json(&da_json(&scritto).unwrap()),
            scritto,
            "ingresso {ingresso}"
        );
    }
}

#[test]
fn le_stringhe_si_scrivono_come_javascript() {
    let casi = voci(&fixture(), "stringhe", "testo", "atteso");
    assert!(casi.len() > 130);
    for (testo, atteso) in &casi {
        let json = format!("{{\n  \"type\": \"text\",\n  \"text\": {atteso}\n}}");
        let nodo = da_json(&json).unwrap();
        assert_eq!(
            nodo.text.as_deref(),
            Some(testo.as_str()),
            "lettura di {atteso}"
        );
        assert_eq!(a_json(&nodo), json, "scrittura di {testo:?}");
    }
}

#[test]
fn numeri_fuori_scala() {
    let scrivi = |n: f64| {
        let mut doc = da_json(r#"{"type":"x"}"#).unwrap();
        doc.attrs.insert("n", Valore::Numero(n));
        a_json(&doc)
    };
    assert!(scrivi(-0.0).contains("\"n\": 0\n"));
    assert!(scrivi(1.0).contains("\"n\": 1\n"));
    assert!(scrivi(1e21).contains("\"n\": 1e+21\n"));
    assert!(scrivi(1e-7).contains("\"n\": 1e-7\n"));
    // Come JSON.stringify: i valori non finiti diventano null.
    assert!(scrivi(f64::NAN).contains("\"n\": null\n"));
    assert!(scrivi(f64::INFINITY).contains("\"n\": null\n"));
}

#[test]
fn una_meta_di_coppia_surrogata_e_un_errore() {
    // JavaScript la scrive come \ud83d: una String di Rust non può contenerla.
    let errore = da_json(r#"{"type":"text","text":"\ud83d"}"#).unwrap_err();
    assert!(matches!(errore, Errore::Json { riga: 1, .. }), "{errore}");
    // La coppia intera, scritta come escape, è l'emoji.
    let nodo = da_json(r#"{"type":"text","text":"\ud83d\ude00"}"#).unwrap();
    assert_eq!(nodo.text.as_deref(), Some("😀"));
}
