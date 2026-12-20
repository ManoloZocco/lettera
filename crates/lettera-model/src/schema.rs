//! Lo schema del documento, come dato.
//!
//! Le tabelle stanno in `schema_generato.rs`, che lo script `scripts/modello/schema.run.ts`
//! ricava dall'editor vero (`createDocumentExtensions`): non si scrivono a mano.

use crate::schema_generato::{MARK, NODI, NODO_RADICE};
use crate::valore::{Attrs, Valore};
use crate::{MarkType, NodeType};

/// Lo schema: quali nodi e mark esistono, con quali attributi e dove possono stare.
#[derive(Debug)]
pub struct Schema {
    radice: NodeType,
    nodi: &'static [DefNodo],
    mark: &'static [DefMark],
}

static SCHEMA: Schema = Schema {
    radice: NODO_RADICE,
    nodi: NODI,
    mark: MARK,
};

/// Lo schema dell'editor di Lettera.
pub fn schema() -> &'static Schema {
    &SCHEMA
}

impl Schema {
    /// Il tipo del nodo radice (`doc`).
    pub fn radice(&self) -> &NodeType {
        &self.radice
    }

    /// Tutti i tipi di nodo, nell'ordine dello schema ProseMirror.
    pub fn nodi(&self) -> &'static [DefNodo] {
        self.nodi
    }

    /// Tutti i tipi di mark, nell'ordine dello schema (che è l'ordine in cui compaiono in un
    /// nodo).
    pub fn marks(&self) -> &'static [DefMark] {
        self.mark
    }

    /// La definizione di un tipo di nodo; `None` per `Altro`.
    pub fn nodo(&self, tipo: &NodeType) -> Option<&'static DefNodo> {
        self.nodi.iter().find(|d| d.tipo == *tipo)
    }

    /// La definizione di un tipo di mark; `None` per `Altro`.
    pub fn mark(&self, tipo: &MarkType) -> Option<&'static DefMark> {
        self.mark.iter().find(|d| d.tipo == *tipo)
    }

    /// La posizione di un mark nello schema: i mark di un nodo stanno in quest'ordine.
    pub(crate) fn rango_mark(&self, tipo: &MarkType) -> Option<usize> {
        self.mark.iter().position(|d| d.tipo == *tipo)
    }
}

/// La definizione di un tipo di nodo.
#[derive(Debug)]
#[non_exhaustive]
pub struct DefNodo {
    /// Il tipo.
    pub tipo: NodeType,
    /// Il nome nel JSON.
    pub nome: &'static str,
    /// I gruppi a cui appartiene (`block`, `inline`, `list`, ...).
    pub gruppi: &'static [&'static str],
    /// L'espressione di contenuto di ProseMirror, per esempio `block+`. Vuota per le foglie.
    pub contenuto: &'static str,
    /// Vero se il contenuto è inline (testo e nodi inline).
    pub contenuto_inline: bool,
    /// Vero se il nodo sta dentro una riga di testo.
    pub inline: bool,
    /// Vero se è una foglia che non si può modificare dentro.
    pub atom: bool,
    /// Vero se contiene codice (niente mark, niente formattazione).
    pub codice: bool,
    /// Vero se il cursore non lo attraversa (celle di tabella).
    pub isolante: bool,
    /// Vero se mantiene la propria forma quando si sostituisce il contenuto.
    pub definente: bool,
    /// I mark ammessi sui figli; `None` se tutti.
    pub mark: Option<&'static [MarkType]>,
    /// Gli attributi, nell'ordine in cui TipTap li scrive.
    pub attrs: &'static [DefAttr],
    /// L'automa del contenuto; lo stato 0 è l'inizio.
    pub(crate) stati: &'static [Stato],
}

/// La definizione di un tipo di mark.
#[derive(Debug)]
#[non_exhaustive]
pub struct DefMark {
    /// Il tipo.
    pub tipo: MarkType,
    /// Il nome nel JSON.
    pub nome: &'static str,
    /// I mark che questo esclude. Comprende sé stesso, salvo che lo schema dica il contrario.
    pub esclude: &'static [MarkType],
    /// Gli attributi, nell'ordine in cui TipTap li scrive.
    pub attrs: &'static [DefAttr],
}

/// Un attributo di un nodo o di un mark.
#[derive(Debug)]
#[non_exhaustive]
pub struct DefAttr {
    /// Il nome.
    pub nome: &'static str,
    /// Il valore di default.
    pub predefinito: Predefinito,
}

/// Il valore di default di un attributo. Sono solo valori semplici: lo script che genera lo
/// schema si ferma davanti a un default che non lo è.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Predefinito {
    /// `null`.
    Null,
    /// Un booleano.
    Bool(bool),
    /// Un numero intero.
    Intero(i64),
    /// Un numero con la virgola.
    Decimale(f64),
    /// Una stringa.
    Testo(&'static str),
}

/// Uno stato dell'automa del contenuto: ProseMirror lo ricava dall'espressione di contenuto.
#[derive(Debug)]
pub(crate) struct Stato {
    /// Vero se i figli possono finire qui.
    pub(crate) valido_in_fine: bool,
    /// Per ogni tipo di figlio ammesso in questo stato, lo stato in cui si passa.
    pub(crate) archi: &'static [(NodeType, usize)],
}

impl Predefinito {
    /// Il valore come `Valore`.
    pub fn a_valore(&self) -> Valore {
        match *self {
            Predefinito::Null => Valore::Null,
            Predefinito::Bool(b) => Valore::Bool(b),
            Predefinito::Intero(n) => Valore::Numero(n as f64),
            Predefinito::Decimale(n) => Valore::Numero(n),
            Predefinito::Testo(t) => Valore::Testo(t.to_owned()),
        }
    }
}

fn predefiniti(attrs: &[DefAttr]) -> Attrs {
    let mut mappa = Attrs::new();
    for a in attrs {
        mappa.insert(a.nome, a.predefinito.a_valore());
    }
    mappa
}

impl DefNodo {
    /// Tutti gli attributi ai loro default, nell'ordine in cui li scrive TipTap.
    pub fn attrs_predefiniti(&self) -> Attrs {
        predefiniti(self.attrs)
    }

    /// Lo stato dell'automa in cui si arriva leggendo un figlio, o `None` se non può stare qui.
    pub(crate) fn passo(&self, stato: usize, figlio: &NodeType) -> Option<usize> {
        let s = self.stati.get(stato)?;
        s.archi
            .iter()
            .find(|(t, _)| t == figlio)
            .map(|&(_, dopo)| dopo)
    }

    /// Vero se i figli possono finire nello stato dato.
    pub(crate) fn valido_in_fine(&self, stato: usize) -> bool {
        self.stati.get(stato).is_some_and(|s| s.valido_in_fine)
    }

    /// Il nodo ammette questo mark sui figli?
    pub(crate) fn ammette_mark(&self, tipo: &MarkType) -> bool {
        self.mark.map_or(true, |ammessi| ammessi.contains(tipo))
    }

    /// Vero se il nodo appartiene al gruppo.
    pub fn nel_gruppo(&self, gruppo: &str) -> bool {
        self.gruppi.contains(&gruppo)
    }
}

impl DefMark {
    /// Tutti gli attributi ai loro default, nell'ordine in cui li scrive TipTap.
    pub fn attrs_predefiniti(&self) -> Attrs {
        predefiniti(self.attrs)
    }
}
