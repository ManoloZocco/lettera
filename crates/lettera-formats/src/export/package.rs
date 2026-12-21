//! The zip package that both writers give.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// Why a package could not be assembled.
#[derive(Debug)]
pub(crate) struct PackageError(pub(crate) String);

fn package_error(e: impl std::fmt::Display) -> PackageError {
    PackageError(e.to_string())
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

/// A package being written, whose entries all have the same time.
pub(crate) struct Package {
    zip: ZipWriter<Cursor<Vec<u8>>>,
    stored: SimpleFileOptions,
}

impl Package {
    pub(crate) fn new(created: &str) -> Self {
        let stored = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(entry_time(created));
        Package { zip: ZipWriter::new(Cursor::new(Vec::new())), stored }
    }

    fn entry(&mut self, path: &str, method: SimpleFileOptions, data: &[u8]) -> Result<(), PackageError> {
        self.zip.start_file(path, method).map_err(package_error)?;
        self.zip.write_all(data).map_err(package_error)
    }

    pub(crate) fn add(&mut self, path: &str, data: impl AsRef<[u8]>) -> Result<(), PackageError> {
        self.entry(path, self.stored.compression_method(CompressionMethod::Deflated), data.as_ref())
    }

    pub(crate) fn add_uncompressed(&mut self, path: &str, data: impl AsRef<[u8]>) -> Result<(), PackageError> {
        self.entry(path, self.stored, data.as_ref())
    }

    pub(crate) fn add_folder(&mut self, path: &str) -> Result<(), PackageError> {
        self.zip.add_directory(path, self.stored).map_err(package_error)
    }

    pub(crate) fn finish(self) -> Result<Vec<u8>, PackageError> {
        Ok(self.zip.finish().map_err(package_error)?.into_inner())
    }
}
