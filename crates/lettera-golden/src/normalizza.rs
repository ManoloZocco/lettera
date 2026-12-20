//! Normalizzazione dei pacchetti zip (DOCX, ODT) del corpus golden: porta 1:1
//! `scripts/golden/normalizza.ts`. Le regole sono le stesse, nello stesso ordine:
//!
//! 1. scompatta lo zip ed elenca le voci nell'ordine in cui compaiono (`_pacchetto.txt`);
//! 2. riscrive le parti XML (`.xml`, `.rels`) con un nodo per riga, senza rientri, con gli
//!    attributi in ordine alfabetico (le dichiarazioni `xmlns` comprese);
//! 3. toglie gli spazi fra i tag: i nodi di solo spazio che contengono un a capo, dentro un
//!    elemento che ha altri elementi come figli;
//! 4. sostituisce con `[data]` il contenuto degli elementi di [`ELEMENTI_DATA`] e il valore degli
//!    attributi di [`ATTRIBUTI_DATA`];
//! 5. rinomina gli identificativi casuali dei collegamenti (`rId` e 21 caratteri) in
//!    `rId-casuale-N`, con N nell'ordine in cui compaiono nel pacchetto;
//! 6. lascia com'è tutto il resto, compresi i file binari.
//!
//! Il TS lavora sul DOM di jsdom; qui si legge l'XML con quick-xml e si costruisce un albero
//! minimo con le stesse regole (testo e CDATA sono nodi di testo, i riferimenti a entità sono
//! risolti, i fine riga normalizzati). Il confronto con gli attesi è byte per byte.

use std::collections::HashMap;
use std::fmt;
use std::io::{Cursor, Read};

use quick_xml::events::Event;
use quick_xml::Reader;

/// Elementi il cui contenuto è un'ora o una data, diversa a ogni esportazione.
pub const ELEMENTI_DATA: [&str; 7] = [
    "dc:date",
    "dcterms:created",
    "dcterms:modified",
    "cp:lastPrinted",
    "meta:creation-date",
    "meta:date",
    "meta:print-date",
];

/// Attributi che contengono una data.
pub const ATTRIBUTI_DATA: [&str; 1] = ["w:date"];

pub const SEGNAPOSTO_DATA: &str = "[data]";

/// Nome del file che elenca le voci dello zip.
pub const FILE_PACCHETTO: &str = "_pacchetto.txt";

/// Cosa può andare storto leggendo un pacchetto.
#[derive(Debug)]
pub enum Errore {
    /// Lo zip non si legge.
    Zip(String),
    /// Una parte XML non è ben formata (o non è UTF-8).
    Xml(String),
}

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Errore::Zip(m) => write!(f, "zip non valido: {m}"),
            Errore::Xml(m) => write!(f, "XML non ben formato: {m}"),
        }
    }
}

impl std::error::Error for Errore {}

/// Una voce del pacchetto normalizzato: percorso con `/` e contenuto in byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voce {
    pub percorso: String,
    pub contenuto: Vec<u8>,
}

/// I nomi che sostituiscono gli identificativi casuali, nell'ordine in cui compaiono.
/// Va condiviso fra le parti dello stesso pacchetto: un link è dichiarato in un file (`.rels`)
/// e usato in un altro.
#[derive(Debug, Default)]
pub struct IdRinominati(HashMap<String, String>);

impl IdRinominati {
    pub fn nuovo() -> Self {
        Self::default()
    }

    fn nome_per(&mut self, id: &str) -> String {
        let prossimo = self.0.len() + 1;
        self.0
            .entry(id.to_owned())
            .or_insert_with(|| format!("rId-casuale-{prossimo}"))
            .clone()
    }
}

/// Un identificativo di relazione generato a caso: `rId` e 21 caratteri (nanoid).
pub fn id_casuale(valore: &str) -> bool {
    match valore.strip_prefix("rId") {
        Some(resto) => {
            resto.len() == 21
                && resto
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }
        None => false,
    }
}

#[derive(Debug)]
enum Nodo {
    Elemento(Elemento),
    /// Testo semplice o CDATA.
    Testo(String),
    Commento(String),
    /// Istruzione di elaborazione dentro l'elemento: conta come figlio, ma non si scrive.
    Istruzione,
}

