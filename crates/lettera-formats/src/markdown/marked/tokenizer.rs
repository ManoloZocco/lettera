//! I tokenizer di marked (`src/Tokenizer.ts`), uno per metodo, con gli stessi nomi. I rami
//! `pedantic` e `breaks` non ci sono (le opzioni dell'app sono quelle di default: GFM sì,
//! `breaks` no, `pedantic` no). Dove `marked` misura o taglia una stringa lo fa per unità UTF-16,
//! come qui.

use super::js16::{self as js, U};
use super::lexer::{Lexer, Prossimi, R};
use super::regole::{Cat, VARIANTI_RIENTRO};
use super::token::{Allineamento, Cella, Tok, Voce};
use super::Errore;

/// Il risultato di `def`: non è un token vero, il lexer lo registra in `links`.
pub(super) struct Def {
    pub raw: U,
    pub tag: U,
    pub href: U,
    pub title: U,
}

/// Il modello `\\(punct)` di `anyPunctuation` applicato come `.replace(anyPunctuation, '$1')`.
fn togli_protezioni(l: &Lexer<'_>, s: &[u16]) -> U {
    l.r.i_any_punctuation
        .sostituisci_tutto(s, |c, fuori| fuori.extend_from_slice(c.gv(1)))
}

/// `indentCodeCompensation(raw, text, rules)`.
fn compensa_rientro(l: &Lexer<'_>, raw: &[u16], text: &[u16]) -> U {
    let Some(m) = l.r.o_indent_code_compensation.cerca(raw) else {
        return text.to_vec();
    };
    let rientro = m.gv(1).len();
    let mut fuori = U::with_capacity(text.len());
    for (i, riga) in text.split(|&c| c == 0x0a).enumerate() {
        if i > 0 {
            fuori.push(0x0a);
        }
        match l.r.o_beginning_space.cerca(riga) {
            None => fuori.extend_from_slice(riga),
            Some(b) => {
                if b.tutto().len() >= rientro {
                    fuori.extend_from_slice(js::da(riga, rientro));
                } else {
                    fuori.extend_from_slice(riga);
                }
            }
        }
    }
    fuori
}

/// `splitCells(tableRow, count)` di `helpers.ts`.
fn dividi_celle(l: &Lexer<'_>, riga: &[u16], conta: Option<usize>) -> Vec<U> {
    // Ogni `|` che separa le celle riceve uno spazio davanti, per distinguerlo da quello protetto.
    let mut con_spazi = U::with_capacity(riga.len() + 8);
    for (i, &c) in riga.iter().enumerate() {
        if c == 0x7c {
            let mut protetto = false;
            let mut k = i;
            while k > 0 && riga[k - 1] == 0x5c {
                protetto = !protetto;
                k -= 1;
            }
            if !protetto {
                con_spazi.push(0x20);
            }
        }
        con_spazi.push(c);
    }
    let mut celle: Vec<U> = Vec::new();
    {
        let mut inizio = 0;
        while let Some(p) = js::cerca_u(&con_spazi, &[0x20, 0x7c], inizio) {
            celle.push(con_spazi[inizio..p].to_vec());
            inizio = p + 2;
        }
        celle.push(con_spazi[inizio..].to_vec());
    }
    if js::trim(&celle[0]).is_empty() {
        celle.remove(0);
    }
    if celle.last().is_some_and(|c| js::trim(c).is_empty()) {
        celle.pop();
    }
    if let Some(n) = conta.filter(|&n| n > 0) {
        if celle.len() > n {
            celle.truncate(n);
        } else {
            while celle.len() < n {
                celle.push(U::new());
            }
        }
    }
    celle
        .iter()
        .map(|c| l.r.o_slash_pipe.sostituisci_tutto(js::trim(c), |_, f| f.push(0x7c)))
        .collect()
}

