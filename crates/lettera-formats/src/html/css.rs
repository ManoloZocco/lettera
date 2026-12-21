//! `element.style`, for the few properties that the editor reads: `color`, `background-color`,
//! `font-weight`, `font-style`, `text-decoration`, `vertical-align`, `white-space`, `text-align` and
//! the custom properties (`--*`). A `style` attribute is read by the rules of CSS (the names in any
//! case, the last valid declaration wins unless an earlier one is `!important`, the shorthands set
//! their longhands), and the values are written as WebKit writes them wherever the editor compares
//! or keeps them. The other properties are dropped: nothing reads them.
//!
//! Known differences from WebKit: escapes in names and values (`re\64`) are not decoded, and the
//! colors of the last group in `color.rs` are kept as they are written.

use lettera_model::js_number;

use super::color::parse_color;

/// The declarations of a `style` attribute, one per property.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Style {
    declarations: Vec<Declaration>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Declaration {
    name: String,
    value: String,
    important: bool,
}

/// The longhands that `all` resets. `text-decoration` stands for the shorthand being there, next to
/// its line; `white-space` is kept as the two longhands it sets.
const PROPERTIES: &[&str] = &[
    "color",
    "background-color",
    "font-weight",
    "font-style",
    "text-decoration",
    "text-decoration-line",
    "vertical-align",
    "white-space-collapse",
    "text-wrap-mode",
    "text-align",
];

impl Style {
    pub(crate) fn parse(text: &str) -> Style {
        let mut style = Style::default();
        for Declaration { name, value, important } in declarations(text) {
            if name.starts_with("--") {
                style.set(&name, &value, important);
                continue;
            }
            // The longhands that the declaration sets, if it is valid.
            for (longhand, value) in longhands(&name.to_ascii_lowercase(), &value).unwrap_or_default() {
                style.set(longhand, &value, important);
            }
        }
        style
    }

    fn set(&mut self, name: &str, value: &str, important: bool) {
        match self.declarations.iter_mut().find(|d| d.name == name) {
            Some(d) if d.important && !important => {}
            Some(d) => {
                d.value = value.to_owned();
                d.important = important;
            }
            None => self.declarations.push(Declaration { name: name.to_owned(), value: value.to_owned(), important }),
        }
    }

    fn declared(&self, name: &str) -> Option<&str> {
        self.declarations.iter().find(|d| d.name == name).map(|d| d.value.as_str())
    }

    /// `style.getPropertyValue(name)`: the empty string if the property is not there.
    pub(crate) fn get(&self, name: &str) -> String {
        match name {
            "white-space" => self.shorthand("white-space-collapse", "text-wrap-mode", white_space_of),
            "text-decoration" => self.shorthand("text-decoration", "text-decoration-line", |_, line| line.to_owned()),
            _ => self.declared(name).map(str::to_owned),
        }
        .unwrap_or_default()
    }

    /// The value of a shorthand from its two longhands, if both are there. A value that stands for the
    /// whole shorthand (a global keyword, one with variables) must be the same in both.
    fn shorthand(&self, a: &str, b: &str, join: fn(&str, &str) -> String) -> Option<String> {
        let (a, b) = (self.declared(a)?, self.declared(b)?);
        let whole = |v: &str| v.is_empty() || is_global_keyword(v) || has_variables(v);
        if whole(a) || whole(b) {
            (a == b).then(|| a.to_owned())
        } else {
            Some(join(a, b))
        }
    }
}

/// The `white-space` that the two longhands make.
fn white_space_of(collapse: &str, wrap: &str) -> String {
    match (collapse, wrap) {
        ("collapse", "wrap") => "normal",
        ("collapse", "nowrap") => "nowrap",
        ("preserve", "wrap") => "pre-wrap",
        ("preserve", "nowrap") => "pre",
        ("preserve-breaks", "wrap") => "pre-line",
        ("break-spaces", "wrap") => "break-spaces",
        _ => return format!("{collapse} {wrap}"),
    }
    .to_owned()
}

