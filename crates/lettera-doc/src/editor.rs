//! A document being edited: the state, what can be undone, and what happens by itself.

use std::sync::Arc;

use crate::autolink::link_addresses;
use crate::commands::{keys, Done};
use crate::history::{History, Recording};
use crate::node::{utf16_len, Node};
use crate::plain;
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::{State, Transaction};
use crate::typing::{convert_composed, convert_on_enter, delete_pair, expand, type_text, End, Typing};
use crate::Error;

/// The keys that do more than moving the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Starts a new block.
    Enter,
    /// With shift: a line break.
    ShiftEnter,
    /// With the command key (control elsewhere): leaves the block.
    ModEnter,
    /// Deletes backwards.
    Backspace,
    /// Deletes forwards.
    Delete,
    /// Goes to the next cell, or one level deeper.
    Tab,
    /// The opposite of Tab.
    ShiftTab,
}

/// A shortcut that Backspace takes back.
#[derive(Debug, Clone)]
struct Conversion {
    /// The conversion, and what it caused.
    changes: [Transaction; 2],
    /// Where the text that completed the shortcut was, before the conversion.
    typed: (usize, usize),
}

/// A document being edited.
///
/// It has no clock: who calls gives the time, in milliseconds from any origin, which decides what
/// is undone together. If something fails, everything stays as it was.
#[derive(Debug, Clone)]
pub struct Editor {
    state: State,
    history: History,
    /// The last shortcut that was converted, if nothing happened since.
    conversion: Option<Conversion>,
    /// What typing does by itself.
    pub typing: Typing,
    /// The abbreviations of the user, and what each stands for, in one line.
    pub abbreviations: Arc<[(String, String)]>,
    /// For a plain text: what Tab writes. Nothing is converted then, and nothing corrected.
    plain: Option<String>,
}

impl Editor {
    /// Starts to edit a document, with the cursor at its start.
    pub fn new(state: State) -> Self {
        Editor {
            state,
            history: History::new(),
            conversion: None,
            typing: Typing::default(),
            abbreviations: Arc::default(),
            plain: None,
        }
    }

    /// Starts to edit a plain text, as [`plain::document`] makes it. `tab` is what Tab writes.
    pub fn plain(doc: Node, tab: &str) -> Self {
        Editor { plain: Some(tab.to_owned()), ..Self::new(State::new(doc)) }
    }

    /// If what is edited is a plain text.
    pub fn is_plain(&self) -> bool {
        self.plain.is_some()
    }

    /// The document, the selection, the marks for the next text.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// What can be undone and redone.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// Applies a transaction made from [`Editor::state`], and corrects what has to be.
    pub fn apply(&mut self, change: &Transaction, how: Recording, time: u64) -> Result<(), Error> {
        self.apply_composed(change, how, time, None)
    }

    /// Like [`Editor::apply`], for a text that an input method is composing: all the changes with
    /// the same `composition` are undone together.
    pub fn apply_composed(
        &mut self,
        change: &Transaction,
        how: Recording,
        time: u64,
        composition: Option<u32>,
    ) -> Result<(), Error> {
        let mut history = self.history.clone();
        history.record(&self.state, change, how, time, composition)?;
        self.finish(change, history, how, time, false).map(|_| ())
    }

    /// Goes to the state after a change that is already in `history`, and gives the corrections.
    /// `travelled` if the change is undone or done again.
    fn finish(
        &mut self,
        change: &Transaction,
        mut history: History,
        how: Recording,
        time: u64,
        travelled: bool,
    ) -> Result<Transaction, Error> {
        let after = self.state.apply(change);
        let mut fixes = after.transaction();
        if self.plain.is_none() {
            link_addresses(&mut fixes, change, travelled)?;
            fixes.settle(&self.state)?;
        }
        let consequence = match how {
            Recording::Skip => Recording::Skip,
            _ => Recording::Continue,
        };
        history.record(&after, &fixes, consequence, time, None)?;
        self.conversion = None;
        self.state = after.apply(&fixes);
        self.history = history;
        Ok(fixes)
    }

    /// Changes the selection.
    pub fn select(&mut self, selection: Selection) -> Result<(), Error> {
        let mut change = self.state.transaction();
        change.set_selection(selection)?;
        self.apply(&change, Recording::Normal, 0)
    }

    /// Makes the document equal to `doc`, which was changed elsewhere: in another view of it, on the
    /// disk. Only what differs is replaced, so the selection and the history stay with their text; and
    /// it is not something to undo here. False if there was nothing to change.
    pub fn follow(&mut self, doc: &Node) -> Done {
        let mut change = self.state.transaction();
        let (mine, its) = (self.state.doc().content(), doc.content());
        let ends = (mine.size(), its.size());
        let Some(from) = mine.diff_start(its, 0) else { return Ok(false) };
        let (to, end) = mine.diff_end(its, ends.0, ends.1).unwrap_or(ends);
        // The same letters can count from both sides: «aa» that becomes «aaa».
        let overlap = from.saturating_sub(to.min(end));
        let (to, end) = (to + overlap, end + overlap);
        let slice = doc.slice(from, end);
        let done = slice.and_then(|slice| change.replace(from, to, &slice));
        if done.is_err() || change.doc() != doc {
            // The ends of what differs are not at the same depth, or are inside a character.
            change = self.state.transaction();
            change.replace(0, ends.0, &Slice::closed(its.clone()))?;
        }
        self.apply(&change, Recording::Skip, 0)?;
        Ok(true)
    }