#[derive(Debug)]
struct Elemento {
    nome: String,
    attributi: Vec<(String, String)>,
    figli: Vec<Nodo>,
}

fn errore_xml(m: impl fmt::Display) -> Errore {
    Errore::Xml(m.to_string())
}

/// Gli spazi di `\s` in JavaScript (non quelli di `char::is_whitespace`: U+0085 e U+FEFF
/// differiscono).
fn spazio_js(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{000B}'
            | '\u{000C}'
            | '\r'
            | ' '
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn riferimento(nome: &str) -> Result<char, Errore> {
    if let Some(num) = nome.strip_prefix('#') {
        let codice = match num.strip_prefix('x') {
            Some(esa) => u32::from_str_radix(esa, 16),
            None => num.parse::<u32>(),
        }
        .map_err(|_| errore_xml(format!("riferimento a carattere &{nome};")))?;
        return char::from_u32(codice)
            .ok_or_else(|| errore_xml(format!("carattere non valido &{nome};")));
    }
    match nome {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "apos" => Ok('\''),
        "quot" => Ok('"'),
        altro => Err(errore_xml(format!("entità sconosciuta &{altro};"))),
    }
}

/// `\r\n` e `\r` diventano `\n`, come fa un parser XML.
fn fine_riga(testo: &str) -> String {
    testo.replace("\r\n", "\n").replace('\r', "\n")
}

fn leggi_nome(byte: &[u8]) -> Result<String, Errore> {
    std::str::from_utf8(byte)
        .map(str::to_owned)
        .map_err(errore_xml)
}

fn apri_elemento(e: &quick_xml::events::BytesStart<'_>) -> Result<Elemento, Errore> {
    let mut attributi = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(errore_xml)?;
        let valore = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(errore_xml)?;
        attributi.push((leggi_nome(a.key.as_ref())?, valore.into_owned()));
    }
    Ok(Elemento {
        nome: leggi_nome(e.name().as_ref())?,
        attributi,
        figli: Vec::new(),
    })
}

/// Aggiunge testo all'ultimo nodo di testo del padre, se è proprio l'ultimo figlio
/// (testo, riferimenti a entità e altro testo formano un solo nodo, come nel DOM).
fn aggiungi_testo(padre: &mut Elemento, testo: &str) {
    if testo.is_empty() {
        return;
    }
    if let Some(Nodo::Testo(esistente)) = padre.figli.last_mut() {
        esistente.push_str(testo);
    } else {
        padre.figli.push(Nodo::Testo(testo.to_owned()));
    }
}