/// `findClosingBracket(str, '()')`: -1 niente da fare, -2 più aperte che chiuse.
fn chiusura_parentesi(s: &[u16]) -> isize {
    if !s.contains(&0x29) {
        return -1;
    }
    let mut livello = 0isize;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            0x5c => i += 1,
            0x28 => livello += 1,
            0x29 => {
                livello -= 1;
                if livello < 0 {
                    return i as isize;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if livello > 0 {
        -2
    } else {
        -1
    }
}

/// `expandTabs(line, indent)`: le tabulazioni diventano spazi fino alla prossima colonna multipla
/// di 4; la colonna conta punti di codice.
fn espandi_tab(riga: &[u16], rientro: usize) -> U {
    let mut col = rientro;
    let mut fuori = U::with_capacity(riga.len());
    for c in char::decode_utf16(riga.iter().copied()) {
        match c {
            Ok('\t') => {
                let aggiunti = 4 - (col % 4);
                fuori.extend(std::iter::repeat(0x20).take(aggiunti));
                col += aggiunti;
            }
            Ok(c) => {
                let mut b = [0u16; 2];
                fuori.extend_from_slice(c.encode_utf16(&mut b));
                col += 1;
            }
            Err(e) => {
                fuori.push(e.unpaired_surrogate());
                col += 1;
            }
        }
    }
    fuori
}

/// `line.search(/[^ ]/)`.
fn primo_non_spazio(riga: &[u16]) -> Option<usize> {
    riga.iter().position(|&c| c != 0x20)
}

/// `str.replace(/\t/g, '    ')`.
fn tab_in_spazi(s: &[u16]) -> U {
    let mut fuori = U::with_capacity(s.len());
    for &c in s {
        if c == 0x09 {
            fuori.extend([0x20; 4]);
        } else {
            fuori.push(c);
        }
    }
    fuori
}

/// Se la prima unità è una di `insieme`: scarta senza chiamare `regress` le regole che non possono
/// cominciare lì (ogni insieme è una condizione necessaria, letta dal sorgente della regola).
fn comincia_con(s: &[u16], insieme: &[u8]) -> bool {
    s.first().is_some_and(|&c| c < 0x80 && insieme.contains(&(c as u8)))
}

fn cifra(s: &[u16]) -> bool {
    s.first().is_some_and(|c| (0x30..=0x39).contains(c))
}

fn vuota(s: &[u16]) -> bool {
    js::trim(s).is_empty()
}

/// Il primo a capo di `s` seguito da una riga che soddisfa `condizione`.
fn a_capo_prima_di(s: &[u16], condizione: impl Fn(&[u16]) -> bool) -> Option<usize> {
    let mut da = 0;
    while let Some(p) = js::cerca_u(s, &[0x0a], da) {
        if condizione(js::prima_riga(js::da(s, p + 1))) {
            return Some(p);
        }
        da = p + 1;
    }
    None
}

/// La parte di `maskedSrc` allineata a `src`, dopo `l_len` caratteri del delimitatore d'apertura.
fn allinea<'t>(masked: &'t [u16], src: &[u16], l_len: i64) -> &'t [u16] {
    js::da(masked, (masked.len() as i64 + l_len - src.len() as i64).max(0) as usize)
}

/// `match[1] || match[2] || … || match[6]`: il delimitatore di chiusura trovato.
fn delimitatore<'t>(m: &Cat<'t>) -> Option<&'t [u16]> {
    (1..=6).filter_map(|i| m.g(i)).find(|s| !s.is_empty())
}

/// Un indirizzo scritto per esteso: il collegamento ha per testo l'indirizzo com'è.
fn link_di_testo(raw: U, href: U, testo: U) -> Tok {
    Tok::Link {
        raw,
        href,
        title: U::new(),
        text: testo.clone(),
        tokens: vec![Tok::Text { raw: testo.clone(), text: testo, tokens: None, escaped: false }],
    }
}

