//! Valori JSON con l'ordine delle chiavi conservato.
//!
//! Gli attributi di nodi e mark sono mappe ordinate: TipTap li scrive in un ordine preciso
//! (prima quelli globali, poi quelli del nodo) e quell'ordine deve sopravvivere all'andata e
//! ritorno. Il crate non usa la funzione `preserve_order` di `serde_json`: Cargo la accende per
//! l'intero workspace e cambierebbe l'ordine delle chiavi anche nel resto dell'app.

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};

/// Un valore JSON. I numeri sono sempre `f64`, come in JavaScript.
#[derive(Debug, Clone, PartialEq)]
pub enum Valore {
    /// `null`.
    Null,
    /// `true` o `false`.
    Bool(bool),
    /// Un numero. Un interno oltre 2^53 perde precisione, come in JavaScript.
    Numero(f64),
    /// Una stringa.
    Testo(String),
    /// Un array.
    Lista(Vec<Valore>),
    /// Un oggetto, con le chiavi nell'ordine di inserimento.
    Oggetto(Attrs),
}

/// Una mappa da nome a valore che conserva l'ordine di inserimento.
///
/// Serve per gli attributi di nodi e mark, e per gli oggetti annidati nei loro valori. Le
/// mappe sono piccole (al più una dozzina di chiavi), quindi la ricerca è lineare.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attrs(Vec<(String, Valore)>);

impl Attrs {
    /// Una mappa vuota.
    pub fn new() -> Self {
        Self::default()
    }

    /// Il valore di una chiave.
    pub fn get(&self, chiave: &str) -> Option<&Valore> {
        self.0.iter().find(|(k, _)| k == chiave).map(|(_, v)| v)
    }

    /// Imposta una chiave. Se esiste già ne cambia il valore senza spostarla; altrimenti la
    /// aggiunge in fondo. Restituisce il valore precedente.
    pub fn insert(&mut self, chiave: impl Into<String>, valore: Valore) -> Option<Valore> {
        let chiave = chiave.into();
        match self.0.iter_mut().find(|(k, _)| *k == chiave) {
            Some((_, v)) => Some(std::mem::replace(v, valore)),
            None => {
                self.0.push((chiave, valore));
                None
            }
        }
    }

    /// Toglie una chiave, lasciando le altre nel loro ordine.
    pub fn remove(&mut self, chiave: &str) -> Option<Valore> {
        let posizione = self.0.iter().position(|(k, _)| k == chiave)?;
        Some(self.0.remove(posizione).1)
    }

    /// Le coppie, nell'ordine di inserimento.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Valore)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// I nomi, nell'ordine di inserimento.
    pub fn chiavi(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(k, _)| k.as_str())
    }

    /// Quante chiavi ci sono.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Vero se non c'è nessuna chiave.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> Deserialize<'de> for Valore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(VisitorValore)
    }
}

impl<'de> Deserialize<'de> for Attrs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(VisitorAttrs)
    }
}

struct VisitorValore;

impl<'de> Visitor<'de> for VisitorValore {
    type Value = Valore;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("un valore JSON")
    }

    fn visit_unit<E>(self) -> Result<Valore, E> {
        Ok(Valore::Null)
    }

    fn visit_none<E>(self) -> Result<Valore, E> {
        Ok(Valore::Null)
    }

    fn visit_bool<E>(self, v: bool) -> Result<Valore, E> {
        Ok(Valore::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Valore, E> {
        Ok(Valore::Numero(v as f64))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Valore, E> {
        Ok(Valore::Numero(v as f64))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Valore, E> {
        Ok(Valore::Numero(v))
    }

    fn visit_str<E>(self, v: &str) -> Result<Valore, E> {
        Ok(Valore::Testo(v.to_owned()))
    }

    fn visit_string<E>(self, v: String) -> Result<Valore, E> {
        Ok(Valore::Testo(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Valore, A::Error> {
        let mut voci = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(v) = seq.next_element()? {
            voci.push(v);
        }
        Ok(Valore::Lista(voci))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Valore, A::Error> {
        VisitorAttrs.visit_map(map).map(Valore::Oggetto)
    }
}

struct VisitorAttrs;

impl<'de> Visitor<'de> for VisitorAttrs {
    type Value = Attrs;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("un oggetto JSON")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Attrs, A::Error> {
        let mut voci: Vec<(String, Valore)> = Vec::new();
        while let Some(chiave) = map.next_key::<String>()? {
            if voci.iter().any(|(k, _)| *k == chiave) {
                return Err(A::Error::custom(format!("chiave duplicata «{chiave}»")));
            }
            voci.push((chiave, map.next_value()?));
        }
        Ok(Attrs(voci))
    }
}
