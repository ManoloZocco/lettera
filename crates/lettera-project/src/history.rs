//! Version history: when a document deserves a version, the names of the versions, and which to
//! delete. The port of `src/lib/history.ts`.

use std::collections::HashSet;

use crate::date::{digit_groups, overflowing, DateTime};

/// Where the versions live, inside the vault.
pub const HISTORY_DIR: &str = ".lettera/history";

/// A document has to sit still this long before its state is worth keeping.
pub const IDLE_BEFORE_VERSION_MS: i64 = 60_000;

/// Or change by this many characters, which earns a version right away.
pub const CHANGE_THRESHOLD_CHARS: usize = 400;

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;
const WEEK_MS: i64 = 7 * DAY_MS;
const MONTH_MS: i64 = 30 * DAY_MS;

/// True if `key` can be joined onto the vault folder (`isValidVaultKey` of `vault-sync.ts`).
///
/// `is_valid_vault_key` of `sync-core` is the same rule with two differences: it counts the length
/// in bytes instead of UTF-16 units, and looks for the `:` of a drive letter at the second byte.
pub fn is_valid_vault_key(key: &str) -> bool {
    if key.is_empty() || key.encode_utf16().nth(1024).is_some() {
        return false;
    }
    if key.contains(['\\', '\0']) || key.starts_with('/') || key.ends_with('/') {
        return false;
    }
    if key.encode_utf16().nth(1) == Some(u16::from(b':')) {
        return false;
    }
    key.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// The folder of the versions of one document, relative to the vault; `None` for a refused key.
pub fn history_dir(key: &str) -> Option<String> {
    is_valid_vault_key(key).then(|| format!("{HISTORY_DIR}/{key}"))
}

/// The name of the version taken at a moment, `YYYY-MM-DD_HHmmss.md`.
pub fn version_name(at: &DateTime) -> String {
    format!(
        "{}-{:02}-{:02}_{:02}{:02}{:02}.md",
        at.year, at.month, at.day, at.hour, at.minute, at.second
    )
}

/// The moment a version name says, or `None`: unlike a snapshot, every field has to be in range.
pub fn parse_version_name(name: &str) -> Option<DateTime> {
    let groups = [(4, Some(b'-')), (2, Some(b'-')), (2, Some(b'_')), (2, None), (2, None), (2, Some(b'.'))];
    let ([year, month, day, hour, minute, second], extension) = digit_groups(name, groups)?;
    if extension.is_empty() || !extension.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let at = overflowing(year, month, day, hour, minute, second);
    let unchanged = at.year == year
        && [at.month, at.day, at.hour, at.minute, at.second].map(i64::from) == [month, day, hour, minute, second];
    unchanged.then_some(at)
}

/// What decides whether the current state deserves a version. Times are in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct VersionCheck {
    /// When the last version was written, if there is one.
    pub last_version_at: Option<i64>,
    /// When the document last changed.
    pub last_change_at: i64,
    /// The distance from the last version, see [`changed_chars`].
    pub changed_chars: usize,
    pub now: i64,
}

/// Whether to write a version: the document moved far enough, or has been still for a minute.
pub fn should_write_version(check: VersionCheck) -> bool {
    if check.changed_chars == 0 || check.last_version_at.is_some_and(|at| check.last_change_at <= at) {
        return false;
    }
    check.changed_chars >= CHANGE_THRESHOLD_CHARS
        || check.now.saturating_sub(check.last_change_at) >= IDLE_BEFORE_VERSION_MS
}

/// A rough distance between two texts, in UTF-16 units: the difference in length, or, for equal
/// lengths, the positions that differ.
pub fn changed_chars(before: &str, after: &str) -> usize {
    if before == after {
        return 0;
    }
    let delta = before.encode_utf16().count().abs_diff(after.encode_utf16().count());
    if delta > 0 {
        return delta;
    }
    before.encode_utf16().zip(after.encode_utf16()).filter(|(a, b)| a != b).count()
}

/// The versions to delete: all of the last day stay, then one an hour for a week, then one a day for
/// a month. `to_epoch` is as in [`crate::backup::snapshots_to_purge`]: a name it cannot place is kept.
pub fn versions_to_purge<S: AsRef<str>>(
    names: &[S],
    now: i64,
    to_epoch: impl Fn(&DateTime) -> Option<i64>,
) -> Vec<String> {
    let mut dated: Vec<(&str, i64)> = names
        .iter()
        .filter_map(|n| Some((n.as_ref(), to_epoch(&parse_version_name(n.as_ref())?)?)))
        .collect();
    dated.sort_by_key(|&(_, at)| std::cmp::Reverse(at));

    let mut purge = Vec::new();
    let mut kept = HashSet::new();
    for (name, at) in dated {
        let age = now.saturating_sub(at);
        if age <= DAY_MS {
            continue;
        }
        let size = if age <= WEEK_MS { HOUR_MS } else { DAY_MS };
        if age > MONTH_MS || !kept.insert((size, at.div_euclid(size))) {
            purge.push(name.to_owned());
        }
    }
    purge
}

/// A saved file split as `extractFrontmatter` of `markdown.ts` does: the frontmatter, with its
/// `---` lines, and the body.
///
/// It is the first half of `restoredVersionContent`; turning the body into a document is for
/// whoever has the Markdown reader.
pub fn split_frontmatter(markdown: &str) -> (Option<String>, &str) {
    let Some(start) = ["---\n", "---\r\n"].iter().find(|o| markdown.starts_with(**o)).map(|o| o.len()) else {
        return (None, markdown);
    };
    let Some(found) = markdown[start..].find("\n---") else {
        return (None, markdown);
    };
    let newline = start + found;
    let end = if newline > start && markdown.as_bytes()[newline - 1] == b'\r' { newline - 1 } else { newline };
    let mut body = &markdown[newline + 4..];
    body = body.strip_prefix('\r').unwrap_or(body);
    body = body.strip_prefix('\n').unwrap_or(body);
    (Some(format!("---\n{}\n---", &markdown[start..end])), body)
}
