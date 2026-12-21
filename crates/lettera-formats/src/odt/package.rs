//! The zip package.

use crate::export::{ExportOptions, Package};

use super::body::Written;
use super::parts::{content_xml, manifest_xml, meta_xml, styles_xml, MIMETYPE};
use super::Error;

/// The entries, in the order of the TypeScript: JSZip also writes one for each folder.
pub(super) fn assemble(written: &Written, options: &ExportOptions) -> Result<Vec<u8>, Error> {
    let mut package = Package::new(&options.created);
    // The mimetype entry comes first and uncompressed, so the file is recognised without inflating anything.
    package.add_uncompressed("mimetype", MIMETYPE)?;
    package.add("content.xml", content_xml(options, &written.automatic_styles, &written.body))?;
    package.add("styles.xml", styles_xml(options))?;
    package.add("meta.xml", meta_xml(options))?;
    if !written.pictures.is_empty() {
        package.add_folder("Pictures/")?;
    }
    for (path, image) in &written.pictures {
        package.add(path, &image.data)?;
    }
    package.add_folder("META-INF/")?;
    package.add("META-INF/manifest.xml", manifest_xml(&written.pictures))?;
    Ok(package.finish()?)
}
