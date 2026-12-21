//! Da e verso il JSON di TipTap (`editor.getJSON()`).

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, Visitor};

use crate::errore::Errore;
use crate::tipi::{Mark, MarkType, Node, NodeType};
use crate::valore::{Attrs, Valore};

/// Legge il JSON di un nodo (di solito il documento intero, `{"type": "doc", ...}`).
///
/// L'ordine delle chiavi degli attributi si conserva. Non controlla lo schema: un tipo
/// sconosciuto diventa `NodeType::Altro` e si legge lo stesso (vedi [`valida`](crate::valida)).
/// Per non perdere niente, una chiave del nodo fuori da `type`, `attrs`, `content`, `marks` e
/// `text` è un errore, come una chiave ripetuta.
///
/// Si ferma a 128 livelli di annidamento del JSON, come `serde_json`: un documento vero ne usa
/// meno di 40. Una stringa con una metà di coppia surrogata (`"\ud800"`) non si può rappresentare
/// in Rust ed è un errore.
pub fn da_json(testo: &str) -> Result<Node, Errore> {
    serde_json::from_str(testo).map_err(|e| Errore::Json {
        messaggio: e.to_string(),
        riga: e.line(),
        colonna: e.column(),
    })
}

/// Scrive un nodo come `JSON.stringify(nodo, null, 2)`, byte per byte: due spazi di rientro,
/// le chiavi del nodo nell'ordine `type`, `attrs`, `content`, `marks`, `text`, `attrs`,
/// `content` e `marks` omessi se vuoti, numeri e stringhe come li scrive JavaScript. Non
/// aggiunge l'a capo finale (`doc.json` ha `+ "\n"`).
///
/// `da_json` seguito da `a_json` restituisce il testo di partenza se questo è già nella forma
/// di `JSON.stringify` (quello di TipTap lo è sempre). Altrimenti lo porta a quella forma: un
/// `"attrs": {}` o un `"content": []` esplicito spariscono, `1.0` diventa `1`.
pub fn a_json(nodo: &Node) -> String {
    let mut uscita = String::new();
    scrivi_nodo(&mut uscita, nodo, 0);
    uscita
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(VisitorNodo)
    }
}

impl<'de> Deserialize<'de> for Mark {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(VisitorMark)
    }
}

/// Mette un campo se non c'è già, altrimenti segnala la ripetizione.
fn una_volta<T, E: serde::de::Error>(
    campo: &mut Option<T>,
    nome: &'static str,
    valore: T,
) -> Result<(), E> {
    if campo.replace(valore).is_some() {
        return Err(E::duplicate_field(nome));
    }
    Ok(())
}

struct VisitorNodo;

const CAMPI_NODO: &[&str] = &["type", "attrs", "content", "marks", "text"];

impl<'de> Visitor<'de> for VisitorNodo {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("un nodo: un oggetto con almeno «type»")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        let (mut kind, mut attrs, mut content, mut marks, mut text) =
            (None, None, None, None, None);
        while let Some(chiave) = map.next_key::<String>()? {
            match chiave.as_str() {
                "type" => una_volta(
                    &mut kind,
                    "type",
                    NodeType::da_nome(&map.next_value::<String>()?),
                )?,
                "attrs" => una_volta(&mut attrs, "attrs", map.next_value::<Attrs>()?)?,
                "content" => una_volta(&mut content, "content", map.next_value::<Vec<Node>>()?)?,
                "marks" => una_volta(&mut marks, "marks", map.next_value::<Vec<Mark>>()?)?,
                "text" => una_volta(&mut text, "text", map.next_value::<String>()?)?,
                altro => return Err(A::Error::unknown_field(altro, CAMPI_NODO)),
            }
        }
        Ok(Node {
            kind: kind.ok_or_else(|| A::Error::missing_field("type"))?,
            attrs: attrs.unwrap_or_default(),
            content: content.unwrap_or_default(),
            marks: marks.unwrap_or_default(),
            text,
        })
    }
}

struct VisitorMark;

const CAMPI_MARK: &[&str] = &["type", "attrs"];

