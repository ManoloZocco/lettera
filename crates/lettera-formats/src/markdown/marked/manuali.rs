//! Regole riscritte a mano, per la velocità.
//!
//! `inline.text` cerca il suo punto d'arresto con un `[\s\S]*?` e una previsione a ogni unità, e si
//! prova su ogni pezzo di testo: con `regress` sul romanzo (953 KB) era quasi metà del tempo. Le
//! altre funzioni trovano dove comincia un'estensione o un tratto da mascherare. Ognuna che
//! sostituisce una regola ha un test che la confronta con `regress` su testo generato (in fondo).

use super::js16 as js;

fn e(s: &[u16], i: usize, c: u8) -> bool {
    s.get(i) == Some(&u16::from(c))
}

/// Le unità di `[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]`, la classe dell'indirizzo e-mail nelle regole.
fn classe_email(c: u16) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?_`{|}~-".contains(&b))
}

/// `(?= {2,}\n)` in `s[i..]`.
fn due_spazi_e_a_capo(s: &[u16], i: usize) -> bool {
    let mut k = i;
    while e(s, k, b' ') {
        k += 1;
    }
    k - i >= 2 && e(s, k, b'\n')
}

/// `(?=[classe]+@)` in `s[i..]`.
fn email_poi_chiocciola(s: &[u16], i: usize) -> bool {
    let mut k = i;
    while s.get(k).copied().is_some_and(classe_email) {
        k += 1;
    }
    k > i && e(s, k, b'@')
}

/// La lunghezza della corrispondenza di `inline.text` (gfm) su `src`, o `None` se non corrisponde:
///
/// ```text
/// ^([`~]+|[^`~])(?:(?= {2,}\n)|(?=[email]+@)|[\s\S]*?(?:(?=[\\<!\[`*~_]|\b_|[hH][tT][tT][pP][sS]?
///   |[fF][tT][pP]:\/\/|www\.|$)|[^ ](?= {2,}\n)|[^email](?=[email]+@)))
/// ```
///
/// Il primo gruppo prende tutta la fila di `` ` `` e `~` (il resto riesce sempre, grazie al `$`,
/// quindi non si torna indietro) oppure un'unità qualunque. Poi si cerca il primo punto che
/// chiude: a ogni unità `j` le tre alternative, nell'ordine.
pub(super) fn testo_in_linea(src: &[u16]) -> Option<usize> {
    let primo = *src.first()?;
    let mut inizio = 1;
    if primo == 0x60 || primo == 0x7e {
        while src.get(inizio).is_some_and(|&c| c == 0x60 || c == 0x7e) {
            inizio += 1;
        }
    }
    if due_spazi_e_a_capo(src, inizio) || email_poi_chiocciola(src, inizio) {
        return Some(inizio);
    }
    let mut j = inizio;
    loop {
        // (?=[\\<!\[`*~_]|\b_|http|ftp://|www\.|$): `\b_` è già dentro l'insieme.
        let Some(&c) = src.get(j) else { return Some(j) };
        match u8::try_from(c) {
            Ok(b'\\' | b'<' | b'!' | b'[' | b'`' | b'*' | b'~' | b'_') => return Some(j),
            Ok(b'h' | b'H') if prefisso_senza_maiuscole(&src[j..], "http") => return Some(j),
            Ok(b'f' | b'F') if prefisso_senza_maiuscole(&src[j..], "ftp://") => return Some(j),
            Ok(b'w') if js::inizia(&src[j..], "www.") => return Some(j),
            _ => {}
        }
        // [^ ](?= {2,}\n): serve uno spazio subito dopo.
        if c != 0x20 && e(src, j + 1, b' ') && due_spazi_e_a_capo(src, j + 1) {
            return Some(j + 1);
        }
        // [^email](?=[email]+@)
        if !classe_email(c) && email_poi_chiocciola(src, j + 1) {
            return Some(j + 1);
        }
        j += 1;
    }
}

/// Se `s` comincia con `ago` (ASCII) a meno delle maiuscole: `[hH][tT][tT][pP]` ecc.
fn prefisso_senza_maiuscole(s: &[u16], ago: &str) -> bool {
    s.len() >= ago.len()
        && ago
            .bytes()
            .zip(s)
            .all(|(a, &c)| c == u16::from(a) || (a.is_ascii_lowercase() && c == u16::from(a.to_ascii_uppercase())))
}

/// Il primo indice `>= da` dove `masked` ha un `[`, un `` ` `` o un `<`: gli unici da cui può
/// cominciare `inline.blockSkip`.
pub(super) fn candidato_blocco(masked: &[u16], da: usize) -> Option<usize> {
    masked
        .get(da..)?
        .iter()
        .position(|&c| c == 0x5b || c == 0x60 || c == 0x3c)
        .map(|p| p + da)
}

