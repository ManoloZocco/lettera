//! What changed between two versions of a text, by paragraphs and then by words.
//!
//! A save gives the whole text, and the CRDT wants to know what was changed in
//! it. One span from the first difference to the last would take with it all
//! that is in between: what another device wrote there would end up elsewhere.

use std::collections::HashMap;
use std::ops::Range;

/// A paragraph with the empty lines after it, or more than one, that is not as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    /// Where it was, and where it is, in bytes.
    old: Range<usize>,
    new: Range<usize>,
    /// Most of its words are still there. Otherwise it is another text, or it is not there any more.
    is_edited: bool,
}

/// The parts of `old` to replace, each with the part of `new` that takes its place, from the first to the last.
pub(crate) fn edits(old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let mut edits = Vec::new();
    for piece in pieces(old, new) {
        if !piece.is_edited {
            edits.push((piece.old, piece.new));
            continue;
        }
        let (was, is) = (words(&old[piece.old.clone()]), words(&new[piece.new.clone()]));
        let (at_old, at_new) = (offsets(&was, piece.old.start), offsets(&is, piece.new.start));
        for (a, b) in gaps(&common(&was, &is), was.len(), is.len()) {
            edits.push((at_old[a.start]..at_old[a.end], at_new[b.start]..at_new[b.end]));
        }
    }
    edits
}

/// Two devices changed `base` at the same time. The parts of `mine` that cannot stay in one text with `theirs`, and
/// that give way to it:
/// - a paragraph that both wrote again, on the device that does not win;
/// - a correction to one that the other wrote again or deleted: the words would be left alone in the middle of it.
pub(crate) fn clashes(base: &str, mine: &str, theirs: &str, wins: bool) -> Vec<Range<usize>> {
    let of_others = pieces(base, theirs);
    let gives_way = |piece: &Piece| {
        let first = of_others.partition_point(|other| other.old.end <= piece.old.start);
        of_others[first..].iter().take_while(|other| other.old.start < piece.old.end).any(|other| {
            let shared = piece.old.start.max(other.old.start)..piece.old.end.min(other.old.end);
            let has_words = shared.start < shared.end && base[shared].contains(char::is_alphanumeric);
            has_words && !other.is_edited && (piece.is_edited || (!wins && !piece.new.is_empty() && !other.new.is_empty()))
        })
    };
    pieces(base, mine).into_iter().filter(gives_way).map(|piece| piece.new).collect()
}

fn pieces(old: &str, new: &str) -> Vec<Piece> {
    let (was, is) = (paragraphs(old), paragraphs(new));
    let (at_old, at_new) = (offsets(&was, 0), offsets(&is, 0));
    let mut pieces = Vec::new();
    for (a, b) in gaps(&common(&was, &is), was.len(), is.len()) {
        let alike = alike(&was[a.clone()], &is[b.clone()]);
        let others = gaps(&alike, a.len(), b.len()).into_iter().map(|(x, y)| (x, y, false));
        let edited = alike.iter().map(|&(x, y)| (x..x + 1, y..y + 1, true));
        for (x, y, is_edited) in others.chain(edited) {
            pieces.push(Piece {
                old: at_old[a.start + x.start]..at_old[a.start + x.end],
                new: at_new[b.start + y.start]..at_new[b.start + y.end],
                is_edited,
            });
        }
    }
    pieces.sort_by_key(|piece| (piece.old.start, piece.new.start));
    pieces
}