impl<'de> Visitor<'de> for VisitorMark {
    type Value = Mark;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("un mark: un oggetto con almeno «type»")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Mark, A::Error> {
        let (mut kind, mut attrs) = (None, None);
        while let Some(chiave) = map.next_key::<String>()? {
            match chiave.as_str() {
                "type" => una_volta(
                    &mut kind,
                    "type",
                    MarkType::da_nome(&map.next_value::<String>()?),
                )?,
                "attrs" => una_volta(&mut attrs, "attrs", map.next_value::<Attrs>()?)?,
                altro => return Err(A::Error::unknown_field(altro, CAMPI_MARK)),
            }
        }
        Ok(Mark {
            kind: kind.ok_or_else(|| A::Error::missing_field("type"))?,
            attrs: attrs.unwrap_or_default(),
        })
    }
}

// --- Scrittura, nella forma di JSON.stringify(x, null, 2) ---

fn rientro(uscita: &mut String, livello: usize) {
    for _ in 0..livello {
        uscita.push_str("  ");
    }
}

fn scrivi_nodo(uscita: &mut String, nodo: &Node, livello: usize) {
    uscita.push_str("{\n");
    let dentro = livello + 1;
    rientro(uscita, dentro);
    uscita.push_str("\"type\": ");
    scrivi_stringa(uscita, nodo.kind.nome());
    if !nodo.attrs.is_empty() {
        uscita.push_str(",\n");
        rientro(uscita, dentro);
        uscita.push_str("\"attrs\": ");
        scrivi_attrs(uscita, &nodo.attrs, dentro);
    }
    if !nodo.content.is_empty() {
        uscita.push_str(",\n");
        rientro(uscita, dentro);
        uscita.push_str("\"content\": [\n");
        for (i, figlio) in nodo.content.iter().enumerate() {
            if i > 0 {
                uscita.push_str(",\n");
            }
            rientro(uscita, dentro + 1);
            scrivi_nodo(uscita, figlio, dentro + 1);
        }
        uscita.push('\n');
        rientro(uscita, dentro);
        uscita.push(']');
    }
    if !nodo.marks.is_empty() {
        uscita.push_str(",\n");
        rientro(uscita, dentro);
        uscita.push_str("\"marks\": [\n");
        for (i, mark) in nodo.marks.iter().enumerate() {
            if i > 0 {
                uscita.push_str(",\n");
            }
            rientro(uscita, dentro + 1);
            uscita.push_str("{\n");
            rientro(uscita, dentro + 2);
            uscita.push_str("\"type\": ");
            scrivi_stringa(uscita, mark.kind.nome());
            if !mark.attrs.is_empty() {
                uscita.push_str(",\n");
                rientro(uscita, dentro + 2);
                uscita.push_str("\"attrs\": ");
                scrivi_attrs(uscita, &mark.attrs, dentro + 2);
            }
            uscita.push('\n');
            rientro(uscita, dentro + 1);
            uscita.push('}');
        }
        uscita.push('\n');
        rientro(uscita, dentro);
        uscita.push(']');
    }
    if let Some(testo) = &nodo.text {
        uscita.push_str(",\n");
        rientro(uscita, dentro);
        uscita.push_str("\"text\": ");
        scrivi_stringa(uscita, testo);
    }
    uscita.push('\n');
    rientro(uscita, livello);
    uscita.push('}');
}

fn scrivi_attrs(uscita: &mut String, attrs: &Attrs, livello: usize) {
    if attrs.is_empty() {
        uscita.push_str("{}");
        return;
    }
    uscita.push_str("{\n");
    for (i, (chiave, valore)) in attrs.iter().enumerate() {
        if i > 0 {
            uscita.push_str(",\n");
        }
        rientro(uscita, livello + 1);
        scrivi_stringa(uscita, chiave);
        uscita.push_str(": ");
        scrivi_valore(uscita, valore, livello + 1);
    }
    uscita.push('\n');
    rientro(uscita, livello);
    uscita.push('}');
}

