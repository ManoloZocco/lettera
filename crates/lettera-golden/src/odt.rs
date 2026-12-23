//! The options of an ODT export as JSON, the form in which they travel between the Rust programs and the
//! TypeScript oracle (`scripts/oracolo/odt.run.ts`): the fields of `DocumentExportOptions`, with `images` as
//! `{ src: { type, width, height, hex } }` and `created`, the date that the TypeScript takes from the clock.

use lettera_formats::export::{ExportImage, ExportOptions, ImageType};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Bytes as hexadecimal digits.
pub fn to_hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// The inverse of [`to_hex`].
pub fn from_hex(text: &str) -> Result<Vec<u8>, String> {
    let digit = |c: u8| char::from(c).to_digit(16).ok_or_else(|| "not a hexadecimal digit".to_owned());
    if !text.len().is_multiple_of(2) {
        return Err("odd number of hexadecimal digits".to_owned());
    }
    text.as_bytes().chunks(2).map(|p| Ok((digit(p[0])? * 16 + digit(p[1])?) as u8)).collect()
}

/// A choice by its name; `None` for one that is not known, or not there.
fn choice<T: DeserializeOwned>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

fn image(value: &Value) -> Result<ExportImage, String> {
    let kind = choice::<ImageType>(&value["type"]).ok_or_else(|| format!("unknown image type: {}", value["type"]))?;
    let size = |k: &str| value[k].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(format!("bad image {k}"));
    Ok(ExportImage {
        data: from_hex(value["hex"].as_str().ok_or("image without bytes")?)?,
        kind,
        width: size("width")?,
        height: size("height")?,
    })
}

/// The Rust options from their JSON form.
pub fn options_from_json(value: &Value) -> Result<ExportOptions, String> {
    let text = |k: &str| value[k].as_str().map(str::to_owned);
    let mut options = ExportOptions {
        title: text("title").unwrap_or_default(),
        style: choice(&value["style"]).unwrap_or_default(),
        author: text("author").unwrap_or_default(),
        language: choice(&value["language"]),
        body_font: text("bodyFont"),
        font_size_pt: value["fontSizePt"].as_f64(),
        line_spacing: choice(&value["lineSpacing"]),
        margins: choice(&value["margins"]).unwrap_or_default(),
        page_numbers: choice(&value["pageNumbers"]),
        created: text("created").unwrap_or_default(),
        ..ExportOptions::default()
    };
    options.variables = value["variables"].as_object().map(|variables| {
        variables.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned())).collect()
    });
    if let Some(images) = value["images"].as_object() {
        for (src, v) in images.iter().filter(|(_, v)| !v.is_null()) {
            options.images.insert(src.clone(), image(v)?);
        }
    }
    Ok(options)
}
