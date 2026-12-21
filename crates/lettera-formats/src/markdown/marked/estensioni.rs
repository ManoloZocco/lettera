//! Le estensioni di marked di Lettera (`src/lib/markdown.ts`, il blocco `marked.use({ extensions })`):
//! callout, formule, evidenziato, apice e pedice, note, variabili, colonne.
//!
//! `marked.use` le mette con `unshift` nell'ordine in cui sono scritte: **la prima provata è
//! l'ultima registrata**. Quindi il lexer prova, in blocco, `layoutColumn`, `layoutRow`,
//! `footnoteDef`, `mathBlock`, `callout`, e in linea `variable`, `footnoteRef`, `subscript`,
//! `superscript`, `highlight`, `mathInline`. Le funzioni `start` (dove un'estensione potrebbe
//! cominciare, per non lasciarla mangiare al paragrafo) invece si accodano nell'ordine di
//! registrazione.

use super::js16::{self as js, U};
use super::lexer::{Lexer, Prossimi, R};
use super::regole::Re;
use super::token::Tok;

/// Il minimo fra le funzioni `start` delle estensioni di blocco, su `src`: il testo meno il primo
/// carattere, che comincia a `qui`. `startInParagraph(src, mark)` cerca solo fino alla prima riga
/// vuota: qui si confrontano le posizioni.
pub(super) fn inizio_blocco_estensione(src: &[u16], qui: usize, prossimi: &mut Prossimi) -> Option<usize> {
    // callout: `src.match(/^> \[!/)?.index`; mathBlock: `src.match(/^\$\$/)?.index`
    if js::inizia(src, "> [!") || js::inizia(src, "$$") {
        return Some(0);
    }
    // footnoteDef: `startInParagraph(src, /\[\^[\w-]+\]:/)`
    let nota = prossimi.nota.da(qui, || super::manuali::inizio_nota(src));
    // layoutRow e layoutColumn: `startInParagraph(src, /:::/)`
    let colonne = prossimi.colonne.da(qui, || js::cerca(src, ":::"));
    let primo = nota.min(colonne);
    let fine = prossimi.riga_vuota.da(qui, || super::manuali::riga_vuota(src));
    (primo < fine).then(|| primo - qui)
}

/// Da `src`, che comincia con un'apertura, fino alla `:::` che la chiude: il testo grezzo e il
/// contenuto. `None` se non si chiude.
fn corpo_di_colonne(src: &[u16]) -> Option<(U, U)> {
    let mut profondita = 0i32;
    let mut righe = Vec::new();
    for riga in src.split(|&c| c == 0x0a) {
        righe.push(riga);
        let riga = js::trim(riga);
        if js::inizia(riga, "::: layout-row") || js::inizia(riga, "::: layout-column") {
            profondita += 1;
        } else if js::uguale(riga, ":::") {
            profondita -= 1;
            if profondita == 0 {
                let raw = js::unisci(righe.iter().copied());
                let contenuto = js::unisci(righe[1..righe.len() - 1].iter().copied());
                return Some((raw, contenuto));
            }
        }
    }
    None
}

/// Un'estensione che comincia con `inizio` e di cui serve solo il primo gruppo della regola.
fn con_un_gruppo(src: &[u16], inizio: &str, regola: &Re, tok: impl FnOnce(U, U) -> Tok) -> Option<Tok> {
    if !js::inizia(src, inizio) {
        return None;
    }
    let m = regola.cerca(src)?;
    Some(tok(m.tutto().to_vec(), m.gv(1).to_vec()))
}

