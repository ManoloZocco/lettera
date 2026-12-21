//! Il lexer di marked (`src/Lexer.ts`), con lo stesso ordine di prova dei tokenizer e le stesse
//! stranezze: le estensioni prima di tutto e nell'ordine in cui `marked.use` le mette
//! (l'ultima registrata per prima), i token che si fondono con il precedente, la coda dei testi
//! in linea che si riempie alla fine.

use std::collections::HashMap;

use super::estensioni::inizio_blocco_estensione;
use super::js16::{self as js, U};
use super::regole::Regole;
use super::token::{Id, Tok};
use super::Errore;

pub(super) type R<T> = Result<T, Errore>;

/// Quanto può annidarsi il testo (citazioni, elenchi, enfasi) prima che si rinunci. marked finisce
/// la pila di JavaScript a una profondità che dipende dal motore; il Rust deve restituire un
/// errore, non chiudere l'app, e a 100 livelli nessun documento vero ci arriva. Ogni livello
/// costa di pila circa 4 KB in release e 40 KB in debug: a 100 sono 0,4 e 4 MB (a 200 erano 8 MB
/// in debug, più di quanto abbia un thread qualunque).
pub(super) const PROFONDITA_MASSIMA: usize = 100;

/// Una definizione di collegamento: `[etichetta]: indirizzo "titolo"`.
pub(super) struct Definizione {
    pub href: U,
    pub title: U,
}

/// Dove comincia la prossima cosa cercata nel testo che si sta leggendo, contando dall'inizio.
/// La lettura va solo avanti: si cerca di nuovo solo dopo averla passata, altrimenti ogni blocco
/// rileggerebbe tutto quello che manca.
#[derive(Default)]
pub(super) struct Prossimo(Option<usize>);

impl Prossimo {
    /// La posizione, da `minimo` in poi; `usize::MAX` se non ce n'è più. `cerca` lavora sul testo
    /// che comincia a `minimo`.
    pub fn da(&mut self, minimo: usize, cerca: impl FnOnce() -> Option<usize>) -> usize {
        match self.0 {
            Some(p) if p >= minimo => p,
            _ => *self.0.insert(cerca().map_or(usize::MAX, |i| minimo + i)),
        }
    }
}

/// Quello che i paragrafi cercano davanti a sé.
#[derive(Default)]
pub(super) struct Prossimi {
    pub riga_vuota: Prossimo,
    pub nota: Prossimo,
    pub colonne: Prossimo,
    pub sottolineatura: Prossimo,
    pub riga_bianca: Prossimo,
}

pub(super) struct Lexer<'r> {
    pub r: &'r Regole,
    /// Le liste di token in linea riempite a fine lettura (`inlineQueue`) e quelle dei token che
    /// le tengono per indice.
    pub liste: Vec<Vec<Tok>>,
    /// `inlineQueue`: il testo da leggere in linea e la lista dove mettere i token.
    pub coda: Vec<(U, Id)>,
    /// `tokens.links`.
    pub links: HashMap<U, Definizione>,
    pub in_link: bool,
    pub in_raw_block: bool,
    pub top: bool,
    profondita: usize,
}

impl<'r> Lexer<'r> {
    pub fn nuovo(r: &'r Regole) -> Self {
        Lexer {
            r,
            liste: Vec::new(),
            coda: Vec::new(),
            links: HashMap::new(),
            in_link: false,
            in_raw_block: false,
            top: true,
            profondita: 0,
        }
    }

    /// Una nuova lista di token in linea, vuota.
    pub fn nuova_lista(&mut self, v: Vec<Tok>) -> Id {
        self.liste.push(v);
        self.liste.len() - 1
    }

    /// `this.lexer.inline(src)`: la lista si riempie a fine lettura.
    pub fn inline(&mut self, src: &[u16]) -> Id {
        let id = self.nuova_lista(Vec::new());
        self.coda.push((src.to_vec(), id));
        id
    }

