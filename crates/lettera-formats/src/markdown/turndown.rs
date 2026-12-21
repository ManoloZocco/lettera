//! Il nucleo di turndown 7.2.5 (`node_modules/turndown/lib/turndown.browser.es.js`), portato sull'albero
//! di `albero.rs`: collasso degli spazi, spazi ai bordi, blocchi vuoti, escape, giunzione e
//! rifinitura. Le regole che trasformano i singoli elementi stanno in `regole.rs`.
//!
//! Il numero di riga che segue ogni funzione è della versione 7.2.5 del file sopra.

use super::albero::{Albero, Id, Tag, NESSUNO};
use super::js;

pub(super) struct Convertitore {
    pub(super) albero: Albero,
    /// La radice con cui sta lavorando turndown: l'elemento `x-turndown` all'inizio, la cella di una
    /// tabella o il testo di una nota quando una regola richiama turndown sul suo `innerHTML`.
    /// I suoi figli hanno come genitore «la radice», non l'elemento reale.
    pub(super) radice: Id,
}

/// `collapseWhitespace` (turndown.browser.es.js:330-420, adattata da collapse-whitespace).
pub(super) fn collassa_spazi(albero: &mut Albero, elemento: Id) {
    if albero.primo(elemento) == NESSUNO || albero.tag(elemento) == Some(Tag::Pre) {
        return;
    }
    let mut testo_prec = NESSUNO;
    let mut mantieni_spazio_iniziale = false;
    let mut prec = NESSUNO;
    let mut nodo = prossimo(albero, prec, elemento);
    while nodo != elemento {
        if albero.e_testo(nodo) {
            let mut testo = comprimi_spazi_ascii(albero.dati(nodo));
            if (testo_prec == NESSUNO || albero.dati(testo_prec).ends_with(' '))
                && !mantieni_spazio_iniziale
                && testo.starts_with(' ')
            {
                testo.remove(0);
            }
            if testo.is_empty() {
                nodo = rimuovi(albero, nodo);
                continue;
            }
            albero.imposta_dati(nodo, testo);
            testo_prec = nodo;
        } else {
            let tag = albero.tag(nodo);
            if tag.is_some_and(|t| t.blocco()) || tag == Some(Tag::Br) {
                if testo_prec != NESSUNO {
                    togli_uno_spazio_finale(albero, testo_prec);
                }
                testo_prec = NESSUNO;
                mantieni_spazio_iniziale = false;
            } else if tag.is_some_and(|t| t.vuoto()) || tag == Some(Tag::Pre) {
                testo_prec = NESSUNO;
                mantieni_spazio_iniziale = true;
            } else if testo_prec != NESSUNO {
                mantieni_spazio_iniziale = false;
            }
        }
        let successivo = prossimo(albero, prec, nodo);
        prec = nodo;
        nodo = successivo;
    }
    if testo_prec != NESSUNO {
        togli_uno_spazio_finale(albero, testo_prec);
        if albero.dati(testo_prec).is_empty() {
            rimuovi(albero, testo_prec);
        }
    }
}

/// `data.replace(/[ \r\n\t]+/g, ' ')`.
fn comprimi_spazi_ascii(s: &str) -> String {
    let mut fuori = String::with_capacity(s.len());
    let mut in_spazio = false;
    for c in s.chars() {
        if js::spazio_ascii(c) {
            if !in_spazio {
                fuori.push(' ');
            }
            in_spazio = true;
        } else {
            fuori.push(c);
            in_spazio = false;
        }
    }
    fuori
}

/// `data.replace(/ $/, '')`.
fn togli_uno_spazio_finale(albero: &mut Albero, id: Id) {
    albero.modifica_dati(id, |t| {
        if t.ends_with(' ') {
            t.pop();
        }
    });
}

