//! What is copied: the text for the others, and the piece of the document for us.

use lettera_doc::{Fragment, Mark, Node, Slice, node_def};
use lettera_model::{NodeType, from_json, to_json};

/// Before the piece of the document, so that what others write is not taken for ours.
const PREFIX: &str = "lettera-slice";

pub(crate) fn to_metadata(slice: &Slice) -> Option<String> {
    let doc = Node::new(
        node_def(&NodeType::Doc).ok()?,
        None,
        slice.content.clone(),
        Vec::new(),
    );
    let json = to_json(&doc.to_model());
    Some(format!(
        "{PREFIX} {} {} {json}",
        slice.open_start, slice.open_end
    ))
}

pub(crate) fn from_metadata(text: &str) -> Option<Slice> {
    let mut parts = text.strip_prefix(PREFIX)?.trim_start().splitn(3, ' ');
    let (open_start, open_end) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    let doc = Node::from_model(&from_json(parts.next()?).ok()?).ok()?;
    let content = doc.content().clone();
    // The levels that are open have to be there.
    let depth = |mut node: Option<&Node>, last: bool| {
        let mut depth = 0;
        while let Some(inner) = node.filter(|n| !n.is_leaf()) {
            depth += 1;
            node = if last {
                inner.content().last()
            } else {
                inner.content().first()
            };
        }
        depth
    };
    let fits =
        open_start <= depth(content.first(), false) && open_end <= depth(content.last(), true);
    fits.then_some(Slice {
        content,
        open_start,
        open_end,
    })
}

/// A paragraph for each line that is not empty: the first and the last go on in those where they
/// are pasted.
pub(crate) fn from_text(text: &str, marks: &[Mark]) -> Option<Slice> {
    let def = node_def(&NodeType::Paragraph).ok()?;
    let lines = text
        .trim_end_matches('\n')
        .split('\n')
        .filter(|line| !line.trim().is_empty());
    let paragraphs: Vec<_> = lines
        .map(|line| {
            let text = Node::new_text(line, marks.to_vec());
            Node::new(
                def,
                None,
                text.map_or(Fragment::empty(), Fragment::from),
                Vec::new(),
            )
        })
        .collect();
    let content = Fragment::from_nodes(paragraphs);
    (!content.is_empty()).then_some(Slice {
        content,
        open_start: 1,
        open_end: 1,
    })
}