    /// Runs a command. False if it had nothing to do.
    pub fn run(&mut self, time: u64, command: impl FnOnce(&mut Transaction) -> Done) -> Done {
        let mut change = self.state.transaction();
        let done = command(&mut change)?;
        if done {
            self.apply(&change, Recording::Normal, time)?;
        }
        Ok(done)
    }

    /// Types a text in place of the selection, and converts the shortcut that it completes.
    pub fn type_text(&mut self, text: &str, time: u64) -> Result<(), Error> {
        if self.plain.is_some() {
            return self.run(time, |tr| plain::insert(tr, text)).map(|_| ());
        }
        let typed = type_text(&self.state, text, self.typing)?;
        self.apply(&typed.text, Recording::Normal, time)?;
        match typed.conversion {
            // If typing the text also corrected something, the shortcut is no longer good.
            Some(change) if change.before() == self.state.doc() => {
                self.convert(change, utf16_len(text), time)
            }
            Some(_) => Ok(()),
            None => match expand(&self.state, &self.abbreviations, End::Typed)? {
                Some(change) => self.convert(change, utf16_len(text), time),
                None => Ok(()),
            },
        }
    }

    /// An input method finished composing a text: converts the shortcut that it completes. False
    /// if there is none.
    pub fn end_composition(&mut self, time: u64) -> Done {
        if self.plain.is_some() {
            return Ok(false);
        }
        match convert_composed(&self.state, self.typing)? {
            Some(change) => self.convert(change, 0, time).map(|()| true),
            None => Ok(false),
        }
    }

    /// Converts a shortcut, completed by a text of the given size before the cursor. It is undone
    /// alone, and leaves what was typed.
    fn convert(&mut self, change: Transaction, size: usize, time: u64) -> Result<(), Error> {
        let (_, cursor) = self.state.selection().range(self.state.doc());
        let mut history = self.history.clone();
        history.close_group();
        history.record(&self.state, &change, Recording::Normal, time, None)?;
        let fixes = self.finish(&change, history, Recording::Normal, time, false)?;
        self.conversion = Some(Conversion {
            changes: [change, fixes],
            typed: (cursor - size, cursor),
        });
        Ok(())
    }

    /// Puts back what was typed before the last shortcut was converted.
    fn take_back(&self) -> Result<Option<Transaction>, Error> {
        let Some(conversion) = &self.conversion else {
            return Ok(None);
        };
        let mut change = self.state.transaction();
        for done in conversion.changes.iter().rev() {
            for (step, before) in done.steps().iter().zip(done.docs()).rev() {
                change.step(step.invert(before)?)?;
            }
        }
        // The text is written again as it is: what is typed next is undone together with it.
        let (from, to) = conversion.typed;
        let typed = change.doc().slice(from, to)?;
        change.replace(from, to, &typed)?;
        Ok(Some(change))
    }

    /// A key. False if it had nothing to do.
    pub fn press(&mut self, key: Key, time: u64) -> Done {
        if let Some(step) = self.plain.clone() {
            return self.run(time, |tr| match key {
                Key::Enter | Key::ShiftEnter | Key::ModEnter => plain::enter(tr),
                Key::Tab => plain::tab(tr, false, &step),
                Key::ShiftTab => plain::tab(tr, true, &step),
                Key::Backspace => keys::backspace(tr),
                Key::Delete => keys::delete(tr),
            });
        }
        match key {
            Key::Enter => {
                if let Some(change) = convert_on_enter(&self.state)? {
                    return self.convert(change, 0, time).map(|()| true);
                }
                if let Some(change) = expand(&self.state, &self.abbreviations, End::Enter)? {
                    self.convert(change, 0, time)?;
                }
                self.run(time, keys::enter)
            }
            Key::ShiftEnter => self.run(time, keys::insert_hard_break),
            Key::ModEnter => self.run(time, keys::mod_enter),
            Key::Backspace => {
                let taken_back = self.take_back()?;
                let pairs = self.typing.close_brackets;
                self.run(time, |tr| {
                    if tr.attempt(keys::clear_code_block)? || pairs && delete_pair(tr)? {
                        return Ok(true);
                    }
                    match taken_back {
                        Some(change) => {
                            *tr = change;
                            Ok(true)
                        }
                        None => keys::backspace(tr),
                    }
                })
            }
            Key::Delete => self.run(time, keys::delete),
            Key::Tab => self.run(time, keys::tab),
            Key::ShiftTab => self.run(time, keys::shift_tab),
        }
    }

    /// The next change will be undone alone, even if it is close to the last.
    pub fn close_group(&mut self) {
        self.history.close_group();
    }

    /// Undoes the last changes. False if there are none.
    pub fn undo(&mut self, time: u64) -> Done {
        let mut history = self.history.clone();
        let change = history.undo(&self.state)?;
        self.travel(change, history, time)
    }

    /// Does again what was undone last. False if there is nothing.
    pub fn redo(&mut self, time: u64) -> Done {
        let mut history = self.history.clone();
        let change = history.redo(&self.state)?;
        self.travel(change, history, time)
    }

    fn travel(&mut self, change: Option<Transaction>, history: History, time: u64) -> Done {
        match change {
            Some(change) => self
                .finish(&change, history, Recording::Normal, time, true)
                .map(|_| true),
            None => Ok(false),
        }
    }
}