/// The paragraphs that are the same one with some words changed, in order.
fn alike(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    /// To look at each with each costs: beyond this they are other texts.
    const MOST: usize = 2_500;
    if old.len() == new.len() {
        return (0..old.len()).filter(|&at| is_alike(old[at], new[at])).map(|at| (at, at)).collect();
    }
    if old.len() * new.len() > MOST {
        return Vec::new();
    }
    let (rows, columns) = (old.len(), new.len());
    let are_alike: Vec<Vec<bool>> = old.iter().map(|a| new.iter().map(|b| is_alike(a, b)).collect()).collect();
    let mut most = vec![vec![0_usize; columns + 1]; rows + 1];
    for a in (0..rows).rev() {
        for b in (0..columns).rev() {
            most[a][b] = if are_alike[a][b] { most[a + 1][b + 1] + 1 } else { most[a + 1][b].max(most[a][b + 1]) };
        }
    }
    let (mut a, mut b, mut pairs) = (0, 0, Vec::new());
    while a < rows && b < columns {
        if are_alike[a][b] {
            pairs.push((a, b));
            (a, b) = (a + 1, b + 1);
        } else if most[a + 1][b] >= most[a][b + 1] {
            a += 1;
        } else {
            b += 1;
        }
    }
    pairs
}

/// Whether at least half of the shorter one is in the other, by the letters of its words.
fn is_alike(old: &str, new: &str) -> bool {
    let letters = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count();
    let shorter = letters(old).min(letters(new));
    let (was, is) = (words(old), words(new));
    // In any order there are at least as many: most texts that are not alike stop here, and to find the order costs.
    let mut left: HashMap<&str, usize> = HashMap::new();
    was.iter().for_each(|word| *left.entry(word).or_default() += 1);
    let in_both = is.iter().filter(|word| left.get_mut(**word).is_some_and(|left| left.checked_sub(1).map(|less| *left = less).is_some()));
    let at_most: usize = in_both.map(|word| letters(word)).sum();
    if shorter == 0 || at_most * 2 < shorter {
        return false;
    }
    let shared: usize = common(&was, &is).iter().map(|&(at, _)| letters(was[at])).sum();
    shared * 2 >= shorter
}

/// The text in paragraphs, or lines, each with the ends of line that follow it.
fn paragraphs(text: &str) -> Vec<&str> {
    split(text, |before, after| before == '\n' && after != '\n')
}

/// The text in words, and all that is not a word in single characters.
fn words(text: &str) -> Vec<&str> {
    // These are written without spaces: a whole sentence would be one word.
    let has_no_spaces = |c: char| {
        matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}' | '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
    };
    let is_in_word = |c: char| c.is_alphanumeric() && !has_no_spaces(c);
    split(text, |before, after| !is_in_word(before) || !is_in_word(after))
}

fn split(text: &str, is_between: impl Fn(char, char) -> bool) -> Vec<&str> {
    let (mut parts, mut start) = (Vec::new(), 0);
    let nexts = text.char_indices().skip(1);
    for (before, (at, after)) in text.chars().zip(nexts) {
        if is_between(before, after) {
            parts.push(&text[start..at]);
            start = at;
        }
    }
    if start < text.len() {
        parts.push(&text[start..]);
    }
    parts
}

/// Where each part starts, and where the last one ends.
fn offsets(parts: &[&str], start: usize) -> Vec<usize> {
    let ends = parts.iter().scan(start, |at, part| {
        *at += part.len();
        Some(*at)
    });
    std::iter::once(start).chain(ends).collect()
}

/// What is between the pairs, on the two sides.
fn gaps(pairs: &[(usize, usize)], old: usize, new: usize) -> Vec<(Range<usize>, Range<usize>)> {
    let (mut gaps, mut a, mut b) = (Vec::new(), 0, 0);
    for &(x, y) in pairs.iter().chain([&(old, new)]) {
        if a < x || b < y {
            gaps.push((a..x, b..y));
        }
        (a, b) = (x + 1, y + 1);
    }
    gaps
}

/// The parts that are the same in both, in order: as many as there can be (Myers, "An O(ND) Difference Algorithm").
fn common(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old_rest, new_rest) = (&old[before..], &new[before..]);
    let after = old_rest.iter().rev().zip(new_rest.iter().rev()).take_while(|(a, b)| a == b).count();
    let (rows, columns) = (old_rest.len() - after, new_rest.len() - after);

    let mut pairs: Vec<_> = (0..before).map(|at| (at, at)).collect();
    let middle = common_middle(&old_rest[..rows], &new_rest[..columns]);
    pairs.extend(middle.into_iter().map(|(a, b)| (before + a, before + b)));
    pairs.extend((0..after).map(|at| (before + rows + at, before + columns + at)));
    pairs
}

