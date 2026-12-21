//! L'albero su cui lavora la conversione: gli elementi che l'editor produce, con i soli attributi
//! che le regole di turndown leggono.
//!
//! Non è un DOM generico e non si legge né si scrive HTML: l'albero si costruisce direttamente dal
//! modello (`da_modello.rs`), con la forma che il DOM avrebbe dopo `editor.getHTML()` e il parser
//! di turndown. Serve perché la logica di turndown (spazi, spazi ai bordi, blocchi vuoti,
//! giunzione) ragiona su genitori e fratelli.

pub(crate) type Id = u32;

/// L'assenza di un nodo (genitore, fratello, figlio).
pub(crate) const NESSUNO: Id = u32::MAX;

/// Gli elementi che il documento dell'editor può contenere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tag {
    /// `x-turndown`, la radice che turndown mette attorno all'HTML.
    Radice,
    P,
    /// `h1`..`h6`, con il livello.
    H(u8),
    Blockquote,
    Ul,
    Ol,
    Li,
    Pre,
    Code,
    Hr,
    Br,
    Img,
    Div,
    Span,
    Strong,
    Em,
    S,
    U,
    A,
    Mark,
    Sup,
    Sub,
    Table,
    Tbody,
    Tr,
    Th,
    Td,
    Label,
    Input,
}

impl Tag {
    /// `blockElements` di turndown (`isBlock`).
    pub(crate) fn blocco(self) -> bool {
        matches!(
            self,
            Tag::H(_)
                | Tag::P
                | Tag::Blockquote
                | Tag::Ul
                | Tag::Ol
                | Tag::Li
                | Tag::Pre
                | Tag::Hr
                | Tag::Div
                | Tag::Table
                | Tag::Tbody
                | Tag::Tr
                | Tag::Th
                | Tag::Td
        )
    }

    /// `voidElements` di turndown (`isVoid`).
    pub(crate) fn vuoto(self) -> bool {
        matches!(self, Tag::Br | Tag::Hr | Tag::Img | Tag::Input)
    }

    /// `meaningfulWhenBlankElements` di turndown.
    pub(crate) fn significativo_se_vuoto(self) -> bool {
        matches!(self, Tag::A | Tag::Table | Tag::Tbody | Tag::Th | Tag::Td)
    }
}

/// Un elemento: il tag e gli attributi presenti.
#[derive(Debug, Clone)]
pub(crate) struct Elemento {
    pub(crate) tag: Tag,
    attrs: Vec<(&'static str, String)>,
}

impl Elemento {
    pub(crate) fn nuovo(tag: Tag) -> Self {
        Elemento {
            tag,
            attrs: Vec::new(),
        }
    }

    pub(crate) fn con(mut self, nome: &'static str, valore: impl Into<String>) -> Self {
        self.imposta(nome, valore.into());
        self
    }

    /// Come `setAttribute`: se c'è già, cambia il valore.
    pub(crate) fn imposta(&mut self, nome: &'static str, valore: String) {
        match self.attrs.iter_mut().find(|(n, _)| *n == nome) {
            Some((_, v)) => *v = valore,
            None => self.attrs.push((nome, valore)),
        }
    }

    /// `getAttribute`, con `None` per `null`.
    pub(crate) fn attr(&self, nome: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| *n == nome)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug)]
enum Dati {
    Testo(String),
    Elemento(Elemento),
}

#[derive(Debug)]
struct Nodo {
    dati: Dati,
    genitore: Id,
    primo: Id,
    ultimo: Id,
    prec: Id,
    succ: Id,
}

/// Un albero di nodi in un vettore, con i legami di un DOM (genitore, primo e ultimo figlio,
/// fratelli) e la rimozione in tempo costante.
#[derive(Debug, Default)]
pub(crate) struct Albero {
    nodi: Vec<Nodo>,
}

impl Albero {
    pub(crate) fn nuovo() -> Self {
        Albero { nodi: Vec::new() }
    }

    fn aggiungi_nodo(&mut self, dati: Dati) -> Id {
        let id = self.nodi.len() as Id;
        self.nodi.push(Nodo {
            dati,
            genitore: NESSUNO,
            primo: NESSUNO,
            ultimo: NESSUNO,
            prec: NESSUNO,
            succ: NESSUNO,
        });
        id
    }

    /// Un elemento nuovo, ancora senza genitore.
    pub(crate) fn elemento(&mut self, e: Elemento) -> Id {
        self.aggiungi_nodo(Dati::Elemento(e))
    }

    /// Mette `figlio` in fondo ai figli di `genitore`.
    pub(crate) fn appendi(&mut self, genitore: Id, figlio: Id) {
        let ultimo = self.nodi[genitore as usize].ultimo;
        self.nodi[figlio as usize].genitore = genitore;
        self.nodi[figlio as usize].prec = ultimo;
        self.nodi[figlio as usize].succ = NESSUNO;
        if ultimo == NESSUNO {
            self.nodi[genitore as usize].primo = figlio;
        } else {
            self.nodi[ultimo as usize].succ = figlio;
        }
        self.nodi[genitore as usize].ultimo = figlio;
    }

    /// Crea un elemento e lo mette in fondo ai figli di `genitore`.
    pub(crate) fn appendi_elemento(&mut self, genitore: Id, e: Elemento) -> Id {
        let id = self.elemento(e);
        self.appendi(genitore, id);
        id
    }

    /// Aggiunge testo in fondo a `genitore`. Il parser HTML fonde i testi vicini e non produce
    /// testi vuoti: stessa cosa qui.
    pub(crate) fn appendi_testo(&mut self, genitore: Id, testo: &str) {
        if testo.is_empty() {
            return;
        }
        let ultimo = self.nodi[genitore as usize].ultimo;
        if ultimo != NESSUNO {
            if let Dati::Testo(t) = &mut self.nodi[ultimo as usize].dati {
                t.push_str(testo);
                return;
            }
        }
        let id = self.aggiungi_nodo(Dati::Testo(testo.to_owned()));
        self.appendi(genitore, id);
    }