    pub fn entra(&mut self) -> R<()> {
        self.profondita += 1;
        if self.profondita > PROFONDITA_MASSIMA {
            return Err(Errore::TroppoAnnidato);
        }
        Ok(())
    }

    pub fn esci(&mut self) {
        self.profondita = self.profondita.saturating_sub(1);
    }

    /// `Lexer.lex(src)`.
    pub fn lex(&mut self, src: &[u16]) -> R<Vec<Tok>> {
        let src = a_capo_unico(src);
        let mut tokens = Vec::new();
        self.block_tokens(&src, &mut tokens, false)?;
        let mut i = 0;
        while i < self.coda.len() {
            let (testo, id) = self.coda[i].clone();
            let mut lista = std::mem::take(&mut self.liste[id]);
            self.inline_tokens(&testo, &mut lista)?;
            self.liste[id] = lista;
            i += 1;
        }
        self.coda.clear();
        Ok(tokens)
    }

    /// `lastToken.raw += ...; lastToken.text += ...; this.inlineQueue.at(-1).src = lastToken.text`.
    /// In coda il testo del token precedente c'è già: si aggiunge anche lì, senza ricopiarlo.
    fn fondi_nel_precedente(&mut self, tokens: &mut [Tok], raw: &[u16], testo: &[u16]) -> R<()> {
        let Some(ultimo) = tokens.last_mut() else {
            return Err(Errore::Interno("manca il token precedente"));
        };
        let r = ultimo.raw_mut();
        if !r.ends_with(&[0x0a]) {
            r.push(0x0a);
        }
        r.extend_from_slice(raw);
        let (Tok::Paragraph { text, .. } | Tok::Text { text, .. }) = ultimo else {
            return Err(Errore::Interno("il token precedente non ha testo"));
        };
        let Some((in_coda, _)) = self.coda.last_mut() else {
            return Err(Errore::Interno("la coda in linea è vuota"));
        };
        for t in [&mut *text, &mut *in_coda] {
            t.push(0x0a);
            t.extend_from_slice(testo);
        }
        debug_assert!(text == in_coda, "in coda c'è il testo di un altro token");
        Ok(())
    }

