//! Da Markdown a HTML, byte per byte come `marked` 17.0.6 con le estensioni di Lettera
//! (`marked.parse(md)` dopo l'import di `src/lib/markdown.ts`), difetti compresi. È la prima metà
//! della lettura di un `.md` (task 5a della Fase 1): dall'HTML in poi (DOMPurify, schede,
//! `DOMParser` di ProseMirror) si occupa la seconda.
//!
//! È il porting di `marked` (<https://github.com/markedjs/marked>, licenza MIT: Copyright (c)
//! 2018+ MarkedJS, Copyright (c) 2011-2018 Christopher Jeffrey) con gli stessi nomi e la stessa
//! struttura, file per file:
//!
//! | qui | in marked |
//! | --- | --- |
//! | `lexer` | `Lexer.ts` |
//! | `tokenizer` | `Tokenizer.ts` |
//! | `render` | `Parser.ts`, `Renderer.ts`, `TextRenderer.ts` |
//! | `estensioni` | le estensioni di `src/lib/markdown.ts` |
//! | `regole`, `regole_generate` | `rules.ts`, già espanse (`bun run marked:regole`) |
//! | `manuali` | niente: le poche regole riscritte a mano per la velocità, con la prova di uguaglianza a `regress` |
//!
//! Il tetto di profondità è 100 livelli (`lexer::PROFONDITA_MASSIMA`): oltre si restituisce
//! `Errore::TroppoAnnidato`, dove marked andrebbe in overflow dello stack di JavaScript.
//!
//! Le stringhe sono UTF-16 (`js16`), perché marked taglia e misura per unità di JavaScript. Le
//! espressioni regolari sono ECMAScript, eseguite da `regress` direttamente sulle unità UTF-16.
//! Non si portano i rami `pedantic` e `breaks`: l'app usa le opzioni di default.

mod estensioni;
mod js16;
mod lexer;
mod manuali;
mod regole;
// Tutte le regole di marked, anche quelle che la porta non usa (`pedantic`, `breaks`): il file si
// rigenera con `bun run marked:regole`, a mano non si tocca.
#[allow(clippy::all, dead_code)]
mod regole_generate;
mod render;
mod token;
mod tokenizer;

use std::fmt;

/// Perché un Markdown non diventa HTML. Solo `TroppoAnnidato` dipende dal documento: gli altri
/// sono difetti del porting, o gli errori che `marked` stesso può lanciare.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Errore {
    /// Una regola non compila (non deve succedere: lo prova un test).
    Regola { nome: String, messaggio: String },
    /// Il testo è annidato oltre il limite (citazioni, elenchi o enfasi dentro altre): marked
    /// qui va in errore di pila, e il Rust risponde con un errore invece di chiudere l'app.
    TroppoAnnidato,
    /// `marked` lancia «Infinite loop on byte N»: nessun tokenizer consuma il testo.
    CicloInfinito(u16),
    /// `marked` lancia «Token with "…" type was not found».
    TokenSconosciuto(&'static str),
    /// Una condizione che nel TypeScript lancerebbe un `TypeError`.
    Interno(&'static str),
}

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Errore::Regola { nome, messaggio } => write!(f, "la regola «{nome}» non compila: {messaggio}"),
            Errore::TroppoAnnidato => f.write_str("il testo è annidato troppo in profondità"),
            Errore::CicloInfinito(b) => write!(f, "Infinite loop on byte: {b}"),
            Errore::TokenSconosciuto(t) => write!(f, "Token with \"{t}\" type was not found."),
            Errore::Interno(m) => write!(f, "errore interno: {m}"),
        }
    }
}

impl std::error::Error for Errore {}

/// L'HTML che `marked.parse(md, { async: false })` dà con le estensioni di Lettera.
///
/// Come in `markdownToHtml`, l'indice delle note parte da 1 a ogni chiamata. I mezzi surrogati
/// che marked può produrre tagliando un'emoji diventano U+FFFD (`toWellFormed`).
///
/// Non è ancora l'HTML che entra nell'editor: `markdownToHtml` poi riporta i commenti `<!-- img:… -->`
/// negli attributi delle immagini, e **dopo** sanifica (la sanificazione toglie i commenti).
///
/// Un testo annidato vicino al tetto usa circa 0,4 MB di pila in release e 4 MB in debug: più dei
/// 2 MB di un thread di Rust, se si compila in debug.
pub fn html_di_marked(md: &str) -> Result<String, Errore> {
    let r = regole::regole()?;
    let sorgente = js16::u(md);
    let mut lexer = lexer::Lexer::nuovo(r);
    let tokens = lexer.lex(&sorgente)?;
    let mut parser = render::Parser::nuovo(&lexer.liste, r);
    let mut fuori = js16::U::new();
    parser.parse(&tokens, &mut fuori)?;
    Ok(js16::testo(&fuori))
}
