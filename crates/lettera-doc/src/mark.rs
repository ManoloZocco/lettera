//! Marks and ordered sets of marks.

use std::sync::Arc;

use lettera_model::{schema, Attrs, MarkDef, MarkType};

use crate::node::full_attrs;
use crate::Error;

/// A mark (bold, link, ...) with its attributes. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Mark {
    def: &'static MarkDef,
    attrs: Arc<Attrs>,
}

impl PartialEq for Mark {
    fn eq(&self, other: &Self) -> bool {
        self.def.kind == other.def.kind
            && (Arc::ptr_eq(&self.attrs, &other.attrs) || self.attrs == other.attrs)
    }
}

/// The definition of a mark type, or an error for `Other`.
pub(crate) fn mark_def(kind: &MarkType) -> Result<&'static MarkDef, Error> {
    schema()
        .mark(kind)
        .ok_or_else(|| Error::UnknownType(kind.name().to_owned()))
}

impl Mark {
    /// A mark of the given type. The attributes that are missing take their default, and those
    /// that the type does not have are dropped.
    pub fn new(kind: &MarkType, attrs: &Attrs) -> Result<Self, Error> {
        let def = mark_def(kind)?;
        Ok(Mark {
            def,
            attrs: Arc::new(full_attrs(def.attrs, attrs)),
        })
    }

    /// The type.
    pub fn kind(&self) -> &'static MarkType {
        &self.def.kind
    }

    /// The definition of the type.
    pub fn def(&self) -> &'static MarkDef {
        self.def
    }

    /// The attributes, all those of the type and in its order.
    pub fn attrs(&self) -> &Attrs {
        &self.attrs
    }

    fn excludes(&self, other: &Mark) -> bool {
        self.def.excludes.contains(&other.def.kind)
    }

    fn rank(&self) -> usize {
        schema().mark_rank(&self.def.kind).unwrap_or(usize::MAX)
    }

    /// The set with this mark added in its place. The marks that it excludes go away; if one of
    /// those present excludes it, the set stays as it is.
    pub fn add_to(&self, set: &[Mark]) -> Vec<Mark> {
        let mut out = Vec::with_capacity(set.len() + 1);
        let mut placed = false;
        for other in set {
            if self == other {
                return set.to_vec();
            }
            if self.excludes(other) {
                continue;
            }
            if other.excludes(self) {
                return set.to_vec();
            }
            if !placed && other.rank() > self.rank() {
                out.push(self.clone());
                placed = true;
            }
            out.push(other.clone());
        }
        if !placed {
            out.push(self.clone());
        }
        out
    }

    /// The set without this mark.
    pub fn remove_from(&self, set: &[Mark]) -> Vec<Mark> {
        set.iter().filter(|m| *m != self).cloned().collect()
    }

    /// The marks in the order of the schema.
    pub(crate) fn sorted(mut marks: Vec<Mark>) -> Vec<Mark> {
        marks.sort_by_key(Mark::rank);
        marks
    }
}
