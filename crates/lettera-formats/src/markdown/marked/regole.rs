//! Le espressioni regolari di marked, compilate con `regress` (sintassi ECMAScript) e cercate
//! direttamente nelle stringhe UTF-16 di JavaScript.
//!
//! Quelle già espanse da marked stanno in `regole_generate.rs` (generato da `scripts/marked/regole.ts`);
//! qui ci sono il guscio che le esegue, l'insieme compilato una volta sola per processo, e i
//! modelli delle poche regole che marked costruisce a ogni chiamata (`listItemRegex`,
//! `nextBulletRegex`, …): le loro varianti possibili sono poche e si compilano insieme alle altre.

use std::sync::OnceLock;

use super::js16::U;
use super::regole_generate as g;
use super::Errore;

/// Una regola: il sorgente e i flag di `RegExp`.
pub(super) struct Regola {
    pub nome: &'static str,
    pub sorgente: &'static str,
    pub flag: &'static str,
}

/// Un'espressione regolare compilata.
pub(super) struct Re {
    re: regress::Regex,
    unicode: bool,
    /// La regola è ancorata all'inizio del testo, ed è compilata come `regola|()`.
    ancorata: bool,
}

/// Una corrispondenza, con i gruppi come sottostringhe del testo.
pub(super) struct Cat<'t> {
    t: &'t [u16],
    m: regress::Match,
}

impl<'t> Cat<'t> {
    /// `match[0]`.
    pub fn tutto(&self) -> &'t [u16] {
        &self.t[self.m.range()]
    }
    /// `match.index`.
    pub fn inizio(&self) -> usize {
        self.m.start()
    }
    /// L'indice dopo la fine (`lastIndex` di una regola globale).
    pub fn fine(&self) -> usize {
        self.m.end()
    }
    /// `match[i]`; `None` è `undefined` (un gruppo che non ha partecipato).
    pub fn g(&self, i: usize) -> Option<&'t [u16]> {
        self.m.group(i).map(|r| &self.t[r])
    }
    /// `match[i]` quando il gruppo c'è sempre.
    pub fn gv(&self, i: usize) -> &'t [u16] {
        self.g(i).unwrap_or(&[])
    }
    /// Se `match[i]` è vero: presente e non vuoto.
    pub fn vero(&self, i: usize) -> bool {
        self.g(i).is_some_and(|s| !s.is_empty())
    }
}

impl Re {
    /// `regress` sulle stringhe UTF-16 non si accorge che una regola è ancorata: se fallisce
    /// all'inizio la riprova a ogni posizione, e ogni fallimento costa quanto il testo che resta
    /// (un elenco di 6000 voci costava 3,5 s invece di 35 ms). Con `regola|()` la prima prova
    /// riesce sempre: se ha preso l'ultimo gruppo, la regola non corrisponde.
    pub fn nuova(nome: &str, sorgente: &str, flag: &str) -> Result<Re, Errore> {
        let ancorata = !flag.contains('m') && tutta_ancorata(sorgente);
        // Anche i cicli pigri costano quanto il testo che resta: `regress` calcola subito fin dove
        // arriverebbe `[\s\S]*?`. Con un'alternativa dentro il ciclo avanza un'unità alla volta.
        let sorgente = &sorgente.replace(r"[\s\S]*?", r"(?:\s|\S)*?");
        let compilata = if ancorata {
            regress::Regex::with_flags(&format!("{sorgente}|()"), flag)
        } else {
            regress::Regex::with_flags(sorgente, flag)
        };
        let re = compilata.map_err(|e| Errore::Regola {
            nome: nome.to_owned(),
            messaggio: e.to_string(),
        })?;
        Ok(Re {
            re,
            unicode: flag.contains('u'),
            ancorata,
        })
    }

    fn da_regola(r: &Regola) -> Result<Re, Errore> {
        Re::nuova(r.nome, r.sorgente, r.flag)
    }

