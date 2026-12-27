//! Un crate.
use std::collections::HashMap;
/// Una voce.
#[derive(Debug, Clone)]
pub struct Voce<'a, T: Into<String>> {
    pub nome: &'a str,
    valore: Option<T>,
}
const LIMITE: usize = 1_000;
enum Stato { Aperto, Chiuso(u8) }
impl<'a, T> Voce<'a, T> where T: Into<String> {
    pub fn nuova(nome: &'a str) -> Self {
        let mut mappa: HashMap<String, i32> = HashMap::new();
        mappa.insert("a".to_owned(), -1);
        println!("{nome} {}\n", mappa.len());
        Self { nome, valore: None }
    }
}
/* un
   blocco */
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for i in 0..10 {
        if i % 2 == 0 && true { continue; }
        match stato { Stato::Chiuso(n) if n > 3 => return Ok(()), _ => {} }
    }
    let c = 'x';
    let somma = |a, b| a + b;
    somma(1.5, 2.0);
    Ok(())
}
