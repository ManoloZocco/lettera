//! Where a position ends up after a change.

/// To which side a position goes when content is inserted right there, or when what surrounds
/// it is replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bias {
    /// It stays before the new content.
    Before,
    /// It moves after the new content.
    After,
}

impl Bias {
    /// The other side.
    pub fn opposite(self) -> Self {
        match self {
            Bias::Before => Bias::After,
            Bias::After => Bias::Before,
        }
    }
}

/// A mapped position, and what happened around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapped {
    /// The new position.
    pub pos: usize,
    /// The content on the side of the bias was deleted.
    pub deleted: bool,
    /// The content before the position was deleted.
    pub deleted_before: bool,
    /// The content after the position was deleted.
    pub deleted_after: bool,
    /// The content on both sides was deleted, with the position inside it.
    pub deleted_across: bool,
}

impl Mapped {
    fn unchanged(pos: usize) -> Self {
        Mapped {
            pos,
            deleted: false,
            deleted_before: false,
            deleted_after: false,
            deleted_across: false,
        }
    }

    /// This, and then the other.
    fn then(self, next: Mapped) -> Self {
        Mapped {
            pos: next.pos,
            deleted: self.deleted | next.deleted,
            deleted_before: self.deleted_before | next.deleted_before,
            deleted_after: self.deleted_after | next.deleted_after,
            deleted_across: self.deleted_across | next.deleted_across,
        }
    }
}

/// A replaced range: where it started, how long it was, how long it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Replaced {
    pub start: usize,
    pub old: usize,
    pub new: usize,
}

/// How one step moves the positions. The ranges are in the old document, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepMap(pub(crate) Vec<Replaced>);

/// Something that moves positions: a step, or a sequence of them.
pub trait Mapping {
    /// The new position, with what happened around it.
    fn map_result(&self, pos: usize, bias: Bias) -> Mapped;

    /// The new position.
    fn map(&self, pos: usize, bias: Bias) -> usize {
        self.map_result(pos, bias).pos
    }
}

impl StepMap {
    /// For a position inside a replaced range, or on the edge that the bias moves it away from:
    /// the index of the range and the distance from its start.
    fn recover(&self, pos: usize, bias: Bias) -> Option<(usize, usize)> {
        let index = self.0.iter().position(|r| pos <= r.start + r.old)?;
        let range = self.0[index];
        let edge = match bias {
            Bias::Before => range.start,
            Bias::After => range.start + range.old,
        };
        (range.start <= pos && pos != edge).then(|| (index, pos - range.start))
    }

    /// The map that undoes this one.
    pub(crate) fn invert(&self) -> StepMap {
        let starts = self.new_ranges();
        StepMap(
            self.0
                .iter()
                .zip(starts)
                .map(|(r, (start, _))| Replaced {
                    start,
                    old: r.new,
                    new: r.old,
                })
                .collect(),
        )
    }

    /// The ranges in the new document: start and end of each.
    pub fn new_ranges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (mut old, mut new) = (0, 0);
        self.0.iter().map(move |r| {
            let start = r.start + new - old;
            old += r.old;
            new += r.new;
            (start, start + r.new)
        })
    }

    /// The ranges in the old document: start and end of each.
    pub fn old_ranges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.0.iter().map(|r| (r.start, r.start + r.old))
    }
}

impl Mapping for StepMap {
    fn map_result(&self, pos: usize, bias: Bias) -> Mapped {
        let (mut old, mut new) = (0, 0);
        for r in &self.0 {
            if r.start > pos {
                break;
            }
            let end = r.start + r.old;
            if pos <= end {
                let side = if r.old == 0 {
                    bias
                } else if pos == r.start {
                    Bias::Before
                } else if pos == end {
                    Bias::After
                } else {
                    bias
                };
                let base = r.start + new - old;
                let removed = r.old > 0;
                let edge = if bias == Bias::Before { r.start } else { end };
                let across = removed && pos != r.start && pos != end;
                return Mapped {
                    pos: base + if side == Bias::Before { 0 } else { r.new },
                    deleted: removed && pos != edge,
                    deleted_before: removed && pos != r.start,
                    deleted_after: removed && (pos == r.start || across),
                    deleted_across: across,
                };
            }
            old += r.old;
            new += r.new;
        }
        Mapped::unchanged(pos + new - old)
    }
}

impl Mapping for [StepMap] {
    fn map_result(&self, pos: usize, bias: Bias) -> Mapped {
        self.iter().fold(Mapped::unchanged(pos), |all, map| {
            all.then(map.map_result(all.pos, bias))
        })
    }
}

/// The maps that the history needs to move a step past others. Undoing a step can bring back what
/// the step had deleted: the two maps are then *mirrors*, and a position that disappears in the
/// first one reappears in the second at the same place.
#[derive(Debug, Default)]
pub(crate) struct Remapping {
    maps: Vec<StepMap>,
    /// For each map, its mirror if it comes later.
    mirrors: Vec<Option<usize>>,
}

impl Remapping {
    pub(crate) fn len(&self) -> usize {
        self.maps.len()
    }

    pub(crate) fn push(&mut self, map: StepMap, mirror: Option<usize>) {
        if let Some(earlier) = mirror.and_then(|m| self.mirrors.get_mut(m)) {
            *earlier = Some(self.maps.len());
        }
        self.maps.push(map);
        self.mirrors.push(None);
    }

    /// The mapping from a map to the end.
    pub(crate) fn since(&self, from: usize) -> RemappingTail<'_> {
        RemappingTail { all: self, from }
    }
}

pub(crate) struct RemappingTail<'a> {
    all: &'a Remapping,
    from: usize,
}

impl Mapping for RemappingTail<'_> {
    fn map_result(&self, pos: usize, bias: Bias) -> Mapped {
        let mut all = Mapped::unchanged(pos);
        let mut i = self.from;
        while let Some(map) = self.all.maps.get(i) {
            let one = map.map_result(all.pos, bias);
            let mirror = self.all.mirrors.get(i).copied().flatten();
            let edge = map.recover(all.pos, bias);
            if let (Some(mirror), Some((range, offset))) = (mirror, edge) {
                if let Some(back) = self.all.maps[mirror].0.get(range) {
                    let before = &self.all.maps[mirror].0[..range];
                    let shift = before.iter().map(|r| r.new as isize - r.old as isize);
                    let start = back.start as isize + shift.sum::<isize>();
                    all.pos = start as usize + offset;
                    i = mirror + 1;
                    continue;
                }
            }
            all = all.then(one);
            i += 1;
        }
        all
    }
}