    /// `re.exec(testo)` partendo dall'indice `da` (`lastIndex`).
    pub fn exec<'t>(&self, t: &'t [u16], da: usize) -> Option<Cat<'t>> {
        if da > t.len() {
            return None;
        }
        self.re
            .find_from_utf16(t, da)
            .next()
            .filter(|m| !(self.ancorata && m.captures.last().is_some_and(Option::is_some)))
            .map(|m| Cat { t, m })
    }

    /// `re.exec(testo)` da capo (regola senza `g`, o con `lastIndex` a zero).
    pub fn cerca<'t>(&self, t: &'t [u16]) -> Option<Cat<'t>> {
        self.exec(t, 0)
    }

    /// `re.test(testo)`.
    pub fn prova(&self, t: &[u16]) -> bool {
        self.exec(t, 0).is_some()
    }

    /// `testo.replace(re, sostituto)` con una regola globale: ogni corrispondenza (le vuote
    /// avanzano di una unità, o di un punto di codice con `u`) è sostituita da `sostituto`.
    pub fn sostituisci_tutto(&self, t: &[u16], mut sostituto: impl FnMut(&Cat<'_>, &mut U)) -> U {
        let mut fuori = U::with_capacity(t.len());
        let mut ultimo = 0;
        let mut da = 0;
        while let Some(c) = self.exec(t, da) {
            fuori.extend_from_slice(&t[ultimo..c.inizio()]);
            sostituto(&c, &mut fuori);
            ultimo = c.fine();
            da = if c.fine() == c.inizio() {
                // Una corrispondenza vuota non avanza: AdvanceStringIndex.
                let passo = if self.unicode && super::js16::lunghezza_primo_punto(&t[c.fine().min(t.len())..]) == 2 {
                    2
                } else {
                    1
                };
                fuori.extend_from_slice(&t[c.fine()..(c.fine() + passo).min(t.len())]);
                ultimo = (c.fine() + passo).min(t.len());
                c.fine() + passo
            } else {
                c.fine()
            };
        }
        fuori.extend_from_slice(&t[ultimo.min(t.len())..]);
        fuori
    }

    /// `testo.replace(re, "")` con una regola globale.
    pub fn togli_tutto(&self, t: &[u16]) -> U {
        self.sostituisci_tutto(t, |_, _| {})
    }
}

/// Vero se ogni alternativa di primo livello comincia con `^`: la regola, senza il flag `m`, può
/// corrispondere solo all'inizio del testo.
fn tutta_ancorata(sorgente: &str) -> bool {
    let mut inizio_alternativa = true;
    let mut livello = 0usize;
    let mut in_classe = false;
    let mut caratteri = sorgente.chars();
    while let Some(c) = caratteri.next() {
        if std::mem::take(&mut inizio_alternativa) && c != '^' {
            return false;
        }
        match c {
            '\\' => drop(caratteri.next()),
            ']' => in_classe = false,
            _ if in_classe => {}
            '[' => in_classe = true,
            '(' => livello += 1,
            ')' => livello = livello.saturating_sub(1),
            '|' if livello == 0 => inizio_alternativa = true,
            _ => {}
        }
    }
    !inizio_alternativa
}

/// Per la forma `{0,N}` di `nextBulletRegex` e simili: `N = min(3, indent - 1)`, quindi 0..=3.
pub(super) const VARIANTI_RIENTRO: usize = 4;

/// I punti di partenza possibili di un elenco: `\*`, `\+`, `\-`, `\d{1,9}\.`, `\d{1,9}\)`.
pub(super) const PUNTATORI: [&str; 5] = [r"\*", r"\+", r"\-", r"\d{1,9}\.", r"\d{1,9}\)"];

