//! Scrittura del Markdown: dal modello del documento al file `.md`, byte per byte come l'app
//! TypeScript (`htmlToMarkdown` e `composeMarkdownFile` di `src/lib/markdown.ts`), difetti compresi.
//!
//! La strada di oggi è JSON → HTML (`editor.getHTML()`) → DOM → turndown. Qui si va dal modello
//! al Markdown senza HTML: `da_modello` costruisce l'albero di elementi che l'HTML avrebbe,
//! `turndown` e `regole` sono il porting di turndown 7.2.5 e delle regole dell'app, `tab` è il
//! giro dei segnaposto per le tabulazioni.

mod albero;
mod da_modello;
mod js;
mod marked;
mod regole;
mod tab;
mod turndown;

use std::fmt;

pub use marked::{html_di_marked, Errore as ErroreMarked};

use lettera_model::Node;

/// Perché un documento non si può scrivere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Errore {
    /// La radice non è un nodo `doc`.
    RadiceNonDoc(String),
    /// Un tipo di nodo che non ha un `renderHTML` (`footnoteRenumber`, `doc` dentro il documento) o
    /// che lo schema non conosce.
    NodoNonScrivibile(String),
    /// Un tipo di mark che lo schema non conosce.
    MarkSconosciuto(String),
    /// Un nodo `text` senza testo.
    TestoMancante,
}

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Errore::RadiceNonDoc(t) => write!(f, "la radice è «{t}», non «doc»"),
            Errore::NodoNonScrivibile(t) => {
                write!(f, "il nodo «{t}» non si può scrivere in Markdown")
            }
            Errore::MarkSconosciuto(t) => write!(f, "il mark «{t}» non è nello schema"),
            Errore::TestoMancante => f.write_str("un nodo di testo non ha testo"),
        }
    }
}

impl std::error::Error for Errore {}

/// Il file Markdown di un documento: il corpo, preceduto dal frontmatter se c'è
/// (`composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter)`).
///
/// `doc` è il nodo radice (`doc`) del modello, come lo dà `lettera_model::da_json`. Non si
/// controlla che rispetti lo schema (lo fa `lettera_model::valida`): un documento che
/// l'editor non può produrre può dare un'uscita qualsiasi.
///
/// Il frontmatter è il YAML grezzo, con i `---`, com'è nella scheda (`Tab.frontmatter`): un
/// frontmatter vuoto vale «nessuno», come nel TypeScript.
pub fn scrivi(doc: &Node, frontmatter: Option<&str>) -> Result<String, Errore> {
    let mut costruito = da_modello::costruisci(doc)?;
    if costruito.ha_tab {
        tab::proteggi(&mut costruito.albero, costruito.radice);
    }
    let corpo = tab::ripristina(&turndown::converti(costruito.albero, costruito.radice));
    Ok(match frontmatter {
        Some(f) if !f.is_empty() => format!("{f}\n\n{corpo}"),
        _ => corpo,
    })
}
