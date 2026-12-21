//! The relationships of a part: which other parts and addresses its identifiers stand for.

use std::collections::HashMap;

use crate::import::package::Package;
use crate::import::Error;

const NAMESPACE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

pub(super) struct Relationship {
    /// The last step of the type (`styles`, `image`), which is the same in the two forms of the types.
    pub(super) kind: String,
    pub(super) target: String,
    pub(super) external: bool,
}

#[derive(Default)]
pub(super) struct Relationships {
    by_id: HashMap<String, Relationship>,
    /// The first of each kind, in the order of the part.
    first: HashMap<String, String>,
}

impl Relationships {
    /// The relationships of the part `name` (of the package, if it is empty). False in the second place if
    /// the part that lists them could not be read whole.
    pub(super) fn of(package: &mut Package, name: &str) -> Result<(Relationships, bool), Error> {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let path = if folder.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{folder}/_rels/{file}.rels")
        };
        let mut relationships = Relationships::default();
        let Some((xml, whole)) = package.xml(&path)? else { return Ok((relationships, true)) };
        for element in xml.root().elements().flat_map(|e| e.elements()) {
            if !element.is(NAMESPACE, "Relationship") {
                continue;
            }
            let (Some(id), Some(target)) = (element.attr("", "Id"), element.attr("", "Target")) else { continue };
            let kind = element.attr("", "Type").unwrap_or("").rsplit('/').next().unwrap_or("");
            let external = element.attr("", "TargetMode") == Some("External");
            relationships.first.entry(kind.to_owned()).or_insert_with(|| id.to_owned());
            let relationship = Relationship { kind: kind.to_owned(), target: target.to_owned(), external };
            relationships.by_id.insert(id.to_owned(), relationship);
        }
        Ok((relationships, whole))
    }

    pub(super) fn get(&self, id: &str) -> Option<&Relationship> {
        self.by_id.get(id)
    }

    /// The part that the first relationship of this kind points to, from the part `base`.
    pub(super) fn part_of_kind(&self, base: &str, kind: &str) -> Option<String> {
        let relationship = self.first.get(kind).and_then(|id| self.by_id.get(id))?;
        if relationship.external || relationship.kind != kind {
            return None;
        }
        resolve(base, &relationship.target)
    }
}

/// The name in the package of what `target` points to from the part `base`. `None` if it goes outside of
/// the package.
pub(super) fn resolve(base: &str, target: &str) -> Option<String> {
    let mut steps: Vec<&str> = Vec::new();
    if !target.starts_with('/') {
        steps.extend(base.split('/'));
        steps.pop();
    }
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                steps.pop()?;
            }
            step if step.contains(':') => return None,
            step => steps.push(step),
        }
    }
    (!steps.is_empty()).then(|| steps.join("/"))
}

/// `%20` and the like, which some producers write in the names of the parts.
pub(super) fn percent_decoded(name: &str) -> Option<String> {
    if !name.contains('%') {
        return None;
    }
    let mut out = Vec::with_capacity(name.len());
    let mut bytes = name.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let mut digit = || char::from(bytes.next()?).to_digit(16);
        let (high, low) = (digit()?, digit()?);
        out.push((high * 16 + low) as u8);
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_resolved_inside_the_package() {
        for (base, target, expected) in [
            ("", "word/document.xml", Some("word/document.xml")),
            ("word/document.xml", "styles.xml", Some("word/styles.xml")),
            ("word/document.xml", "../media/a.png", Some("media/a.png")),
            ("word/document.xml", "/word/media/a.png", Some("word/media/a.png")),
            ("word/document.xml", "./media/a.png", Some("word/media/a.png")),
            ("word/document.xml", "../../etc/passwd", None),
            ("word/document.xml", "https://e.org/a.png", None),
            ("", "", None),
        ] {
            assert_eq!(resolve(base, target).as_deref(), expected, "{base} {target}");
        }
        assert_eq!(percent_decoded("a%20b.png").unwrap(), "a b.png");
        assert_eq!(percent_decoded("a%2").as_deref(), None);
    }
}
