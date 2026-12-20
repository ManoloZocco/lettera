//! L'errore del crate.

use std::fmt;

/// Perché un nodo non rispetta lo schema (vedi [`valida`](crate::valida)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Motivo {
    /// Il tipo di nodo non è nello schema.
    TipoNodoSconosciuto(String),
    /// Il tipo di mark non è nello schema.
    TipoMarkSconosciuto(String),
    /// Un attributo che il tipo non ha. `su` è il nome del nodo o del mark.
    AttributoSconosciuto {
        /// Il tipo di nodo o di mark.
        su: String,
        /// Il nome dell'attributo.
        attributo: String,
    },
    /// Il figlio all'indice dato non può stare qui.
    FiglioNonAmmesso {
        /// L'indice del figlio.
        indice: usize,
        /// Il suo tipo.
        tipo: String,
    },
    /// I figli finiscono prima del dovuto: ne mancano.
    ContenutoIncompleto {
        /// L'espressione di contenuto del nodo, per esempio `block+`.
        espressione: String,
    },
    /// Un nodo `text` senza testo, o un altro nodo con del testo.
    TestoNonCoerente,
    /// Un nodo `text` vuoto: ProseMirror non lo ammette.
    TestoVuoto,
    /// Un mark che il nodo genitore non ammette sui suoi figli.
    MarkNonAmmesso(String),
    /// Due mark che non possono stare insieme (o lo stesso mark due volte).
    MarkIncompatibili(String, String),
    /// I mark non sono nell'ordine dello schema.
    MarkFuoriOrdine(String, String),
}

/// L'errore del crate: o il JSON non si legge, o l'albero non rispetta lo schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Errore {
    /// Il testo non è un JSON valido, o non ha la forma di un nodo.
    Json {
        /// Che cosa non va.
        messaggio: String,
        /// La riga (da 1), o 0 se non c'è.
        riga: usize,
        /// La colonna (da 1), o 0 se non c'è.
        colonna: usize,
    },
    /// Un nodo non rispetta lo schema.
    Invalido {
        /// Dove: il percorso, come puntatore JSON dalla radice (per esempio `/content/3/content/0`;
        /// vuoto per la radice stessa).
        percorso: String,
        /// Perché.
        motivo: Motivo,
    },
}

impl fmt::Display for Motivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Motivo::TipoNodoSconosciuto(t) => write!(f, "tipo di nodo sconosciuto «{t}»"),
            Motivo::TipoMarkSconosciuto(t) => write!(f, "tipo di mark sconosciuto «{t}»"),
            Motivo::AttributoSconosciuto { su, attributo } => {
                write!(f, "«{su}» non ha l'attributo «{attributo}»")
            }
            Motivo::FiglioNonAmmesso { indice, tipo } => {
                write!(f, "il figlio {indice} («{tipo}») non può stare qui")
            }
            Motivo::ContenutoIncompleto { espressione } => {
                write!(f, "contenuto incompleto: servirebbe «{espressione}»")
            }
            Motivo::TestoNonCoerente => {
                f.write_str("il testo c'è solo nei nodi «text», e ci deve essere")
            }
            Motivo::TestoVuoto => f.write_str("un nodo «text» non può essere vuoto"),
            Motivo::MarkNonAmmesso(m) => write!(f, "il mark «{m}» non è ammesso qui"),
            Motivo::MarkIncompatibili(a, b) => {
                write!(f, "i mark «{a}» e «{b}» non possono stare insieme")
            }
            Motivo::MarkFuoriOrdine(a, b) => write!(f, "il mark «{a}» deve venire dopo «{b}»"),
        }
    }
}

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Errore::Json {
                messaggio,
                riga,
                colonna,
            } if *riga > 0 => {
                write!(
                    f,
                    "JSON non valido (riga {riga}, colonna {colonna}): {messaggio}"
                )
            }
            Errore::Json { messaggio, .. } => write!(f, "JSON non valido: {messaggio}"),
            Errore::Invalido { percorso, motivo } if percorso.is_empty() => {
                write!(f, "documento non valido: {motivo}")
            }
            Errore::Invalido { percorso, motivo } => {
                write!(f, "documento non valido in {percorso}: {motivo}")
            }
        }
    }
}

impl std::error::Error for Motivo {}
impl std::error::Error for Errore {}
