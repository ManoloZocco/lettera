//! Controllo di un albero contro lo schema.

use crate::errore::{Errore, Motivo};
use crate::schema::{schema, DefNodo};
use crate::tipi::{Mark, Node, NodeType};

/// Controlla che un nodo e tutti i suoi discendenti rispettino lo schema, come fa
/// `Node.check()` di ProseMirror:
/// - i tipi di nodo e di mark esistono, e gli attributi sono fra quelli del tipo (un attributo
///   assente va bene: ProseMirror gli mette il default; sui valori non si controlla niente);
/// - i figli seguono il contenuto che il tipo ammette (per esempio un `listItem` comincia con
///   un `paragraph`, una `table` ha solo `tableRow`);
/// - un nodo `text` ha del testo non vuoto e gli altri nodi no;
/// - i mark sono ammessi dal genitore, compatibili fra loro e nell'ordine dello schema.
///
/// Non controlla che il nodo sia la radice: si può validare anche un pezzo di documento.
///
/// Si ferma al primo problema.
pub fn valida(nodo: &Node) -> Result<(), Errore> {
    let mut percorso = Vec::new();
    controlla(nodo, &mut percorso)
}

fn errore(percorso: &[usize], motivo: Motivo) -> Errore {
    let mut p = String::new();
    for indice in percorso {
        p.push_str("/content/");
        p.push_str(&indice.to_string());
    }
    Errore::Invalido {
        percorso: p,
        motivo,
    }
}

fn controlla(nodo: &Node, percorso: &mut Vec<usize>) -> Result<(), Errore> {
    let def = schema().nodo(&nodo.kind).ok_or_else(|| {
        errore(
            percorso,
            Motivo::TipoNodoSconosciuto(nodo.kind.nome().to_owned()),
        )
    })?;

    for chiave in nodo.attrs.chiavi() {
        if !def.attrs.iter().any(|a| a.nome == chiave) {
            return Err(errore(
                percorso,
                Motivo::AttributoSconosciuto {
                    su: def.nome.to_owned(),
                    attributo: chiave.to_owned(),
                },
            ));
        }
    }

    match (&nodo.kind, &nodo.text) {
        (NodeType::Text, Some(t)) if t.is_empty() => {
            return Err(errore(percorso, Motivo::TestoVuoto))
        }
        (NodeType::Text, Some(_)) => {}
        (NodeType::Text, None) | (_, Some(_)) => {
            return Err(errore(percorso, Motivo::TestoNonCoerente))
        }
        (_, None) => {}
    }

    controlla_contenuto(nodo, def, percorso)?;
    for (indice, figlio) in nodo.content.iter().enumerate() {
        percorso.push(indice);
        controlla(figlio, percorso)?;
        percorso.pop();
    }
    Ok(())
}

/// Un percorso lungo `percorso` + `indice` per un errore sul figlio.
fn errore_su_figlio(percorso: &[usize], indice: usize, motivo: Motivo) -> Errore {
    let mut p = percorso.to_vec();
    p.push(indice);
    errore(&p, motivo)
}

fn controlla_contenuto(nodo: &Node, def: &DefNodo, percorso: &[usize]) -> Result<(), Errore> {
    let mut stato = 0;
    for (indice, figlio) in nodo.content.iter().enumerate() {
        if let NodeType::Altro(nome) = &figlio.kind {
            return Err(errore_su_figlio(
                percorso,
                indice,
                Motivo::TipoNodoSconosciuto(nome.clone()),
            ));
        }
        stato = def.passo(stato, &figlio.kind).ok_or_else(|| {
            errore(
                percorso,
                Motivo::FiglioNonAmmesso {
                    indice,
                    tipo: figlio.kind.nome().to_owned(),
                },
            )
        })?;
        if let Some(motivo) = problema_mark(def, &figlio.marks) {
            return Err(errore_su_figlio(percorso, indice, motivo));
        }
    }
    if !def.valido_in_fine(stato) {
        return Err(errore(
            percorso,
            Motivo::ContenutoIncompleto {
                espressione: def.contenuto.to_owned(),
            },
        ));
    }
    Ok(())
}

/// Il primo problema dei mark di un figlio, dato il genitore che li ospita.
fn problema_mark(genitore: &DefNodo, marks: &[Mark]) -> Option<Motivo> {
    let schema = schema();
    for (i, mark) in marks.iter().enumerate() {
        let Some(def) = schema.mark(&mark.kind) else {
            return Some(Motivo::TipoMarkSconosciuto(mark.kind.nome().to_owned()));
        };
        if let Some(chiave) = mark
            .attrs
            .chiavi()
            .find(|k| !def.attrs.iter().any(|a| a.nome == *k))
        {
            return Some(Motivo::AttributoSconosciuto {
                su: def.nome.to_owned(),
                attributo: chiave.to_owned(),
            });
        }
        if !genitore.ammette_mark(&mark.kind) {
            return Some(Motivo::MarkNonAmmesso(def.nome.to_owned()));
        }
        for prima in marks.iter().take(i) {
            let esclusi = def.esclude.contains(&prima.kind)
                || schema
                    .mark(&prima.kind)
                    .is_some_and(|d| d.esclude.contains(&mark.kind));
            if esclusi || prima.kind == mark.kind {
                return Some(Motivo::MarkIncompatibili(
                    prima.kind.nome().to_owned(),
                    def.nome.to_owned(),
                ));
            }
            if schema.rango_mark(&prima.kind) > schema.rango_mark(&mark.kind) {
                return Some(Motivo::MarkFuoriOrdine(
                    prima.kind.nome().to_owned(),
                    def.nome.to_owned(),
                ));
            }
        }
    }
    None
}
