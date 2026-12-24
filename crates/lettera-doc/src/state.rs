//! The document with its selection, and the transactions that change them.

use std::ops::{Deref, DerefMut};

use lettera_model::MarkType;

use crate::map::Bias;
use crate::mark::Mark;
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::selection::{side_after, Selection};
use crate::slice::Slice;
use crate::step::Step;
use crate::table::{fix_tables, normalized};
use crate::transform::Transform;
use crate::Error;

/// What is being edited at one moment: immutable, and cheap to clone.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    doc: Node,
    selection: Selection,
    stored_marks: Option<Vec<Mark>>,
}

impl State {
    /// A document with the cursor at its start.
    pub fn new(doc: Node) -> Self {
        let selection = Selection::at_start(&doc);
        State {
            doc,
            selection,
            stored_marks: None,
        }
    }

    /// The same document with another selection.
    pub fn with_selection(mut self, selection: Selection) -> Result<Self, Error> {
        selection.check(&self.doc)?;
        self.selection = selection;
        self.stored_marks = None;
        Ok(self)
    }

    /// The document.
    pub fn doc(&self) -> &Node {
        &self.doc
    }

    /// The selection.
    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// The marks chosen for the next text, when they are not those of the text around the cursor.
    pub fn stored_marks(&self) -> Option<&[Mark]> {
        self.stored_marks.as_deref()
    }

    /// Starts a transaction.
    pub fn transaction(&self) -> Transaction {
        Transaction {
            change: Transform::new(self.doc.clone()),
            selection: self.selection,
            selection_at: 0,
            stored_marks: self.stored_marks.clone(),
            marks_at: 0,
        }
    }

    /// The state after a transaction.
    pub fn apply(&self, transaction: &Transaction) -> State {
        let selection = transaction.selection();
        let marks = transaction.stored_marks().map(<[Mark]>::to_vec);
        State {
            doc: transaction.doc().clone(),
            selection,
            stored_marks: marks.filter(|_| selection.cursor_pos().is_some()),
        }
    }
}

/// A [`Transform`] that also moves the selection and keeps the marks for the next text.
///
/// The commands work on a transaction, one after the other, and each sees what the previous ones
/// did.
#[derive(Debug, Clone)]
pub struct Transaction {
    change: Transform,
    /// Valid after `selection_at` steps; [`Transaction::selection`] moves it past the others.
    selection: Selection,
    selection_at: usize,
    /// Valid only if there have been no steps since.
    stored_marks: Option<Vec<Mark>>,
    marks_at: usize,
}

impl Deref for Transaction {
    type Target = Transform;

    fn deref(&self) -> &Transform {
        &self.change
    }
}

impl DerefMut for Transaction {
    fn deref_mut(&mut self) -> &mut Transform {
        &mut self.change
    }
}

impl Transaction {
    /// The selection, after the steps done so far.
    pub fn selection(&self) -> Selection {
        let steps = &self.maps()[self.selection_at..];
        if steps.is_empty() {
            self.selection
        } else {
            let before = &self.docs()[self.selection_at];
            self.selection.map(before, self.doc(), steps)
        }
    }

    /// The start and the end of the selection, resolved.
    pub fn selection_ends(&self) -> Result<(ResolvedPos, ResolvedPos), Error> {
        self.selection().ends(self.doc())
    }

    /// The position of the cursor, resolved, if nothing is selected.
    pub fn cursor(&self) -> Result<Option<ResolvedPos>, Error> {
        let pos = self.selection().cursor_pos();
        pos.map(|pos| self.doc().resolve(pos)).transpose()
    }

    /// Changes the selection.
    pub fn set_selection(&mut self, selection: Selection) -> Result<(), Error> {
        selection.check(self.doc())?;
        self.selection = selection;
        self.selection_at = self.steps().len();
        self.stored_marks = None;
        Ok(())
    }

    /// The marks chosen for the next text. A change to the document forgets them.
    pub fn stored_marks(&self) -> Option<&[Mark]> {
        self.stored_marks
            .as_deref()
            .filter(|_| self.marks_at == self.steps().len())
    }

    /// Chooses the marks for the next text, or goes back to those of the text around.
    pub fn set_stored_marks(&mut self, marks: Option<Vec<Mark>>) {
        self.stored_marks = marks;
        self.marks_at = self.steps().len();
    }

    /// The marks that a text typed now would take.
    pub fn active_marks(&self) -> Result<Vec<Mark>, Error> {
        match self.stored_marks() {
            Some(marks) => Ok(marks.to_vec()),
            None => {
                let (_, head) = self.selection().anchor_head(self.doc());
                Ok(self.doc().resolve(head)?.marks())
            }
        }
    }

    /// Makes sure that the next text takes exactly these marks.
    pub fn ensure_marks(&mut self, marks: Vec<Mark>) -> Result<(), Error> {
        let current = match self.stored_marks() {
            Some(marks) => marks.to_vec(),
            None => self.selection_ends()?.0.marks(),
        };
        if current != marks {
            self.set_stored_marks(Some(marks));
        }
        Ok(())
    }

    /// Adds a mark to those of the next text.
    pub fn add_stored_mark(&mut self, mark: &Mark) -> Result<(), Error> {
        self.ensure_marks(mark.add_to(&self.active_marks()?))
    }

    /// Removes the marks of a type from those of the next text.
    pub fn remove_stored_mark(&mut self, kind: &MarkType) -> Result<(), Error> {
        let mut marks = self.active_marks()?;
        marks.retain(|m| m.kind() != kind);
        self.ensure_marks(marks)
    }

