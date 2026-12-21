//! The zip package.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::export::{ExportOptions, Package};

use super::body::Written;
use super::parts::{self, Relationships};
use super::Error;

/// Replaces each `{key}` that has a value, in one pass, as the library does on the whole XML of a part: so text
/// such as `{bullets-0}` in the document is replaced too.
fn replace_placeholders<'x>(xml: &'x str, values: &HashMap<String, String>) -> Cow<'x, str> {
    let mut out = String::with_capacity(xml.len());
    let (mut copied, mut at) = (0, 0);
    while let Some(open) = xml[at..].find('{').map(|i| at + i) {
        let Some(end) = xml[open + 1..].find(['{', '}']).map(|i| open + 1 + i) else { break };
        if xml.as_bytes()[end] == b'{' {
            at = end;
            continue;
        }
        if let Some(value) = values.get(&xml[open + 1..end]) {
            out.extend([&xml[copied..open], value.as_str()]);
            copied = end + 1;
        }
        at = end + 1;
    }
    if copied == 0 {
        return xml.into();
    }
    out.push_str(&xml[copied..]);
    out.into()
}

/// The names of the media files: each extension has its own count.
fn media_names(written: &Written) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    written
        .pictures
        .iter()
        .map(|image| {
            let extension = image.kind.extension();
            let count = counts.entry(extension).or_insert(0);
            *count += 1;
            format!("image{count}.{extension}")
        })
        .collect()
}

pub(super) fn assemble(written: Written, options: &ExportOptions) -> Result<Vec<u8>, Error> {
    let footer = options.page_numbers.map(parts::footer);
    let media = media_names(&written);

    // The numbers of the lists, for the placeholders that the body and the styles have.
    let mut values: HashMap<String, String> = HashMap::new();
    values.insert("default-bullet-numbering-0".to_owned(), "1".to_owned());
    for (i, &list) in written.numbered.iter().enumerate() {
        values.insert(parts::list_key(list), parts::list_number(i).to_string());
    }

    let mut relationships = Relationships::new();
    let mut count = 0;
    let mut add = |relationships: &mut Relationships, kind: &str, target: &str| {
        count += 1;
        relationships.add(count, kind, target);
        count
    };
    add(&mut relationships, "styles", "styles.xml");
    add(&mut relationships, "numbering", "numbering.xml");
    add(&mut relationships, "footnotes", "footnotes.xml");
    add(&mut relationships, "endnotes", "endnotes.xml");
    add(&mut relationships, "settings", "settings.xml");
    let footer_id = footer.is_some().then(|| add(&mut relationships, "footer", "footer1.xml"));
    add(&mut relationships, "theme", "theme/theme1.xml");
    written.links.iter().for_each(|&link| relationships.add_link(link));
    // Pictures and the font table are numbered after all the rest, hyperlinks included.
    let first = count + written.links.len() + 1;
    for (i, name) in media.iter().enumerate() {
        relationships.add(first + i, "image", &format!("media/{name}"));
        values.insert(format!("\0{i}"), (first + i).to_string());
    }
    relationships.add(first + media.len(), "fontTable", "fontTable.xml");

    let document = parts::document(options, &written.body, footer_id);
    // The body can be large, and the document now has a copy of it.
    drop(written.body);
    let styles = parts::styles(options)?;

    let mut footnote_relationships = Relationships::new();
    let mut footnotes = String::from(include_str!("fixed/footnotes-head.xml"));
    for note in &written.notes {
        footnotes.push_str(&note.xml);
        note.links.iter().for_each(|&link| footnote_relationships.add_link(link));
    }
    footnotes.push_str("</w:footnotes>");
    let numbering = parts::numbering(&written.ordered, &written.numbered)?;

    let mut package = Package::new(&options.created);
    package.add("word/_rels/document.xml.rels", relationships.xml())?;
    package.add("word/document.xml", &*replace_placeholders(&document, &values))?;
    drop(document);
    package.add("word/styles.xml", &*replace_placeholders(&styles, &values))?;
    package.add("docProps/core.xml", parts::core(options))?;
    package.add("_rels/.rels", parts::ROOT_RELATIONSHIPS)?;
    if let Some(footer) = &footer {
        package.add("word/_rels/footer1.xml.rels", parts::EMPTY_RELATIONSHIPS)?;
        package.add("word/footer1.xml", footer)?;
    }
    package.add("docProps/custom.xml", parts::CUSTOM)?;
    package.add("docProps/app.xml", parts::APP)?;
    package.add("word/footnotes.xml", &*replace_placeholders(&footnotes, &values))?;
    package.add("word/_rels/footnotes.xml.rels", footnote_relationships.xml())?;
    package.add("word/endnotes.xml", parts::ENDNOTES)?;
    package.add("word/_rels/endnotes.xml.rels", parts::EMPTY_RELATIONSHIPS)?;
    package.add("word/settings.xml", parts::SETTINGS)?;
    package.add("word/fontTable.xml", parts::FONT_TABLE)?;
    package.add("word/_rels/fontTable.xml.rels", parts::EMPTY_RELATIONSHIPS)?;
    package.add("word/theme/theme1.xml", parts::THEME)?;
    package.add("word/numbering.xml", numbering)?;
    package.add("[Content_Types].xml", parts::content_types(footer.is_some()))?;
    for (name, image) in media.iter().zip(&written.pictures) {
        package.add(&format!("word/media/{name}"), &image.data)?;
    }
    Ok(package.finish()?)
}
