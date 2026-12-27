//! The icons of Lucide, that are in `icons/` with their licence.

use std::borrow::Cow;

use gpui::{Hsla, Svg, prelude::*, px, svg};

macro_rules! icons {
    ($($name:literal)*) => {
        &[$(($name, include_bytes!(concat!("../icons/", $name, ".svg")))),*]
    };
}

const ALL: &[(&str, &[u8])] = icons! {
    "align-center" "align-justify" "align-left" "align-right" "align-vertical-justify-center" "align-vertical-justify-end"
    "align-vertical-justify-start" "arrow-down-up" "arrow-left" "arrow-left-right" "arrow-right" "arrow-right-left"
    "audio-lines" "audio-waveform" "between-horizontal-end" "between-vertical-end" "bold" "book-a" "book-open" "bookmark"
    "bookmark-plus" "bug" "calendar" "chart-column" "check" "chevron-down" "chevron-left" "chevron-right" "chevron-up"
    "chevrons-down-up" "circle-alert" "circle-play" "clipboard" "clock" "cloud-lightning" "cloud-rain" "code" "coffee"
    "columns2" "command" "compass" "copy" "download" "droplets" "ellipsis" "eraser" "external-link" "eye" "file" "file-code"
    "file-down" "file-image" "file-output" "file-plus" "file-spreadsheet" "file-text" "files" "flame" "folder" "folder-input"
    "folder-open" "folder-plus" "ghost" "graduation-cap" "grip-horizontal" "grip-vertical" "hash" "heading1" "heading2"
    "heading3" "headphones" "highlighter" "history" "image" "image-off" "info" "italic" "key-round" "keyboard" "languages"
    "layers" "layout-grid" "layout-list" "layout-template" "link" "link2" "link2-off" "list" "list-ordered" "list-tree"
    "loader-circle" "maximize" "message-square-quote" "minimize2" "minus" "monitor" "moon" "newspaper" "palette" "panel-left"
    "notice-bad" "notice-careful" "notice-good" "notice-news" "pause" "pen" "pen-line" "pencil" "pilcrow" "pin" "pin-off" "play" "plus" "presentation" "printer" "quote" "refresh-cw"
    "replace" "replace-all" "rotate-ccw" "save" "scroll-text" "search" "settings" "settings-2" "markdown" "sigma"
    "sliders-horizontal" "snowflake" "sparkles" "spell-check" "square" "square-check-big" "sticky-note" "strikethrough"
    "subscript" "sun" "superscript" "table2" "target" "text-cursor-input" "timer" "trash2" "tree-palm" "trending-up"
    "triangle-alert" "type" "underline" "upload" "wand-sparkles" "waves" "wifi" "wifi-off" "window-close" "window-maximize" "window-minimize" "workflow" "x"
};

/// What is before their names, among the other addresses.
const PREFIX: &str = "icons/";

/// What is after them, if their lines are to be thinner.
const THIN: &str = "~";

pub fn find(address: &str) -> Option<Cow<'static, [u8]>> {
    let name = address.strip_prefix(PREFIX)?;
    let whole = name.strip_suffix(THIN);
    let (_, file) = ALL.iter().find(|(icon, _)| *icon == whole.unwrap_or(name))?;
    Some(match whole {
        Some(_) => String::from_utf8_lossy(file).replace("stroke-width=\"2\"", "stroke-width=\"1.5\"").into_bytes().into(),
        None => (*file).into(),
    })
}

/// An icon as tall as the text beside it.
pub fn icon(name: &'static str, color: Hsla) -> Svg {
    sized(name, 14., color)
}

pub fn sized(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path(name)).size(px(size)).flex_none().text_color(color)
}

/// Where an icon is.
pub fn path(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// Where it is with thinner lines, for the large ones.
pub fn thin_path(name: &str) -> String {
    format!("{PREFIX}{name}{THIN}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_icon_has_the_same_lines() {
        let read = |address: &str| String::from_utf8(find(address).unwrap().into_owned()).unwrap();
        // Those of the notices and of the window are not of Lucide, and are never thin.
        let is_ours = |name: &str| name == "markdown" || name.starts_with("notice-") || name.starts_with("window-");
        for (name, _) in ALL.iter().filter(|(name, _)| !is_ours(name)) {
            let (thick, thin) = (read(&format!("{PREFIX}{name}")), read(&thin_path(name)));
            assert_eq!(thin.replace("\"1.5\"", "\"2\""), thick);
            assert_ne!(thin, thick, "{name}");
        }
        assert!(find("icons/none").is_none());
    }
}
