//! The sorted line files the thesaurus is built from (see
//! scripts/thesaurus/build.py for how they are written).
//!
//! Each file is Brotli-compressed UTF-8: a header line, a fixed number of
//! preamble lines, then lines sorted by the bytes of their first field, which
//! is what lets a lookup bisect them instead of building a map.

use std::io::Read;
use std::path::Path;

/// The shipped files decompress to a few megabytes; a file that grows past
/// this is not one of them.
const MAX_DECOMPRESSED: u64 = 64 * 1024 * 1024;

pub struct Lines {
    text: String,
    /// Byte offset of every line in `text`.
    starts: Vec<u32>,
}

impl Lines {
    /// Reads and decompresses `path`, checks that it is a `kind` file for
    /// `lang`, and returns its `preamble` lines with the sorted table.
    pub fn load(path: &Path, kind: &str, lang: &str, preamble: usize) -> Result<(Vec<String>, Lines), String> {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        let bytes = std::fs::read(path).map_err(|e| format!("Cannot read thesaurus file {name}: {e}"))?;
        let mut text = String::new();
        brotli_decompressor::Decompressor::new(&bytes[..], 64 * 1024)
            .take(MAX_DECOMPRESSED)
            .read_to_string(&mut text)
            .map_err(|e| format!("Corrupt thesaurus file {name}: {e}"))?;
        drop(bytes);
        if text.len() as u64 >= MAX_DECOMPRESSED {
            return Err(format!("{name} is too large"));
        }

        let mut offset = 0;
        let mut next_line = |text: &str| -> Option<String> {
            let end = text[offset..].find('\n')? + offset;
            let line = text[offset..end].to_string();
            offset = end + 1;
            Some(line)
        };
        let header = next_line(&text).unwrap_or_default();
        if header != format!("lettera-thesaurus\t1\t{kind}\t{lang}") {
            return Err(format!("{name} is not a {kind} file for {lang}"));
        }
        let mut lines = Vec::with_capacity(preamble);
        for _ in 0..preamble {
            lines.push(next_line(&text).ok_or_else(|| format!("{name} is truncated"))?);
        }
        let body = text.split_off(offset);
        if body.len() > u32::MAX as usize {
            return Err(format!("{name} is too large"));
        }

        let mut starts = Vec::with_capacity(body.bytes().filter(|&b| b == b'\n').count() + 1);
        let mut at_line_start = true;
        for (i, b) in body.bytes().enumerate() {
            if at_line_start {
                starts.push(i as u32);
            }
            at_line_start = b == b'\n';
        }
        let table = Lines { text: body, starts };
        if !table.is_sorted() {
            return Err(format!("{name} is not sorted"));
        }
        Ok((lines, table))
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn line(&self, i: usize) -> &str {
        let start = self.starts[i] as usize;
        let end = self
            .starts
            .get(i + 1)
            .map(|&s| s as usize - 1)
            .unwrap_or_else(|| self.text.len() - usize::from(self.text.ends_with('\n')));
        &self.text[start..end]
    }

    fn key(&self, i: usize) -> &str {
        let line = self.line(i);
        line.split('\t').next().unwrap_or(line)
    }

    /// The rest of the line whose first field is `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.key(mid).as_bytes() < key.as_bytes() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo < self.len() && self.key(lo) == key).then(|| {
            let line = self.line(lo);
            line.split_once('\t').map(|(_, rest)| rest).unwrap_or("")
        })
    }

    fn is_sorted(&self) -> bool {
        (1..self.len()).all(|i| self.key(i - 1).as_bytes() <= self.key(i).as_bytes())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
        let mut out = Vec::new();
        {
            let mut w = brotli::CompressorWriter::new(&mut out, 4096, 5, 20);
            std::io::Write::write_all(&mut w, text.as_bytes()).unwrap();
        }
        let path = dir.join(name);
        std::fs::write(&path, out).unwrap();
        path
    }

    #[test]
    fn finds_keys_and_rejects_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            "it.syn",
            "lettera-thesaurus\t1\tsyn\tit\nPRE\nalto\ta|x|y\nbello\ta||carino;grazioso\nbellezza\tn||grazia\n",
        );
        // "bellezza" sorts before "bello" by bytes: the file is not sorted.
        assert!(Lines::load(&path, "syn", "it", 1).err().unwrap().contains("not sorted"));

        let path = write(
            dir.path(),
            "it.syn",
            "lettera-thesaurus\t1\tsyn\tit\nPRE\nalto\ta|x|y\nbellezza\tn||grazia\nbello\ta||carino;grazioso\n",
        );
        let (pre, t) = Lines::load(&path, "syn", "it", 1).unwrap();
        assert_eq!(pre, vec!["PRE"]);
        assert_eq!(t.get("bello"), Some("a||carino;grazioso"));
        assert_eq!(t.get("alto"), Some("a|x|y"));
        assert_eq!(t.get("bell"), None);
        assert_eq!(t.get("zzz"), None);
        assert!(Lines::load(&path, "syn", "en", 1)
            .err()
            .unwrap()
            .contains("not a syn file for en"));
        assert!(Lines::load(&dir.path().join("missing"), "syn", "it", 0).is_err());
    }
}