/// `remove(node)` (turndown.browser.es.js:424): toglie il nodo e dà il successivo.
fn rimuovi(albero: &mut Albero, id: Id) -> Id {
    let succ = albero.succ(id);
    let dopo = if succ != NESSUNO {
        succ
    } else {
        albero.genitore(id)
    };
    albero.rimuovi(id);
    dopo
}

/// `next(prev, current, isPre)` (turndown.browser.es.js:441).
fn prossimo(albero: &Albero, prec: Id, corrente: Id) -> Id {
    let e_pre = albero.tag(corrente) == Some(Tag::Pre);
    if (prec != NESSUNO && albero.genitore(prec) == corrente) || e_pre {
        let s = albero.succ(corrente);
        return if s != NESSUNO {
            s
        } else {
            albero.genitore(corrente)
        };
    }
    let p = albero.primo(corrente);
    if p != NESSUNO {
        return p;
    }
    let s = albero.succ(corrente);
    if s != NESSUNO {
        return s;
    }
    albero.genitore(corrente)
}

/// I testi vuoti non esistono dopo `innerHTML` e un nuovo parse: turndown richiama sé stesso
/// sull'`innerHTML` di una cella o di una nota, quindi i testi che il collasso ha lasciato vuoti
/// spariscono.
pub(super) fn togli_testi_vuoti(albero: &mut Albero, radice: Id) {
    let da_togliere: Vec<Id> = albero
        .discendenti(radice)
        .into_iter()
        .filter(|&d| albero.e_testo(d) && albero.dati(d).is_empty())
        .collect();
    for d in da_togliere {
        albero.rimuovi(d);
    }
}

/// `escapeMarkdown` (turndown.browser.es.js:61): le dodici sostituzioni di `markdownEscapes`,
/// una dopo l'altra. Quelle ancorate all'inizio (`^`) si escludono a vicenda e non dipendono
/// dalle altre, quindi si riducono a una sola scansione.
pub(super) fn escape(testo: &str) -> String {
    let mut fuori = String::with_capacity(testo.len() + 8);
    let mut resto = testo;
    let b = testo.as_bytes();
    // Le sostituzioni ancorate all'inizio del testo.
    if b.first() == Some(&b'-') {
        fuori.push_str("\\-");
        resto = &testo[1..];
    } else if let Some(dopo) = testo.strip_prefix("+ ") {
        fuori.push_str("\\+ ");
        resto = dopo;
    } else if b.first() == Some(&b'=') {
        let n = b.iter().take_while(|&&c| c == b'=').count();
        fuori.push('\\');
        fuori.push_str(&testo[..n]);
        resto = &testo[n..];
    } else if b.first() == Some(&b'#') {
        let n = b.iter().take_while(|&&c| c == b'#').count();
        if (1..=6).contains(&n) && b.get(n) == Some(&b' ') {
            fuori.push('\\');
            fuori.push_str(&testo[..=n]);
            resto = &testo[n + 1..];
        }
    } else if let Some(dopo) = testo.strip_prefix("~~~") {
        fuori.push_str("\\~~~");
        resto = dopo;
    } else if b.first() == Some(&b'>') {
        fuori.push_str("\\>");
        resto = &testo[1..];
    } else if b.first().is_some_and(u8::is_ascii_digit) {
        let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if b.get(n) == Some(&b'.') && b.get(n + 1) == Some(&b' ') {
            fuori.push_str(&testo[..n]);
            fuori.push_str("\\. ");
            resto = &testo[n + 2..];
        }
    }
    for c in resto.chars() {
        if matches!(c, '\\' | '*' | '`' | '[' | ']' | '_') {
            fuori.push('\\');
        }
        fuori.push(c);
    }
    fuori
}

/// `trimLeadingNewlines` e `trimTrailingNewlines` (turndown.browser.es.js:12-20).
fn senza_a_capo_iniziali(s: &str) -> &str {
    s.trim_start_matches('\n')
}
fn senza_a_capo_finali(s: &str) -> &str {
    s.trim_end_matches('\n')
}
pub(super) fn senza_a_capo(s: &str) -> &str {
    senza_a_capo_finali(senza_a_capo_iniziali(s))
}

