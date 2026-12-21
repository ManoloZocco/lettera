//! Footnote numbering for the whole document.
//!
//! Lettera keeps the note text in `footnoteContent` blocks at the end and puts a `footnoteRef` atom in the
//! text. Word and Writer want the text of the note at the point of reference instead, so each reference is
//! paired with its content here. Notes are numbered in order of first reference, which is also the order
//! Word and Writer number them in. A note referenced twice is embedded only once; the later references
//! print its number.

use std::collections::{HashMap, HashSet};
use std::ptr;

use lettera_model::{Node, NodeType, Value};

use crate::js;

/// What a reference points to.
#[derive(Debug, Clone, Copy)]
pub struct NoteReference<'a> {
    /// The number of the note; `None` if the content is referenced only from the text of notes that
    /// nothing references (the TypeScript prints `undefined` there).
    pub number: Option<usize>,
    /// The `footnoteContent` block.
    pub content: &'a Node,
    /// True the first time the content is taken: that is where its text goes.
    pub first: bool,
}

/// The pairing of references and contents.
#[derive(Debug, Default)]
pub struct FootnotePlan<'a> {
    by_id: HashMap<&'a str, &'a Node>,
    by_index: HashMap<u64, &'a Node>,
    numbers: HashMap<*const Node, usize>,
    emitted: HashSet<*const Node>,
}

/// A `Map` key for a number: `-0` and `0` are the same.
fn key(number: f64) -> u64 {
    (number + 0.0).to_bits()
}

impl<'a> FootnotePlan<'a> {
    /// Reads the contents and numbers the references of a document.
    pub fn new(doc: &'a Node) -> Self {
        let mut plan = FootnotePlan::default();
        plan.collect_contents(doc);
        plan.number_references(doc);
        plan
    }

    fn collect_contents(&mut self, node: &'a Node) {
        if node.kind == NodeType::FootnoteContent {
            if let Some(Value::String(id)) = node.attrs.get("id") {
                if !id.is_empty() {
                    self.by_id.insert(id, node);
                }
            }
            let index = js::to_number(node.attrs.get("index"));
            if index.is_finite() {
                self.by_index.entry(key(index)).or_insert(node);
            }
            return;
        }
        node.content.iter().for_each(|c| self.collect_contents(c));
    }

    fn number_references(&mut self, node: &'a Node) {
        if node.kind == NodeType::FootnoteRef {
            if let Some(content) = self.content_for(node) {
                let next = self.numbers.len() + 1;
                self.numbers.entry(ptr::from_ref(content)).or_insert(next);
            }
            return;
        }
        if node.kind == NodeType::FootnoteContent {
            return;
        }
        node.content.iter().for_each(|c| self.number_references(c));
    }

    fn content_for(&self, reference: &Node) -> Option<&'a Node> {
        if let Some(Value::String(id)) = reference.attrs.get("id") {
            if !id.is_empty() {
                return self.by_id.get(id.as_str()).copied();
            }
        }
        let index = js::to_number(reference.attrs.get("index"));
        if index.is_finite() {
            self.by_index.get(&key(index)).copied()
        } else {
            None
        }
    }

    /// The note of a reference. Call once per reference, in document order.
    pub fn take(&mut self, reference: &Node) -> Option<NoteReference<'a>> {
        let content = self.content_for(reference)?;
        let first = self.emitted.insert(ptr::from_ref(content));
        Some(NoteReference { number: self.numbers.get(&ptr::from_ref(content)).copied(), content, first })
    }

    /// True when the block is carried by a reference and must not repeat in the body.
    pub fn is_referenced(&self, content: &Node) -> bool {
        self.numbers.contains_key(&ptr::from_ref(content))
    }
}

/// The inline children of a footnote, whether stored inline or wrapped in paragraphs.
pub fn footnote_paragraphs(content: &Node) -> Vec<&[Node]> {
    if content.content.iter().all(|c| c.kind == NodeType::Paragraph) {
        content.content.iter().map(|c| c.content.as_slice()).collect()
    } else {
        vec![content.content.as_slice()]
    }
}