macro_rules! regole {
    ($($campo:ident => $costante:expr,)*) => {
        /// Tutte le regole compilate.
        pub(super) struct Regole {
            $(pub $campo: Re,)*
            /// `listItemRegex(bull)`, per i cinque punti di partenza.
            pub voce_elenco: [Re; 5],
            /// `nextBulletRegex(indent)` ecc.: una per ogni `min(3, indent - 1)`.
            pub prossimo_puntatore: [Re; VARIANTI_RIENTRO],
            pub hr_rientrato: [Re; VARIANTI_RIENTRO],
            pub recinti_inizio: [Re; VARIANTI_RIENTRO],
            pub titolo_inizio: [Re; VARIANTI_RIENTRO],
            pub html_inizio: [Re; VARIANTI_RIENTRO],
            pub citazione_inizio: [Re; VARIANTI_RIENTRO],
        }

        impl Regole {
            fn compila() -> Result<Regole, Errore> {
                Ok(Regole {
                    $($campo: Re::da_regola(&$costante)?,)*
                    voce_elenco: [
                        voce_elenco(PUNTATORI[0])?,
                        voce_elenco(PUNTATORI[1])?,
                        voce_elenco(PUNTATORI[2])?,
                        voce_elenco(PUNTATORI[3])?,
                        voce_elenco(PUNTATORI[4])?,
                    ],
                    prossimo_puntatore: per_rientro(|n| format!(r"^ {{0,{n}}}(?:[*+-]|\d{{1,9}}[.)])((?:[ \t][^\n]*)?(?:\n|$))"), "")?,
                    hr_rientrato: per_rientro(|n| format!(r"^ {{0,{n}}}((?:- *){{3,}}|(?:_ *){{3,}}|(?:\* *){{3,}})(?:\n+|$)"), "")?,
                    recinti_inizio: per_rientro(|n| format!(r"^ {{0,{n}}}(?:```|~~~)"), "")?,
                    titolo_inizio: per_rientro(|n| format!(r"^ {{0,{n}}}#"), "")?,
                    html_inizio: per_rientro(|n| format!(r"^ {{0,{n}}}<(?:[a-z].*>|!--)"), "i")?,
                    citazione_inizio: per_rientro(|n| format!(r"^ {{0,{n}}}>"), "")?,
                })
            }
        }
    };
}

fn voce_elenco(bull: &str) -> Result<Re, Errore> {
    Re::nuova(
        "voce_elenco",
        &format!(r"^( {{0,3}}{bull})((?:[\t ][^\n]*)?(?:\n|$))"),
        "",
    )
}

fn per_rientro(modello: impl Fn(usize) -> String, flag: &str) -> Result<[Re; VARIANTI_RIENTRO], Errore> {
    Ok([
        Re::nuova("rientro", &modello(0), flag)?,
        Re::nuova("rientro", &modello(1), flag)?,
        Re::nuova("rientro", &modello(2), flag)?,
        Re::nuova("rientro", &modello(3), flag)?,
    ])
}

