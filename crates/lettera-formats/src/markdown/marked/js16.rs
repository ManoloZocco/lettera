//! Le stringhe di JavaScript, che sono sequenze di unità UTF-16: `marked` taglia, misura e cerca
//! per unità, e un taglio può cadere dentro una coppia di surrogati (un'emoji). Per ripetere gli
//! stessi risultati, byte per byte, il porting tiene i testi come `Vec<u16>` e li passa come
//! `&[u16]`; le funzioni qui sotto sono le poche operazioni di `String` che servono.

use crate::markdown::js::spazio;

/// Una stringa JavaScript che possediamo.
pub(super) type U = Vec<u16>;

/// Da `&str` a stringa JavaScript.
pub(super) fn u(s: &str) -> U {
    s.encode_utf16().collect()
}

/// Da stringa JavaScript a `String`, con U+FFFD al posto dei mezzi surrogati
/// (`String.prototype.toWellFormed`).
pub(super) fn testo(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

/// Se l'unità è uno spazio per `\s` e `trim()` di JavaScript.
pub(super) fn e_spazio(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(spazio)
}

/// `String.prototype.trim`.
pub(super) fn trim(s: &[u16]) -> &[u16] {
    trim_end(trim_start(s))
}

/// `String.prototype.trimStart`.
pub(super) fn trim_start(s: &[u16]) -> &[u16] {
    let n = s.iter().take_while(|&&c| e_spazio(c)).count();
    &s[n..]
}

/// `String.prototype.trimEnd`.
pub(super) fn trim_end(s: &[u16]) -> &[u16] {
    let n = s.iter().rev().take_while(|&&c| e_spazio(c)).count();
    &s[..s.len() - n]
}

/// `s.slice(da, a)` con indici che possono essere negativi (contano dalla fine).
pub(super) fn fetta(s: &[u16], da: isize, a: isize) -> &[u16] {
    let n = s.len() as isize;
    let norm = |i: isize| if i < 0 { (n + i).max(0) } else { i.min(n) } as usize;
    let (da, a) = (norm(da), norm(a));
    if da >= a {
        &[]
    } else {
        &s[da..a]
    }
}

/// `s.slice(da)`.
pub(super) fn da(s: &[u16], da: usize) -> &[u16] {
    &s[da.min(s.len())..]
}

/// `s.substring(0, n)`.
pub(super) fn primi(s: &[u16], n: usize) -> &[u16] {
    &s[..n.min(s.len())]
}

/// `s.indexOf(ago)` per un ago letterale.
pub(super) fn cerca(s: &[u16], ago: &str) -> Option<usize> {
    if ago.is_ascii() {
        let b = ago.as_bytes();
        let Some(&primo) = b.first() else { return Some(0) };
        if b.len() > s.len() {
            return None;
        }
        let ultimo_inizio = s.len() - b.len();
        let mut i = 0;
        while i <= ultimo_inizio {
            let p = s[i..=ultimo_inizio].iter().position(|&c| c == u16::from(primo))?;
            i += p;
            if b.iter().zip(&s[i..]).all(|(&a, &c)| c == u16::from(a)) {
                return Some(i);
            }
            i += 1;
        }
        return None;
    }
    let ago: Vec<u16> = ago.encode_utf16().collect();
    cerca_u(s, &ago, 0)
}

/// `s.indexOf(ago, da)`.
pub(super) fn cerca_u(s: &[u16], ago: &[u16], da: usize) -> Option<usize> {
    if ago.is_empty() {
        return Some(da.min(s.len()));
    }
    if da >= s.len() || ago.len() > s.len() - da {
        return None;
    }
    let primo = ago[0];
    let ultimo_inizio = s.len() - ago.len();
    let mut i = da;
    while i <= ultimo_inizio {
        i += s[i..=ultimo_inizio].iter().position(|&c| c == primo)?;
        if &s[i..i + ago.len()] == ago {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// La posizione di un'unità.
pub(super) fn posizione(s: &[u16], c: u16) -> Option<usize> {
    s.iter().position(|&x| x == c)
}

/// `s.startsWith(ago)`.
pub(super) fn inizia(s: &[u16], ago: &str) -> bool {
    let mut it = s.iter();
    ago.encode_utf16().all(|c| it.next() == Some(&c))
}

/// `s === "letterale"`.
pub(super) fn uguale(s: &[u16], altro: &str) -> bool {
    s.iter().copied().eq(altro.encode_utf16())
}

/// `s.split("\n")`.
pub(super) fn righe(s: &[u16]) -> Vec<&[u16]> {
    s.split(|&c| c == 0x0a).collect()
}

/// `lines.join('\n')`.
pub(super) fn unisci<'a>(righe: impl Iterator<Item = &'a [u16]>) -> U {
    let mut fuori = U::new();
    for (i, r) in righe.enumerate() {
        if i > 0 {
            fuori.push(0x0a);
        }
        fuori.extend_from_slice(r);
    }
    fuori
}

/// `s.split("\n", 1)[0]`: fino al primo a capo, escluso.
pub(super) fn prima_riga(s: &[u16]) -> &[u16] {
    match posizione(s, 0x0a) {
        Some(p) => &s[..p],
        None => s,
    }
}

/// `rtrim(s, c)` di marked: toglie le `c` in fondo.
pub(super) fn rtrim(s: &[u16], c: u16) -> &[u16] {
    let n = s.iter().rev().take_while(|&&x| x == c).count();
    &s[..s.len() - n]
}

/// `s.replace(/c$/, '')`: toglie una sola `c` in fondo.
pub(super) fn rtrim_una_volta(s: &[u16], c: u16) -> &[u16] {
    match s.split_last() {
        Some((&ultimo, resto)) if ultimo == c => resto,
        _ => s,
    }
}

/// Quanti punti di codice ha la stringa (`[...s].length`): una coppia di surrogati ne vale uno.
pub(super) fn punti_di_codice(s: &[u16]) -> usize {
    char::decode_utf16(s.iter().copied()).count()
}

/// Le unità del primo punto di codice (`[...s][0].length`): 2 per una coppia, altrimenti 1; 0 se
/// la stringa è vuota.
pub(super) fn lunghezza_primo_punto(s: &[u16]) -> usize {
    match s {
        [] => 0,
        [0xd800..=0xdbff, 0xdc00..=0xdfff, ..] => 2,
        _ => 1,
    }
}

/// `s.toLowerCase()`: i mezzi surrogati restano com'erano.
pub(super) fn minuscolo(s: &[u16]) -> U {
    let mut fuori = U::with_capacity(s.len());
    let mut tratto = String::new();
    let vuota = |tratto: &mut String, fuori: &mut U| {
        if !tratto.is_empty() {
            fuori.extend(tratto.to_lowercase().encode_utf16());
            tratto.clear();
        }
    };
    for c in char::decode_utf16(s.iter().copied()) {
        match c {
            Ok(c) => tratto.push(c),
            Err(e) => {
                vuota(&mut tratto, &mut fuori);
                fuori.push(e.unpaired_surrogate());
            }
        }
    }
    vuota(&mut tratto, &mut fuori);
    fuori
}

/// `+cifre` per una stringa di sole cifre ASCII (al massimo nove: il numero di un elenco).
pub(super) fn numero(cifre: &[u16]) -> u64 {
    cifre.iter().fold(0u64, |a, &c| a * 10 + u64::from(c - 0x30))
}

/// `encodeURI(s)`, oppure `None` se `s` ha un mezzo surrogato (JavaScript lancia `URIError`).
pub(super) fn encode_uri(s: &[u16]) -> Option<U> {
    const NON_RISERVATI: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789;,/?:@&=+$-_.!~*'()#";
    let mut fuori = U::with_capacity(s.len());
    for c in char::decode_utf16(s.iter().copied()) {
        let c = c.ok()?;
        if c.is_ascii() && NON_RISERVATI.contains(&(c as u8)) {
            fuori.push(c as u16);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                fuori.extend(format!("%{b:02X}").encode_utf16());
            }
        }
    }
    Some(fuori)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    #[test]
    fn taglia_come_javascript() {
        let s = u("abcdef");
        assert_eq!(testo(fetta(&s, 1, -1)), "bcde");
        assert_eq!(testo(fetta(&s, -2, 10)), "ef");
        assert_eq!(testo(fetta(&s, 4, 2)), "");
        assert_eq!(testo(da(&s, 9)), "");
    }

    #[test]
    fn cerca_unita() {
        let s = u("a:::b:::");
        assert_eq!(cerca(&s, ":::"), Some(1));
        assert_eq!(cerca_u(&s, &u(":::"), 2), Some(5));
        assert_eq!(cerca(&s, "x"), None);
        assert_eq!(cerca(&s, ""), Some(0));
    }

    #[test]
    fn emoji_vale_due_unita_e_un_punto() {
        let s = u("😀a");
        assert_eq!(s.len(), 3);
        assert_eq!(punti_di_codice(&s), 2);
        assert_eq!(lunghezza_primo_punto(&s), 2);
        assert_eq!(lunghezza_primo_punto(&s[1..]), 1);
    }

    #[test]
    fn encode_uri_come_javascript() {
        assert_eq!(testo(&encode_uri(&u("a b/é?x=1#y")).unwrap()), "a%20b/%C3%A9?x=1#y");
        assert!(encode_uri(&[0xd800]).is_none());
        assert_eq!(testo(&encode_uri(&u("😀")).unwrap()), "%F0%9F%98%80");
        assert_eq!(testo(&encode_uri(&u("[]%")).unwrap()), "%5B%5D%25");
    }

    #[test]
    fn trim_con_gli_spazi_di_js() {
        assert_eq!(testo(trim(&u("\u{feff} a \u{85}"))), "a \u{85}");
    }

    #[test]
    fn minuscolo_con_surrogati_isolati() {
        let mut s = u("ÀB");
        s.push(0xd800);
        s.extend(u("C"));
        let m = minuscolo(&s);
        assert_eq!(m, [u("àb"), vec![0xd800], u("c")].concat());
    }
}