    /// `blockTokens(src, tokens, lastParagraphClipped)`.
    pub fn block_tokens(&mut self, src: &[u16], tokens: &mut Vec<Tok>, mut last_clipped: bool) -> R<()> {
        self.entra()?;
        let totale = src.len();
        let mut prossimi = Prossimi::default();
        let mut src = src;
        while !src.is_empty() {
            // estensioni (l'ultima registrata per prima)
            if let Some(tok) = self.estensioni_di_blocco(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // newline
            if let Some(tok) = self.space(src)? {
                src = consuma(src, &tok)?;
                match tokens.last_mut() {
                    Some(ultimo) if tok.raw().len() == 1 => ultimo.raw_mut().push(0x0a),
                    _ => tokens.push(tok),
                }
                continue;
            }

            // code
            if let Some(tok) = self.code(src)? {
                src = consuma(src, &tok)?;
                // Un blocco rientrato non interrompe un paragrafo.
                let (raw, testo) = match &tok {
                    Tok::Code { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Errore::Interno("code")),
                };
                if matches!(tokens.last(), Some(Tok::Paragraph { .. } | Tok::Text { .. })) {
                    self.fondi_nel_precedente(tokens, &raw, &testo)?;
                } else {
                    tokens.push(tok);
                }
                continue;
            }

            // fences
            if let Some(tok) = self.fences(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // heading
            if let Some(tok) = self.heading(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // hr
            if let Some(tok) = self.hr(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // blockquote
            if let Some(tok) = self.blockquote(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // list
            if let Some(tok) = self.list(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // html
            if let Some(tok) = self.html(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // def
            if let Some(def) = self.def(src)? {
                let raw_len = def.raw.len();
                if matches!(tokens.last(), Some(Tok::Paragraph { .. } | Tok::Text { .. })) {
                    // `lastToken.text += '\n' + token.raw`
                    self.fondi_nel_precedente(tokens, &def.raw, &def.raw)?;
                } else if !self.links.contains_key(&def.tag) {
                    self.links.insert(
                        def.tag.clone(),
                        Definizione {
                            href: def.href.clone(),
                            title: def.title.clone(),
                        },
                    );
                    tokens.push(Tok::Def { raw: def.raw });
                }
                src = js::da(src, raw_len);
                continue;
            }

            // table (gfm)
            if let Some(tok) = self.table(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // lheading
            if let Some(tok) = self.lheading(src, totale - src.len(), &mut prossimi)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            if self.top {
                // Il paragrafo di primo livello non deve mangiare le estensioni: si taglia `src`
                // dove ne comincia una.
                let inizio = inizio_blocco_estensione(js::da(src, 1), totale - src.len() + 1, &mut prossimi);
                let taglio = inizio.map_or(src, |inizio| js::primi(src, inizio + 1));
                if let Some(tok) = self.paragraph(taglio)? {
                    let (raw, testo) = match &tok {
                        Tok::Paragraph { raw, text, .. } => (raw.clone(), text.clone()),
                        _ => return Err(Errore::Interno("paragraph")),
                    };
                    if last_clipped && matches!(tokens.last(), Some(Tok::Paragraph { .. })) {
                        self.coda.pop();
                        self.fondi_nel_precedente(tokens, &raw, &testo)?;
                    } else {
                        tokens.push(tok);
                    }
                    last_clipped = taglio.len() != src.len();
                    src = js::da(src, raw.len());
                    continue;
                }
            }

            // text
            if let Some(tok) = self.text(src)? {
                let (raw, testo) = match &tok {
                    Tok::Text { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Errore::Interno("text")),
                };
                src = js::da(src, raw.len());
                if matches!(tokens.last(), Some(Tok::Text { .. })) {
                    self.coda.pop();
                    self.fondi_nel_precedente(tokens, &raw, &testo)?;
                } else {
                    tokens.push(tok);
                }
                continue;
            }

            if let Some(&c) = src.first() {
                return Err(Errore::CicloInfinito(c));
            }
        }
        self.top = true;
        self.esci();
        Ok(())
    }

    /// `inlineTokens(src, tokens)`.
    pub fn inline_tokens(&mut self, src: &[u16], tokens: &mut Vec<Tok>) -> R<()> {
        self.entra()?;
        let r = self.r;
        let mut masked: U = src.to_vec();

        // Maschera i collegamenti per riferimento.
        if !self.links.is_empty() {
            let mut ultimo = 0;
            while let Some(m) = r.i_reflink_search.exec(&masked, ultimo) {
                let tutto = m.tutto();
                let nome = {
                    let apre = tutto.iter().rposition(|&c| c == 0x5b).map_or(0, |p| p + 1);
                    js::fetta(tutto, apre as isize, -1)
                };
                let incluso = self.links.contains_key(nome);
                let (inizio, fine) = (m.inizio(), m.fine());
                if incluso {
                    maschera(&mut masked, inizio, fine);
                }
                ultimo = fine;
            }
        }

        // Maschera i caratteri protetti.
        {
            let mut ultimo = 0;
            // Senza una barra rovescia davanti non c'è niente da cercare.
            while masked.get(ultimo..).is_some_and(|t| t.contains(&0x5c)) {
                let Some(m) = r.i_any_punctuation.exec(&masked, ultimo) else { break };
                let (inizio, fine) = (m.inizio(), m.fine());
                // Un segno fuori dal piano di base occupa tre unità e diventa due: come in marked.
                masked.splice(inizio..fine, [0x2b, 0x2b]);
                ultimo = fine;
            }
        }

        // Maschera il resto (collegamenti, codice, HTML), da non confondere con enfasi e grassetto.
        {
            let mut ultimo = 0;
            // `blockSkip` comincia solo da `[`, `` ` `` o `<`: si salta il resto senza `regress`.
            while let Some(da) = super::manuali::candidato_blocco(&masked, ultimo) {
                let Some(m) = r.i_block_skip.exec(&masked, da) else { break };
                let offset = m.g(2).map_or(0, <[u16]>::len);
                let (inizio, fine) = (m.inizio(), m.fine());
                maschera(&mut masked, inizio + offset, fine);
                ultimo = fine;
            }
        }

        let totale = src.len();
        let mut prossima_estensione = Prossimo::default();
        let mut src = src;
        let mut tieni_prec = false;
        let mut prec: U = Vec::new();
        while !src.is_empty() {
            if !tieni_prec {
                prec.clear();
            }
            tieni_prec = false;

            // estensioni
            if let Some(tok) = self.estensioni_in_linea(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // escape
            if let Some(tok) = self.escape(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // tag
            if let Some(tok) = self.tag(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // link
            if let Some(tok) = self.link(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // reflink, nolink
            if let Some(tok) = self.reflink(src)? {
                src = consuma(src, &tok)?;
                match (&tok, tokens.last_mut()) {
                    (Tok::Text { raw, text, .. }, Some(Tok::Text { raw: r0, text: t0, .. })) => {
                        r0.extend_from_slice(raw);
                        t0.extend_from_slice(text);
                    }
                    _ => tokens.push(tok),
                }
                continue;
            }

            // em & strong
            if let Some(tok) = self.em_strong(src, &masked, &prec)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // code
            if let Some(tok) = self.codespan(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // br
            if let Some(tok) = self.br(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // del (gfm)
            if let Some(tok) = self.del(src, &masked, &prec)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // autolink
            if let Some(tok) = self.autolink(src)? {
                src = consuma(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // url (gfm)
            if !self.in_link {
                if let Some(tok) = self.url(src)? {
                    src = consuma(src, &tok)?;
                    tokens.push(tok);
                    continue;
                }
            }

            // text: `src` si taglia dove comincia un'estensione in linea
            let qui = totale - src.len();
            let estensione = prossima_estensione
                .da(qui + 1, || super::manuali::inizio_estensione_in_linea(js::da(src, 1)));
            let taglio = js::primi(src, estensione - qui);
            if let Some(tok) = self.inline_text(taglio)? {
                let (raw, testo) = match &tok {
                    Tok::Text { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Errore::Interno("inline text")),
                };
                src = js::da(src, raw.len());
                if raw.last() != Some(&0x5f) {
                    // Tiene `prevChar` prima di una serie di `_`.
                    prec = raw.last().map(|&c| vec![c]).unwrap_or_default();
                }
                tieni_prec = true;
                match tokens.last_mut() {
                    Some(Tok::Text { raw: r0, text: t0, .. }) => {
                        r0.extend_from_slice(&raw);
                        t0.extend_from_slice(&testo);
                    }
                    _ => tokens.push(tok),
                }
                continue;
            }

            if let Some(&c) = src.first() {
                return Err(Errore::CicloInfinito(c));
            }
        }
        self.esci();
        Ok(())
    }
}

/// `'[' + 'a'.repeat(n - 2) + ']'` al posto di `inizio..fine`.
fn maschera(testo: &mut U, inizio: usize, fine: usize) {
    let dentro = std::iter::repeat(u16::from(b'a')).take((fine - inizio).saturating_sub(2));
    testo.splice(inizio..fine, std::iter::once(0x5b).chain(dentro).chain(std::iter::once(0x5d)));
}

/// `src = src.substring(token.raw.length)`: se il token non consuma niente, JavaScript girerebbe
/// all'infinito.
fn consuma<'a>(src: &'a [u16], tok: &Tok) -> R<&'a [u16]> {
    let n = tok.raw().len();
    if n == 0 {
        return Err(Errore::CicloInfinito(src.first().copied().unwrap_or(0)));
    }
    Ok(js::da(src, n))
}

/// `src.replace(/\r\n|\r/g, '\n')`.
fn a_capo_unico(src: &[u16]) -> U {
    let mut fuori = U::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] == 0x0d {
            fuori.push(0x0a);
            if src.get(i + 1) == Some(&0x0a) {
                i += 1;
            }
        } else {
            fuori.push(src[i]);
        }
        i += 1;
    }
    fuori
}
