//! Le tabulazioni nel Markdown: `src/lib/tab-characters.ts` (`protectTabs`, `restoreTabs`).
//!
//! HTML trasforma una tabulazione in uno spazio dove collassa gli spazi, e turndown fa lo stesso.
//! Prima di turndown le tabulazioni diventano segnaposto che non tocca; dopo, tornano come
//! tabulazione fra due parole, come `&#9;` dove Markdown le leggerebbe come rientro.

use super::albero::{Albero, Id, Tag};
use super::js;

/// Una tabulazione nel testo corrente. U+FDD0 e U+FDD1 sono non-caratteri: nessun documento li ha.
const TAB_TESTO: char = '\u{FDD0}';
/// Una tabulazione dentro il codice in linea, dove `&#9;` si vedrebbe così com'è.
const TAB_CODICE: char = '\u{FDD1}';
/// Una tabulazione in una voce di elenco, dove marked trasforma una tabulazione in spazi.
const TAB_ELENCO: char = '\u{FDD2}';

/// `protectTabs` (`tab-characters.ts:150`).
pub(super) fn proteggi(albero: &mut Albero, radice: Id) {
    let testi: Vec<Id> = albero
        .discendenti(radice)
        .into_iter()
        .filter(|&d| albero.e_testo(d) && albero.dati(d).contains('\t'))
        .collect();
    for t in testi {
        let genitore = albero.genitore(t);
        // `insidePre`
        if albero.closest(genitore, Tag::Pre).is_some() {
            continue;
        }
        let segnaposto = if albero.closest(genitore, Tag::Code).is_some() {
            TAB_CODICE
        } else if albero.closest(genitore, Tag::Li).is_some() {
            TAB_ELENCO
        } else {
            TAB_TESTO
        };
        let nuovo = albero.dati(t).replace('\t', &segnaposto.to_string());
        albero.imposta_dati(t, nuovo);
    }
}

/// `restoreTabs` (`tab-characters.ts:170`).
pub(super) fn ripristina(markdown: &str) -> String {
    if !markdown.contains([TAB_TESTO, TAB_CODICE, TAB_ELENCO]) {
        return markdown.to_owned();
    }
    let car: Vec<char> = markdown.chars().collect();
    let mut fuori = String::with_capacity(markdown.len());
    let mut i = 0;
    while i < car.len() {
        match car[i] {
            TAB_TESTO => {
                let inizio = i;
                while i < car.len() && car[i] == TAB_TESTO {
                    i += 1;
                }
                let prima = inizio.checked_sub(1).map(|p| car[p]);
                let dopo = car.get(i).copied();
                let fra_parole =
                    prima.is_some_and(|c| !js::spazio(c)) && dopo.is_some_and(|c| !js::spazio(c));
                for _ in inizio..i {
                    if fra_parole {
                        fuori.push('\t');
                    } else {
                        fuori.push_str("&#9;");
                    }
                }
            }
            TAB_CODICE => {
                fuori.push('\t');
                i += 1;
            }
            TAB_ELENCO => {
                fuori.push_str("&#9;");
                i += 1;
            }
            c => {
                fuori.push(c);
                i += 1;
            }
        }
    }
    fuori
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn tra_due_parole_resta_una_tabulazione() {
        assert_eq!(ripristina("a\u{FDD0}b"), "a\tb");
        assert_eq!(ripristina("a \u{FDD0}b"), "a &#9;b");
        assert_eq!(ripristina("\u{FDD0}\u{FDD0}b"), "&#9;&#9;b");
    }
}