regole! {
    // blocco (`Lexer.rules.block.gfm`)
    b_blockquote => g::BLOCK_BLOCKQUOTE,
    b_code => g::BLOCK_CODE,
    b_def => g::BLOCK_DEF,
    b_fences => g::BLOCK_FENCES,
    b_heading => g::BLOCK_HEADING,
    b_hr => g::BLOCK_HR,
    b_html => g::BLOCK_HTML,
    b_lheading => g::BLOCK_LHEADING,
    b_list => g::BLOCK_LIST,
    b_newline => g::BLOCK_NEWLINE,
    b_paragraph => g::BLOCK_PARAGRAPH,
    b_table => g::BLOCK_TABLE,
    b_text => g::BLOCK_TEXT,
    // in linea (`Lexer.rules.inline.gfm`)
    i_backpedal => g::INLINE_BACKPEDAL,
    i_any_punctuation => g::INLINE_ANY_PUNCTUATION,
    i_autolink => g::INLINE_AUTOLINK,
    i_block_skip => g::INLINE_BLOCK_SKIP,
    i_br => g::INLINE_BR,
    i_code => g::INLINE_CODE,
    i_del_ldelim => g::INLINE_DEL_LDELIM,
    i_del_rdelim => g::INLINE_DEL_RDELIM,
    i_em_strong_ldelim => g::INLINE_EM_STRONG_LDELIM,
    i_em_strong_rdelim_ast => g::INLINE_EM_STRONG_RDELIM_AST,
    i_em_strong_rdelim_und => g::INLINE_EM_STRONG_RDELIM_UND,
    i_escape => g::INLINE_ESCAPE,
    i_link => g::INLINE_LINK,
    i_nolink => g::INLINE_NOLINK,
    i_punctuation => g::INLINE_PUNCTUATION,
    i_reflink => g::INLINE_REFLINK,
    i_reflink_search => g::INLINE_REFLINK_SEARCH,
    i_tag => g::INLINE_TAG,
    i_url => g::INLINE_URL,
    // piccole regole di servizio (`tokenizer.rules.other`)
    o_code_remove_indent => g::OTHER_CODE_REMOVE_INDENT,
    o_output_link_replace => g::OTHER_OUTPUT_LINK_REPLACE,
    o_indent_code_compensation => g::OTHER_INDENT_CODE_COMPENSATION,
    o_beginning_space => g::OTHER_BEGINNING_SPACE,
    o_ending_hash => g::OTHER_ENDING_HASH,
    o_ending_space_char => g::OTHER_ENDING_SPACE_CHAR,
    o_non_space_char => g::OTHER_NON_SPACE_CHAR,
    o_starting_space_char => g::OTHER_STARTING_SPACE_CHAR,
    o_multiple_space_global => g::OTHER_MULTIPLE_SPACE_GLOBAL,
    o_blank_line => g::OTHER_BLANK_LINE,
    o_double_blank_line => g::OTHER_DOUBLE_BLANK_LINE,
    o_blockquote_start => g::OTHER_BLOCKQUOTE_START,
    o_blockquote_setext_replace => g::OTHER_BLOCKQUOTE_SETEXT_REPLACE,
    o_blockquote_setext_replace2 => g::OTHER_BLOCKQUOTE_SETEXT_REPLACE2,
    o_list_is_task => g::OTHER_LIST_IS_TASK,
    o_list_replace_task => g::OTHER_LIST_REPLACE_TASK,
    o_list_task_checkbox => g::OTHER_LIST_TASK_CHECKBOX,
    o_any_line => g::OTHER_ANY_LINE,
    o_href_brackets => g::OTHER_HREF_BRACKETS,
    o_table_delimiter => g::OTHER_TABLE_DELIMITER,
    o_table_align_chars => g::OTHER_TABLE_ALIGN_CHARS,
    o_table_row_blank_line => g::OTHER_TABLE_ROW_BLANK_LINE,
    o_table_align_right => g::OTHER_TABLE_ALIGN_RIGHT,
    o_table_align_center => g::OTHER_TABLE_ALIGN_CENTER,
    o_table_align_left => g::OTHER_TABLE_ALIGN_LEFT,
    o_start_a_tag => g::OTHER_START_ATAG,
    o_end_a_tag => g::OTHER_END_ATAG,
    o_start_pre_script_tag => g::OTHER_START_PRE_SCRIPT_TAG,
    o_end_pre_script_tag => g::OTHER_END_PRE_SCRIPT_TAG,
    o_start_angle_bracket => g::OTHER_START_ANGLE_BRACKET,
    o_end_angle_bracket => g::OTHER_END_ANGLE_BRACKET,
    o_unicode_alpha_numeric => g::OTHER_UNICODE_ALPHA_NUMERIC,
    o_slash_pipe => g::OTHER_SLASH_PIPE,
    // le regole delle estensioni di Lettera (`src/lib/markdown.ts`)
    e_callout => lettera::CALLOUT,
    e_math_inline => lettera::MATH_INLINE,
    e_highlight => lettera::HIGHLIGHT,
    e_superscript => lettera::SUPERSCRIPT,
    e_subscript => lettera::SUBSCRIPT,
    e_footnote_ref => lettera::FOOTNOTE_REF,
    e_footnote_def => lettera::FOOTNOTE_DEF,
    e_variable => lettera::VARIABLE,
    e_layout_row_apertura => lettera::LAYOUT_ROW_APERTURA,
    e_layout_column_apertura => lettera::LAYOUT_COLUMN_APERTURA,
    e_math_block => lettera::MATH_BLOCK,
    e_note_a_capo => lettera::NOTE_A_CAPO,
    e_callout_citazione => lettera::CALLOUT_CITAZIONE,
    e_task_checkbox => lettera::TASK_CHECKBOX,
}

