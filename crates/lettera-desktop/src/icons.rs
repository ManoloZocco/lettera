//! The icons of Lucide, that are in `icons/` with their licence.

use gpui::{Hsla, Svg, prelude::*, px, svg};

macro_rules! icons {
    ($($name:literal)*) => {
        &[$(($name, include_bytes!(concat!("../icons/", $name, ".svg")))),*]
    };
}

const ALL: &[(&str, &[u8])] = icons! {
    "align-center" "align-justify" "align-left" "align-right" "bold" "book-a" "chevron-down" "code" "eraser" "highlighter"
    "italic" "link" "pilcrow" "strikethrough" "subscript" "superscript" "underline"
};

/// What is before their names, among the other addresses.
const PREFIX: &str = "icons/";

pub fn find(address: &str) -> Option<&'static [u8]> {
    let name = address.strip_prefix(PREFIX)?;
    ALL.iter().find(|(icon, _)| *icon == name).map(|(_, file)| *file)
}

/// An icon as tall as the text beside it.
pub fn icon(name: &'static str, color: Hsla) -> Svg {
    svg().path(format!("{PREFIX}{name}")).size(px(14.)).flex_none().text_color(color)
}