/// `join(output, replacement)` (turndown.browser.es.js:727). L'originale tiene un array di pezzi
/// e guarda l'ultimo; con un'unica stringa l'effetto è lo stesso, perché l'ultimo pezzo non è mai
/// fatto di soli a capo preceduti da altri a capo.
pub(super) fn unisci(uscita: &mut String, sostituzione: &str) {
    let senza_coda = senza_a_capo_finali(uscita).len();
    let a_capo_coda = uscita.len() - senza_coda;
    let s2 = senza_a_capo_iniziali(sostituzione);
    let a_capo_nuovi = sostituzione.len() - s2.len();
    let n = a_capo_coda.max(a_capo_nuovi).min(2);
    uscita.truncate(senza_coda);
    for _ in 0..n {
        uscita.push('\n');
    }
    uscita.push_str(s2);
}

/// `postProcess` (turndown.browser.es.js:660): toglie `[\t\r\n]+` all'inizio e `[\t\r\n\s]+`
/// alla fine.
pub(super) fn rifinisci(uscita: &str) -> String {
    let inizio = uscita.trim_start_matches(['\t', '\r', '\n']);
    inizio
        .trim_end_matches(|c: char| js::spazio(c) || matches!(c, '\t' | '\r' | '\n'))
        .to_owned()
}

/// I bordi bianchi di una stringa: `edgeWhitespace` (turndown.browser.es.js:603).
pub(super) struct Bordi<'a> {
    pub(super) iniziale: &'a str,
    pub(super) iniziale_ascii: &'a str,
    pub(super) iniziale_non_ascii: &'a str,
    pub(super) finale: &'a str,
    pub(super) finale_non_ascii: &'a str,
    pub(super) finale_ascii: &'a str,
}