impl Lexer<'_> {
    /// `this.options.extensions.block`, nell'ordine di prova.
    pub fn estensioni_di_blocco(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if let Some(t) = self.layout(src)? {
            return Ok(Some(t));
        }
        if let Some(t) = self.footnote_def(src)? {
            return Ok(Some(t));
        }
        if let Some(t) = self.math_block(src) {
            return Ok(Some(t));
        }
        self.callout(src)
    }

    /// `this.options.extensions.inline`, nell'ordine di prova.
    pub fn estensioni_in_linea(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        let prima = con_un_gruppo(src, "{{", &r.e_variable, |raw, key| Tok::Variable { raw, key })
            .or_else(|| con_un_gruppo(src, "[^", &r.e_footnote_ref, |raw, label| Tok::FootnoteRef { raw, label }))
            .or_else(|| con_un_gruppo(src, "~", &r.e_subscript, |raw, text| Tok::Subscript { raw, text }))
            .or_else(|| con_un_gruppo(src, "^", &r.e_superscript, |raw, text| Tok::Superscript { raw, text }));
        if prima.is_some() {
            return Ok(prima);
        }
        if let Some(t) = self.highlight(src)? {
            return Ok(Some(t));
        }
        Ok(con_un_gruppo(src, "$", &r.e_math_inline, |raw, text| Tok::MathInline { raw, text }))
    }

    /// `layoutColumn` e `layoutRow`: la stessa lettura, con due aperture che si escludono.
    fn layout(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::inizia(src, ":::") {
            return Ok(None);
        }
        let colonna = self.r.e_layout_column_apertura.cerca(src);
        if colonna.is_none() && !self.r.e_layout_row_apertura.prova(src) {
            return Ok(None);
        }
        let Some((raw, contenuto)) = corpo_di_colonne(src) else {
            return Ok(None);
        };
        let mut tokens = Vec::new();
        self.block_tokens(&contenuto, &mut tokens, false)?;
        Ok(Some(match colonna {
            Some(m) => Tok::LayoutColumn { raw, width: m.gv(1).to_vec(), tokens },
            None => Tok::LayoutRow { raw, tokens },
        }))
    }

    fn footnote_def(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::inizia(src, "[^") {
            return Ok(None);
        }
        let r = self.r;
        let Some(m) = r.e_footnote_def.cerca(src) else {
            return Ok(None);
        };
        // Le righe di continuazione si uniscono: `.replace(/\n\s*/g, " ").trim()`.
        let unito = r.e_note_a_capo.sostituisci_tutto(m.gv(2), |_, f| f.push(0x20));
        let testo = js::trim(&unito);
        let mut tokens = Vec::new();
        self.inline_tokens(testo, &mut tokens)?;
        Ok(Some(Tok::FootnoteDef {
            raw: m.tutto().to_vec(),
            label: m.gv(1).to_vec(),
            tokens,
        }))
    }

    fn math_block(&self, src: &[u16]) -> Option<Tok> {
        if !js::inizia(src, "$$") {
            return None;
        }
        let m = self.r.e_math_block.cerca(src)?;
        Some(Tok::MathBlock {
            raw: m.tutto().to_vec(),
            text: js::trim(m.gv(1)).to_vec(),
        })
    }

    fn callout(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::inizia(src, "> [!") {
            return Ok(None);
        }
        let r = self.r;
        let Some(m) = r.e_callout.cerca(src) else {
            return Ok(None);
        };
        let titolo = m.g(2).map(js::trim);
        let corpo_grezzo = r.e_callout_citazione.togli_tutto(m.gv(3));
        let corpo = js::trim(&corpo_grezzo);
        // Il titolo è un paragrafo in grassetto a sé, come lo mostrano GitHub e Obsidian.
        let contenuto: U = match titolo {
            Some(t) if !t.is_empty() => [js::u("**"), t.to_vec(), js::u("**\n\n"), corpo.to_vec()].concat(),
            _ => corpo.to_vec(),
        };
        let mut tokens = Vec::new();
        self.block_tokens(&contenuto, &mut tokens, false)?;
        Ok(Some(Tok::Callout {
            raw: m.tutto().to_vec(),
            kind: js::minuscolo(m.gv(1)),
            tokens,
        }))
    }

    fn highlight(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::inizia(src, "==") {
            return Ok(None);
        }
        let Some(m) = self.r.e_highlight.cerca(src) else {
            return Ok(None);
        };
        let mut tokens = Vec::new();
        self.inline_tokens(m.gv(1), &mut tokens)?;
        Ok(Some(Tok::Highlight {
            raw: m.tutto().to_vec(),
            tokens,
        }))
    }
}
