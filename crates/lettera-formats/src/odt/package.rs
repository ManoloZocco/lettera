//! The zip package.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::export::ExportOptions;

use super::body::Written;
use super::parts::{content_xml, manifest_xml, meta_xml, styles_xml, MIMETYPE};
use super::Error;

fn package_error(e: impl std::fmt::Display) -> Error {
    Error::Package(e.to_string())
}

/// The time of the entries, from `YYYY-MM-DDTHH:MM:SS`; the earliest one that a zip has if it is not so.
fn entry_time(created: &str) -> DateTime {
    let mut parts = created.split(['-', 'T', ':']).map(|p| p.parse::<u16>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let (year, month, day, hour, minute, second) = (next(), next(), next(), next(), next(), next());
    let byte = |n: u16| u8::try_from(n).unwrap_or(u8::MAX);
    DateTime::from_date_and_time(year, byte(month), byte(day), byte(hour), byte(minute), byte(second))
        .unwrap_or_default()
}

/// The entries, in the order of the TypeScript: JSZip also writes one for each folder.
pub(super) fn assemble(written: &Written, options: &ExportOptions) -> Result<Vec<u8>, Error> {
    let time = entry_time(&options.created);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).last_modified_time(time);
    let deflated = stored.compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let add = |zip: &mut ZipWriter<Cursor<Vec<u8>>>, path: &str, method, data: &[u8]| {
        zip.start_file(path, method).map_err(package_error)?;
        zip.write_all(data).map_err(package_error)
    };

    // The mimetype entry comes first and uncompressed, so the file is recognised without inflating anything.
    add(&mut zip, "mimetype", stored, MIMETYPE.as_bytes())?;
    let content = content_xml(options, &written.automatic_styles, &written.body);
    add(&mut zip, "content.xml", deflated, content.as_bytes())?;
    add(&mut zip, "styles.xml", deflated, styles_xml(options).as_bytes())?;
    add(&mut zip, "meta.xml", deflated, meta_xml(options).as_bytes())?;
    if !written.pictures.is_empty() {
        zip.add_directory("Pictures/", stored).map_err(package_error)?;
    }
    for (path, image) in &written.pictures {
        add(&mut zip, path, deflated, &image.data)?;
    }
    zip.add_directory("META-INF/", stored).map_err(package_error)?;
    add(&mut zip, "META-INF/manifest.xml", deflated, manifest_xml(&written.pictures).as_bytes())?;
    Ok(zip.finish().map_err(package_error)?.into_inner())
}