/// The text of a `style` attribute after `element.style.whiteSpace = "pre-wrap"`: the declarations of
/// the property go and the new one comes last. The others stay as they are written.
pub(crate) fn with_pre_wrap(text: &str) -> String {
    const REPLACED: &[&str] = &["white-space", "white-space-collapse", "text-wrap", "text-wrap-mode"];
    let mut out = String::new();
    for Declaration { name, value, important } in declarations(text) {
        if !REPLACED.contains(&name.to_ascii_lowercase().as_str()) {
            let priority = if important { " !important" } else { "" };
            out.push_str(&format!("{name}: {value}{priority}; "));
        }
    }
    out + "white-space: pre-wrap;"
}

// ---------------------------------------------------------------------------------------------
// The text of a declaration list.

/// The declarations of the text, in order. As in CSS, a `;` inside a string or brackets does not end
/// a declaration, those left open are closed at the end, and a comment separates like a space.
fn declarations(text: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut closers: Vec<char> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut previous = '\0';
                for n in chars.by_ref() {
                    if previous == '*' && n == '/' {
                        break;
                    }
                    previous = n;
                }
                current.push(' ');
            }
            '"' | '\'' => {
                current.push(c);
                while let Some(n) = chars.next().filter(|n| *n != c) {
                    current.push(n);
                    if n == '\\' {
                        current.extend(chars.next());
                    }
                }
                current.push(c);
            }
            ';' if closers.is_empty() => out.extend(declaration(&std::mem::take(&mut current))),
            _ => {
                match c {
                    '(' => closers.push(')'),
                    '[' => closers.push(']'),
                    '{' => closers.push('}'),
                    _ if closers.last() == Some(&c) => {
                        closers.pop();
                    }
                    _ => {}
                }
                current.push(c);
            }
        }
    }
    current.extend(closers.iter().rev());
    out.extend(declaration(&current));
    out
}

fn declaration(text: &str) -> Option<Declaration> {
    let (name, value) = text.split_once(':')?;
    let name = name.trim_matches(is_css_space);
    if name.is_empty() || !name.chars().all(is_name_char) {
        return None;
    }
    let mut value = value.trim_matches(is_css_space);
    let mut important = false;
    if let Some((before, after)) = value.rsplit_once('!') {
        if after.trim_matches(is_css_space).eq_ignore_ascii_case("important") {
            important = true;
            value = before.trim_matches(is_css_space);
        }
    }
    Some(Declaration { name: name.to_owned(), value: value.to_owned(), important })
}

pub(super) fn is_css_space(c: char) -> bool {
    c.is_ascii_whitespace()
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii()
}

/// The parts of a value: split at white space, with `/` and `,` as parts of their own, all outside
/// brackets and strings.
fn parts(v: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (i, c) in v.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 && (is_css_space(c) || matches!(c, '/' | ',')) => {
                out.push(&v[start..i]);
                start = i + c.len_utf8();
                if !is_css_space(c) {
                    out.push(&v[i..start]);
                }
            }
            _ => {}
        }
    }
    out.push(&v[start..]);
    out.retain(|p| !p.is_empty());
    out
}

// ---------------------------------------------------------------------------------------------
// Values.

pub(super) fn is_global_keyword(lower: &str) -> bool {
    matches!(lower, "initial" | "inherit" | "unset" | "revert" | "revert-layer")
}

/// True if the value is not known until the page is laid out.
fn has_variables(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("var(") || lower.contains("env(")
}

