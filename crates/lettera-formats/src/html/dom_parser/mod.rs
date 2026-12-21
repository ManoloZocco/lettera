//! ProseMirror's `DOMParser`, ported from `prosemirror-model/src/from_dom.ts` (1.25.13), with the
//! parse rules that the editor's extensions give it: `DOMParser.fromSchema(schema).parse(element)`.

mod content;
mod context;
mod rules;
mod tiptap;

use lettera_model::Node;

use super::dom::{Dom, Id};
use super::error::Error;

/// How deep a tree can be for the parser to run on the stack of the caller, which may be small: the
/// parser calls itself for every level.
const LEVELS_HERE: usize = 48;

/// The stack for each level of a deeper tree, with plenty to spare: a level takes up to 2 KB in a
/// release build and 8 KB in a debug one (a list directly inside a list, which makes two of one).
const STACK_PER_LEVEL: usize = 32 * 1024;

/// `DOMParser.fromSchema(schema).parse(dom)`: the document of the content of an element. The tree
/// can change (the parser moves nested lists and merges the styles of nested spans, as the
/// original does).
pub(crate) fn parse(dom: &mut Dom, root: Id) -> Result<Node, Error> {
    let levels = dom.depth(root);
    if levels <= LEVELS_HERE {
        return parse_here(dom, root);
    }
    // The HTML parser bounds the depth (`parser::MAX_OPEN`), so the stack is about 16 MB at most, and
    // only what is used of it takes memory.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(levels * STACK_PER_LEVEL)
            .spawn_scoped(scope, || parse_here(dom, root))
            .map_err(|e| Error::Parse(format!("no thread for a deep document: {e}")))?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn parse_here(dom: &mut Dom, root: Id) -> Result<Node, Error> {
    let mut context = context::ParseContext::new(dom)?;
    context.add_all(root, &[])?;
    Ok(context.finish())
}