    /// Toglie il nodo dal suo genitore (`removeChild`).
    pub(crate) fn rimuovi(&mut self, id: Id) {
        let Nodo {
            genitore,
            prec,
            succ,
            ..
        } = self.nodi[id as usize];
        if genitore == NESSUNO {
            return;
        }
        if prec == NESSUNO {
            self.nodi[genitore as usize].primo = succ;
        } else {
            self.nodi[prec as usize].succ = succ;
        }
        if succ == NESSUNO {
            self.nodi[genitore as usize].ultimo = prec;
        } else {
            self.nodi[succ as usize].prec = prec;
        }
        let n = &mut self.nodi[id as usize];
        n.genitore = NESSUNO;
        n.prec = NESSUNO;
        n.succ = NESSUNO;
    }

    pub(crate) fn genitore(&self, id: Id) -> Id {
        self.nodi[id as usize].genitore
    }
    pub(crate) fn primo(&self, id: Id) -> Id {
        self.nodi[id as usize].primo
    }
    pub(crate) fn ultimo(&self, id: Id) -> Id {
        self.nodi[id as usize].ultimo
    }
    pub(crate) fn prec(&self, id: Id) -> Id {
        self.nodi[id as usize].prec
    }
    pub(crate) fn succ(&self, id: Id) -> Id {
        self.nodi[id as usize].succ
    }

    pub(crate) fn e_testo(&self, id: Id) -> bool {
        matches!(self.nodi[id as usize].dati, Dati::Testo(_))
    }

    /// Il testo di un nodo di testo (`nodeValue`); vuoto per un elemento.
    pub(crate) fn dati(&self, id: Id) -> &str {
        match &self.nodi[id as usize].dati {
            Dati::Testo(t) => t,
            Dati::Elemento(_) => "",
        }
    }

    pub(crate) fn imposta_dati(&mut self, id: Id, nuovo: String) {
        if let Dati::Testo(t) = &mut self.nodi[id as usize].dati {
            *t = nuovo;
        }
    }

    pub(crate) fn modifica_dati(&mut self, id: Id, f: impl FnOnce(&mut String)) {
        if let Dati::Testo(t) = &mut self.nodi[id as usize].dati {
            f(t);
        }
    }

    /// L'elemento, se il nodo lo è.
    pub(crate) fn el(&self, id: Id) -> Option<&Elemento> {
        if id == NESSUNO {
            return None;
        }
        match &self.nodi[id as usize].dati {
            Dati::Elemento(e) => Some(e),
            Dati::Testo(_) => None,
        }
    }

    pub(crate) fn tag(&self, id: Id) -> Option<Tag> {
        self.el(id).map(|e| e.tag)
    }

    pub(crate) fn attr(&self, id: Id, nome: &str) -> Option<&str> {
        self.el(id).and_then(|e| e.attr(nome))
    }

    /// I figli, in ordine.
    pub(crate) fn figli(&self, id: Id) -> Figli<'_> {
        Figli {
            albero: self,
            corrente: self.primo(id),
        }
    }

    /// `textContent`.
    pub(crate) fn contenuto_testo(&self, id: Id) -> String {
        let mut fuori = String::new();
        self.accoda_testo(id, &mut fuori);
        fuori
    }

    fn accoda_testo(&self, id: Id, fuori: &mut String) {
        match &self.nodi[id as usize].dati {
            Dati::Testo(t) => fuori.push_str(t),
            Dati::Elemento(_) => {
                for f in self.figli(id) {
                    self.accoda_testo(f, fuori);
                }
            }
        }
    }

    /// I discendenti (non il nodo stesso), in ordine di documento.
    pub(crate) fn discendenti(&self, id: Id) -> Vec<Id> {
        let mut fuori = Vec::new();
        self.raccogli(id, &mut fuori);
        fuori
    }

    fn raccogli(&self, id: Id, fuori: &mut Vec<Id>) {
        for f in self.figli(id) {
            fuori.push(f);
            self.raccogli(f, fuori);
        }
    }

    /// Il primo discendente (in ordine di documento) che soddisfa la condizione.
    pub(crate) fn trova(&self, id: Id, condizione: &dyn Fn(&Albero, Id) -> bool) -> Option<Id> {
        for f in self.figli(id) {
            if condizione(self, f) {
                return Some(f);
            }
            if let Some(t) = self.trova(f, condizione) {
                return Some(t);
            }
        }
        None
    }

    /// Vero se un discendente soddisfa la condizione.
    pub(crate) fn ha_discendente(&self, id: Id, condizione: &dyn Fn(&Albero, Id) -> bool) -> bool {
        self.trova(id, condizione).is_some()
    }

    /// `closest(tag)`: l'elemento stesso o il suo più vicino antenato con questo tag.
    pub(crate) fn closest(&self, id: Id, tag: Tag) -> Option<Id> {
        let mut g = id;
        while g != NESSUNO {
            if self.tag(g) == Some(tag) {
                return Some(g);
            }
            g = self.genitore(g);
        }
        None
    }
}

pub(crate) struct Figli<'a> {
    albero: &'a Albero,
    corrente: Id,
}

impl Iterator for Figli<'_> {
    type Item = Id;
    fn next(&mut self) -> Option<Id> {
        if self.corrente == NESSUNO {
            return None;
        }
        let id = self.corrente;
        self.corrente = self.albero.succ(id);
        Some(id)
    }
}