/// The longhands that a declaration sets, with their values; `None` if the value is not valid (or the
/// property is one that nobody reads).
fn longhands(name: &str, value: &str) -> Option<Vec<(&'static str, String)>> {
    let names: &[&'static str] = match name {
        "all" => PROPERTIES,
        "background" => &["background-color"],
        "font" => &["font-weight", "font-style"],
        "text-decoration" | "-webkit-text-decoration" => &["text-decoration", "text-decoration-line"],
        "white-space" => &["white-space-collapse", "text-wrap-mode"],
        "text-wrap" => &["text-wrap-mode"],
        _ => std::slice::from_ref(PROPERTIES.iter().find(|p| **p == name)?),
    };
    let same = |v: &str| Some(names.iter().map(|n| (*n, v.to_owned())).collect());
    let lower = value.to_ascii_lowercase();
    if is_global_keyword(&lower) {
        return same(&lower);
    }
    if has_variables(&lower) {
        // The longhands of these shorthands read as empty.
        return same(if matches!(name, "all" | "font" | "background") { "" } else { value });
    }
    if lower.is_empty() {
        // WebKit takes these two without a value as their initial one.
        return match name {
            "white-space" => longhands(name, "normal"),
            "text-wrap" => longhands(name, "wrap"),
            _ => None,
        };
    }
    let parts = parts(&lower);
    let one = match parts.as_slice() {
        [one] => Some(*one),
        _ => None,
    };
    let values = match name {
        "color" | "background-color" => vec![parse_color(&lower)?],
        "background" => vec![background_color(&parts)?],
        "font-weight" => vec![font_weight(one?)?],
        "font-style" => vec![font_style(&parts)?],
        "font" => font(&parts)?.into(),
        "text-decoration" | "-webkit-text-decoration" | "text-decoration-line" => {
            let line = decoration_line(&parts, name == "text-decoration-line")?;
            vec![line; names.len()]
        }
        "vertical-align" => vec![vertical_align(one?)?],
        "white-space" => white_space(&parts)?.map(str::to_owned).into(),
        "white-space-collapse" => vec![one.filter(|v| COLLAPSE.contains(v))?.to_owned()],
        "text-wrap-mode" => vec![one.filter(|v| WRAP.contains(v))?.to_owned()],
        "text-wrap" => vec![match one? {
            "nowrap" => "nowrap",
            "wrap" | "auto" | "balance" | "stable" | "pretty" => "wrap",
            _ => return None,
        }
        .to_owned()],
        "text-align" => vec![one.filter(|v| ALIGN.contains(v))?.to_owned()],
        // `all` takes only the global keywords.
        _ => return None,
    };
    Some(names.iter().copied().zip(values).collect())
}

const COLLAPSE: &[&str] = &["collapse", "preserve", "preserve-breaks", "break-spaces"];
const WRAP: &[&str] = &["wrap", "nowrap"];
const ALIGN: &[&str] = &[
    "start", "end", "left", "right", "center", "justify", "match-parent", "-webkit-left", "-webkit-right",
    "-webkit-center", "-webkit-match-parent", "-webkit-auto",
];

/// The two longhands of `white-space`.
fn white_space<'a>(parts: &[&'a str]) -> Option<[&'a str; 2]> {
    Some(match parts {
        ["normal"] => ["collapse", "wrap"],
        ["pre"] => ["preserve", "nowrap"],
        ["pre-wrap"] => ["preserve", "wrap"],
        ["pre-line"] => ["preserve-breaks", "wrap"],
        [a] if COLLAPSE.contains(a) => [*a, "wrap"],
        [a] if WRAP.contains(a) => ["collapse", *a],
        [a, b] if COLLAPSE.contains(a) && WRAP.contains(b) => [*a, *b],
        [a, b] if WRAP.contains(a) && COLLAPSE.contains(b) => [*b, *a],
        _ => return None,
    })
}

