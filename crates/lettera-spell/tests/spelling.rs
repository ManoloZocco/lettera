//! With the dictionaries that Lettera has.

#![allow(clippy::unwrap_used)]

use std::io::Read;
use std::path::Path;

use lettera_lang::language::Language;
use lettera_spell::{dictionaries, Speller, Taught};

fn read(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("dictionaries").join(format!("{name}.gz"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap()).read_to_string(&mut text).unwrap();
    text
}

fn speller(language: Language) -> Speller {
    let files: Vec<_> = dictionaries(language).iter().map(|name| (read(&format!("{name}.aff")), read(&format!("{name}.dic")))).collect();
    Speller::new(language, files.iter().map(|(rules, words)| (rules.as_str(), words.as_str()))).unwrap()
}

fn wrong<'a>(speller: &Speller, text: &'a str) -> Vec<&'a str> {
    speller.check(text, &Taught::default()).into_iter().map(|word| &text[word]).collect()
}

#[test]
fn italian() {
    let it = speller(Language::Italian);
    let right = "L’amico dell'università c’è: un po’ d’acqua, sant'Antonio e l’«Espresso». Qual è? E' tardi, «dell’» \
                 nell’82 ho visto 'casa' e la NATO; scrivi a nome.cognome@esempio.it o vedi https://esempio.it/pagina e note.md, x_uno.";
    assert_eq!(wrong(&it, right), [""; 0]);
    assert_eq!(wrong(&it, "Qual'è la caza propio perche? L’amicco politico-econnomico"), ["Qual'è", "caza", "propio", "perche", "L’amicco", "econnomico"]);
    assert_eq!(it.suggest("propio")[0], "proprio");
    assert!(it.suggest("dell’universita").contains(&"dell’università".to_owned()), "{:?}", it.suggest("dell’universita"));
}

#[test]
fn the_other_languages() {
    let en = speller(Language::English);
    assert_eq!(wrong(&en, "The colour of Mary's color isn’t grey, o'clock realise 'quoted'. Teh recieve"), ["Teh", "recieve"]);
    assert!(en.suggest("recieve").contains(&"receive".to_owned()));
    let fr = speller(Language::French);
    assert_eq!(wrong(&fr, "L’homme qu’il aujourd’hui porte-monnaie, est-ce cœur ? accomoder"), ["accomoder"]);
    assert_eq!(wrong(&speller(Language::Spanish), "El niño está aquí, ¿qué haces? hablár"), ["hablár"]);
    assert_eq!(wrong(&speller(Language::German), "Die Straße, Schreibtischlampe, geht’s gut. Strasze"), ["Strasze"]);
    assert_eq!(wrong(&speller(Language::Portuguese), "Ele disse-me que a ação, você e o facto. coraçao"), ["coraçao"]);
}

#[test]
fn what_the_user_taught_is_right() {
    let it = speller(Language::Italian);
    let mut taught = Taught::read("Zorblax\r\n\nfrabula\n");
    let check = |text: &str, taught: &Taught| it.check(text, taught).len();
    assert_eq!(check("Zorblax vide l’Zorblax, ZORBLAX. Frabula e frabula", &taught), 0);
    // The name of someone is not written as any word.
    assert_eq!(check("zorblax", &taught), 1);
    assert!(taught.add("quell’altrove") && !taught.add("quell'altrove"));
    assert_eq!(taught.write(), "Zorblax\nfrabula\nquell'altrove\n");
    assert!(taught.remove("Zorblax") && !taught.contains("Zorblax"));
    assert_eq!(check("Zorblax", &taught), 1);
}
