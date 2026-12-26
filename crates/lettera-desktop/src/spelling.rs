//! The spelling: the dictionary of the language of the text, and the words that the user taught to it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, AppContext, Global, Task};
use lettera_config::settings::Settings;
use lettera_disk::atomic_write;
use lettera_lang::language::Language;
use lettera_spell::{Speller, Taught, dictionaries};

use crate::settings_panel::changed;
use crate::{Environment, resources};

/// The words of the user, one for each line, in the folder of the app.
const TAUGHT: &str = "dictionary.txt";

enum Found {
    Looking(#[allow(dead_code)] Task<()>),
    Ready(Arc<Speller>),
    /// Its files are not there, or are damaged.
    Missing,
}

struct Spelling {
    found: HashMap<&'static str, Found>,
    taught: Rc<Taught>,
    /// What the editors have, with the language that it is for.
    given: Option<(Language, lettera_editor::Spelling)>,
    system: Rc<System>,
}

/// What the system said of the words that are not in the dictionary. It is another process that answers, and the
/// editors ask while they draw: each word is asked once.
#[derive(Default)]
struct System(RefCell<HashMap<String, bool>>);

impl System {
    fn knows(&self, word: &str, ask: impl Fn(&str) -> bool) -> bool {
        let mut answers = self.0.borrow_mut();
        if let Some(known) = answers.get(word) {
            return *known;
        }
        let known = ask(word);
        answers.insert(word.to_owned(), known);
        known
    }
}

impl Global for Spelling {}

/// The language of the spelling, if it is on.
fn language(settings: &Settings) -> Option<Language> {
    Language::from_code(settings.spellcheck_language.as_str()).filter(|_| settings.spellcheck)
}

fn read(language: Language) -> Option<Speller> {
    let folder = resources("dictionaries", "crates/lettera-spell/dictionaries");
    let read = |name: String| {
        let mut text = String::new();
        let file = std::fs::File::open(folder.join(name)).ok()?;
        flate2::read::GzDecoder::new(file).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let files = dictionaries(language).iter().map(|name| Some((read(format!("{name}.aff.gz"))?, read(format!("{name}.dic.gz"))?)));
    let files: Vec<_> = files.collect::<Option<_>>()?;
    Speller::new(language, files.iter().map(|(rules, words)| (rules.as_str(), words.as_str()))).ok()
}

fn path(cx: &App) -> PathBuf {
    cx.global::<Environment>().config_dir.join(TAUGHT)
}

fn state(cx: &mut App) -> &mut Spelling {
    if !cx.has_global::<Spelling>() {
        let text = std::fs::read(path(cx)).unwrap_or_default();
        let taught = Rc::new(Taught::read(&String::from_utf8_lossy(&text)));
        cx.set_global(Spelling { found: HashMap::new(), taught, given: None, system: Rc::default() });
    }
    cx.global_mut::<Spelling>()
}

/// The dictionary of now, if it is ready. The first time it is read, and then every window is told.
fn speller(cx: &mut App) -> Option<Arc<Speller>> {
    let language = language(&cx.global::<Environment>().settings)?;
    match state(cx).found.get(language.code()) {
        Some(Found::Ready(speller)) => return Some(speller.clone()),
        Some(_) => return None,
        None => {}
    }
    let reading = cx.background_spawn(async move { read(language) });
    let task = cx.spawn(async move |cx| {
        let speller = reading.await.map_or(Found::Missing, |speller| Found::Ready(Arc::new(speller)));
        cx.update(|cx| {
            state(cx).found.insert(language.code(), speller);
            changed(false, Ok(()), cx);
        });
    });
    state(cx).found.insert(language.code(), Found::Looking(task));
    None
}

/// What the editors ask which words are wrong.
pub(crate) fn for_the_editor(cx: &mut App) -> Option<lettera_editor::Spelling> {
    let speller = speller(cx)?;
    let state = state(cx);
    if let Some((_, given)) = state.given.as_ref().filter(|(language, _)| *language == speller.language()) {
        return Some(given.clone());
    }
    let (language, taught, system) = (speller.language(), state.taught.clone(), state.system.clone());
    let given = lettera_editor::Spelling::new(move |text| {
        let mut wrong = speller.check(text, &taught);
        wrong.retain(|word| !system.knows(&text[word.clone()], system_knows));
        wrong
    });
    state.given = Some((language, given.clone()));
    Some(given)
}

/// The user comes back to the app: another one may have taught a word to the system.
pub(crate) fn ask_again(cx: &mut App) {
    if cx.has_global::<Spelling>() {
        state(cx).system.0.borrow_mut().clear();
    }
}

/// If the user taught a word to the system, from any app: today's app has the spelling of the system, and would not mark it.
#[cfg(all(target_os = "macos", not(test)))]
fn system_knows(word: &str) -> bool {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;

    let word = NSString::from_str(word);
    // SAFETY: the shared checker of AppKit, on the thread of the windows, where the editors draw.
    unsafe {
        let checker: Retained<AnyObject> = msg_send![class!(NSSpellChecker), sharedSpellChecker];
        let knows: Bool = msg_send![&*checker, hasLearnedWord: &*word];
        knows.as_bool()
    }
}

/// In the tests, always the same: they do not depend on who runs them.
#[cfg(test)]
fn system_knows(word: &str) -> bool {
    word == "Vattelapesca"
}

#[cfg(all(not(target_os = "macos"), not(test)))]
fn system_knows(_: &str) -> bool {
    false
}

/// What a wrong word could be.
pub(crate) fn suggest(word: String, cx: &mut App) -> Task<Vec<String>> {
    let Some(speller) = speller(cx) else { return Task::ready(Vec::new()) };
    cx.background_spawn(async move { speller.suggest(&word) })
}

/// If the user taught this word.
pub(crate) fn is_taught(word: &str, cx: &mut App) -> bool {
    language(&cx.global::<Environment>().settings).is_some() && state(cx).taught.contains(word)
}

/// Teaches a word, or forgets it.
pub(crate) fn teach(word: &str, known: bool, cx: &mut App) {
    let path = path(cx);
    let state = state(cx);
    let taught = Rc::make_mut(&mut state.taught);
    if !(if known { taught.add(word) } else { taught.remove(word) }) {
        return;
    }
    let text = taught.write();
    state.given = None;
    let saved = path.parent().is_some_and(|folder| std::fs::create_dir_all(folder).is_ok()) && atomic_write(&path, text.as_bytes()).is_ok();
    changed(false, saved.then_some(()).ok_or(TAUGHT), cx);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    #[test]
    fn the_system_is_asked_once_for_each_word() {
        let (system, asked) = (super::System::default(), Cell::new(0));
        let ask = |word: &str| {
            asked.set(asked.get() + 1);
            word == "sì"
        };
        for _ in 0..3 {
            assert!(system.knows("sì", ask) && !system.knows("no", ask));
        }
        assert_eq!(asked.get(), 2);
    }
}
