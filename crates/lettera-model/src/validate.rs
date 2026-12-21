//! Checking a tree against the schema.

use crate::error::{Error, Reason};
use crate::schema::{schema, NodeDef};
use crate::types::{Mark, Node, NodeType};

/// Checks that a node and all its descendants respect the schema, as ProseMirror's
/// `Node.check()` does:
/// - node and mark types exist, and the attributes are among those of the type (a missing
///   attribute is fine: ProseMirror gives it the default; the values are not checked at all);
/// - the children follow the content that the type allows (for example a `listItem` starts
///   with a `paragraph`, a `table` has only `tableRow`);
/// - a `text` node has non-empty text and the other nodes have none;
/// - the marks are allowed by the parent, compatible with each other and in the order of the
///   schema.
///
/// It does not check that the node is the root: a piece of a document can be validated too.
///
/// It stops at the first problem.
pub fn validate(node: &Node) -> Result<(), Error> {
    let mut path = Vec::new();
    check(node, &mut path)
}

fn error(path: &[usize], reason: Reason) -> Error {
    let mut p = String::new();
    for index in path {
        p.push_str("/content/");
        p.push_str(&index.to_string());
    }
    Error::Invalid { path: p, reason }
}

fn check(node: &Node, path: &mut Vec<usize>) -> Result<(), Error> {
    let def = schema()
        .node(&node.kind)
        .ok_or_else(|| error(path, Reason::UnknownNodeType(node.kind.name().to_owned())))?;

    for key in node.attrs.keys() {
        if !def.attrs.iter().any(|a| a.name == key) {
            return Err(error(
                path,
                Reason::UnknownAttribute {
                    owner: def.name.to_owned(),
                    attribute: key.to_owned(),
                },
            ));
        }
    }

    match (&node.kind, &node.text) {
        (NodeType::Text, Some(t)) if t.is_empty() => return Err(error(path, Reason::EmptyText)),
        (NodeType::Text, Some(_)) => {}
        (NodeType::Text, None) | (_, Some(_)) => return Err(error(path, Reason::InconsistentText)),
        (_, None) => {}
    }

    check_content(node, def, path)?;
    for (index, child) in node.content.iter().enumerate() {
        path.push(index);
        check(child, path)?;
        path.pop();
    }
    Ok(())
}

/// A path made of `path` + `index`, for an error on the child.
fn child_error(path: &[usize], index: usize, reason: Reason) -> Error {
    let mut p = path.to_vec();
    p.push(index);
    error(&p, reason)
}

fn check_content(node: &Node, def: &NodeDef, path: &[usize]) -> Result<(), Error> {
    let mut state = 0;
    for (index, child) in node.content.iter().enumerate() {
        if let NodeType::Other(name) = &child.kind {
            return Err(child_error(
                path,
                index,
                Reason::UnknownNodeType(name.clone()),
            ));
        }
        state = def.step(state, &child.kind).ok_or_else(|| {
            error(
                path,
                Reason::ChildNotAllowed {
                    index,
                    kind: child.kind.name().to_owned(),
                },
            )
        })?;
        if let Some(reason) = mark_problem(def, &child.marks) {
            return Err(child_error(path, index, reason));
        }
    }
    if !def.valid_end(state) {
        return Err(error(
            path,
            Reason::IncompleteContent {
                expression: def.content.to_owned(),
            },
        ));
    }
    Ok(())
}

/// The first problem with the marks of a child, given the parent that hosts them.
fn mark_problem(parent: &NodeDef, marks: &[Mark]) -> Option<Reason> {
    let schema = schema();
    for (i, mark) in marks.iter().enumerate() {
        let Some(def) = schema.mark(&mark.kind) else {
            return Some(Reason::UnknownMarkType(mark.kind.name().to_owned()));
        };
        if let Some(key) = mark
            .attrs
            .keys()
            .find(|k| !def.attrs.iter().any(|a| a.name == *k))
        {
            return Some(Reason::UnknownAttribute {
                owner: def.name.to_owned(),
                attribute: key.to_owned(),
            });
        }
        if !parent.allows_mark(&mark.kind) {
            return Some(Reason::MarkNotAllowed(def.name.to_owned()));
        }
        for previous in marks.iter().take(i) {
            let excluded = def.excludes.contains(&previous.kind)
                || schema
                    .mark(&previous.kind)
                    .is_some_and(|d| d.excludes.contains(&mark.kind));
            if excluded || previous.kind == mark.kind {
                return Some(Reason::IncompatibleMarks(
                    previous.kind.name().to_owned(),
                    def.name.to_owned(),
                ));
            }
            if schema.mark_rank(&previous.kind) > schema.mark_rank(&mark.kind) {
                return Some(Reason::MarksOutOfOrder(
                    previous.kind.name().to_owned(),
                    def.name.to_owned(),
                ));
            }
        }
    }
    None
}
