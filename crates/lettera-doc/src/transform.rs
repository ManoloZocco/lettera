//! Changes to a document, made of steps.

use lettera_model::{schema, Attrs, MarkType, NodeDef, NodeType, Value};

use crate::content::{is_leaf, is_textblock, valid_content, ContentMatch};
use crate::fit::{fits_trivially, replace_step};
use crate::fragment::Fragment;
use crate::map::{Bias, Mapping, StepMap};
use crate::mark::Mark;
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::slice::Slice;
use crate::step::{one_or_set, push_mark, Step};
use crate::structure::insert_point;
use crate::Error;

/// A document and the steps that changed it. If a method fails, the steps it had already done
/// stay: who wants all or nothing works on a copy.
#[derive(Debug, Clone)]
pub struct Transform {
    doc: Node,
    steps: Vec<Step>,
    docs: Vec<Node>,
    maps: Vec<StepMap>,
}

/// Which marks to remove.
#[derive(Debug, Clone, Copy)]
pub enum MarkFilter<'a> {
    /// All of them.
    All,
    /// Those of a type, whatever their attributes.
    Kind(&'a MarkType),
    /// This one.
    Exactly(&'a Mark),
}

impl MarkFilter<'_> {
    pub(crate) fn accepts(&self, mark: &Mark) -> bool {
        match self {
            MarkFilter::All => true,
            MarkFilter::Kind(kind) => mark.kind() == *kind,
            MarkFilter::Exactly(other) => mark == *other,
        }
    }
}

/// How newlines change when a block changes type.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Newlines {
    /// They become spaces, if the new type does not keep them.
    ToSpaces,
    /// The line break nodes become newlines: the block becomes code.
    FromBreaks,
    /// The newlines become line break nodes: code becomes text.
    ToBreaks,
}

impl Newlines {
    pub(crate) fn for_type(def: &'static NodeDef) -> Self {
        let breaks = ContentMatch::start(def)
            .match_type(schema().linebreak())
            .is_some();
        match (def.code, breaks) {
            (true, false) => Newlines::FromBreaks,
            (false, true) => Newlines::ToBreaks,
            _ => Newlines::ToSpaces,
        }
    }
}

/// Where the newlines of a text are: offset and length in UTF-16 units. `\r\n` counts as one.
fn newlines(text: &str) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    let (mut offset, mut previous) = (0, ' ');
    for c in text.chars() {
        match found.last_mut() {
            Some((_, len)) if c == '\n' && previous == '\r' => *len = 2,
            _ if c == '\n' || c == '\r' => found.push((offset, 1)),
            _ => {}
        }
        offset += c.len_utf16();
        previous = c;
    }
    found
}

impl Transform {
    /// Starts from a document.
    pub fn new(doc: Node) -> Self {
        Transform {
            doc,
            steps: Vec::new(),
            docs: Vec::new(),
            maps: Vec::new(),
        }
    }

    /// The document, after the steps done so far.
    pub fn doc(&self) -> &Node {
        &self.doc
    }

    /// The document at the start.
    pub fn before(&self) -> &Node {
        self.docs.first().unwrap_or(&self.doc)
    }

    /// The steps.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The document before each step.
    pub fn docs(&self) -> &[Node] {
        &self.docs
    }

    /// How each step moves the positions. The tail from the step `n` is a [`Mapping`] that starts
    /// from the document before that step.
    pub fn maps(&self) -> &[StepMap] {
        &self.maps
    }