fn common_middle(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    /// With more differences than these the texts are not the same one: the memory grows with the square.
    const MOST: usize = 2_000;
    let (rows, columns) = (old.len(), new.len());
    if rows == 0 || columns == 0 {
        return Vec::new();
    }
    // A diagonal has the places with the same `row - column`. They are counted from one, and the first place is on `start`.
    let start = columns + 1;
    let column = |row: usize, diagonal: usize| row + start - diagonal;
    // The furthest row on each diagonal, plus one: zero is where nothing came.
    let mut reached = vec![0_usize; rows + columns + 3];
    let mut trace: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut found = None;
    'search: for steps in 0..=(rows + columns).min(MOST) {
        let (first, last) = (start.saturating_sub(steps).max(1), (start + steps).min(rows + columns + 1));
        trace.push((first - 1, reached[first - 1..=last + 1].to_vec()));
        for diagonal in (first..=last).filter(|diagonal| diagonal.abs_diff(start) % 2 == steps % 2) {
            let from = if steps == 0 { Some((0, start)) } else { step(|at| reached[at], diagonal, rows) };
            let Some((mut row, _)) = from else { continue };
            while row < rows && column(row, diagonal) < columns && old[row] == new[column(row, diagonal)] {
                row += 1;
            }
            reached[diagonal] = row + 1;
            if row == rows && column(row, diagonal) == columns {
                found = Some(diagonal);
                break 'search;
            }
        }
    }
    let Some(mut diagonal) = found else { return Vec::new() };
    let (mut row, mut pairs) = (rows, Vec::new());
    for (steps, (offset, was)) in trace.iter().enumerate().rev() {
        let was = |at: usize| was[at - offset];
        let from = if steps == 0 { None } else { step(was, diagonal, rows) };
        let same = from.map_or(0, |(from, _)| from)..row;
        pairs.extend(same.rev().map(|row| (row, column(row, diagonal))));
        if let Some((_, before)) = from {
            (row, diagonal) = (was(before) - 1, before);
        }
    }
    pairs.reverse();
    pairs
}

