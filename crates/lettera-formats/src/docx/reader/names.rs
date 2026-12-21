//! The namespaces of WordprocessingML, in their two forms: the one that everybody writes and the "Strict" one.

use crate::import::package::Element;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ns {
    /// WordprocessingML.
    Word,
    /// DrawingML.
    Drawing,
    /// The place of a drawing in the text.
    Anchor,
    /// Office Math.
    Math,
    /// Markup compatibility.
    Compat,
    /// VML.
    Vml,
    Other,
}

const WORD: [&str; 2] = [
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    "http://purl.oclc.org/ooxml/wordprocessingml/main",
];
const RELATIONSHIPS: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://purl.oclc.org/ooxml/officeDocument/relationships",
];

pub(super) fn ns(element: Element) -> Ns {
    match element.ns() {
        uri if WORD.contains(&uri) => Ns::Word,
        "http://schemas.openxmlformats.org/drawingml/2006/main"
        | "http://purl.oclc.org/ooxml/drawingml/main" => Ns::Drawing,
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
        | "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing" => Ns::Anchor,
        "http://schemas.openxmlformats.org/officeDocument/2006/math"
        | "http://purl.oclc.org/ooxml/officeDocument/math" => Ns::Math,
        "http://schemas.openxmlformats.org/markup-compatibility/2006" => Ns::Compat,
        "urn:schemas-microsoft-com:vml" => Ns::Vml,
        _ => Ns::Other,
    }
}

/// True for the element `local` of WordprocessingML.
pub(super) fn is_word(element: Element, local: &str) -> bool {
    element.local() == local && ns(element) == Ns::Word
}

/// The first child `local` of WordprocessingML.
pub(super) fn child<'x>(element: Element<'x>, local: &str) -> Option<Element<'x>> {
    element.elements().find(|&e| is_word(e, local))
}

/// An attribute of WordprocessingML (`w:val`).
pub(super) fn attr<'x>(element: Element<'x>, local: &str) -> Option<&'x str> {
    WORD.iter().find_map(|uri| element.attr(uri, local))
}

/// The `w:val` of the child `local`.
pub(super) fn child_val<'x>(element: Element<'x>, local: &str) -> Option<&'x str> {
    attr(child(element, local)?, "val")
}

/// An attribute that refers to a relationship (`r:id`, `r:embed`).
pub(super) fn relationship<'x>(element: Element<'x>, local: &str) -> Option<&'x str> {
    RELATIONSHIPS.iter().find_map(|uri| element.attr(uri, local))
}

/// An element that is on unless it says that it is off (`ST_OnOff`).
pub(super) fn is_on(element: Element) -> bool {
    !matches!(attr(element, "val"), Some("0" | "false" | "off" | "none"))
}

/// The namespaces that a `mc:Choice` can ask for and have its content read. The others (the emoji of
/// `w16se`, ink, 3D models) have a `mc:Fallback` that the reader understands better.
const UNDERSTOOD: [&str; 12] = ["w", "r", "v", "o", "a", "pic", "wp", "wp14", "wps", "wpg", "wpc", "w14"];

/// The one branch of an `mc:AlternateContent` that is read: never both.
pub(super) fn branch(alternate: Element) -> Option<Element> {
    let choices = || alternate.elements().filter(|e| e.local() == "Choice" && ns(*e) == Ns::Compat);
    let understood = |choice: &Element| {
        choice.attr("", "Requires").unwrap_or("").split_whitespace().all(|prefix| UNDERSTOOD.contains(&prefix))
    };
    choices()
        .find(understood)
        .or_else(|| alternate.elements().find(|e| e.local() == "Fallback" && ns(*e) == Ns::Compat))
        .or_else(|| choices().next())
}