/// A CSS number at the start of `s`: its value and the rest. `1e3` is an exponent, `1em` a unit.
pub(super) fn number_prefix(s: &str) -> Option<(f64, &str)> {
    let b = s.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let sign = |i: usize| i + usize::from(matches!(b.get(i), Some(b'+' | b'-')));
    let start = sign(0);
    let mut end = digits(start);
    if b.get(end) == Some(&b'.') && digits(end + 1) > end + 1 {
        end = digits(end + 1);
    }
    if end == start {
        return None;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let exponent = sign(end + 1);
        if digits(exponent) > exponent {
            end = digits(exponent);
        }
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

/// `calc()` and the like: taken as valid, without working out the value.
fn is_math(part: &str) -> bool {
    ["calc(", "min(", "max(", "clamp("].iter().any(|f| part.starts_with(f)) && part.ends_with(')')
}

const LENGTH_UNITS: &[&str] = &[
    "px", "em", "rem", "ex", "rex", "ch", "rch", "cap", "rcap", "ic", "ric", "lh", "rlh", "vw", "vh", "vi", "vb",
    "vmin", "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw",
    "dvh", "dvi", "dvb", "dvmin", "dvmax", "cm", "mm", "q", "in", "pt", "pc", "%",
];

/// True for a length or a percentage of at least `min`.
fn is_length(part: &str, min: f64) -> bool {
    is_math(part)
        || number_prefix(part)
            .is_some_and(|(n, unit)| n >= min && (LENGTH_UNITS.contains(&unit) || (unit.is_empty() && n == 0.0)))
}

fn font_weight(part: &str) -> Option<String> {
    if matches!(part, "normal" | "bold" | "bolder" | "lighter") || is_math(part) {
        return Some(part.to_owned());
    }
    let (n, rest) = number_prefix(part)?;
    (rest.is_empty() && (1.0..=1000.0).contains(&n)).then(|| js_number(n))
}

fn font_style(parts: &[&str]) -> Option<String> {
    match parts {
        [one @ ("normal" | "italic" | "oblique")] => Some((*one).to_owned()),
        ["oblique", angle] => {
            let degrees = degrees(angle)?;
            match degrees {
                _ if degrees == 0.0 => Some("normal".to_owned()),
                _ if (-90.0..=90.0).contains(&degrees) => Some(format!("oblique {angle}")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// An angle, in degrees.
pub(super) fn degrees(part: &str) -> Option<f64> {
    let (n, unit) = number_prefix(part)?;
    Some(match unit {
        "deg" => n,
        "grad" => n * 0.9,
        "rad" => n.to_degrees(),
        "turn" => n * 360.0,
        _ => return None,
    })
}

fn vertical_align(part: &str) -> Option<String> {
    const KEYWORDS: &[&str] = &[
        "baseline", "sub", "super", "text-top", "text-bottom", "middle", "top", "bottom", "-webkit-baseline-middle",
    ];
    (KEYWORDS.contains(&part) || is_length(part, f64::NEG_INFINITY)).then(|| part.to_owned())
}

/// The lines of a `text-decoration`, which may also have a style, a color and a thickness, one each.
fn decoration_line(parts: &[&str], only_line: bool) -> Option<String> {
    const LINES: &[&str] = &["underline", "overline", "line-through", "blink"];
    let mut lines: Vec<&str> = Vec::new();
    let mut others = [false; 3];
    for part in parts {
        let other = match *part {
            "none" | "underline" | "overline" | "line-through" | "blink" => {
                if lines.contains(part) || lines.contains(&"none") || (*part == "none" && !lines.is_empty()) {
                    return None;
                }
                lines.push(part);
                continue;
            }
            _ if only_line => return None,
            "solid" | "double" | "dotted" | "dashed" | "wavy" => 0,
            "auto" | "from-font" => 1,
            p if is_length(p, f64::NEG_INFINITY) => 1,
            p => {
                parse_color(p)?;
                2
            }
        };
        if std::mem::replace(&mut others[other], true) {
            return None;
        }
    }
    let written: Vec<&str> = LINES.iter().copied().filter(|l| lines.contains(l)).collect();
    Some(if written.is_empty() { "none".to_owned() } else { written.join(" ") })
}

/// The weight and the style that a `font` sets.
fn font(parts: &[&str]) -> Option<[String; 2]> {
    const STRETCH: &[&str] = &[
        "ultra-condensed", "extra-condensed", "condensed", "semi-condensed", "semi-expanded", "expanded",
        "extra-expanded", "ultra-expanded",
    ];
    const SIZES: &[&str] = &[
        "xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "smaller", "larger",
    ];
    if let ["caption" | "icon" | "menu" | "message-box" | "small-caption" | "status-bar"] = parts {
        // The fonts of the system: their weight and style are not known here.
        return Some([String::new(), String::new()]);
    }
    let (mut weight, mut style) = (None, None);
    let (mut caps, mut stretch, mut normals) = (false, false, 0);
    let mut rest = parts;
    // At most one of each before the size; `normal` stands for any of them.
    loop {
        let (&first, after) = rest.split_first()?;
        rest = after;
        match first {
            "normal" => normals += 1,
            "small-caps" if !caps => caps = true,
            p if STRETCH.contains(&p) && !stretch => stretch = true,
            "italic" | "oblique" if style.is_none() => {
                let angle = after.first().filter(|a| first == "oblique" && degrees(a).is_some());
                let taken: Vec<&str> = std::iter::once(first).chain(angle.copied()).collect();
                style = Some(font_style(&taken)?);
                rest = &after[taken.len() - 1..];
            }
            p if is_length(p, 0.0) || SIZES.contains(&p) => break,
            p if weight.is_none() => weight = Some(font_weight(p)?),
            _ => return None,
        }
        if usize::from(caps) + usize::from(stretch) + usize::from(style.is_some()) + usize::from(weight.is_some()) + normals > 4 {
            return None;
        }
    }
    if let ["/", height, after @ ..] = rest {
        let number = number_prefix(height).is_some_and(|(n, unit)| n >= 0.0 && unit.is_empty());
        if !(number || *height == "normal" || is_length(height, 0.0)) {
            return None;
        }
        rest = after;
    }
    // The families: strings, or names of one or more words.
    let is_word = |p: &&str| p.chars().all(is_name_char) && !p.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit());
    let families_ok = rest.split(|p| *p == ",").all(|family| match family {
        [one] => one.starts_with(['"', '\'']) || (is_word(one) && !is_global_keyword(one)),
        words => !words.is_empty() && words.iter().all(is_word),
    });
    let or_normal = |v: Option<String>| v.unwrap_or_else(|| "normal".to_owned());
    families_ok.then(|| [or_normal(weight), or_normal(style)])
}

/// The color that a `background` sets: the one in its last layer, or `transparent`.
fn background_color(parts: &[&str]) -> Option<String> {
    let layers: Vec<&[&str]> = parts.split(|p| *p == ",").collect();
    let mut color = None;
    for (i, layer) in layers.iter().enumerate() {
        if layer.is_empty() || color.is_some() {
            return None;
        }
        // How many of each: image, attachment, box, repeat, position.
        let mut seen = [0usize; 5];
        let mut rest = *layer;
        while let Some((&part, after)) = rest.split_first() {
            rest = after;
            let (kind, most) = match part {
                "none" => (0, 1),
                p if is_image(p) => (0, 1),
                "scroll" | "fixed" | "local" => (1, 1),
                "border-box" | "padding-box" | "content-box" | "text" => (2, 2),
                "repeat-x" | "repeat-y" => (3, 1),
                "repeat" | "no-repeat" | "round" | "space" => (3, 2),
                "left" | "right" | "top" | "bottom" | "center" => (4, 4),
                p if is_length(p, f64::NEG_INFINITY) => (4, 4),
                "/" if seen[4] > 0 => {
                    let size = |p: &&&str| **p == "auto" || is_length(p, 0.0);
                    let taken = match after {
                        ["cover" | "contain", ..] => 1,
                        _ => after.iter().take(2).take_while(size).count(),
                    };
                    if taken == 0 {
                        return None;
                    }
                    rest = &after[taken..];
                    continue;
                }
                p => {
                    if color.is_some() || i + 1 < layers.len() {
                        return None;
                    }
                    color = Some(parse_color(p)?);
                    continue;
                }
            };
            seen[kind] += 1;
            if seen[kind] > most {
                return None;
            }
        }
    }
    Some(color.unwrap_or_else(|| "transparent".to_owned()))
}

fn is_image(part: &str) -> bool {
    part.split_once('(').is_some_and(|(function, _)| {
        matches!(function, "url" | "image-set" | "-webkit-image-set" | "cross-fade" | "-webkit-cross-fade")
            || function.ends_with("-gradient")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(text: &str, name: &str) -> String {
        Style::parse(text).get(name)
    }

    #[test]
    fn the_last_valid_declaration_wins_unless_one_is_important() {
        assert_eq!(get("color: red; color: blue", "color"), "blue");
        assert_eq!(get("color: red; color: bogus", "color"), "red");
        assert_eq!(get("color: red !important; color: blue", "color"), "red");
        assert_eq!(get("color: red !important; color: blue ! IMPORTANT", "color"), "blue");
        assert_eq!(get("--Table-x:  a  b ", "--Table-x"), "a  b");
        assert_eq!(get("--Table-x: a", "--table-x"), "");
    }

    #[test]
    fn names_are_read_in_any_case() {
        assert_eq!(get("COLOR: red", "color"), "red");
        assert_eq!(get("FONT-WEIGHT: Bold", "font-weight"), "bold");
    }

    #[test]
    fn a_font_sets_the_weight_and_the_style() {
        for (font, weight, style) in [
            ("bold 12px Arial", "bold", "normal"),
            ("italic 1em/2 \"A b\", serif", "normal", "italic"),
            ("condensed 700 80% A B", "700", "normal"),
            ("oblique 10deg 12px X", "normal", "oblique 10deg"),
            ("12px bold X", "normal", "normal"),
            ("inherit", "inherit", "inherit"),
            ("caption", "", ""),
            ("bold 12px", "", ""),
            ("bold bold 12px X", "", ""),
            ("bold 12px X, 3", "", ""),
            ("bold 12px \"X\" serif", "", ""),
            ("600 12 X", "", ""),
            ("normal normal normal normal normal 12px X", "", ""),
        ] {
            let style_attribute = format!("font: {font}");
            assert_eq!(get(&style_attribute, "font-weight"), weight, "{font}");
            assert_eq!(get(&style_attribute, "font-style"), style, "{font}");
        }
        assert_eq!(get("font: bold 12px X; font-weight: 400", "font-weight"), "400");
        assert_eq!(get("font-weight: bold; font: 12px X", "font-weight"), "normal");
        assert_eq!(get("font-weight: bold; font: var(--x)", "font-weight"), "");
        assert_eq!(get("font-weight: bold; all: var(--x)", "font-weight"), "");
    }

    #[test]
    fn a_background_sets_the_color() {
        for (background, color) in [
            ("url(a.png) no-repeat top left / cover red", "red"),
            ("url(a.png), red", "red"),
            ("none", "transparent"),
            ("0 0", "transparent"),
            ("red, url(a.png)", ""),
            ("red blue", ""),
            ("bold", ""),
            ("/ cover", ""),
        ] {
            assert_eq!(get(&format!("background: {background}"), "background-color"), color, "{background}");
        }
        assert_eq!(get("background: red; background-color: yellow", "background-color"), "yellow");
        assert_eq!(get("background-color: yellow; background: none", "background-color"), "transparent");
    }

    #[test]
    fn a_decoration_reads_as_its_lines() {
        assert_eq!(get("text-decoration: red wavy line-through underline", "text-decoration"), "underline line-through");
        assert_eq!(get("text-decoration: underline none", "text-decoration"), "");
        assert_eq!(get("text-decoration: underline; text-decoration-line: none", "text-decoration"), "none");
        assert_eq!(get("text-decoration-line: underline", "text-decoration"), "");
        assert_eq!(get("text-decoration: underline; text-decoration: ", "text-decoration"), "underline");
        assert_eq!(get("text-decoration: var(--x)", "text-decoration"), "var(--x)");
        assert_eq!(get("text-decoration: var(--x); text-decoration-line: underline", "text-decoration"), "");
        assert_eq!(get("all: var(--x); text-decoration-line: underline", "text-decoration"), "");
        assert_eq!(get("all: unset", "text-decoration"), "unset");
        assert_eq!(get("all: unset; text-decoration-line: underline", "text-decoration"), "");
    }

    #[test]
    fn white_space_is_made_of_two_longhands() {
        assert_eq!(get("white-space: PRE", "white-space"), "pre");
        assert_eq!(get("white-space: pre; text-wrap: wrap", "white-space"), "pre-wrap");
        assert_eq!(get("white-space: nowrap preserve", "white-space"), "pre");
        assert_eq!(get("white-space: nowrap preserve-breaks", "white-space"), "preserve-breaks nowrap");
        assert_eq!(get("white-space-collapse: preserve", "white-space"), "");
        assert_eq!(get("white-space: pre; white-space: ", "white-space"), "normal");
        for text in [
            "",
            "color: red",
            "white-space: normal",
            "white-space: normal !important",
            "white-space: normal !important; color: (",
            "white-space: normal !important; color: '",
            "white-space-collapse: collapse !important; color: red /*",
        ] {
            assert_eq!(get(&with_pre_wrap(text), "white-space"), "pre-wrap", "{text}");
        }
    }

    #[test]
    fn declarations_are_split_as_css_does() {
        for (text, color) in [
            ("color:red;;;", "red"),
            ("color:red}", ""),
            ("color:red;}color:blue", "red"),
            ("@media x{a:b};color:red", "red"),
            ("color:red;color:(blue;color:green", "red"),
            ("color:red;\"color:blue", "red"),
            ("col/**/or:red", ""),
            ("/**/color/**/:/**/red/**/", "red"),
            ("color:rgb(1 2 3/4", "rgb(1, 2, 3)"),
            ("color:red !important !important", ""),
            ("color::red;background:red", ""),
        ] {
            assert_eq!(get(text, "color"), color, "{text}");
        }
    }
}
