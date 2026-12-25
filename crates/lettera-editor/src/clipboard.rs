//! What is copied: the text for the others, and the piece of the document for us.

use lettera_doc::{Fragment, Mark, Node, Slice, node_def};
use lettera_formats::{html, rtf};
use lettera_model::{MarkType, NodeType, Value, from_json, to_json};

/// Before the piece of the document, so that what others write is not taken for ours.
const PREFIX: &str = "lettera-slice";

/// A text as the programs exchange it: plain, and with a format if there is one.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Rich {
    pub text: String,
    pub rtf: Option<String>,
    pub html: Option<String>,
}

// Only macOS takes it, for now: GPUI has just the plain text for the others.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn to_rtf(slice: &Slice) -> Option<String> {
    let doc = Node::new(
        node_def(&NodeType::Doc).ok()?,
        None,
        blocks(slice)?,
        Vec::new(),
    );
    // What is copied from inside a paragraph continues the one where it goes.
    Some(rtf::write(&doc.to_model(), slice.open_end > 0))
}

/// The words alone if they are from inside a paragraph, so that they do not bring one with them.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn to_html(slice: &Slice) -> Option<String> {
    let content = match slice.content.nodes() {
        [node] if node.is_textblock() && slice.open_start > 0 && slice.open_end > 0 => {
            node.content().clone()
        }
        _ => slice.content.clone(),
    };
    let doc = Node::new(node_def(&NodeType::Doc).ok()?, None, content, Vec::new());
    Some(html::write(&doc.to_model()))
}

/// The content of a slice as blocks: a text alone goes in a paragraph.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn blocks(slice: &Slice) -> Option<Fragment> {
    let inline = slice.content.first().is_some_and(|node| !node.is_block());
    if !inline {
        return Some(slice.content.clone());
    }
    let paragraph = node_def(&NodeType::Paragraph).ok()?;
    let paragraph = Node::new(paragraph, None, slice.content.clone(), Vec::new());
    Some(Fragment::from(paragraph))
}

/// What another program copied, with its format. A web page is better in HTML.
pub(crate) fn from_rich(rich: &Rich) -> Option<Slice> {
    let from_html = || html::to_document(rich.html.as_deref()?).ok();
    let from_rtf = || {
        Some(
            rtf::read(rich.rtf.as_deref()?.as_bytes(), "")
                .ok()?
                .document,
        )
    };
    let mut doc = from_html().or_else(from_rtf)?;
    clean(&mut doc);
    let doc = Node::from_model(&doc).ok()?;
    let mut nodes = doc.content().nodes();
    // The paragraph that a document always has at its end.
    if let [before @ .., last] = nodes
        && !before.is_empty()
        && last.kind() == &NodeType::Paragraph
        && last.content().is_empty()
    {
        nodes = before;
    }
    let content = Fragment::from_nodes(nodes.to_vec());
    let open = |node: Option<&Node>| usize::from(node.is_some_and(Node::is_textblock));
    let (open_start, open_end) = (open(content.first()), open(content.last()));
    (content.first()?.content().size() > 0 || content.nodes().len() > 1).then_some(Slice {
        content,
        open_start,
        open_end,
    })
}

/// The colors of a page are not a choice of who writes: dark text would disappear on a dark
/// background. The highlighted text stays. The pictures inside the text cannot be kept here.
fn clean(node: &mut lettera_model::Node) {
    node.content.retain(|child| match child.attrs.get("src") {
        Some(Value::String(src)) => child.kind != NodeType::Image || src.contains("://"),
        _ => true,
    });
    for mark in &mut node.marks {
        if mark.kind == MarkType::TextStyle {
            mark.attrs.insert("color", Value::Null);
        }
    }
    node.marks.retain(|mark| {
        mark.kind != MarkType::TextStyle || mark.attrs.iter().any(|(_, v)| *v != Value::Null)
    });
    for child in &mut node.content {
        clean(child);
    }
}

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