impl Lexer<'_> {
    pub fn space(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" \t\n") {
            return Ok(None);
        }
        Ok(self.r.b_newline.cerca(src).and_then(|c| {
            (!c.tutto().is_empty()).then(|| Tok::Space { raw: c.tutto().to_vec() })
        }))
    }

    pub fn code(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" \t") {
            return Ok(None);
        }
        let Some(c) = self.r.b_code.cerca(src) else {
            return Ok(None);
        };
        let testo = self.r.o_code_remove_indent.togli_tutto(c.tutto());
        Ok(Some(Tok::Code {
            raw: c.tutto().to_vec(),
            text: js::rtrim(&testo, 0x0a).to_vec(),
            lang: None,
        }))
    }

    pub fn fences(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" `~") {
            return Ok(None);
        }
        let Some(c) = self.r.b_fences.cerca(src) else {
            return Ok(None);
        };
        let raw = c.tutto();
        let testo = compensa_rientro(self, raw, c.g(3).unwrap_or(&[]));
        let lang = c.g(2).map(|l| {
            if l.is_empty() {
                U::new()
            } else {
                togli_protezioni(self, js::trim(l))
            }
        });
        Ok(Some(Tok::Code {
            raw: raw.to_vec(),
            text: testo,
            lang,
        }))
    }

    pub fn heading(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" #") {
            return Ok(None);
        }
        let Some(c) = self.r.b_heading.cerca(src) else {
            return Ok(None);
        };
        let mut testo = js::trim(c.gv(2));
        if self.r.o_ending_hash.prova(testo) {
            let tagliato = js::rtrim(testo, 0x23);
            // CommonMark vuole uno spazio prima dei `#` finali.
            if tagliato.is_empty() || self.r.o_ending_space_char.prova(tagliato) {
                testo = js::trim(tagliato);
            }
        }
        let tokens = self.inline(testo);
        Ok(Some(Tok::Heading {
            raw: c.tutto().to_vec(),
            depth: c.gv(1).len(),
            tokens,
        }))
    }

    pub fn hr(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" -_*") {
            return Ok(None);
        }
        Ok(self.r.b_hr.cerca(src).map(|c| Tok::Hr {
            raw: js::rtrim(c.tutto(), 0x0a).to_vec(),
        }))
    }

    pub fn blockquote(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" >") {
            return Ok(None);
        }
        let Some(c) = self.r.b_blockquote.cerca(src) else {
            return Ok(None);
        };
        self.entra()?;
        let esito = self.blockquote_da(js::rtrim(c.tutto(), 0x0a));
        self.esci();
        esito.map(Some)
    }

    fn blockquote_da(&mut self, grezzo: &[u16]) -> R<Tok> {
        let r = self.r;
        let mut righe: Vec<U> = js::righe(grezzo).into_iter().map(<[u16]>::to_vec).collect();
        let mut raw = U::new();
        let mut text = U::new();
        let mut tokens: Vec<Tok> = Vec::new();

        while !righe.is_empty() {
            let mut in_citazione = false;
            let mut correnti: Vec<&U> = Vec::new();
            let mut i = 0;
            while i < righe.len() {
                // le righe fino a una continuazione
                if r.o_blockquote_start.prova(&righe[i]) {
                    correnti.push(&righe[i]);
                    in_citazione = true;
                } else if !in_citazione {
                    correnti.push(&righe[i]);
                } else {
                    break;
                }
                i += 1;
            }
            let corrente_raw = js::unisci(correnti.iter().map(|r| r.as_slice()));
            drop(correnti);
            righe.drain(..i);

            // Una continuazione di setext comincia con quattro spazi, perché non sia un setext.
            let con_setext = r.o_blockquote_setext_replace.sostituisci_tutto(&corrente_raw, |m, f| {
                f.extend([0x0a, 0x20, 0x20, 0x20, 0x20]);
                f.extend_from_slice(m.gv(1));
            });
            let corrente_testo = r.o_blockquote_setext_replace2.togli_tutto(&con_setext);
            raw = if raw.is_empty() { corrente_raw } else { [raw, vec![0x0a], corrente_raw].concat() };
            text = if text.is_empty() { corrente_testo.clone() } else { [text, vec![0x0a], corrente_testo.clone()].concat() };

            // Il testo della citazione si legge come token di primo livello; se è una
            // continuazione i paragrafi si fondono.
            let top = self.top;
            self.top = true;
            self.block_tokens(&corrente_testo, &mut tokens, true)?;
            self.top = top;

            if righe.is_empty() {
                break;
            }

            match tokens.last() {
                Some(Tok::Code { .. }) => break, // dopo un blocco di codice non c'è continuazione
                Some(Tok::Blockquote { raw: vecchio_raw, text: vecchio_text, .. }) => {
                    // la continuazione va nella citazione annidata
                    let (vecchio_raw, vecchio_text) = (vecchio_raw.clone(), vecchio_text.clone());
                    let nuovo_testo = [vecchio_raw.clone(), vec![0x0a], js::unisci(righe.iter().map(Vec::as_slice))].concat();
                    let nuovo = self
                        .blockquote(&nuovo_testo)?
                        .ok_or(Errore::Interno("blockquote annidata"))?;
                    let (nuovo_raw, nuovo_text) = match &nuovo {
                        Tok::Blockquote { raw, text, .. } => (raw.clone(), text.clone()),
                        _ => return Err(Errore::Interno("blockquote")),
                    };
                    let ultimo = tokens.len() - 1;
                    tokens[ultimo] = nuovo;
                    raw = [js::primi(&raw, raw.len().saturating_sub(vecchio_raw.len())), &nuovo_raw[..]].concat();
                    text = [js::primi(&text, text.len().saturating_sub(vecchio_text.len())), &nuovo_text[..]].concat();
                    break;
                }
                Some(Tok::List { raw: vecchio_raw, .. }) => {
                    // la continuazione va nell'elenco annidato
                    let vecchio_raw = vecchio_raw.clone();
                    let nuovo_testo = [vecchio_raw.clone(), vec![0x0a], js::unisci(righe.iter().map(Vec::as_slice))].concat();
                    let nuovo = self.list(&nuovo_testo)?.ok_or(Errore::Interno("elenco annidato"))?;
                    let nuovo_raw = nuovo.raw().clone();
                    let ultimo = tokens.len() - 1;
                    tokens[ultimo] = nuovo;
                    raw = [js::primi(&raw, raw.len().saturating_sub(vecchio_raw.len())), &nuovo_raw[..]].concat();
                    text = [js::primi(&text, text.len().saturating_sub(vecchio_raw.len())), &nuovo_raw[..]].concat();
                    righe = js::righe(js::da(&nuovo_testo, nuovo_raw.len())).into_iter().map(<[u16]>::to_vec).collect();
                }
                _ => {}
            }
        }

        Ok(Tok::Blockquote { raw, text, tokens })
    }

    pub fn list(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !(comincia_con(src, b" *+-") || cifra(src)) {
            return Ok(None);
        }
        let Some(cap) = r.b_list.cerca(src) else {
            return Ok(None);
        };
        let bull = js::trim(cap.gv(1));
        let ordinato = bull.len() > 1;
        let inizio = if ordinato { js::numero(js::fetta(bull, 0, -1)) } else { 0 };
        // indice del punto di partenza fra `\*`, `\+`, `\-`, `\d{1,9}\.`, `\d{1,9}\)`
        let indice_bull = if ordinato {
            if bull.last() == Some(&0x2e) { 3 } else { 4 }
        } else {
            match bull[0] {
                0x2a => 0,
                0x2b => 1,
                _ => 2,
            }
        };
        let regola_voce = &r.voce_elenco[indice_bull];

        let mut raw_elenco = U::new();
        let mut voci: Vec<Voce> = Vec::new();
        let mut larga = false;
        let mut finisce_con_riga_vuota = false;
        let mut src = src;

        while !src.is_empty() {
            let mut fine_anticipata = false;
            let Some(cap) = regola_voce.cerca(src) else {
                break;
            };

            if r.b_hr.prova(src) {
                // l'elenco finisce se il puntatore era un filetto
                break;
            }

            let mut raw = cap.tutto().to_vec();
            src = js::da(src, raw.len());

            let mut riga = espandi_tab(js::prima_riga(cap.gv(2)), cap.gv(1).len());
            let mut riga_dopo = js::prima_riga(src);
            let mut riga_vuota = vuota(&riga);

            let rientro;
            let mut contenuto: U;
            if riga_vuota {
                rientro = cap.gv(1).len() + 1;
                contenuto = U::new();
            } else {
                let r0 = primo_non_spazio(&riga).map_or(-1isize, |p| p as isize);
                // un blocco di codice rientrato (più di 4 spazi) vale un rientro solo
                let r1 = if r0 > 4 { 1 } else { r0 };
                contenuto = js::da(&riga, r1.max(0) as usize).to_vec();
                rientro = (r1 + cap.gv(1).len() as isize).max(0) as usize;
            }

            if riga_vuota && r.o_blank_line.prova(riga_dopo) {
                // le voci cominciano al più con una riga vuota
                raw.extend_from_slice(riga_dopo);
                raw.push(0x0a);
                src = js::da(src, riga_dopo.len() + 1);
                fine_anticipata = true;
            }

            if !fine_anticipata {
                let n = rientro.saturating_sub(1).min(VARIANTI_RIENTRO - 1);
                let prossimo_puntatore = &r.prossimo_puntatore[n];
                let hr_rientrato = &r.hr_rientrato[n];
                let recinti = &r.recinti_inizio[n];
                let titolo = &r.titolo_inizio[n];
                let html = &r.html_inizio[n];
                let citazione = &r.citazione_inizio[n];

                // le righe seguenti che appartengono alla voce
                while !src.is_empty() {
                    let riga_grezza = js::prima_riga(src);
                    riga_dopo = riga_grezza;
                    let senza_tab = tab_in_spazi(riga_dopo);

                    if recinti.prova(riga_dopo)
                        || titolo.prova(riga_dopo)
                        || html.prova(riga_dopo)
                        || citazione.prova(riga_dopo)
                        || prossimo_puntatore.prova(riga_dopo)
                        || hr_rientrato.prova(riga_dopo)
                    {
                        break;
                    }

                    let abbastanza = primo_non_spazio(&senza_tab).is_some_and(|p| p >= rientro);
                    if abbastanza || vuota(riga_dopo) {
                        // si toglie il rientro, se si può
                        contenuto.push(0x0a);
                        contenuto.extend_from_slice(js::da(&senza_tab, rientro));
                    } else {
                        // rientro insufficiente
                        if riga_vuota {
                            break;
                        }
                        // continuazione del paragrafo, salvo che la riga prima fosse un altro blocco
                        if primo_non_spazio(&riga).is_some_and(|p| p >= 4) {
                            break;
                        }
                        if recinti.prova(&riga) || titolo.prova(&riga) || hr_rientrato.prova(&riga) {
                            break;
                        }
                        contenuto.push(0x0a);
                        contenuto.extend_from_slice(riga_dopo);
                    }

                    riga_vuota = vuota(riga_dopo);
                    raw.extend_from_slice(riga_grezza);
                    raw.push(0x0a);
                    src = js::da(src, riga_grezza.len() + 1);
                    riga = js::da(&senza_tab, rientro).to_vec();
                }
            }

            if !larga {
                // Se la voce prima finiva con una riga vuota, l'elenco è largo.
                if finisce_con_riga_vuota {
                    larga = true;
                } else if r.o_double_blank_line.prova(&raw) {
                    finisce_con_riga_vuota = true;
                }
            }

            let task = r.o_list_is_task.prova(&contenuto);
            raw_elenco.extend_from_slice(&raw);
            voci.push(Voce {
                raw,
                task,
                checked: None,
                text: contenuto,
                tokens: Vec::new(),
            });
        }

        // Non si consumano gli a capo in fondo all'ultima voce.
        let Some(ultima) = voci.last_mut() else {
            return Ok(None);
        };
        ultima.raw = js::trim_end(&ultima.raw).to_vec();
        ultima.text = js::trim_end(&ultima.text).to_vec();
        let raw_elenco = js::trim_end(&raw_elenco).to_vec();

        // I token figli si leggono alla fine, perché serviva prima l'ultima voce tagliata.
        for voce in &mut voci {
            self.top = false;
            let mut figli = Vec::new();
            let testo = voce.text.clone();
            self.block_tokens(&testo, &mut figli, false)?;
            voce.tokens = figli;
            if voce.task {
                // Via la casella dal testo.
                voce.text = r.o_list_replace_task.togli_tutto(&voce.text);
                if let Some(Tok::Text { raw, text, .. } | Tok::Paragraph { raw, text, .. }) = voce.tokens.first_mut() {
                    *raw = r.o_list_replace_task.togli_tutto(raw);
                    *text = r.o_list_replace_task.togli_tutto(text);
                }
                if matches!(voce.tokens.first(), Some(Tok::Text { .. } | Tok::Paragraph { .. })) {
                    for i in (0..self.coda.len()).rev() {
                        if r.o_list_is_task.prova(&self.coda[i].0) {
                            self.coda[i].0 = r.o_list_replace_task.togli_tutto(&self.coda[i].0);
                            break;
                        }
                    }
                }

                if let Some(casella) = r.o_list_task_checkbox.cerca(&voce.raw) {
                    let spuntata = casella.tutto() != js::u("[ ]").as_slice();
                    let raw_casella: U = [casella.tutto(), &[0x20][..]].concat();
                    voce.checked = Some(spuntata);
                    let casella_tok = Tok::Checkbox {
                        raw: raw_casella.clone(),
                        checked: spuntata,
                    };
                    if larga {
                        let id_primo = match voce.tokens.first_mut() {
                            Some(Tok::Paragraph { raw, text, tokens, .. }) => Some((raw, text, *tokens)),
                            Some(Tok::Text { raw, text, tokens: Some(t), .. }) => Some((raw, text, *t)),
                            _ => None,
                        };
                        if let Some((raw, text, id)) = id_primo {
                            *raw = [&raw_casella[..], &raw[..]].concat();
                            *text = [&raw_casella[..], &text[..]].concat();
                            self.liste[id].insert(0, casella_tok);
                        } else {
                            let id = self.nuova_lista(vec![casella_tok]);
                            voce.tokens.insert(
                                0,
                                Tok::Paragraph {
                                    raw: raw_casella.clone(),
                                    text: raw_casella,
                                    tokens: id,
                                },
                            );
                        }
                    } else {
                        voce.tokens.insert(0, casella_tok);
                    }
                }
            }

            if !larga {
                // L'elenco è largo se uno spazio ha più di un a capo.
                let spaziatori_multipli = voce
                    .tokens
                    .iter()
                    .filter(|t| matches!(t, Tok::Space { .. }))
                    .any(|t| r.o_any_line.prova(t.raw()));
                larga = spaziatori_multipli;
            }
        }

        // Se l'elenco è largo lo sono tutte le voci.
        if larga {
            for voce in &mut voci {
                for t in &mut voce.tokens {
                    if let Tok::Text { raw, text, tokens: Some(id), .. } = t {
                        *t = Tok::Paragraph {
                            raw: std::mem::take(raw),
                            text: std::mem::take(text),
                            tokens: *id,
                        };
                    }
                }
            }
        }

        Ok(Some(Tok::List {
            raw: raw_elenco,
            ordered: ordinato,
            start: inizio,
            items: voci,
        }))
    }

    pub fn html(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" <") {
            return Ok(None);
        }
        Ok(self.r.b_html.cerca(src).map(|c| Tok::Html {
            raw: c.tutto().to_vec(),
            text: c.tutto().to_vec(),
        }))
    }

    pub fn def(&mut self, src: &[u16]) -> R<Option<Def>> {
        if !comincia_con(src, b" [") {
            return Ok(None);
        }
        let Some(c) = self.r.b_def.cerca(src) else {
            return Ok(None);
        };
        let tag = {
            let minuscolo = js::minuscolo(c.gv(1));
            self.r.o_multiple_space_global.sostituisci_tutto(&minuscolo, |_, f| f.push(0x20))
        };
        let href = match c.g(2).filter(|h| !h.is_empty()) {
            Some(h) => {
                let senza_angoli = match self.r.o_href_brackets.cerca(h) {
                    Some(m) => m.gv(1).to_vec(),
                    None => h.to_vec(),
                };
                togli_protezioni(self, &senza_angoli)
            }
            None => U::new(),
        };
        let title = match c.g(3).filter(|t| !t.is_empty()) {
            Some(t) => togli_protezioni(self, js::fetta(t, 1, t.len() as isize - 1)),
            None => U::new(),
        };
        Ok(Some(Def {
            raw: c.tutto().to_vec(),
            tag,
            href,
            title,
        }))
    }

    pub fn table(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        // La seconda riga dev'essere quella dei delimitatori: dopo al più tre spazi, `|`, `:` o `-`.
        match js::posizione(src, 0x0a) {
            None => return Ok(None),
            Some(p) => {
                let seconda = js::da(src, p + 1);
                let spazi = seconda.iter().take(3).take_while(|&&c| c == 0x20).count();
                if !comincia_con(js::da(seconda, spazi), b"|:-") {
                    return Ok(None);
                }
            }
        }
        let Some(c) = r.b_table.cerca(src) else {
            return Ok(None);
        };
        if !r.o_table_delimiter.prova(c.gv(2)) {
            // la riga dei delimitatori deve avere un `|` o un `:`, altrimenti è un setext
            return Ok(None);
        }

        let intestazioni = dividi_celle(self, c.gv(1), None);
        let senza_barre = r.o_table_align_chars.togli_tutto(c.gv(2));
        let allineamenti: Vec<&[u16]> = senza_barre.split(|&x| x == 0x7c).collect();
        let righe: Vec<U> = match c.g(3) {
            Some(g) if !js::trim(g).is_empty() => {
                // `replace(tableRowBlankLine, '')`, senza `g`: solo la prima corrispondenza
                let pulito = match r.o_table_row_blank_line.cerca(g) {
                    Some(m) => [&g[..m.inizio()], &g[m.fine()..]].concat(),
                    None => g.to_vec(),
                };
                pulito.split(|&x| x == 0x0a).map(<[u16]>::to_vec).collect()
            }
            _ => Vec::new(),
        };
        self.tabella_da(c.tutto(), intestazioni, &allineamenti, righe)
    }

    fn tabella_da(&mut self, raw: &[u16], intestazioni: Vec<U>, allineamenti: &[&[u16]], righe: Vec<U>) -> R<Option<Tok>> {
        let r = self.r;
        if intestazioni.len() != allineamenti.len() {
            // intestazione e allineamento devono avere lo stesso numero di colonne
            return Ok(None);
        }
        let mut align: Vec<Option<Allineamento>> = Vec::new();
        for a in allineamenti {
            align.push(if r.o_table_align_right.prova(a) {
                Some(Allineamento::Destra)
            } else if r.o_table_align_center.prova(a) {
                Some(Allineamento::Centro)
            } else if r.o_table_align_left.prova(a) {
                Some(Allineamento::Sinistra)
            } else {
                None
            });
        }

        let mut header = Vec::new();
        for (i, h) in intestazioni.iter().enumerate() {
            header.push(Cella {
                tokens: self.inline(h),
                header: true,
                align: align[i],
            });
        }
        let mut rows = Vec::new();
        for riga in &righe {
            let celle = dividi_celle(self, riga, Some(header.len()));
            let mut v = Vec::new();
            for (i, cella) in celle.iter().enumerate() {
                v.push(Cella {
                    tokens: self.inline(cella),
                    header: false,
                    align: align.get(i).copied().flatten(),
                });
            }
            rows.push(v);
        }
        Ok(Some(Tok::Table {
            raw: raw.to_vec(),
            header,
            rows,
        }))
    }

    pub fn lheading(&mut self, src: &[u16], qui: usize, prossimi: &mut Prossimi) -> R<Option<Tok>> {
        // Serve una riga con `=` o `-` dopo al più tre spazi, prima della prima riga vuota.
        let sottolineatura = prossimi.sottolineatura.da(qui, || {
            a_capo_prima_di(src, |riga| {
                let spazi = riga.iter().take(3).take_while(|&&c| c == 0x20).count();
                comincia_con(js::da(riga, spazi), b"=-")
            })
        });
        if sottolineatura == usize::MAX || prossimi.riga_bianca.da(qui, || a_capo_prima_di(src, |riga| riga.iter().all(|&c| c == 0x20 || c == 0x09))) < sottolineatura {
            return Ok(None);
        }
        let Some(c) = self.r.b_lheading.cerca(src) else {
            return Ok(None);
        };
        let testo = js::trim(c.gv(1));
        let tokens = self.inline(testo);
        Ok(Some(Tok::Heading {
            raw: c.tutto().to_vec(),
            depth: if c.gv(2).first() == Some(&0x3d) { 1 } else { 2 },
            tokens,
        }))
    }

    pub fn paragraph(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let Some(c) = self.r.b_paragraph.cerca(src) else {
            return Ok(None);
        };
        let g1 = c.gv(1);
        let testo = if g1.last() == Some(&0x0a) { js::fetta(g1, 0, -1) } else { g1 };
        let tokens = self.inline(testo);
        Ok(Some(Tok::Paragraph {
            raw: c.tutto().to_vec(),
            text: testo.to_vec(),
            tokens,
        }))
    }

    pub fn text(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let Some(c) = self.r.b_text.cerca(src) else {
            return Ok(None);
        };
        let tokens = self.inline(c.tutto());
        Ok(Some(Tok::Text {
            raw: c.tutto().to_vec(),
            text: c.tutto().to_vec(),
            tokens: Some(tokens),
            escaped: false,
        }))
    }

    pub fn escape(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b"\\") {
            return Ok(None);
        }
        Ok(self.r.i_escape.cerca(src).map(|c| Tok::Escape {
            raw: c.tutto().to_vec(),
            text: c.gv(1).to_vec(),
        }))
    }

    pub fn tag(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"<") {
            return Ok(None);
        }
        let Some(c) = r.i_tag.cerca(src) else {
            return Ok(None);
        };
        let tutto = c.tutto();
        if !self.in_link && r.o_start_a_tag.prova(tutto) {
            self.in_link = true;
        } else if self.in_link && r.o_end_a_tag.prova(tutto) {
            self.in_link = false;
        }
        if !self.in_raw_block && r.o_start_pre_script_tag.prova(tutto) {
            self.in_raw_block = true;
        } else if self.in_raw_block && r.o_end_pre_script_tag.prova(tutto) {
            self.in_raw_block = false;
        }
        Ok(Some(Tok::Html {
            raw: tutto.to_vec(),
            text: tutto.to_vec(),
        }))
    }

    pub fn link(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"![") {
            return Ok(None);
        }
        let Some(c) = r.i_link.cerca(src) else {
            return Ok(None);
        };
        let mut cap0 = c.tutto().to_vec();
        let cap1 = c.gv(1);
        let mut cap2 = c.gv(2).to_vec();
        let mut cap3: Option<U> = c.g(3).map(<[u16]>::to_vec);
        let url_tagliato = js::trim(&cap2);
        if r.o_start_angle_bracket.prova(url_tagliato) {
            // CommonMark vuole le parentesi angolari in coppia
            if !r.o_end_angle_bracket.prova(url_tagliato) {
                return Ok(None);
            }
            // la parentesi angolare finale non può essere protetta
            let senza_barre = js::rtrim(js::fetta(url_tagliato, 0, -1), 0x5c);
            if (url_tagliato.len() - senza_barre.len()) % 2 == 0 {
                return Ok(None);
            }
        } else {
            // cerca la parentesi chiusa
            let ultima = chiusura_parentesi(&cap2);
            if ultima == -2 {
                // più aperte che chiuse
                return Ok(None);
            }
            if ultima > -1 {
                let inizio = if cap0.first() == Some(&0x21) { 5 } else { 4 };
                let lunghezza = inizio + cap1.len() + ultima as usize;
                cap2 = js::primi(&cap2, ultima as usize).to_vec();
                cap0 = js::trim(js::primi(&cap0, lunghezza)).to_vec();
                cap3 = Some(U::new());
            }
        }
        let mut href: &[u16] = &cap2;
        let titolo: U = match &cap3 {
            Some(t) if !t.is_empty() => js::fetta(t, 1, -1).to_vec(),
            _ => U::new(),
        };
        href = js::trim(href);
        if r.o_start_angle_bracket.prova(href) {
            href = js::fetta(href, 1, -1);
        }
        let href = if href.is_empty() { U::new() } else { togli_protezioni(self, href) };
        let title = if titolo.is_empty() { U::new() } else { togli_protezioni(self, &titolo) };
        let e_immagine = cap0.first() == Some(&0x21);
        Ok(Some(self.output_link(cap1, href, title, cap0, e_immagine)?))
    }

    /// `outputLink(cap, link, raw, lexer, rules)`.
    fn output_link(&mut self, cap1: &[u16], href: U, title: U, raw: U, e_immagine: bool) -> R<Tok> {
        let testo = self
            .r
            .o_output_link_replace
            .sostituisci_tutto(cap1, |m, f| f.extend_from_slice(m.gv(1)));
        self.in_link = true;
        let mut tokens = Vec::new();
        let esito = self.inline_tokens(&testo, &mut tokens);
        self.in_link = false;
        esito?;
        Ok(if e_immagine {
            Tok::Image { raw, href, title, text: testo, tokens }
        } else {
            Tok::Link { raw, href, title, text: testo, tokens }
        })
    }

    pub fn reflink(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"![") {
            return Ok(None);
        }
        let cap: Option<Cat<'_>> = r.i_reflink.cerca(src).or_else(|| r.i_nolink.cerca(src));
        let Some(c) = cap else {
            return Ok(None);
        };
        let base = c.g(2).filter(|s| !s.is_empty()).unwrap_or_else(|| c.gv(1));
        let stringa = r.o_multiple_space_global.sostituisci_tutto(base, |_, f| f.push(0x20));
        let chiave = js::minuscolo(&stringa);
        let Some(def) = self.links.get(&chiave) else {
            let testo = js::primi(c.tutto(), 1).to_vec();
            return Ok(Some(Tok::Text {
                raw: testo.clone(),
                text: testo,
                tokens: None,
                escaped: false,
            }));
        };
        let (href, title) = (def.href.clone(), def.title.clone());
        let e_immagine = c.tutto().first() == Some(&0x21);
        Ok(Some(self.output_link(c.gv(1), href, title, c.tutto().to_vec(), e_immagine)?))
    }

    pub fn em_strong(&mut self, src: &[u16], masked: &[u16], prev: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"*_") {
            return Ok(None);
        }
        let Some(m) = r.i_em_strong_ldelim.cerca(src) else {
            return Ok(None);
        };
        if !m.vero(1) && !m.vero(2) && !m.vero(3) && !m.vero(4) {
            return Ok(None);
        }
        // `_` non può stare fra due alfanumerici (\p{L}\p{N}: anche gli alfabeti non inglesi)
        if m.vero(4) && r.o_unicode_alpha_numeric.prova(prev) {
            return Ok(None);
        }
        let prossimo = if m.vero(1) { m.gv(1) } else { m.gv(3) };
        if prossimo.is_empty() || prev.is_empty() || r.i_punctuation.prova(prev) {
            let l_len = js::punti_di_codice(m.tutto()) as i64 - 1;
            let mut delim_totale = l_len;
            let mut delim_mezzo = 0i64;
            let fine = if m.tutto().first() == Some(&0x2a) {
                &r.i_em_strong_rdelim_ast
            } else {
                &r.i_em_strong_rdelim_und
            };
            let mascherato = allinea(masked, src, l_len);

            let mut ultimo = 0;
            while let Some(f) = fine.exec(mascherato, ultimo) {
                ultimo = f.fine();
                let Some(r_delim) = delimitatore(&f) else {
                    continue; // un `*` solo dentro `__abc*abc__`
                };
                let mut r_len = js::punti_di_codice(r_delim) as i64;

                if f.vero(3) || f.vero(4) {
                    // un altro delimitatore di apertura
                    delim_totale += r_len;
                    continue;
                } else if (f.vero(5) || f.vero(6)) && l_len % 3 != 0 && (l_len + r_len) % 3 == 0 {
                    // regole 9-10 di CommonMark
                    delim_mezzo += r_len;
                    continue;
                }

                delim_totale -= r_len;
                if delim_totale > 0 {
                    continue; // mancano delimitatori di chiusura
                }

                // Si tolgono i caratteri in più: `*a***` → `*a*`.
                r_len = r_len.min(r_len + delim_totale + delim_mezzo);
                let ultimo_car = js::lunghezza_primo_punto(f.tutto()) as i64;
                let fino = l_len + f.inizio() as i64 + ultimo_car + r_len;
                let raw = js::fetta(src, 0, fino as isize).to_vec();

                // `em` se il delimitatore più piccolo ha un numero dispari di caratteri.
                if l_len.min(r_len) % 2 != 0 {
                    let text = js::fetta(&raw, 1, -1).to_vec();
                    let tokens = self.inline_figli(&text)?;
                    return Ok(Some(Tok::Em { raw, text, tokens }));
                }
                let text = js::fetta(&raw, 2, -2).to_vec();
                let tokens = self.inline_figli(&text)?;
                return Ok(Some(Tok::Strong { raw, text, tokens }));
            }
        }
        Ok(None)
    }

    /// `this.lexer.inlineTokens(text)`: una lista nuova, subito piena.
    pub fn inline_figli(&mut self, testo: &[u16]) -> R<Vec<Tok>> {
        let mut tokens = Vec::new();
        self.inline_tokens(testo, &mut tokens)?;
        Ok(tokens)
    }

    pub fn codespan(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"`") {
            return Ok(None);
        }
        let Some(c) = r.i_code.cerca(src) else {
            return Ok(None);
        };
        let mut testo: U = c.gv(2).iter().map(|&x| if x == 0x0a { 0x20 } else { x }).collect();
        let ha_non_spazi = r.o_non_space_char.prova(&testo);
        let spazi_ai_lati = r.o_starting_space_char.prova(&testo) && r.o_ending_space_char.prova(&testo);
        if ha_non_spazi && spazi_ai_lati {
            testo = js::fetta(&testo, 1, testo.len() as isize - 1).to_vec();
        }
        Ok(Some(Tok::Codespan {
            raw: c.tutto().to_vec(),
            text: testo,
        }))
    }

    pub fn br(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b" \\") {
            return Ok(None);
        }
        Ok(self.r.i_br.cerca(src).map(|c| Tok::Br { raw: c.tutto().to_vec() }))
    }

    pub fn del(&mut self, src: &[u16], masked: &[u16], prev: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !comincia_con(src, b"~") {
            return Ok(None);
        }
        let Some(m) = r.i_del_ldelim.cerca(src) else {
            return Ok(None);
        };
        let prossimo = m.gv(1);
        if prossimo.is_empty() || prev.is_empty() || r.i_punctuation.prova(prev) {
            let l_len = js::punti_di_codice(m.tutto()) as i64 - 1;
            let mut delim_totale = l_len;
            let mascherato = allinea(masked, src, l_len);

            let mut ultimo = 0;
            while let Some(f) = r.i_del_rdelim.exec(mascherato, ultimo) {
                ultimo = f.fine();
                let Some(r_delim) = delimitatore(&f) else {
                    continue;
                };
                let mut r_len = js::punti_di_codice(r_delim) as i64;
                if r_len != l_len {
                    continue;
                }
                if f.vero(3) || f.vero(4) {
                    delim_totale += r_len;
                    continue;
                }
                delim_totale -= r_len;
                if delim_totale > 0 {
                    continue;
                }
                r_len = r_len.min(r_len + delim_totale);
                let ultimo_car = js::lunghezza_primo_punto(f.tutto()) as i64;
                let fino = l_len + f.inizio() as i64 + ultimo_car + r_len;
                let raw = js::fetta(src, 0, fino as isize).to_vec();
                let text = js::fetta(&raw, l_len as isize, -(l_len as isize)).to_vec();
                let tokens = self.inline_figli(&text)?;
                return Ok(Some(Tok::Del { raw, text, tokens }));
            }
        }
        Ok(None)
    }

    pub fn autolink(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !comincia_con(src, b"<") {
            return Ok(None);
        }
        let Some(c) = self.r.i_autolink.cerca(src) else {
            return Ok(None);
        };
        let testo = c.gv(1).to_vec();
        let href = if c.g(2) == Some(&[0x40][..]) {
            [js::u("mailto:"), testo.clone()].concat()
        } else {
            testo.clone()
        };
        Ok(Some(link_di_testo(c.tutto().to_vec(), href, testo)))
    }

    pub fn url(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        let Some(c) = r.i_url.cerca(src) else {
            return Ok(None);
        };
        let (testo, href, raw);
        if c.g(2) == Some(&[0x40][..]) {
            testo = c.tutto().to_vec();
            href = [js::u("mailto:"), testo.clone()].concat();
            raw = c.tutto().to_vec();
        } else {
            // si controlla il percorso dell'indirizzo esteso
            let mut cap0 = c.tutto().to_vec();
            loop {
                let prima = cap0.clone();
                cap0 = r.i_backpedal.cerca(&prima).map(|m| m.tutto().to_vec()).unwrap_or_default();
                if prima == cap0 {
                    break;
                }
            }
            testo = cap0.clone();
            href = if c.g(1) == Some(&js::u("www.")[..]) {
                [js::u("http://"), cap0.clone()].concat()
            } else {
                cap0.clone()
            };
            raw = cap0;
        }
        Ok(Some(link_di_testo(raw, href, testo)))
    }

    pub fn inline_text(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let escaped = self.in_raw_block;
        // La regola `inline.text` è a mano (`manuali`), con la prova di uguaglianza a `regress`.
        Ok(super::manuali::testo_in_linea(src).map(|n| Tok::Text {
            raw: src[..n].to_vec(),
            text: src[..n].to_vec(),
            tokens: None,
            escaped,
        }))
    }
}
