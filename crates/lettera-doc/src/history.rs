//! Undo and redo.

use crate::map::{Bias, Mapping, Remapping, StepMap};
use crate::node::Node;
use crate::selection::{Bookmark, Selection};
use crate::state::{State, Transaction};
use crate::step::Step;
use crate::Error;

/// How many changes can be undone. The oldest ones go away a few at a time.
const DEPTH: usize = 100;
const DEPTH_OVERFLOW: usize = 20;
/// The changes closer than this, in milliseconds, and next to each other are undone together.
const GROUP_DELAY: u64 = 500;

/// How a change enters the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recording {
    /// It can be undone, alone or with the ones typed right before.
    #[default]
    Normal,
    /// It is undone together with the previous one, of which it is a consequence.
    Continue,
    /// It cannot be undone: it comes from elsewhere (another device, a renumbering). Those that
    /// can move past it.
    Skip,
}

#[derive(Debug, Clone)]
struct Item {
    /// How the change moved the positions.
    map: StepMap,
    /// The step that undoes it; none for the changes that are not undone.
    step: Option<Step>,
    /// The selection before the change, on the first item of each group.
    selection: Option<Bookmark>,
    /// When the item is the undoing of another, how many places before it that one is: a position
    /// deleted there comes back here.
    mirror: Option<usize>,
}