pub(super) fn bordi(s: &str) -> Bordi<'_> {
    let fine_ascii = s
        .char_indices()
        .find(|&(_, c)| !js::spazio_ascii(c))
        .map_or(s.len(), |(i, _)| i);
    let fine_spazi = s
        .char_indices()
        .find(|&(_, c)| !js::spazio(c))
        .map_or(s.len(), |(i, _)| i);
    if fine_spazi == s.len() {
        // Vuota o solo spazi: tutta la stringa è «iniziale»; il finale è vuoto.
        return Bordi {
            iniziale: s,
            iniziale_ascii: &s[..fine_ascii],
            iniziale_non_ascii: &s[fine_ascii..],
            finale: "",
            finale_non_ascii: "",
            finale_ascii: "",
        };
    }
    let inizio_finale = s
        .char_indices()
        .rev()
        .find(|&(_, c)| !js::spazio(c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let coda = &s[inizio_finale..];
    let inizio_ascii = coda
        .char_indices()
        .rev()
        .find(|&(_, c)| !js::spazio_ascii(c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    Bordi {
        iniziale: &s[..fine_spazi],
        iniziale_ascii: &s[..fine_ascii],
        iniziale_non_ascii: &s[fine_ascii..fine_spazi],
        finale: coda,
        finale_non_ascii: &coda[..inizio_ascii],
        finale_ascii: &coda[inizio_ascii..],
    }
}

/// Vero se l'ultimo carattere del testo di un fratello è uno spazio ASCII (`/ $/`) o il primo (`/^ /`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Lato {
    Sinistra,
    Destra,
}

impl Convertitore {
    /// `isBlank` (turndown.browser.es.js:589).
    pub(super) fn e_vuoto(&self, id: Id) -> bool {
        let Some(tag) = self.albero.tag(id) else {
            return false;
        };
        if tag.vuoto() || tag.significativo_se_vuoto() {
            return false;
        }
        !self.albero.ha_discendente(id, &|a, d| match a.tag(d) {
            None => a.dati(d).chars().any(|c| !js::spazio(c)),
            Some(t) => t.vuoto() || t.significativo_se_vuoto(),
        })
    }

    /// `isFlankedByWhitespace` (turndown.browser.es.js:633).
    fn con_spazio_accanto(&self, lato: Lato, id: Id) -> bool {
        let fratello = if lato == Lato::Sinistra {
            self.albero.prec(id)
        } else {
            self.albero.succ(id)
        };
        if fratello == NESSUNO {
            return false;
        }
        let verifica = |t: &str| {
            if lato == Lato::Sinistra {
                t.ends_with(' ')
            } else {
                t.starts_with(' ')
            }
        };
        if self.albero.e_testo(fratello) {
            verifica(self.albero.dati(fratello))
        } else if self.albero.tag(fratello).is_some_and(|t| !t.blocco()) {
            verifica(&self.albero.contenuto_testo(fratello))
        } else {
            false
        }
    }

    /// `flankingWhitespace` (turndown.browser.es.js:597): gli spazi che restano fuori dal
    /// delimitatore di un elemento in linea.
    pub(super) fn spazi_ai_bordi(&self, id: Id) -> (String, String) {
        if self.albero.tag(id).is_some_and(|t| t.blocco()) {
            return (String::new(), String::new());
        }
        let testo = self.albero.contenuto_testo(id);
        let b = bordi(&testo);
        let mut iniziale = b.iniziale;
        let mut finale = b.finale;
        if !b.iniziale_ascii.is_empty() && self.con_spazio_accanto(Lato::Sinistra, id) {
            iniziale = b.iniziale_non_ascii;
        }
        if !b.finale_ascii.is_empty() && self.con_spazio_accanto(Lato::Destra, id) {
            finale = b.finale_non_ascii;
        }
        (iniziale.to_owned(), finale.to_owned())
    }

    /// `node.isCode`: dentro un `<code>`, fino alla radice.
    fn in_codice(&self, id: Id) -> bool {
        let mut g = self.albero.genitore(id);
        while g != NESSUNO && g != self.radice {
            if self.albero.tag(g) == Some(Tag::Code) {
                return true;
            }
            g = self.albero.genitore(g);
        }
        false
    }

    /// `process` (turndown.browser.es.js:595-620): converte i figli di un nodo.
    pub(super) fn elabora(&mut self, genitore: Id) -> String {
        let mut uscita = String::new();
        let mut figlio = self.albero.primo(genitore);
        while figlio != NESSUNO {
            let sostituzione = if self.albero.e_testo(figlio) {
                let valore = self.albero.dati(figlio);
                if self.in_codice(figlio) || self.albero.tag(genitore) == Some(Tag::Code) {
                    valore.to_owned()
                } else {
                    escape(valore)
                }
            } else {
                self.sostituzione_per_nodo(figlio)
            };
            unisci(&mut uscita, &sostituzione);
            figlio = self.albero.succ(figlio);
        }
        uscita
    }

    /// Richiama turndown sull'`innerHTML` di un elemento (le regole delle tabelle e delle note
    /// lo fanno: `turndown.turndown(cell.innerHTML)`): una conversione con una nuova radice.
    pub(super) fn converti_figli(&mut self, elemento: Id) -> String {
        togli_testi_vuoti(&mut self.albero, elemento);
        if self.albero.primo(elemento) == NESSUNO {
            return String::new();
        }
        let salvata = self.radice;
        self.radice = elemento;
        let uscita = self.elabora(elemento);
        self.radice = salvata;
        rifinisci(&uscita)
    }
}

/// `TurndownService.turndown` su un albero già costruito: collasso degli spazi, conversione dei
/// figli della radice e rifinitura.
pub(super) fn converti(albero: Albero, radice: Id) -> String {
    let mut albero = albero;
    collassa_spazi(&mut albero, radice);
    let mut convertitore = Convertitore { albero, radice };
    let uscita = convertitore.elabora(radice);
    rifinisci(&uscita)
}