/// Le regole delle estensioni di Lettera (`src/lib/markdown.ts`), con il sorgente com'è nel TypeScript.
pub(super) mod lettera {
    use super::Regola;

    macro_rules! r {
        ($id:ident, $nome:literal, $sorgente:literal, $flag:literal) => {
            pub(in super::super) const $id: Regola = Regola {
                nome: $nome,
                sorgente: $sorgente,
                flag: $flag,
            };
        };
    }

    // `CALLOUT_LINE` (markdown.ts:108), con `CALLOUT_TYPES.join("|")`.
    r!(CALLOUT, "callout", r"^> \[!(note|info|tip|success|important|warning|caution|error)\](?: +([^\n]*))?(?:\n|$)((?:>(?: .*)?(?:\n|$))*)", "i");
    r!(MATH_INLINE, "mathInline", r"^\$(?=[^\s$])([^$\n]*?[^\s\\])\$(?!\d)", "");
    r!(HIGHLIGHT, "highlight", r"^==([^=]+)==", "");
    r!(SUPERSCRIPT, "superscript", r"^\^([^^\s]+?)\^", "");
    r!(SUBSCRIPT, "subscript", r"^~([^~\s]+?)~(?!~)", "");
    r!(FOOTNOTE_REF, "footnoteRef", r"^\[\^([\w-]+)\](?!:)", "");
    r!(FOOTNOTE_DEF, "footnoteDef", r"^\[\^([\w-]+)\]:\s+([^\n]+(?:\n(?!\[\^[\w-]+\]:|\n)[^\n]+)*)", "");
    // `startInParagraph(src, /\[\^[\w-]+\]:/)`: a mano in `manuali`; qui solo per la prova.
    #[cfg(test)]
    r!(FOOTNOTE_START, "footnoteDef.start", r"\[\^[\w-]+\]:", "");
    r!(VARIABLE, "variable", r"^\{\{\s*([a-zA-Z0-9_-]+)\s*\}\}", "");
    r!(LAYOUT_ROW_APERTURA, "layoutRow", r"^:::\s+layout-row[^\n]*\n", "");
    r!(LAYOUT_COLUMN_APERTURA, "layoutColumn", r#"^:::\s+layout-column(?:\s+\{width="([^"]+)"\})?[^\n]*\n"#, "");
    r!(MATH_BLOCK, "mathBlock", r"^\$\$\n([\s\S]*?)\n\$\$", "");
    // `src.search(/\n[ \t]*\n/)` di `startInParagraph`: a mano in `manuali`; qui solo per la prova.
    #[cfg(test)]
    r!(RIGA_VUOTA, "startInParagraph", r"\n[ \t]*\n", "");
    // `.replace(/\n\s*/g, " ")` della definizione di una nota.
    r!(NOTE_A_CAPO, "footnoteDef.capo", r"\n\s*", "g");
    // `.replace(/^> ?/gm, "")` del corpo di un callout.
    r!(CALLOUT_CITAZIONE, "callout.citazione", r"^> ?", "gm");
    // `.replace(/<input[^>]*type="checkbox"[^>]*>\s*/, "")` di `listitem`.
    r!(TASK_CHECKBOX, "listitem", r#"<input[^>]*type="checkbox"[^>]*>\s*"#, "");
}

/// Le regole compilate, una volta sola per processo. Se una non compila (non deve succedere:
/// lo prova un test) l'errore torna a chi chiama, e a ogni chiamata dopo.
pub(super) fn regole() -> Result<&'static Regole, Errore> {
    static REGOLE: OnceLock<Result<Regole, Errore>> = OnceLock::new();
    REGOLE
        .get_or_init(Regole::compila)
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    #[test]
    fn tutte_le_regole_compilano() {
        // Se una regola non compilasse in `regress` (una sintassi di V8 che non ha), lo dice qui,
        // con il nome, e non a metà di un documento.
        let r = regole().unwrap();
        assert!(r.b_paragraph.prova(&crate::markdown::marked::js16::u("a")));
    }

    #[test]
    fn le_regole_delle_estensioni_sono_quelle_del_typescript() {
        // Sono copiate a mano da `src/lib/markdown.ts`: se là ne cambia una, qui si deve sapere.
        let radice = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ts = std::fs::read_to_string(radice.join("src/lib/markdown.ts")).unwrap();
        use lettera::*;
        for r in [
            MATH_INLINE, HIGHLIGHT, SUPERSCRIPT, SUBSCRIPT, FOOTNOTE_REF, FOOTNOTE_DEF, FOOTNOTE_START, VARIABLE, LAYOUT_ROW_APERTURA, LAYOUT_COLUMN_APERTURA, MATH_BLOCK, NOTE_A_CAPO, CALLOUT_CITAZIONE, TASK_CHECKBOX,
        ] {
            assert!(ts.contains(&format!("/{}/{}", r.sorgente, r.flag)), "{} non è in markdown.ts", r.nome);
        }
        // `CALLOUT_LINE` prende i tipi da `CALLOUT_TYPES`.
        let estensione = std::fs::read_to_string(radice.join("src/components/editor/extensions/Callout.ts")).unwrap();
        let tipi = estensione.split_once("CALLOUT_TYPES = [").unwrap().1.split_once(']').unwrap().0;
        let tipi = tipi.replace('"', "").replace(", ", "|");
        assert!(CALLOUT.sorgente.contains(&format!("({tipi})")), "tipi di callout: {tipi}");
        assert!(ts.contains(&CALLOUT.sorgente.replace(&tipi, r#"${CALLOUT_TYPES.join("|")}"#)));
    }

    #[test]
    fn si_riconosce_una_regola_tutta_ancorata() {
        for si in [r"^a", r"^a|^b", r"^(?:a|b)[|(]\|c", r"^[^\]|]x"] {
            assert!(tutta_ancorata(si), "{si}");
        }
        for no in ["", "a", r"^a|b", r"^\||\| *$", r"^a|", r"(?:^a)", r"[^a]"] {
            assert!(!tutta_ancorata(no), "{no}");
        }
    }

    #[test]
    fn una_regola_ancorata_non_cerca_oltre_l_inizio() {
        let u = crate::markdown::marked::js16::u;
        let re = Re::nuova("prova", r"^(a)(b)?|^(c)", "").unwrap();
        assert!(re.ancorata);
        assert!(!re.prova(&u("xab")));
        assert!(!re.prova(&u("")));
        let (testo, vuoto) = (u("ac"), Re::nuova("prova", r"^(x*)", "").unwrap());
        let c = re.cerca(&testo).unwrap();
        assert_eq!((c.fine(), c.g(1).is_some(), c.g(2), c.g(3)), (1, true, None, None));
        // Corrispondere con il vuoto non è fallire.
        assert_eq!(vuoto.cerca(&testo).unwrap().fine(), 0);
        // E non si riparte da metà testo, nemmeno con `lastIndex`.
        assert!(re.exec(&u("aa"), 1).is_none());
    }

    #[test]
    fn una_regola_che_non_compila_e_un_errore_tipizzato() {
        let Err(e) = Re::nuova("prova", "(", "") else { panic!("doveva fallire") };
        assert!(matches!(&e, Errore::Regola { nome, .. } if nome == "prova"), "{e}");
    }
}