fn scrivi_valore(uscita: &mut String, valore: &Valore, livello: usize) {
    match valore {
        Valore::Null => uscita.push_str("null"),
        Valore::Bool(true) => uscita.push_str("true"),
        Valore::Bool(false) => uscita.push_str("false"),
        Valore::Numero(n) => scrivi_numero(uscita, *n),
        Valore::Testo(t) => scrivi_stringa(uscita, t),
        Valore::Oggetto(attrs) => scrivi_attrs(uscita, attrs, livello),
        Valore::Lista(voci) if voci.is_empty() => uscita.push_str("[]"),
        Valore::Lista(voci) => {
            uscita.push_str("[\n");
            for (i, voce) in voci.iter().enumerate() {
                if i > 0 {
                    uscita.push_str(",\n");
                }
                rientro(uscita, livello + 1);
                scrivi_valore(uscita, voce, livello + 1);
            }
            uscita.push('\n');
            rientro(uscita, livello);
            uscita.push(']');
        }
    }
}

/// Un numero finito come lo scrive `JSON.stringify` e come lo dà `String(x)` in JavaScript
/// (l'algoritmo `Number::toString` di ECMAScript). Per un valore non finito dà `null`, come
/// `JSON.stringify`.
pub fn numero_js(x: f64) -> String {
    let mut uscita = String::new();
    scrivi_numero(&mut uscita, x);
    uscita
}

/// Una stringa come la scrive `JSON.stringify`, virgolette comprese.
pub fn stringa_json(testo: &str) -> String {
    let mut uscita = String::new();
    scrivi_stringa(&mut uscita, testo);
    uscita
}

/// Una stringa come la scrive `JSON.stringify`: fra virgolette, con `\"`, `\\`, `\b`, `\f`,
/// `\n`, `\r`, `\t`, gli altri caratteri di controllo come `\u00xx` (minuscolo) e tutto il
/// resto (anche U+007F, U+2028 e U+2029) così com'è.
fn scrivi_stringa(uscita: &mut String, testo: &str) {
    uscita.push('"');
    for c in testo.chars() {
        match c {
            '"' => uscita.push_str("\\\""),
            '\\' => uscita.push_str("\\\\"),
            '\u{8}' => uscita.push_str("\\b"),
            '\u{c}' => uscita.push_str("\\f"),
            '\n' => uscita.push_str("\\n"),
            '\r' => uscita.push_str("\\r"),
            '\t' => uscita.push_str("\\t"),
            c if (c as u32) < 0x20 => uscita.push_str(&format!("\\u{:04x}", c as u32)),
            c => uscita.push(c),
        }
    }
    uscita.push('"');
}

/// Un numero come lo scrive `JSON.stringify` (l'algoritmo `Number::toString` di ECMAScript):
/// niente `.0` sugli interi, `-0` è `0`, notazione esponenziale (`1e+21`, `1e-7`) solo fuori
/// da [1e-6, 1e21), `null` per i valori non finiti.
fn scrivi_numero(uscita: &mut String, x: f64) {
    if !x.is_finite() {
        uscita.push_str("null");
        return;
    }
    if x == 0.0 {
        uscita.push('0');
        return;
    }
    if x < 0.0 {
        uscita.push('-');
    }
    // Rust scrive le cifre più brevi che tornano allo stesso numero, `d.ddde<esp>`: le stesse
    // cifre di JavaScript. Quello che cambia è dove mette la virgola.
    let scientifico = format!("{:e}", x.abs());
    let (mantissa, esponente) = scientifico.split_once('e').unwrap_or((&scientifico, "0"));
    let esponente: i32 = esponente.parse().unwrap_or(0);
    let cifre: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = cifre.len() as i32;
    // Il valore è 0.<cifre> × 10^n.
    let n = esponente + 1;
    if k <= n && n <= 21 {
        uscita.push_str(&cifre);
        uscita.extend(std::iter::repeat('0').take((n - k) as usize));
    } else if 0 < n && n <= 21 {
        uscita.push_str(&cifre[..n as usize]);
        uscita.push('.');
        uscita.push_str(&cifre[n as usize..]);
    } else if -6 < n && n <= 0 {
        uscita.push_str("0.");
        uscita.extend(std::iter::repeat('0').take((-n) as usize));
        uscita.push_str(&cifre);
    } else {
        uscita.push_str(&cifre[..1]);
        if k > 1 {
            uscita.push('.');
            uscita.push_str(&cifre[1..]);
        }
        uscita.push('e');
        uscita.push(if n - 1 < 0 { '-' } else { '+' });
        uscita.push_str(&(n - 1).abs().to_string());
    }
}
