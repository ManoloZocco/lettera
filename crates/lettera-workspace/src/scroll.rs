//! The preview follows its source: the headings are the points that both have.

/// The line without its indent, up to 3 spaces; `None` with more, which is code.
fn unindented(line: &str) -> Option<&str> {
    let text = line.trim_start_matches(' ');
    (line.len() - text.len() <= 3).then_some(text)
}

fn is_blank(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t'))
}

fn is_atx_heading(line: &str) -> bool {
    let Some(text) = unindented(line) else { return false };
    let rest = text.trim_start_matches('#');
    (1..=6).contains(&(text.len() - rest.len())) && (rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// The character and the length of a code fence, with what follows it.
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let text = unindented(line)?;
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = text.trim_start_matches(mark);
    let length = text.len() - rest.len();
    (length >= 3).then_some((mark, length, rest))
}

fn is_setext_underline(line: &str) -> bool {
    unindented(line).is_some_and(|text| {
        ['=', '-'].into_iter().any(|mark| text.starts_with(mark) && is_blank(text.trim_start_matches(mark)))
    })
}

fn is_thematic_break(text: &str) -> bool {
    ['-', '*', '_'].into_iter().any(|mark| {
        text.starts_with(mark)
            && text.chars().all(|c| c == mark || matches!(c, ' ' | '\t'))
            && text.matches(mark).count() >= 3
    })
}

fn is_list_item(text: &str) -> bool {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = if (1..=9).contains(&digits) {
        text[digits..].strip_prefix(['.', ')'])
    } else {
        text.strip_prefix(['-', '+', '*'])
    };
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// If the line can be the text of a heading underlined by the next one.
fn is_setext_text(line: &str) -> bool {
    if line.trim().is_empty() || is_atx_heading(line) || fence(line).is_some() {
        return false;
    }
    unindented(line).is_none_or(|text| !(text.starts_with('>') || is_list_item(text) || is_thematic_break(text)))
}

/// The first line after the YAML block at the top, if there is one.
fn frontmatter_end(lines: &[&str]) -> usize {
    if lines.first() != Some(&"---") {
        return 0;
    }
    let end = lines.iter().skip(1).position(|line| matches!(*line, "---" | "..."));
    end.map_or(0, |at| at + 2)
}

/// The lines of the headings of a Markdown text, from 1.
pub fn heading_lines(markdown: &str) -> Vec<usize> {
    let lines: Vec<&str> = markdown.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let mut found = Vec::new();
    let mut open: Option<(char, usize)> = None;
    // If the line before can be the text of an underlined heading.
    let mut after_text = false;
    for (i, line) in lines.iter().enumerate().skip(frontmatter_end(&lines)) {
        let here = fence(line);
        if let Some((mark, length)) = open {
            if here.is_some_and(|(m, l, rest)| m == mark && l >= length && is_blank(rest)) {
                open = None;
            }
        } else if let Some((mark, length, _)) = here {
            open = Some((mark, length));
            after_text = false;
        } else if is_atx_heading(line) {
            found.push(i + 1);
            after_text = false;
        } else if after_text && is_setext_underline(line) {
            found.push(i);
            after_text = false;
        } else {
            after_text = is_setext_text(line);
        }
    }
    found
}

/// A line of the source, and how far down the preview has the same thing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub line: f64,
    pub top: f64,
}

/// How far the preview scrolls to show what the source shows at `line`, the first one on the screen.
/// `height` is of all the preview, `visible` of what is seen of it.
pub fn preview_top(line: f64, lines: usize, anchors: &[Anchor], height: f64, visible: f64) -> f64 {
    let max = (height - visible).max(0.0);
    let last_line = lines.max(1) as f64;
    let mut anchors: Vec<Anchor> = anchors.iter().copied().filter(|a| a.line.is_finite() && a.top.is_finite()).collect();
    anchors.sort_by(|a, b| a.line.total_cmp(&b.line));

    let wanted = line.clamp(1.0, last_line);
    let end = Anchor { line: last_line, top: max };
    let mut before = Anchor { line: 1.0, top: 0.0 };
    // Only the points that go forward count, and the end closes them.
    for point in anchors.into_iter().filter(|a| a.line <= last_line).chain([end]) {
        let forward = point.line > before.line && (point.top >= before.top || point == end);
        if !forward {
            continue;
        }
        if wanted <= point.line {
            let share = (wanted - before.line) / (point.line - before.line);
            return (before.top + share * (point.top - before.top)).clamp(0.0, max);
        }
        before = point;
    }
    before.top.clamp(0.0, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn check(cases: &[(&str, &[usize])]) {
        for (text, expected) in cases {
            assert_eq!(heading_lines(text), *expected, "{text:?}");
        }
    }

    #[test]
    fn headings_with_hashes() {
        check(&[
            ("# Uno\n## Due\n### Tre\n#### Quattro\n##### Cinque\n###### Sei\ntesto", &[1, 2, 3, 4, 5, 6]),
            ("   # Titolo", &[1]),
            ("a\n\n  ## Titolo", &[3]),
            ("    # Titolo", &[]),
            ("#Titolo", &[]),
            ("#\tTitolo", &[1]),
            ("#", &[1]),
            ("##", &[1]),
            ("####### x", &[]),
            ("# ", &[1]),
            ("testo # non titolo", &[]),
            ("", &[]),
            ("solo testo\n\naltro testo", &[]),
        ]);
    }

    #[test]
    fn underlined_headings() {
        check(&[
            ("primo\n\nSecondo\n======", &[3]),
            ("Uno\n===", &[1]),
            ("Due\n---", &[1]),
            ("Tre\n=", &[1]),
            ("Titolo\n   ===   ", &[1]),
            ("Titolo\n ---\t", &[1]),
            ("Titolo\n    ===", &[]),
            ("Titolo\n=-=", &[]),
            ("testo\n\n---", &[]),
            ("***\n---", &[]),
            ("primo\nsecondo\n===", &[2]),
            ("- elemento\n---", &[]),
            ("1. elemento\n===", &[]),
            ("> citazione\n---", &[]),
            ("# Titolo\n---", &[1]),
            ("```\n---", &[]),
            ("   \n===", &[]),
            ("Titolo\n===\n---", &[1]),
        ]);
    }

    #[test]
    fn the_block_at_the_top_has_no_headings() {
        check(&[
            ("---\ntitle: x\n# non titolo\n---\n# Titolo", &[5]),
            ("---\ntitle: x\n...\n# Titolo", &[4]),
            ("---\nchiave\n---\nTitolo\n======", &[4]),
            ("testo\n---\n# Titolo", &[1, 3]),
            ("---\n# Titolo", &[2]),
            ("---\n# x\n----\n# Titolo", &[2, 4]),
        ]);
    }

    #[test]
    fn code_has_no_headings() {
        check(&[
            ("```\n# non titolo\n```\n# Titolo", &[4]),
            ("~~~\n# non titolo\n~~~\n# Titolo", &[4]),
            ("   ```\n# non titolo\n   ```\n# Titolo", &[4]),
            ("    ```\n# Titolo\n    ```", &[2]),
            ("```\n# x\n~~~\n# y\n```\n# Titolo", &[6]),
            ("````\n# x\n```\n# y\n````\n# Titolo", &[6]),
            ("```\n# x\n`````\n# Titolo", &[4]),
            ("```\n# x\n``` foo\n# Titolo", &[]),
            ("# Uno\n```\n# dentro", &[1]),
            ("```\ncodice\n```\nTitolo\n---", &[4]),
        ]);
    }

    #[test]
    fn line_ends_of_windows() {
        check(&[
            ("# Uno\r\ntesto\r\n## Due\r\n", &[1, 3]),
            ("---\r\n# x\r\n---\r\n```\r\n# y\r\n```\r\n# Titolo", &[7]),
            ("Titolo\r\n===\r\n", &[1]),
        ]);
    }

    /// The place in a preview that is 1000 high, of which 200 are seen, for a source of 100 lines.
    #[track_caller]
    fn place(line: f64, anchors: &[(f64, f64)], expected: f64) {
        let anchors: Vec<Anchor> = anchors.iter().map(|&(line, top)| Anchor { line, top }).collect();
        let top = preview_top(line, 100, &anchors, 1000.0, 200.0);
        assert!((top - expected).abs() < 1e-9, "{line} {anchors:?}: {top}, not {expected}");
    }

    #[test]
    fn without_headings_the_preview_scrolls_evenly() {
        place(1.0, &[], 0.0);
        place(100.0, &[], 800.0);
        place(50.5, &[], 49.5 / 99.0 * 800.0);
        place(-10.0, &[], 0.0);
        place(500.0, &[], 800.0);
    }

    #[test]
    fn headings_are_the_points_of_the_way() {
        place(50.0, &[(50.0, 300.0)], 300.0);
        place(25.0, &[(50.0, 300.0)], 24.0 / 49.0 * 300.0);
        place(75.0, &[(50.0, 300.0)], 550.0);
        for anchors in [[(10.0, 100.0), (20.0, 400.0)], [(20.0, 400.0), (10.0, 100.0)]] {
            place(15.0, &anchors, 250.0);
            place(20.0, &anchors, 400.0);
            place(60.0, &anchors, 600.0);
        }
        place(15.0, &[(10.0, 100.0), (20.0, 100.0)], 100.0);
        // One on the last line takes the place of the end.
        place(50.0, &[(100.0, 500.0)], 49.0 / 99.0 * 500.0);
        place(100.0, &[(100.0, 500.0)], 500.0);
    }

    #[test]
    fn points_that_cannot_be_are_ignored() {
        place(25.0, &[(0.0, 500.0)], 24.0 / 99.0 * 800.0);
        place(50.0, &[(101.0, 500.0)], 49.0 / 99.0 * 800.0);
        place(20.0, &[(10.0, 100.0), (20.0, 50.0)], 100.0 + 10.0 / 90.0 * 700.0);
        place(10.0, &[(10.0, 100.0), (10.0, 300.0)], 100.0);
        place(1.0, &[(1.0, 500.0)], 0.0);
        place(25.0, &[(f64::NAN, 300.0), (50.0, f64::INFINITY)], 24.0 / 99.0 * 800.0);
        // Below the end of the preview.
        place(40.0, &[(50.0, 5000.0)], 800.0);
    }

    #[test]
    fn a_preview_that_fits_does_not_scroll() {
        let anchor = [Anchor { line: 50.0, top: 300.0 }];
        for (line, height) in [(1.0, 200.0), (50.0, 100.0), (100.0, 150.0)] {
            assert_eq!(preview_top(line, 100, &anchor, height, 200.0), 0.0);
        }
        assert_eq!(preview_top(1.0, 0, &[], 1000.0, 200.0), 0.0);
        assert_eq!(preview_top(5.0, 0, &[], 1000.0, 200.0), 0.0);
    }
}