/// The row where one more difference leads on a diagonal, and the diagonal it comes from: a part of the new text more,
/// or one of the old text less.
fn step(reached: impl Fn(usize) -> usize, diagonal: usize, rows: usize) -> Option<(usize, usize)> {
    let (added, removed) = (reached(diagonal + 1), reached(diagonal - 1));
    let added = (added > 0 && added <= diagonal).then(|| (added - 1, diagonal + 1));
    let removed = (removed > 0 && removed <= rows).then(|| (removed, diagonal - 1));
    added.max(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The new text, made from the old one with its edits.
    fn made(old: &str, new: &str) -> String {
        let mut text = old.to_owned();
        for (was, is) in edits(old, new).into_iter().rev() {
            text.replace_range(was, &new[is]);
        }
        text
    }

    fn changed<'a>(old: &'a str, new: &'a str) -> Vec<(&'a str, &'a str)> {
        edits(old, new).into_iter().map(|(was, is)| (&old[was], &new[is])).collect()
    }

    #[test]
    fn what_is_between_two_changes_is_not_one() {
        let (old, new) = ("Uno.\n\nDue.\n\nTre qui.\n", "Uno bis.\n\nDue.\n\nTre là.\n");
        assert_eq!(changed(old, new), [("", " bis"), ("qui", "là")]);
        assert_eq!(changed("uguale", "uguale"), []);
        assert_eq!(changed("", "nuovo"), [("", "nuovo")]);
        assert_eq!(changed("vecchio", ""), [("vecchio", "")]);
    }

    #[test]
    fn a_paragraph_with_other_words_is_another_one() {
        let (old, new) = ("La casa era vuota.\n", "La villa sembrava disabitata.\n");
        assert_eq!(changed(old, new), [(old, new)]);
        // One more after it does not make it another.
        assert_eq!(changed("La casa era vuota.", "La casa era vuota ieri.\n\nPoi no."), [("", " ieri"), ("", "\n\n"), ("", "Poi no.")]);
        assert_eq!(changed("猫が好きです。", "犬が好きです。"), [("猫", "犬")]);
    }

    #[test]
    fn the_edits_of_any_two_texts_make_the_new_one() {
        let parts = ["a", "è", " ", "\n", "\n\n", "casa", "vuota", "😀", ".", "猫", "e\u{301}", "\r\n"];
        let mut seed = 7_u64;
        let mut next = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % below as u64).unwrap()
        };
        for _ in 0..20_000 {
            let [base, one, two] = [(); 3].map(|()| (0..next(16)).map(|_| parts[next(parts.len())]).collect::<String>());
            assert_eq!(made(&base, &one), one, "from {base:?}");
            let mut last = 0;
            for part in clashes(&base, &one, &two, false) {
                assert!(last <= part.start && one.get(part.clone()).is_some());
                last = part.end;
            }
        }
    }

    #[test]
    fn a_long_text_changed_at_its_ends_is_compared_quickly() {
        let old: String = (0..20_000).map(|at| format!("Il paragrafo numero {at} della storia.\n\n")).collect();
        let new = format!("Prima.\n\n{}Dopo.\n", old.replace("numero 9999 ", "numero 9999 bis "));
        let start = std::time::Instant::now();
        assert_eq!(changed(&old, &new), [("", "Prima.\n\n"), ("", "bis "), ("", "Dopo.\n")]);
        // Long paragraphs in place of others, not as many.
        let long = |from: usize, many: usize| (from..from + many).map(|at| format!("{}\n\n", (0..500).map(|word| format!("p{at}x{word} ")).collect::<String>())).collect::<String>();
        assert_eq!(made(&long(0, 50), &long(100, 49)), long(100, 49));
        // All of it is another text.
        let other: String = (0..20_000).map(|at| format!("Tutta un'altra cosa, {at}.\n\n")).collect();
        assert_eq!(made(&old, &other), other);
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn a_paragraph_written_again_by_both_gives_way_on_one_device_only() {
        let base = "Uno.\n\nLa casa era vuota.\n\nTre.\n";
        let one = "Uno.\n\nNessuno abitava più lì.\n\nTre bis.\n";
        let two = "Uno.\n\nIl palazzo pareva deserto.\n\nTre.\n";
        let lost = |mine: &'static str, theirs: &str, wins| clashes(base, mine, theirs, wins).into_iter().map(|part| &mine[part]).collect::<Vec<_>>();
        assert_eq!(lost(one, two, false), ["Nessuno abitava più lì.\n\n"]);
        assert!(lost(two, one, true).is_empty());
        // A correction gives way to it, whoever wins, and never the other way round.
        let corrected = "Uno.\n\nLa casa rossa era vuota.\n\nTre.\n";
        let deleted = "Uno.\n\nTre.\n";
        for wins in [true, false] {
            for other in [one, deleted] {
                assert_eq!(lost(corrected, other, wins), ["La casa rossa era vuota.\n\n"]);
                assert!(clashes(base, other, corrected, wins).is_empty());
            }
            // These stay together.
            assert!(clashes(base, one, deleted, wins).is_empty());
            assert!(clashes(base, deleted, one, wins).is_empty());
            assert!(clashes(base, corrected, "Uno.\n\nLa casa era vuota ieri.\n\nTre.\n", wins).is_empty());
            assert!(clashes("", "Ciao.", "Salve.", wins).is_empty());
        }
    }
}