    /// True if there are steps.
    pub fn doc_changed(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Where a position goes with the steps from `since` on.
    pub(crate) fn mapped(&self, since: usize, pos: usize) -> usize {
        self.maps[since..].map(pos, Bias::After)
    }

    /// Applies a step.
    pub fn step(&mut self, step: Step) -> Result<(), Error> {
        let doc = step.apply(&self.doc)?;
        self.maps.push(step.map());
        self.docs.push(std::mem::replace(&mut self.doc, doc));
        self.steps.push(step);
        Ok(())
    }

    /// Replaces a range with a slice, adapting the slice to the place if needed.
    pub fn replace(&mut self, from: usize, to: usize, slice: &Slice) -> Result<(), Error> {
        match replace_step(&self.doc, from, to, slice)? {
            Some(step) => self.step(step),
            None => Ok(()),
        }
    }

    /// Replaces a range with some nodes.
    pub fn replace_with(
        &mut self,
        from: usize,
        to: usize,
        content: impl Into<Fragment>,
    ) -> Result<(), Error> {
        self.replace(from, to, &Slice::closed(content))
    }

    /// Deletes exactly a range.
    pub fn delete(&mut self, from: usize, to: usize) -> Result<(), Error> {
        self.replace(from, to, &Slice::empty())
    }

    /// Inserts some nodes.
    pub fn insert(&mut self, pos: usize, content: impl Into<Fragment>) -> Result<(), Error> {
        self.replace_with(pos, pos, content)
    }

    /// Replaces a range as a paste does: the range and the slice are hints, and the result keeps
    /// the nodes that define the content (a heading, an item) when it makes sense.
    pub fn replace_range(&mut self, from: usize, to: usize, slice: &Slice) -> Result<(), Error> {
        if slice.size() == 0 {
            return self.delete_range(from, to);
        }
        let (start, end) = (self.doc.resolve(from)?, self.doc.resolve(to)?);
        if fits_trivially(&start, &end, slice) {
            return self.step(Step::Replace {
                from,
                to,
                slice: slice.clone(),
                structure: false,
            });
        }
        // The depths of the nodes to replace: positive to replace the node whole, negative to
        // replace only from its start.
        let mut targets: Vec<isize> = covered_depths(&start, &end)
            .into_iter()
            .map(|d| d as isize)
            .collect();
        if targets.last() == Some(&0) {
            targets.pop();
        }
        let mut preferred = -(start.depth() as isize + 1);
        targets.insert(0, preferred);
        for (up, depth) in (1..=start.depth()).rev().enumerate() {
            let def = start.node(depth).def();
            if def.defining || def.isolating {
                break;
            }
            let depth_i = depth as isize;
            if targets.contains(&depth_i) {
                preferred = depth_i;
            } else if start.before(depth) + 1 + up == start.pos() {
                targets.insert(1, -depth_i);
            }
        }
        let preferred_index = targets.iter().position(|t| *t == preferred).unwrap_or(0);

        let mut left_nodes = Vec::new();
        let mut content = &slice.content;
        for _ in 0..=slice.open_start {
            let Some(node) = content.first() else { break };
            left_nodes.push(node);
            content = node.content();
        }
        // The outermost node of the slice that has to be kept.
        let mut preferred_depth = slice.open_start;
        for depth in (0..slice.open_start).rev() {
            let Some(node) = left_nodes.get(depth) else {
                continue;
            };
            let context = start.node(preferred.unsigned_abs() - 1);
            if node.def().defining && !node.same_markup(context) {
                preferred_depth = depth;
            } else if node.def().defining || !node.is_textblock() {
                break;
            }
        }
        for j in (0..=slice.open_start).rev() {
            let open_depth = (j + preferred_depth + 1) % (slice.open_start + 1);
            let Some(insert) = left_nodes.get(open_depth) else {
                continue;
            };
            for i in 0..targets.len() {
                let target = targets[(i + preferred_index) % targets.len()];
                let depth = target.unsigned_abs();
                let (parent, index) = (start.node(depth - 1), start.index(depth - 1));
                if parent.can_replace_with(index, index, insert.kind())
                    && crate::content::allows_marks(parent.def(), insert)
                {
                    let to = if target > 0 { end.after(depth) } else { to };
                    return self.replace(start.before(depth), to, &slice.close_start(open_depth)?);
                }
            }
        }
        let steps = self.steps.len();
        let (mut from, mut to) = (from, to);
        for target in targets.iter().rev() {
            self.replace(from, to, slice)?;
            if self.steps.len() > steps {
                break;
            }
            if let Ok(depth) = usize::try_from(*target) {
                from = start.before(depth);
                to = end.after(depth);
            }
        }
        Ok(())
    }

    /// Replaces a range with a node, moving it to the edge of the block if it does not fit inside.
    pub fn replace_range_with(&mut self, from: usize, to: usize, node: Node) -> Result<(), Error> {
        let (mut from, mut to) = (from, to);
        if !node.is_inline() && from == to && !self.doc.resolve(from)?.parent().content().is_empty()
        {
            if let Some(point) = insert_point(&self.doc, from, node.kind())? {
                (from, to) = (point, point);
            }
        }
        self.replace_range(from, to, &Slice::closed(node))
    }

    /// Deletes a range and the nodes that it covers entirely.
    pub fn delete_range(&mut self, from: usize, to: usize) -> Result<(), Error> {
        if from > to {
            return Err(Error::OutOfRange(from));
        }
        let (mut start, mut end) = (self.doc.resolve(from)?, self.doc.resolve(to)?);
        // From the start of a block to the start of another: the first one goes away whole.
        if start.parent().is_textblock()
            && end.parent().is_textblock()
            && !start.same_parent(&end)
            && start.parent_offset() == 0
            && end.parent_offset() == 0
        {
            let shared = start.shared_depth(to);
            let isolated =
                |pos: &ResolvedPos| (shared + 1..=pos.depth()).any(|d| pos.node(d).def().isolating);
            if !isolated(&start) && !isolated(&end) {
                let outermost = |pos: &ResolvedPos| {
                    let mut at = pos.pos();
                    for d in (1..=pos.depth()).rev() {
                        if at != pos.start(d) {
                            break;
                        }
                        at = pos.before(d);
                    }
                    at
                };
                let (from, to) = (outermost(&start), outermost(&end));
                start = self.doc.resolve(from)?;
                end = self.doc.resolve(to)?;
            }
        }
        let (from, to) = (start.pos(), end.pos());
        let covered = covered_depths(&start, &end);
        for (i, &depth) in covered.iter().enumerate() {
            let last = i + 1 == covered.len();
            if (last && depth == 0) || start.node(depth).def().valid_end(0) {
                return self.delete(start.start(depth), end.end(depth));
            }
            if depth > 0
                && (last
                    || start.node(depth - 1).can_replace(
                        start.index(depth - 1),
                        end.index_after(depth - 1),
                        &Fragment::empty(),
                    ))
            {
                return self.delete(start.before(depth), end.after(depth));
            }
        }
        for d in 1..=start.depth().min(end.depth()) {
            if from - start.start(d) == start.depth() - d
                && to > start.end(d)
                && end.end(d) - to != end.depth() - d
                && start.start(d - 1) == end.start(d - 1)
                && start.node(d - 1).can_replace(
                    start.index(d - 1),
                    end.index(d - 1),
                    &Fragment::empty(),
                )
            {
                return self.delete(start.before(d), to);
            }
        }
        self.delete(from, to)
    }

    /// Adds a mark to the inline content of a range, where the parents allow it.
    pub fn add_mark(&mut self, from: usize, to: usize, mark: &Mark) -> Result<(), Error> {
        let mut steps = Vec::new();
        self.doc.nodes_between(from, to, |node, pos, parent, _| {
            if node.is_inline()
                && !node.marks().contains(mark)
                && parent.def().allows_mark(mark.kind())
            {
                let end = (pos + node.size()).min(to);
                push_mark(&mut steps, true, pos.max(from), end, mark);
            }
            true
        });
        self.mark_steps(steps)
    }

    /// Removes marks from the inline content of a range.
    pub fn remove_mark(
        &mut self,
        from: usize,
        to: usize,
        filter: MarkFilter<'_>,
    ) -> Result<(), Error> {
        struct Matched {
            mark: Mark,
            from: usize,
            to: usize,
            last: usize,
        }
        let mut matched: Vec<Matched> = Vec::new();
        let mut count = 0;
        self.doc.nodes_between(from, to, |node, pos, _, _| {
            if !node.is_inline() || !node.is_atom() {
                return true;
            }
            count += 1;
            let end = (pos + node.size()).min(to);
            for mark in node.marks().iter().filter(|m| filter.accepts(m)) {
                let open = matched
                    .iter_mut()
                    .rev()
                    .find(|m| m.last + 1 == count && m.mark == *mark);
                if let Some(open) = open {
                    open.to = end;
                    open.last = count;
                } else {
                    matched.push(Matched {
                        mark: mark.clone(),
                        from: pos.max(from),
                        to: end,
                        last: count,
                    });
                }
            }
            true
        });
        let steps = matched.into_iter().map(|m| Step::RemoveMark {
            from: m.from,
            to: m.to,
            mark: m.mark,
        });
        self.mark_steps(steps.collect())
    }

    /// Several changes of marks, as one step: one for each block of a long selection would keep
    /// as many versions of the document.
    fn mark_steps(&mut self, steps: Vec<Step>) -> Result<(), Error> {
        if steps.is_empty() {
            return Ok(());
        }
        self.step(one_or_set(steps))
    }

    /// Removes from the node at a position what a node of another type, after the content read by
    /// `at`, could not hold.
    pub(crate) fn clear_incompatible(
        &mut self,
        pos: usize,
        def: &'static NodeDef,
        mut at: ContentMatch,
        newlines_to_spaces: bool,
    ) -> Result<(), Error> {
        let node = self.doc.node_at(pos).ok_or(Error::NoNode(pos))?.clone();
        let mut replacements = Vec::new();
        let mut cur = pos + 1;
        for child in node.content().iter() {
            let end = cur + child.size();
            if let Some(next) = at.match_type(child.kind()) {
                at = next;
                for mark in child.marks().iter().filter(|m| !def.allows_mark(m.kind())) {
                    self.step(Step::RemoveMark {
                        from: cur,
                        to: end,
                        mark: mark.clone(),
                    })?;
                }
                if let Some(text) = child.text().filter(|_| newlines_to_spaces && !def.code) {
                    let marks = child.marks().iter().filter(|m| def.allows_mark(m.kind()));
                    let space = Node::new_text(" ", marks.cloned().collect());
                    let slice = space.map_or(Slice::empty(), Slice::closed);
                    replacements.extend(
                        newlines(text)
                            .into_iter()
                            .map(|(offset, len)| (cur + offset, cur + offset + len, slice.clone())),
                    );
                }
            } else {
                replacements.push((cur, end, Slice::empty()));
            }
            cur = end;
        }
        if !at.valid_end() {
            let fill = at
                .fill_before(&[], true)
                .ok_or(Error::InvalidContent(def.name))?;
            self.replace_with(cur, cur, fill)?;
        }
        for (from, to, slice) in replacements.into_iter().rev() {
            self.step(Step::Replace {
                from,
                to,
                slice,
                structure: false,
            })?;
        }
        Ok(())
    }

    /// Turns the newlines of a node into line breaks, or the other way round. The positions of
    /// `node` are those before the step `since`.
    pub(crate) fn convert_newlines(
        &mut self,
        node: &Node,
        pos: usize,
        since: usize,
        how: Newlines,
    ) -> Result<(), Error> {
        let def = crate::node::node_def(schema().linebreak())?;
        let mut offset = pos + 1;
        for child in node.content().iter() {
            match how {
                Newlines::ToBreaks => {
                    for (at, len) in child.text().map(newlines).unwrap_or_default() {
                        let start = self.mapped(since, offset + at);
                        let node = Node::plain(def, Fragment::empty());
                        self.replace_with(start, start + len, node)?;
                    }
                }
                Newlines::FromBreaks if child.kind() == &def.kind => {
                    let start = self.mapped(since, offset);
                    if let Some(text) = Node::new_text("\n", Vec::new()) {
                        self.replace_with(start, start + 1, text)?;
                    }
                }
                _ => {}
            }
            offset += child.size();
        }
        Ok(())
    }

    /// Changes the type of the text blocks of a range, dropping what the new type cannot hold.
    pub fn set_block_type(
        &mut self,
        from: usize,
        to: usize,
        def: &'static NodeDef,
        attrs: Option<&Attrs>,
    ) -> Result<(), Error> {
        if !is_textblock(def) {
            return Err(Error::DoesNotFit("the new type is not a block of text"));
        }
        let since = self.steps.len();
        let wanted = Node::new(def, attrs, Fragment::empty(), Vec::new());
        let mut blocks = Vec::new();
        self.doc.nodes_between(from, to, |node, pos, _, _| {
            if node.is_textblock() {
                blocks.push((node.clone(), pos));
            }
            !node.is_textblock()
        });
        for (node, pos) in blocks {
            if node.same_markup(&wanted) {
                continue;
            }
            let start = self.doc.resolve(self.mapped(since, pos))?;
            let index = start.index(start.depth());
            if !start.parent().can_replace_with(index, index + 1, &def.kind) {
                continue;
            }
            let how = Newlines::for_type(def);
            if how == Newlines::FromBreaks {
                self.convert_newlines(&node, pos, since, how)?;
            }
            let start = self.mapped(since, pos);
            self.clear_incompatible(
                start,
                def,
                ContentMatch::start(def),
                how == Newlines::ToSpaces,
            )?;
            let start = self.mapped(since, pos);
            let end = self.mapped(since, pos + node.size());
            let markup = wanted.with_marks(node.marks().to_vec());
            self.step(rewrap(start, end, markup))?;
            if how == Newlines::ToBreaks {
                self.convert_newlines(&node, pos, since, how)?;
            }
        }
        Ok(())
    }

    /// Changes the type and the attributes of the node at a position, keeping its content and its
    /// marks. Without a type, the type stays.
    pub fn set_node_markup(
        &mut self,
        pos: usize,
        def: Option<&'static NodeDef>,
        attrs: Option<&Attrs>,
    ) -> Result<(), Error> {
        let node = self.doc.node_at(pos).ok_or(Error::NoNode(pos))?;
        let def = def.unwrap_or(node.def());
        if def.kind == NodeType::Text {
            return Err(Error::NoNode(pos));
        }
        let markup = Node::new(def, attrs, Fragment::empty(), node.marks().to_vec());
        let size = node.size();
        // A leaf has no content to keep: the new type has to be able to be empty.
        if !valid_content(def, node.content()) {
            return Err(Error::InvalidContent(def.name));
        }
        if node.is_leaf() {
            return self.replace_with(pos, pos + size, markup);
        }
        if is_leaf(def) {
            return self.step(Step::Replace {
                from: pos,
                to: pos + size,
                slice: Slice::closed(markup),
                structure: false,
            });
        }
        self.step(rewrap(pos, pos + size, markup))
    }

    /// Sets one attribute of the node at a position.
    pub fn set_node_attribute(
        &mut self,
        pos: usize,
        attr: &str,
        value: Value,
    ) -> Result<(), Error> {
        self.step(Step::Attr {
            pos,
            attr: attr.to_owned(),
            value,
        })
    }
}

/// The step that changes the node of a range, keeping its content.
fn rewrap(from: usize, to: usize, markup: Node) -> Step {
    Step::ReplaceAround {
        from,
        to,
        gap_from: from + 1,
        gap_to: to - 1,
        slice: Slice::closed(markup),
        insert: 1,
        structure: true,
    }
}

/// The depths, from the innermost, of the nodes that the range covers entirely.
fn covered_depths(from: &ResolvedPos, to: &ResolvedPos) -> Vec<usize> {
    let mut result = Vec::new();
    let (inner_from, inner_to) = (from.depth(), to.depth());
    for d in (0..=inner_from.min(inner_to)).rev() {
        let start = from.start(d);
        if start + (inner_from - d) < from.pos()
            || to.end(d) > to.pos() + (inner_to - d)
            || from.node(d).def().isolating
            || to.node(d).def().isolating
        {
            break;
        }
        let adjacent = d > 0
            && d == inner_from
            && d == inner_to
            && from.parent().def().inline_content
            && to.parent().def().inline_content
            && to.start(d - 1) + 1 == start;
        if start == to.start(d) || adjacent {
            result.push(d);
        }
    }
    result
}