impl Item {
    fn only_map(map: &StepMap) -> Self {
        Item {
            map: map.clone(),
            step: None,
            selection: None,
            mirror: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Branch {
    items: Vec<Item>,
    groups: usize,
}

struct Popped {
    transaction: Transaction,
    selection: Selection,
}

impl Branch {
    fn push_all(
        &mut self,
        transaction: &Transaction,
        mut selection: Option<Bookmark>,
    ) -> Result<(), Error> {
        let changes = transaction.steps().iter().zip(transaction.docs());
        for ((step, before), map) in changes.zip(transaction.maps()) {
            let step = step.invert(before)?;
            // Undoing goes backwards: the new step comes before the one that is already there.
            let merged = match (&selection, self.items.last()) {
                (None, Some(last)) => last.step.as_ref().and_then(|s| step.merge(s)),
                _ => None,
            };
            if let (Some(step), Some(last)) = (merged, self.items.last_mut()) {
                last.map = step.map().invert();
                last.step = Some(step);
                continue;
            }
            self.groups += usize::from(selection.is_some());
            self.items.push(Item {
                map: map.clone(),
                step: Some(step),
                selection: selection.take(),
                mirror: None,
            });
        }
        if self.groups > DEPTH + DEPTH_OVERFLOW {
            let excess = self.groups - DEPTH;
            let starts = self.items.iter().enumerate();
            let mut starts = starts.filter(|(_, item)| item.selection.is_some());
            if let Some((cut, _)) = starts.nth(excess) {
                self.items.drain(..cut);
                self.groups -= excess;
            }
        }
        Ok(())
    }

    /// Changes that are not undone: only their maps are needed.
    fn push_maps(&mut self, maps: &[StepMap]) {
        if self.groups > 0 {
            self.items.extend(maps.iter().map(Item::only_map));
        }
    }

    /// The transaction that undoes the last group. What was changed from elsewhere stays.
    fn pop(&mut self, state: &State) -> Result<Option<Popped>, Error> {
        let Some(start) = self.items.iter().rposition(|i| i.selection.is_some()) else {
            return Ok(None);
        };
        let group = self.items.split_off(start);
        self.groups -= 1;
        let mut transaction = state.transaction();
        // Needed only if there are changes to move past.
        let mut remap: Option<(Remapping, usize)> = None;
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut selection = None;
        for (i, item) in group.iter().enumerate().rev() {
            let Some(step) = &item.step else {
                let (_, from) = remap.get_or_insert_with(|| {
                    let mut maps = Remapping::default();
                    for (at, item) in group[..=i].iter().enumerate() {
                        let mirror = item.mirror.and_then(|back| at.checked_sub(back));
                        maps.push(item.map.clone(), mirror);
                    }
                    let len = maps.len();
                    (maps, len)
                });
                *from -= 1;
                before.push(Item::only_map(&item.map));
                continue;
            };
            if let Some((maps, from)) = &mut remap {
                before.push(Item::only_map(&item.map));
                let moved = step.rebase(&maps.since(*from));
                *from -= 1;
                if let Some(step) = moved {
                    if transaction.step(step).is_ok() {
                        if let Some(map) = transaction.maps().last() {
                            after.push(Item {
                                mirror: Some(after.len() + before.len()),
                                ..Item::only_map(map)
                            });
                            maps.push(map.clone(), Some(*from));
                        }
                    }
                }
                selection = item.selection.map(|s| s.map(&maps.since(*from)));
            } else {
                // A step that no longer applies is skipped, like in ProseMirror.
                let _ = transaction.step(step.clone());
                selection = item.selection;
            }
        }
        if self.groups > 0 {
            before.reverse();
            self.items.append(&mut before);
            self.items.append(&mut after);
        }
        let Some(selection) = selection else {
            return Ok(None);
        };
        Ok(Some(Popped {
            selection: selection.resolve(transaction.doc())?,
            transaction,
        }))
    }
}

/// The changes that can be undone and redone.
#[derive(Debug, Clone, Default)]
pub struct History {
    done: Branch,
    undone: Branch,
    /// Where the last change was, in the document of now, to know if the next one touches it.
    last_ranges: Option<Vec<(usize, usize)>>,
    /// When the last change was made; none if the group is closed.
    last_time: Option<u64>,
    last_composition: Option<u32>,
    /// What was done last, if it was not a change.
    moved: Option<Move>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    Undo,
    Redo,
}

impl History {
    /// An empty history.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a transaction made from `state`. `time` is in milliseconds, from any origin;
    /// `composition` identifies a text being composed with an input method, which is undone as
    /// one thing.
    pub fn record(
        &mut self,
        state: &State,
        transaction: &Transaction,
        how: Recording,
        time: u64,
        composition: Option<u32>,
    ) -> Result<(), Error> {
        if !transaction.doc_changed() {
            return Ok(());
        }
        let maps = transaction.maps();
        if how == Recording::Skip {
            self.done.push_maps(maps);
            self.undone.push_maps(maps);
            self.move_ranges(maps);
            return Ok(());
        }
        // The consequence of an undo is redone with it, and the other way round.
        match self.moved.filter(|_| how == Recording::Continue) {
            Some(Move::Undo) => return self.undone.push_all(transaction, None),
            Some(Move::Redo) => return self.done.push_all(transaction, None),
            None => self.moved = None,
        }
        let same_composition = composition.is_some() && composition == self.last_composition;
        let new_group = match self.last_time {
            None => true,
            Some(last) => {
                how == Recording::Normal
                    && !same_composition
                    && (last + GROUP_DELAY < time || !self.touches_last(&maps[0]))
            }
        };
        let selection = new_group.then(|| Bookmark::new(state.selection()));
        self.done.push_all(transaction, selection)?;
        self.undone = Branch::default();
        if how == Recording::Continue {
            self.move_ranges(maps);
        } else {
            self.last_ranges = Some(changed_ranges(maps));
        }
        self.last_time = Some(time);
        self.last_composition = composition.or(self.last_composition);
        Ok(())
    }

    /// The next change starts a new group, even if it is close to the last.
    pub fn close_group(&mut self) {
        self.last_ranges = None;
        self.last_time = None;
        self.last_composition = None;
    }

    /// The transaction that undoes the last group of changes, already recorded for redoing. None
    /// if there is nothing to undo.
    pub fn undo(&mut self, state: &State) -> Result<Option<Transaction>, Error> {
        let Some(popped) = self.done.pop(state)? else {
            return Ok(None);
        };
        self.close_group();
        self.moved = Some(Move::Undo);
        Self::finish(&mut self.undone, state, popped)
    }

    /// Like [`History::undo`], for the last group undone.
    pub fn redo(&mut self, state: &State) -> Result<Option<Transaction>, Error> {
        let Some(popped) = self.undone.pop(state)? else {
            return Ok(None);
        };
        self.close_group();
        self.moved = Some(Move::Redo);
        Self::finish(&mut self.done, state, popped)
    }

    fn finish(
        other: &mut Branch,
        state: &State,
        popped: Popped,
    ) -> Result<Option<Transaction>, Error> {
        let Popped {
            mut transaction,
            selection,
        } = popped;
        let back = selection_from_changes(state, &transaction)?;
        other.push_all(&transaction, Some(Bookmark::new(back)))?;
        transaction.set_selection(selection)?;
        Ok(Some(transaction))
    }

    /// How many groups can be undone.
    pub fn undo_depth(&self) -> usize {
        self.done.groups
    }

    /// How many groups can be redone.
    pub fn redo_depth(&self) -> usize {
        self.undone.groups
    }

    fn move_ranges(&mut self, maps: &[StepMap]) {
        if let Some(ranges) = &mut self.last_ranges {
            let moved = ranges
                .iter()
                .map(|&(from, to)| (maps.map(from, Bias::After), maps.map(to, Bias::Before)));
            *ranges = moved.filter(|(from, to)| from <= to).collect();
        }
    }

    fn touches_last(&self, map: &StepMap) -> bool {
        let Some(ranges) = &self.last_ranges else {
            return false;
        };
        map.old_ranges()
            .any(|(start, end)| ranges.iter().any(|&(from, to)| start <= to && end >= from))
    }
}

/// The ranges, in the new document, of the last step that moved something.
fn changed_ranges(maps: &[StepMap]) -> Vec<(usize, usize)> {
    maps.iter()
        .rev()
        .map(|map| map.new_ranges().collect::<Vec<_>>())
        .find(|ranges| !ranges.is_empty())
        .unwrap_or_default()
}

/// Where the cursor goes when the change is redone: where the first of its steps is.
fn selection_from_changes(state: &State, transaction: &Transaction) -> Result<Selection, Error> {
    let doc: &Node = state.doc();
    for (step, map) in transaction.steps().iter().zip(transaction.maps()) {
        let pos = map.old_ranges().last().map(|(_, end)| end);
        let pos = pos.or(match step {
            Step::AddMark { to, .. } | Step::RemoveMark { to, .. } => Some(*to),
            _ => None,
        });
        if let Some(pos) = pos {
            return Ok(Selection::near(&doc.resolve(pos)?, Bias::After));
        }
    }
    Ok(state.selection())
}