    /// Replaces the selection, and puts the cursor after what was inserted.
    pub fn replace_selection(&mut self, slice: &Slice) -> Result<(), Error> {
        let selection = self.selection();
        if matches!(selection, Selection::Cells { .. }) {
            return self.replace_cells(slice);
        }
        let nothing = slice.content.is_empty();
        if selection == Selection::All && nothing {
            let size = self.doc().content().size();
            self.delete(0, size)?;
            let start = Selection::at_start(self.doc());
            if start != self.selection() {
                self.set_selection(start)?;
            }
            return Ok(());
        }
        let (from, to) = selection.ends(self.doc())?;
        let since = self.steps().len();
        self.replace_range(from.pos(), to.pos(), slice)?;
        self.select_insertion_end(since, side_after(slice))?;
        // Text typed over a deleted one takes its marks.
        if nothing && matches!(selection, Selection::Text { .. }) {
            if let Some(marks) = from.marks_across(&to) {
                self.ensure_marks(marks)?;
            }
        }
        Ok(())
    }

    /// Replaces the selection with a node. With `inherit`, it takes the marks of the text around.
    pub fn replace_selection_with(&mut self, node: Node, inherit: bool) -> Result<(), Error> {
        let (from, to) = self.selection_ends()?;
        let node = if inherit {
            node.with_marks(self.marks_for(&from, &to))
        } else {
            node
        };
        if matches!(self.selection(), Selection::Cells { .. }) {
            return self.replace_cells(&Slice::closed(node));
        }
        let side = if node.is_inline() {
            Bias::Before
        } else {
            Bias::After
        };
        let since = self.steps().len();
        self.replace_range_with(from.pos(), to.pos(), node)?;
        self.select_insertion_end(since, side)
    }

    /// Puts a slice in the head cell and empties the others.
    fn replace_cells(&mut self, slice: &Slice) -> Result<(), Error> {
        let since = self.steps().len();
        let ranges = self.selection().ranges(self.doc());
        let mut content = Some(slice);
        for &(from, to) in &ranges {
            let (from, to) = (self.mapped(since, from), self.mapped(since, to));
            self.replace(from, to, content.take().unwrap_or(&Slice::empty()))?;
        }
        if let Some(&(_, end)) = ranges.first() {
            let end = self.doc().resolve(self.mapped(since, end))?;
            if let Some(selection) = Selection::find_from(&end, Bias::Before, false) {
                self.set_selection(selection)?;
            }
        }
        Ok(())
    }

    /// Deletes what is selected.
    pub fn delete_selection(&mut self) -> Result<(), Error> {
        self.replace_selection(&Slice::empty())
    }

    /// Types a text in place of the selection. An empty text deletes it.
    pub fn insert_text(&mut self, text: &str) -> Result<(), Error> {
        match Node::new_text(text, Vec::new()) {
            Some(node) => self.replace_selection_with(node, true),
            None => self.delete_selection(),
        }
    }

    /// Writes a text in place of a range, with the marks that it finds there. If the selection
    /// ends there, the cursor goes after the text.
    pub fn insert_text_at(&mut self, text: &str, from: usize, to: usize) -> Result<(), Error> {
        if text.is_empty() {
            return self.delete_range(from, to);
        }
        let marks = self.marks_for(&self.doc().resolve(from)?, &self.doc().resolve(to)?);
        let Some(node) = Node::new_text(text, marks) else {
            return Ok(());
        };
        let end = from + node.size();
        self.replace_range_with(from, to, node)?;
        let (start, stop) = self.selection().range(self.doc());
        if start != stop && stop == end {
            let near = Selection::near(&self.doc().resolve(stop)?, Bias::After);
            self.set_selection(near)?;
        }
        Ok(())
    }

    /// Puts the cursor at the end of what the last step inserted, if there are steps after
    /// `since`.
    pub(crate) fn select_insertion_end(&mut self, since: usize, side: Bias) -> Result<(), Error> {
        if self.steps().len() <= since {
            return Ok(());
        }
        let end = match (self.steps().last(), self.maps().last()) {
            (Some(Step::Replace { .. } | Step::ReplaceAround { .. }), Some(map)) => {
                map.new_ranges().next().map(|(_, end)| end)
            }
            _ => None,
        };
        if let Some(end) = end {
            let near = Selection::near(&self.doc().resolve(end)?, side);
            self.set_selection(near)?;
        }
        Ok(())
    }

    /// What the editor corrects by itself after each change: the tables that lost their shape, and
    /// the selections that cut a table badly. `before` is the document before the change.
    ///
    /// Done in a transaction of its own, it goes in the history with [`Recording::Continue`], or
    /// with [`Recording::Skip`] if the change did.
    ///
    /// [`Recording::Continue`]: crate::Recording::Continue
    /// [`Recording::Skip`]: crate::Recording::Skip
    pub fn settle(&mut self, before: &Node) -> Result<(), Error> {
        fix_tables(self, Some(before))?;
        let current = self.selection();
        let selection = normalized(current, self.doc())?;
        if selection != current {
            self.set_selection(selection)?;
        }
        Ok(())
    }

    /// Runs a command that may give up halfway: if it answers false or fails, the transaction
    /// stays as it was.
    pub fn attempt(
        &mut self,
        command: impl FnOnce(&mut Transaction) -> Result<bool, Error>,
    ) -> Result<bool, Error> {
        let mut copy = self.clone();
        let done = command(&mut copy)?;
        if done {
            *self = copy;
        }
        Ok(done)
    }

    /// The marks of a text that takes the place of a range.
    fn marks_for(&self, from: &ResolvedPos, to: &ResolvedPos) -> Vec<Mark> {
        match self.stored_marks() {
            Some(marks) => marks.to_vec(),
            None if from.pos() == to.pos() => from.marks(),
            None => from.marks_across(to).unwrap_or_default(),
        }
    }
}