/// Il primo indice di `\n[ \t]*\n` in `s`: la fine del primo paragrafo (la regola
/// `RIGA_VUOTA` delle estensioni).
pub(super) fn riga_vuota(s: &[u16]) -> Option<usize> {
    let mut da = 0;
    while let Some(p) = js::posizione(js::da(s, da), 0x0a) {
        let p = da + p;
        let mut k = p + 1;
        while s.get(k).is_some_and(|&c| c == 0x20 || c == 0x09) {
            k += 1;
        }
        if e(s, k, b'\n') {
            return Some(p);
        }
        da = p + 1;
    }
    None
}

/// Il primo indice di `\[\^[\w-]+\]:` in `s` (l'inizio di una definizione di nota).
pub(super) fn inizio_nota(s: &[u16]) -> Option<usize> {
    let mut da = 0;
    while let Some(p) = js::cerca_u(s, &[0x5b, 0x5e], da) {
        let mut k = p + 2;
        while s
            .get(k)
            .is_some_and(|&c| u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        {
            k += 1;
        }
        if k > p + 2 && e(s, k, b']') && e(s, k + 1, b':') {
            return Some(p);
        }
        da = p + 1;
    }
    None
}

/// `min(indexOf)` di `$`, `==`, `^`, `~`, `[^` e `{{`: l'inizio in linea delle estensioni.
pub(super) fn inizio_estensione_in_linea(s: &[u16]) -> Option<usize> {
    (0..s.len()).find(|&i| match u8::try_from(s[i]) {
        Ok(b'$' | b'^' | b'~') => true,
        Ok(b'=') => e(s, i + 1, b'='),
        Ok(b'[') => e(s, i + 1, b'^'),
        Ok(b'{') => e(s, i + 1, b'{'),
        _ => false,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::super::regole::{lettera, Re};
    use super::super::regole_generate as g;
    use super::js::U;
    use super::*;

    /// Un generatore di numeri a caso, deterministico (xorshift).
    struct Caso(u64);
    impl Caso {
        fn prossimo(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn fino(&mut self, n: usize) -> usize {
            (self.prossimo() % n as u64) as usize
        }
    }

    fn testo_a_caso(c: &mut Caso, alfabeto: &[&str], max: usize) -> U {
        let n = c.fino(max + 1);
        let mut s = String::new();
        for _ in 0..n {
            s.push_str(alfabeto[c.fino(alfabeto.len())]);
        }
        js::u(&s)
    }

    const ALFABETO_TESTO: &[&str] = &[
        "a", "b", "Z", "9", " ", "  ", "\n", "\t", "`", "~", "\\", "<", "!", "[", "*", "_", "-", ".", "@", "h", "H", "http", "HTTPS", "tTp", "ftp://", "FTP:", "www.", "www", "x@y", "é", "😀", "\u{2028}",
        "\u{a0}", "#", "$", "|", "=",
    ];

    #[test]
    fn il_testo_a_mano_e_uguale_a_regress() {
        let i_text = Re::nuova("inline.text", g::INLINE_TEXT.sorgente, g::INLINE_TEXT.flag).unwrap();
        let mut c = Caso(0x9e37_79b9_7f4a_7c15);
        for _ in 0..200_000 {
            let s = testo_a_caso(&mut c, ALFABETO_TESTO, 14);
            let atteso = i_text.cerca(&s).map(|m| m.tutto().len());
            assert_eq!(testo_in_linea(&s), atteso, "testo {:?}", js::testo(&s));
        }
    }

    #[test]
    fn le_ricerche_delle_estensioni_a_mano_sono_uguali_a_regress() {
        let riga_vuota_re = Re::nuova("riga vuota", lettera::RIGA_VUOTA.sorgente, "").unwrap();
        let nota_re = Re::nuova("nota", lettera::FOOTNOTE_START.sorgente, "").unwrap();
        let alfabeto = &["a", "[", "^", "]", ":", "-", "_", "1", "\n", " ", "\t", "{", "}", "=", "$", "~", ":::", "[^1]:", "\n\n", "😀"];
        let mut c = Caso(0xdead_beef_cafe_f00d);
        for _ in 0..300_000 {
            let s = testo_a_caso(&mut c, alfabeto, 12);
            assert_eq!(riga_vuota(&s), riga_vuota_re.cerca(&s).map(|m| m.inizio()), "riga vuota su {:?}", js::testo(&s));
            assert_eq!(inizio_nota(&s), nota_re.cerca(&s).map(|m| m.inizio()), "nota su {:?}", js::testo(&s));
            let atteso = ["$", "==", "^", "~", "[^", "{{"].iter().filter_map(|a| js::cerca(&s, a)).min();
            assert_eq!(inizio_estensione_in_linea(&s), atteso, "in linea su {:?}", js::testo(&s));
        }
    }
}
