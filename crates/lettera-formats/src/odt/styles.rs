//! The automatic styles, made on demand: one for each distinct combination of properties.

use std::collections::HashMap;
use std::hash::Hash;

use super::parts::cm;

/// Styles of one family, named `P1`, `P2`... in the order in which they are first asked for.
pub(super) struct Registry<T> {
    prefix: char,
    names: HashMap<T, usize>,
    xml: String,
}

impl<T: Hash + Eq> Registry<T> {
    pub(super) fn new(prefix: char) -> Self {
        Registry { prefix, names: HashMap::new(), xml: String::new() }
    }

    /// The name of the style for `key`; `xml` writes the definition of a new one.
    pub(super) fn name(&mut self, key: T, xml: impl FnOnce(&str, &T) -> String) -> String {
        let next = self.names.len() + 1;
        if let Some(n) = self.names.get(&key) {
            return format!("{}{n}", self.prefix);
        }
        let name = format!("{}{next}", self.prefix);
        self.xml.push_str(&xml(&name, &key));
        self.names.insert(key, next);
        name
    }

    /// The definitions, in order of name.
    pub(super) fn xml(&self) -> &str {
        &self.xml
    }
}

/// The formatting of a body paragraph.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct ParaProps {
    pub(super) parent: String,
    pub(super) align: Option<&'static str>,
    pub(super) keep_next: bool,
    pub(super) margin_left_cm: Option<f64>,
    pub(super) border: Option<String>,
    pub(super) background: Option<&'static str>,
    pub(super) break_before: bool,
}

impl ParaProps {
    pub(super) fn new(parent: &str) -> Self {
        ParaProps { parent: parent.to_owned(), ..Self::default() }
    }

    /// True if nothing but the parent style is asked for.
    pub(super) fn is_plain(&self) -> bool {
        *self == ParaProps::new(&self.parent)
    }

    /// What tells two styles apart: every property, the numbers as they print.
    pub(super) fn key(&self) -> String {
        format!("{self:?}")
    }

    pub(super) fn xml(&self, name: &str) -> String {
        let mut attrs: Vec<String> = Vec::new();
        if let Some(align) = self.align {
            attrs.push(format!("fo:text-align=\"{align}\""));
            if align == "justify" {
                attrs.push("style:justify-single-word=\"false\"".to_owned());
            }
        }
        if self.break_before {
            attrs.push("fo:break-before=\"page\"".to_owned());
        }
        if let Some(margin) = self.margin_left_cm {
            attrs.push(format!("fo:margin-left=\"{}\" fo:text-indent=\"0cm\"", cm(margin)));
        }
        if let Some(border) = &self.border {
            attrs.push(format!(
                "fo:border-left=\"{border}\" fo:border-right=\"none\" fo:border-top=\"none\" \
                 fo:border-bottom=\"none\" fo:padding-left=\"0.2cm\""
            ));
        }
        if let Some(background) = self.background {
            attrs.push(format!("fo:background-color=\"#{background}\""));
        }
        if self.keep_next {
            attrs.push("fo:keep-with-next=\"always\"".to_owned());
        }
        format!(
            "<style:style style:name=\"{name}\" style:family=\"paragraph\" style:parent-style-name=\"{}\">\
             <style:paragraph-properties {}/></style:style>",
            self.parent,
            attrs.join(" ")
        )
    }
}

/// A property of a run of text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum TextProp {
    Bold,
    Italic,
    Underline,
    Strike,
    Mono,
    Position(&'static str),
    Color(String),
    Background(String),
}

/// The formatting of a run of text. The order in which the properties are set tells styles apart, as the
/// keys of the object do in the TypeScript: bold then italic and italic then bold are two styles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct TextProps(Vec<TextProp>);

impl TextProps {
    pub(super) fn of(props: impl IntoIterator<Item = TextProp>) -> Self {
        let mut out = TextProps::default();
        props.into_iter().for_each(|p| out.set(p));
        out
    }

    /// Sets a property; one that is already there changes its value and keeps its place.
    pub(super) fn set(&mut self, prop: TextProp) {
        let same = |p: &&mut TextProp| std::mem::discriminant(*p) == std::mem::discriminant(&prop);
        match self.0.iter_mut().find(same) {
            Some(p) => *p = prop,
            None => self.0.push(prop),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn xml(&self, name: &str) -> String {
        // The attributes are written in this order, whatever the order of the properties.
        let rank = |p: &TextProp| match p {
            TextProp::Bold => 0,
            TextProp::Italic => 1,
            TextProp::Underline => 2,
            TextProp::Strike => 3,
            TextProp::Mono => 4,
            TextProp::Position(_) => 5,
            TextProp::Color(_) => 6,
            TextProp::Background(_) => 7,
        };
        let mut props: Vec<&TextProp> = self.0.iter().collect();
        props.sort_by_key(|p| rank(p));
        let attrs: Vec<String> = props
            .into_iter()
            .map(|p| match p {
                TextProp::Bold => "fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" \
                                   style:font-weight-complex=\"bold\""
                    .to_owned(),
                TextProp::Italic => "fo:font-style=\"italic\" style:font-style-asian=\"italic\" \
                                     style:font-style-complex=\"italic\""
                    .to_owned(),
                TextProp::Underline => "style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" \
                                        style:text-underline-color=\"font-color\""
                    .to_owned(),
                TextProp::Strike => {
                    "style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"".to_owned()
                }
                TextProp::Mono => "style:font-name=\"Mono\" fo:font-size=\"90%\"".to_owned(),
                TextProp::Position(position) => format!("style:text-position=\"{position} 58%\""),
                TextProp::Color(color) => format!("fo:color=\"#{color}\""),
                TextProp::Background(color) => format!("fo:background-color=\"#{color}\""),
            })
            .collect();
        format!(
            "<style:style style:name=\"{name}\" style:family=\"text\"><style:text-properties {}/></style:style>",
            attrs.join(" ")
        )
    }
}