fn leggi_albero(xml: &str) -> Result<Elemento, Errore> {
    let mut lettore = Reader::from_str(xml);
    // Pila degli elementi aperti: l'ultimo è quello in cui si scrive.
    let mut pila: Vec<Elemento> = Vec::new();
    let mut radice: Option<Elemento> = None;
    // Dopo un CDATA il testo che segue è un nodo nuovo (nel DOM sono nodi distinti).
    let mut dopo_cdata = false;

    loop {
        match lettore.read_event().map_err(errore_xml)? {
            Event::Start(e) => pila.push(apri_elemento(&e)?),
            Event::Empty(e) => {
                chiudi(apri_elemento(&e)?, &mut pila, &mut radice)?;
            }
            Event::End(_) => {
                let finito = pila
                    .pop()
                    .ok_or_else(|| errore_xml("tag di chiusura senza apertura"))?;
                chiudi(finito, &mut pila, &mut radice)?;
            }
            Event::Text(t) => {
                if let Some(padre) = pila.last_mut() {
                    let testo = t.xml10_content().map_err(errore_xml)?;
                    if dopo_cdata {
                        padre.figli.push(Nodo::Testo(String::new()));
                        dopo_cdata = false;
                    }
                    aggiungi_testo(padre, &testo);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(padre) = pila.last_mut() {
                    let nome = r.decode().map_err(errore_xml)?;
                    let c = riferimento(&nome)?;
                    if dopo_cdata {
                        padre.figli.push(Nodo::Testo(String::new()));
                        dopo_cdata = false;
                    }
                    aggiungi_testo(padre, c.encode_utf8(&mut [0; 4]));
                }
            }
            Event::CData(c) => {
                if let Some(padre) = pila.last_mut() {
                    let testo = c.xml10_content().map_err(errore_xml)?;
                    if !testo.is_empty() {
                        padre.figli.push(Nodo::Testo(testo.into_owned()));
                        dopo_cdata = true;
                    }
                }
            }
            Event::Comment(c) => {
                if let Some(padre) = pila.last_mut() {
                    let testo = c.xml10_content().map_err(errore_xml)?;
                    padre.figli.push(Nodo::Commento(fine_riga(&testo)));
                    dopo_cdata = false;
                }
            }
            Event::PI(_) => {
                if let Some(padre) = pila.last_mut() {
                    padre.figli.push(Nodo::Istruzione);
                    dopo_cdata = false;
                }
            }
            Event::Decl(_) | Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if !pila.is_empty() {
        return Err(errore_xml("elemento non chiuso"));
    }
    radice.ok_or_else(|| errore_xml("documento senza elemento radice"))
}

fn chiudi(
    finito: Elemento,
    pila: &mut [Elemento],
    radice: &mut Option<Elemento>,
) -> Result<(), Errore> {
    match pila.last_mut() {
        Some(padre) => padre.figli.push(Nodo::Elemento(finito)),
        None if radice.is_none() => *radice = Some(finito),
        None => return Err(errore_xml("più di un elemento radice")),
    }
    Ok(())
}

fn escape_testo(testo: &str) -> String {
    let mut fuori = String::with_capacity(testo.len());
    for c in testo.chars() {
        match c {
            '&' => fuori.push_str("&amp;"),
            '<' => fuori.push_str("&lt;"),
            '>' => fuori.push_str("&gt;"),
            '\r' => fuori.push_str("&#13;"),
            '\n' => fuori.push_str("&#10;"),
            altro => fuori.push(altro),
        }
    }
    fuori
}

fn escape_attributo(valore: &str) -> String {
    let mut fuori = String::with_capacity(valore.len());
    for c in escape_testo(valore).chars() {
        match c {
            '"' => fuori.push_str("&quot;"),
            '\t' => fuori.push_str("&#9;"),
            altro => fuori.push(altro),
        }
    }
    fuori
}

/// I figli che si scrivono: via i nodi di spazio con a capo, se l'elemento ha altri elementi.
fn nodi_figli(elemento: &Elemento) -> Vec<&Nodo> {
    let ha_elementi = elemento
        .figli
        .iter()
        .any(|n| matches!(n, Nodo::Elemento(_)));
    elemento
        .figli
        .iter()
        .filter(|n| match n {
            Nodo::Testo(t) => {
                !(ha_elementi
                    && t.chars().all(spazio_js)
                    && t.chars().any(|c| c == '\r' || c == '\n'))
            }
            _ => true,
        })
        .collect()
}

/// Confronto fra stringhe come in JavaScript: per unità di codice UTF-16.
fn ordine_js(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn valore_attributo(nome: &str, valore: &str, ids: &mut IdRinominati) -> String {
    if ATTRIBUTI_DATA.contains(&nome) {
        return SEGNAPOSTO_DATA.to_owned();
    }
    if !id_casuale(valore) {
        return valore.to_owned();
    }
    ids.nome_per(valore)
}

fn attributi_ordinati(elemento: &Elemento, ids: &mut IdRinominati) -> String {
    let mut attributi: Vec<&(String, String)> = elemento.attributi.iter().collect();
    // `sort_by` è stabile, come `Array.prototype.sort`.
    attributi.sort_by(|a, b| ordine_js(&a.0, &b.0));
    let mut fuori = String::new();
    for (nome, valore) in attributi {
        let valore = valore_attributo(nome, valore, ids);
        fuori.push_str(&format!(" {nome}=\"{}\"", escape_attributo(&valore)));
    }
    fuori
}

fn scrivi(elemento: &Elemento, righe: &mut Vec<String>, ids: &mut IdRinominati) {
    let nome = elemento.nome.as_str();
    let apertura = format!("<{nome}{}", attributi_ordinati(elemento, ids));
    let figli = nodi_figli(elemento);

    if figli.is_empty() {
        righe.push(format!("{apertura}/>"));
        return;
    }
    if figli.iter().all(|n| matches!(n, Nodo::Testo(_))) {
        let testo = if ELEMENTI_DATA.contains(&nome) {
            SEGNAPOSTO_DATA.to_owned()
        } else {
            figli
                .iter()
                .filter_map(|n| match n {
                    Nodo::Testo(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<String>()
        };
        righe.push(format!("{apertura}>{}</{nome}>", escape_testo(&testo)));
        return;
    }
    righe.push(format!("{apertura}>"));
    for figlio in figli {
        match figlio {
            Nodo::Elemento(e) => scrivi(e, righe, ids),
            Nodo::Testo(t) => righe.push(escape_testo(t)),
            Nodo::Commento(c) => righe.push(format!("<!--{}-->", escape_testo(c))),
            Nodo::Istruzione => {}
        }
    }
    righe.push(format!("</{nome}>"));
}

/// Riscrive un documento XML nella forma canonica descritta sopra. `ids` va condiviso fra le
/// parti dello stesso pacchetto.
pub fn normalizza_xml(xml: &str, ids: &mut IdRinominati) -> Result<String, Errore> {
    let xml = xml.strip_prefix('\u{FEFF}').unwrap_or(xml);
    let radice = leggi_albero(xml)?;
    let mut righe = Vec::new();
    scrivi(&radice, &mut righe, ids);
    Ok(righe.join("\n") + "\n")
}

const ESTENSIONI_XML: [&str; 2] = [".xml", ".rels"];

/// Scompatta un pacchetto zip e ne restituisce le voci normalizzate, con `_pacchetto.txt` in fondo.
pub fn normalizza_pacchetto(zip_bytes: &[u8]) -> Result<Vec<Voce>, Errore> {
    let mut archivio =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| Errore::Zip(e.to_string()))?;
    let mut voci = Vec::new();
    let mut elenco = Vec::new();
    let mut ids = IdRinominati::nuovo();
    for i in 0..archivio.len() {
        let mut file = archivio
            .by_index(i)
            .map_err(|e| Errore::Zip(e.to_string()))?;
        let percorso = file
            .name()
            .map_err(|e| Errore::Zip(e.to_string()))?
            .into_owned();
        elenco.push(percorso.clone());
        if file.is_dir() {
            continue;
        }
        let mut dati = Vec::new();
        file.read_to_end(&mut dati)
            .map_err(|e| Errore::Zip(format!("{percorso}: {e}")))?;
        let contenuto = if ESTENSIONI_XML.iter().any(|e| percorso.ends_with(e)) {
            let testo = std::str::from_utf8(&dati)
                .map_err(|e| Errore::Xml(format!("{percorso}: {e}")))?;
            normalizza_xml(testo, &mut ids)
                .map_err(|e| Errore::Xml(format!("{percorso}: {e}")))?
                .into_bytes()
        } else {
            dati
        };
        voci.push(Voce { percorso, contenuto });
    }
    voci.push(Voce {
        percorso: FILE_PACCHETTO.to_owned(),
        contenuto: (elenco.join("\n") + "\n").into_bytes(),
    });
    Ok(voci)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    fn norm(xml: &str) -> String {
        normalizza_xml(xml, &mut IdRinominati::nuovo()).unwrap()
    }

    // I casi seguono `scripts/golden/normalizza.test.ts`.

    #[test]
    fn ordina_gli_attributi_uno_per_riga_anche_le_dichiarazioni_xmlns() {
        let xml = r#"<?xml version="1.0"?><a:r xmlns:b="B" z="1" xmlns:a="A" b:y="2"><a:t>ciao</a:t><a:br/></a:r>"#;
        assert_eq!(
            norm(xml),
            "<a:r b:y=\"2\" xmlns:a=\"A\" xmlns:b=\"B\" z=\"1\">\n<a:t>ciao</a:t>\n<a:br/>\n</a:r>\n"
        );
    }

    #[test]
    fn toglie_gli_spazi_fra_i_tag_ma_non_il_testo_misto() {
        let xml = "<p>\n  <s> </s>\n  <s>a</s> <s>b</s>\n</p>";
        assert_eq!(norm(xml), "<p>\n<s> </s>\n<s>a</s>\n \n<s>b</s>\n</p>\n");
    }

    #[test]
    fn scrive_a_capo_e_riferimenti_come_riferimenti() {
        assert_eq!(norm("<t>a\nb &amp; c &lt; d</t>"), "<t>a&#10;b &amp; c &lt; d</t>\n");
        assert_eq!(norm("<t>a&#13;b&#x41;</t>"), "<t>a&#13;bA</t>\n");
    }

    #[test]
    fn i_fine_riga_del_documento_si_normalizzano() {
        assert_eq!(norm("<t>a\r\nb\rc</t>"), "<t>a&#10;b&#10;c</t>\n");
    }

    #[test]
    fn gli_attributi_perdono_tabulazioni_e_a_capo_letterali() {
        assert_eq!(norm("<t a=\"x\ty\nz\"/>"), "<t a=\"x y z\"/>\n");
        assert_eq!(norm("<t a=\"x&#9;y&#10;z\"/>"), "<t a=\"x&#9;y&#10;z\"/>\n");
    }

    #[test]
    fn sostituisce_le_date_e_solo_quelle() {
        let xml = r#"<m xmlns:dc="D" xmlns:dcterms="T" xmlns:w="W"><dcterms:created>2026-12-14T10:00:00Z</dcterms:created><dc:title>2026</dc:title><w:ins w:author="x" w:date="2026-01-01"/></m>"#;
        assert_eq!(
            norm(xml),
            "<m xmlns:dc=\"D\" xmlns:dcterms=\"T\" xmlns:w=\"W\">\n<dcterms:created>[data]</dcterms:created>\n<dc:title>2026</dc:title>\n<w:ins w:author=\"x\" w:date=\"[data]\"/>\n</m>\n"
        );
    }

    #[test]
    fn rinomina_gli_id_casuali_nell_ordine_in_cui_compaiono_uguali_fra_le_parti() {
        let mut ids = IdRinominati::nuovo();
        let a = "rIdxv2fnnj8bd1mcg9ji2qkv";
        let b = "rIdjewycwi3rurdf9-vzw3qb";
        let rels = normalizza_xml(
            &format!(r#"<R><Relationship Id="rId6"/><Relationship Id="{a}"/><Relationship Id="{b}"/></R>"#),
            &mut ids,
        )
        .unwrap();
        let corpo = normalizza_xml(
            &format!(r#"<d><h r:id="{b}" xmlns:r="R"/><h r:id="{a}" xmlns:r="R"/><h r:id="rId9" xmlns:r="R"/></d>"#),
            &mut ids,
        )
        .unwrap();
        assert_eq!(
            rels,
            "<R>\n<Relationship Id=\"rId6\"/>\n<Relationship Id=\"rId-casuale-1\"/>\n<Relationship Id=\"rId-casuale-2\"/>\n</R>\n"
        );
        assert_eq!(
            corpo,
            "<d>\n<h r:id=\"rId-casuale-2\" xmlns:r=\"R\"/>\n<h r:id=\"rId-casuale-1\" xmlns:r=\"R\"/>\n<h r:id=\"rId9\" xmlns:r=\"R\"/>\n</d>\n"
        );
    }

    #[test]
    fn cdata_e_commenti_come_nel_dom() {
        assert_eq!(norm("<t><![CDATA[a<b]]></t>"), "<t>a&lt;b</t>\n");
        assert_eq!(norm("<t>x<!--c-->y</t>"), "<t>\nx\n<!--c-->\ny\n</t>\n");
    }

    #[test]
    fn rifiuta_un_xml_mal_formato() {
        assert!(normalizza_xml("<a><b></a>", &mut IdRinominati::nuovo()).is_err());
    }

    #[test]
    fn il_riconoscimento_degli_id_casuali() {
        assert!(id_casuale("rIdxv2fnnj8bd1mcg9ji2qkv"));
        assert!(!id_casuale("rId6"));
        assert!(!id_casuale("rIdxv2fnnj8bd1mcg9ji2qkv1"));
    }
}
