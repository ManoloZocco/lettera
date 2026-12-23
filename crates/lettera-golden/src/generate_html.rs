//! Raw-HTML generators for the HTML-to-document oracle (`bin/oracle_html.rs`). The same seed
//! gives the same documents.
//!
//! - [`from_soup`]: a sequence of random markers (opening and closing tags, text, comments,
//!   entities) from a vocabulary of allowed, forbidden, void, raw-text and foreign tags: badly
//!   nested tags, tables without `tbody`, a trailing `<br>`, attributes that are not allowed;
//! - [`from_tree`]: a mostly well-formed tree (as `marked` or a converter writes it), with the
//!   same spices in small doses;
//! - [`from_deep`]: a few hundred nested elements, around the depth where WebKit stops nesting;
//! - [`SPECIAL`]: hand-written cases, one for each corner;
//! - [`styled`]: a document with a `style` attribute on every element whose style the editor reads.
//!
//! They do not cover: lone surrogates (a `&str` cannot hold them); very long documents (the golden
//! novel and `measure_html` cover those); the NUL character (WebKit reads `<` before one as a tag, and
//! no text file has it); `name="body"`: in WebKit such an `<img>` takes the place of `document.body`, and
//! the app loses the document if it starts with white space, a defect that the Rust side does not copy.

use crate::generate_md::Rng;

const TAGS_ALLOWED: &[&str] = &[
    "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "p", "a", "ul", "ol", "nl", "li", "b", "i", "strong", "em",
    "strike", "code", "hr", "br", "div", "pre", "span", "mark", "sup", "sub", "u", "s", "del", "input", "label",
    "table", "thead", "caption", "tbody", "tr", "th", "td", "colgroup", "col", "img", "figure", "figcaption",
];

const TAGS_ODD: &[&str] = &[
    "script", "style", "iframe", "object", "embed", "form", "textarea", "title", "select", "option", "button", "svg",
    "math", "template", "noscript", "noembed", "noframes", "xmp", "plaintext", "listing", "frameset", "frame", "head",
    "html", "body", "base", "meta", "link", "font", "center", "dd", "dt", "dl", "details", "summary", "video", "audio",
    "canvas", "section", "article", "custom-el", "my-tag", "foreignObject", "annotation-xml", "mi", "mtext", "desc",
    "image", "a:b", "x", "tfoot", "address", "nobr", "rb", "ruby", "wbr", "param", "source", "track", "keygen", "bgsound",
    "basefont", "area", "map", "marquee", "isindex", "menu", "dialog", "fieldset", "legend", "optgroup", "datalist",
    "output", "progress", "meter", "slot", "picture", "selectedcontent", "hgroup", "main", "nav", "aside", "footer",
];

const TAGS_FOREIGN: &[&str] = &["svg", "math", "mi", "mo", "mn", "ms", "mtext", "annotation-xml", "foreignObject", "desc", "title", "path", "g", "style", "script", "a", "image", "use", "circle"];

const ATTRIBUTES: &[&str] = &[
    "href=\"http://a.b/c\"", "href=\"https://a.b\"", "href=\"mailto:a@b.cc\"", "href=\"javascript:alert(1)\"",
    "href=\" javascript:alert(1)\"", "href=\"java\tscript:x\"", "href=\"JaVaScRiPt:x\"", "href=\"data:text/html,x\"",
    "href=\"vbscript:x\"", "href=\"#a\"", "href=\"/a/b\"", "href=\"a.html\"", "href=\"tel:123\"", "href=\"foo:bar\"",
    "href=\"\"", "href", "href=\"&#106;avascript:x\"", "href=\"\u{1}javascript:x\"", "href=\"\u{a0}javascript:x\"",
    "href=\"ftp://a.b\"", "href=\"//a.b/c\"", "href=\"?x\"", "href=\"1:2\"", "href=\"a b\"", "href=\"+x:y\"", "href=\"a+b:c\"",
    "src=\"a.png\"", "src=\"http://a.b/c.png\"", "src=\"data:image/png;base64,AAAA\"", "src=\"data:text/html,x\"",
    "src=\"javascript:x\"", "src=\"localfile://localhost/a\"", "src=\"\"", "src", "src='a.png'", "src=a.png", "src=\"a\" src=\"b\"",
    "alt=\"a\"", "alt=\"\"", "alt", "title=\"t\"", "title='t \"q\"'", "class=\"c d\"", "class=\"lettera-link\"", "id=\"x\"",
    "id=\"cookie\"", "id=\"body\"", "name=\"x\"", "name=\"cookie\"", "name=\"forms\"", "name=\"length\"",
    "name=\"constructor\"", "name=\"toString\"", "name=\"nodeName\"", "name=\"submit\"", "name=\"__proto__\"", "name=\"children\"",
    "name=\"\"", "name", "target=\"_blank\"", "type=\"checkbox\"", "type=\"text\"", "checked", "checked=\"\"", "checked=\"checked\"",
    "disabled", "value=\"x\"", "data-type=\"taskItem\"", "data-type=\"taskList\"", "data-type=\"math-block\"", "data-type=\"math-inline\"",
    "data-type=\"callout\"", "data-type=\"mermaid-diagram\"", "data-type=\"variable\"", "data-type=\"layout-row\"",
    "data-type=\"layout-column\"", "data-callout-type=\"warning\"", "data-footnote-ref", "data-footnote-ref=\"\"", "data-footnote-id=\"1\"",
    "data-footnote-content", "data-checked=\"true\"", "data-checked", "data-checked=\"false\"", "data-width=\"50\"", "data-width=\"abc\"",
    "data-width=\"0\"", "data-width=\"1e3\"", "data-width=\"50%\"", "data-width-preset=\"half\"", "data-caption=\"c\"", "data-relative-src=\"a/b.png\"",
    "data-placeholder=\"true\"", "data-ph-width=\"10\"", "data-ph-height=\"20\"", "data-key=\"k\"", "data-color=\"#ff0\"", "data-language=\"js\"",
    "data-text-align=\"center\"", "data-border-style=\"none\"", "data-x=\"1\"", "data-=\"1\"", "data-é=\"1\"", "data-a.b=\"1\"", "data-A=\"1\"",
    "data-a_b=\"1\"", "data-a:b=\"1\"", "aria-label=\"x\"", "aria-=\"x\"", "aria-hidden", "ARIA-X=\"1\"",
    "start=\"3\"", "start=\"0\"", "start=\"-1\"", "start=\"x\"", "start=\"2.5\"", "start=\"\"", "start", "type=\"a\"", "type=\"I\"", "type=\"1\"",
    "colspan=\"2\"", "colspan=\"x\"", "colspan=\"0\"", "rowspan=\"3\"", "colspan=\" 2 \"", "colwidth=\"100\"", "colwidth=\"100,200\"", "colwidth=\"a\"",
    "width=\"100\"", "align=\"center\"", "align=\"right\"", "align=\"CENTER\"", "valign=\"top\"", "bgcolor=\"red\"", "height=\"10\"", "border=\"1\"",
    "onclick=\"alert(1)\"", "onerror=\"x\"", "onload=\"x\"", "ONCLICK=\"x\"", "onmouseover=x", "formaction=\"x\"", "is=\"x\"", "srcdoc=\"x\"",
    "xlink:href=\"x\"", "xmlns=\"http://www.w3.org/1999/xhtml\"", "for=\"x\"", "patchsrc=\"x\"", "attributename=\"href\"", "content=\"x\"",
    "contenteditable", "tabindex=\"1\"", "lang=\"it\"", "dir=\"rtl\"", "hidden", "role=\"x\"", "rel=\"noopener\"", "download", "style=\"x\"",
    "title=\"a<b\"", "title=\"a>b\"", "title=\"</style>\"", "title=\"</script>\"", "title=\"--!>\"", "title=\"]>\"", "title=\"-->\"", "title=\"</noscript>\"",
    "alt=\"</textarea>\"", "alt=\"a&amp;b\"", "alt=\"a&b\"", "alt=\"&lt;b&gt;\"", "alt=\"&quot;\"", "alt=\"\u{a0}\"", "alt=\"a\r\nb\"", "alt=\"a\nb\"",
    "alt=\"  a  \"", "alt=\"\ta\t\"", "title=\"\u{feff}a\u{feff}\"", "title=\"\u{2028}a\"", "alt=\"/>\"", "alt=\"{{x}}\"", "alt=\"${x}\"", "alt=\"<%x%>\"",
    "style=\"color: red\"", "style=\"font-weight:bold\"", "style=\"white-space: pre-wrap\"", "style=\"text-align:center\"", "style=\"color:#F00;background-color:#abc\"",
    "style=\"font-style: italic; text-decoration: underline\"", "style=\"vertical-align: super\"", "style=\"text-decoration: line-through\"",
    "style=\"--table-padding: 12px; --table-align: center\"", "style=\"background-color: yellow\"", "style=\"font-weight: 700\"", "style=\"font-weight: 400\"",
    "style=\"expression(alert(1))\"", "style=\"background:url(javascript:x)\"", "style=\"\"", "style", "style=\"color\"", "style=\"x:y\"",
    "style=\"font-size: 12pt; font-family: Arial\"", "style='font-family: \"A B\"'", "style=\"margin: 0 auto\"", "style=\"width: 50%\"",
];

const TEXTS: &[&str] = &[
    "a", "b", "casa", "Giulia", "è", "x", "uno due", " ", "  ", "\n", "\t", "a\tb", "\ta", "a\t", "\n\n", "a\nb", "a\r\nb", "a\rb",
    "\u{a0}", "a\u{a0}b", "&amp;", "&lt;", "&gt;", "&quot;", "&nbsp;", "&copy;", "&#9;", "&#x9;", "&Tab;", "&#0009;", "&#x09;", "&NewLine;",
    "&#10;", "&unknown;", "&amp", "&", "<", ">", "a < b", "a > b", "a <b", "<3", "&#0;", "&#x110000;", "&#xD800;", "&#128512;", "&#x80;", "&#150;",
    "😀", "日本語", "{{x}}", "${x}", "<%x%>", "{{", "}}", "javascript:alert(1)", "<script>", "</script>", "<!--", "-->", "--!>", "]]>", "<![CDATA[x]]>",
    "\u{1}", "\u{feff}", "\u{2028}", "\u{85}", "\u{b}", "\u{c}", "-", "--", "<>", "</>", "<?", "<!", "</", "<a", "&#", "&#x", "&#xzz;",
    "\u{200b}", "\u{200d}", "e\u{301}", "ß", "İ", "ǅ",
];

const COMMENTS: &[&str] = &[
    "<!-- c -->", "<!---->", "<!-->", "<!--->", "<!-- -- -->", "<!-- --!> x -->", "<!--<b>-->", "<!-- <b> -->", "<!-- </p> -->", "<!--[if IE]>x<![endif]-->",
    "<!-- img:{\"width\":50} -->", "<!--x", "<!-- a--", "<!-- a-->b", "<!--\n-->", "<!-- ]> -->", "<!-- <!- -->", "<!-- - -->", "<!-- a <!-- b -->",
    "<?php x ?>", "<?xml version=\"1.0\"?>", "<![CDATA[x]]>", "<!DOCTYPE html>", "<!doctype html><p>", "<!ELEMENT x>", "<!x>", "</ x>", "</>", "<!-- --> <!-- -->",
];

fn attributes(r: &mut Rng) -> String {
    let mut s = String::new();
    let count = match r.up_to(10) {
        0..=3 => 0,
        4..=6 => 1,
        7..=8 => 2,
        _ => 3 + r.up_to(3),
    };
    for _ in 0..count {
        s.push(' ');
        s.push_str(r.pick(ATTRIBUTES));
    }
    s
}

fn text(r: &mut Rng) -> String {
    let mut s = String::new();
    for _ in 0..(1 + r.up_to(3)) {
        s.push_str(r.pick(TEXTS));
    }
    s
}

fn tag_name(r: &mut Rng) -> &'static str {
    match r.up_to(10) {
        0 => r.pick(TAGS_ODD),
        1 => r.pick(TAGS_FOREIGN),
        _ => r.pick(TAGS_ALLOWED),
    }
}

/// A sequence of random markers.
pub fn from_soup(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0x2B3D_9A1F) ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    r.next_u64();
    let mut s = String::new();
    let count = 1 + r.up_to(30);
    let mut open: Vec<&'static str> = Vec::new();
    for _ in 0..count {
        match r.up_to(14) {
            0..=4 => {
                let t = tag_name(&mut r);
                s.push('<');
                s.push_str(t);
                s.push_str(&attributes(&mut r));
                s.push_str(match r.up_to(12) {
                    0 => "/>",
                    1 => " />",
                    _ => ">",
                });
                open.push(t);
            }
            5..=7 => {
                let t = if !open.is_empty() && !r.one_in(3) { open.remove(r.up_to(open.len())) } else { tag_name(&mut r) };
                s.push_str("</");
                s.push_str(t);
                s.push_str(r.pick(&[">", ">", ">", " >", "\n>", " x>"]));
            }
            8..=10 => s.push_str(&text(&mut r)),
            11 => s.push_str(r.pick(COMMENTS)),
            12 => {
                let t = r.pick(TAGS_ALLOWED);
                s.push_str(&format!("<{t}{}>{}</{t}>", attributes(&mut r), text(&mut r)));
            }
            _ => s.push_str(r.pick(&["\n", "\r\n", "\t", "  ", "<br>", "<br/>", "<hr>", "</p>", "<p>", "<table>", "</table>", "<tr>", "<td>", "<li>", "<ul>", "</ul>"])),
        }
    }
    // Usually some closing tags, sometimes none.
    if r.one_in(2) {
        while let Some(t) = open.pop() {
            if r.one_in(4) {
                continue;
            }
            s.push_str(&format!("</{t}>"));
        }
    }
    s
}

fn tree(r: &mut Rng, depth: usize, s: &mut String) {
    let kids = 1 + r.up_to(4);
    for _ in 0..kids {
        match r.up_to(12) {
            0..=3 => s.push_str(&text(r)),
            4 => s.push_str(r.pick(COMMENTS)),
            5 if depth > 0 => {
                // Blocks as `marked` writes them: tables, lists, quotes.
                let block = r.pick(&[
                    "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>",
                    "<table><tr><td>1</td></tr></table>",
                    "<ul><li>a</li><li>b</li></ul>",
                    "<ol start=\"3\"><li>a</li></ol>",
                    "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked></label><div><p>x</p></div></li></ul>",
                    "<blockquote><p>q</p></blockquote>",
                    "<pre><code class=\"language-js\">let a;\n</code></pre>",
                    "<p><img src=\"a.png\" alt=\"x\"><!-- img:{\"width\":50} --></p>",
                    "<div data-type=\"callout\" data-callout-type=\"tip\"><p>c</p></div>",
                    "<sup data-footnote-ref data-footnote-id=\"1\">1</sup>",
                    "<div data-footnote-content data-footnote-id=\"1\"><span class=\"lettera-footnote-text\"><p>n</p></span><a class=\"lettera-footnote-back\">1.</a></div>",
                    "<span data-type=\"math-inline\">x</span>",
                    "<div data-type=\"math-block\">x</div>",
                    "<div data-type=\"mermaid-diagram\"><pre><code>A-->B</code></pre></div>",
                    "<div data-type=\"layout-row\"><div data-type=\"layout-column\" data-width=\"30%\"><p>a</p></div></div>",
                    "<span data-type=\"variable\" data-key=\"k\"></span>",
                    "<hr>",
                    "<h2>t</h2>",
                    "<p style=\"text-align:center\">c</p>",
                ]);
                s.push_str(block);
            }
            _ => {
                let t = if r.one_in(8) { tag_name(r) } else { r.pick(&TAGS_ALLOWED[..30]) };
                let is_void = matches!(t, "br" | "hr" | "img" | "input" | "col");
                s.push('<');
                s.push_str(t);
                s.push_str(&attributes(r));
                s.push('>');
                if !is_void {
                    if depth > 0 && !r.one_in(3) {
                        tree(r, depth - 1, s);
                    } else {
                        s.push_str(&text(r));
                    }
                    if !r.one_in(10) {
                        s.push_str(&format!("</{t}>"));
                    }
                }
            }
        }
    }
}

/// A mostly well-formed tree with a bit of everything.
pub fn from_tree(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0xA17E_5EED) ^ index.wrapping_mul(0xD1B5_4A32_D192_ED03));
    r.next_u64();
    let mut s = String::new();
    let depth = 1 + r.up_to(4);
    tree(&mut r, depth, &mut s);
    if r.one_in(6) {
        s.push('\n');
    }
    s
}

/// Between 430 and 630 elements one inside the other, some with text in and around them; then some of
/// them are closed, with more text and shallow elements after. Without `b` and `li` among the nested
/// tags: beyond the limit they are the known differences of `bin/oracle_html.rs`.
pub fn from_deep(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0xDEE9_0512) ^ index.wrapping_mul(0x9E6C_63D0_876A_68E5));
    r.next_u64();
    // Few kinds of tags in each document, so the levels add up in the document too.
    let kinds: Vec<&str> =
        (0..1 + r.up_to(3)).map(|_| r.pick(&["blockquote", "blockquote", "div", "ul", "span", "section", "sup", "svg"])).collect();
    let mut s = String::new();
    let mut open = Vec::new();
    for _ in 0..430 + r.up_to(200) {
        let t = r.pick(&kinds);
        s.push_str(&format!("<{t}>"));
        if r.one_in(40) {
            s.push_str(r.pick(&["x", "<p>x</p>", "<br>", "<b>y</b>", "<!-- c -->", " "]));
        }
        open.push(t);
    }
    s.push_str(r.pick(&["x", "<p>x", "<ul><li>x</li></ul>", ""]));
    for _ in 0..r.up_to(open.len()) {
        if let Some(t) = open.pop() {
            s.push_str(&format!("</{t}>"));
        }
        if r.one_in(20) {
            s.push_str(r.pick(&["z", "<p>z</p>", "<hr>", "<blockquote>z</blockquote>", "<ul><li>z</li></ul>"]));
        }
    }
    s
}

const STYLE_VALUES: &[(&str, &[&str])] = &[
    ("color", &["red", "RED", "#F00", "#ff0000", "#abc", "#ABCDEF", "#abcd", "#aabbccdd", "rgb(255,0,0)", "rgb(255 0 0)", "rgb(255, 0, 0)", "rgba(255, 0, 0, .5)", "rgba(0,0,0,1)", "hsl(0 100% 50%)", "hsl(120, 50%, 50%)", "hsla(0,0%,0%,.3)", "transparent", "currentColor", "inherit", "initial", "unset", "bogus", "'red'", "#12", "#12345", "rgb(1,2)", "rgb(300,0,0)", "rgb(10%, 20%, 30%)", "rebeccapurple", "canvastext", "var(--x)", "red !important", "RED!important", "  red  ", "hwb(0 0% 0%)", "navy", "grey", "gray", "lightgoldenrodyellow", "#FFFFFF", "#000", "rgb(0 0 0 / 50%)", "none", "10px", "lab(50% 40 59)", "oklch(63.7% 0.237 25.331)", "oklch(60% 0.1 -20 / .3)", "oklab(50% 40% none)", "lch(50 -40 400)", "color(display-p3 1 0 0)", "color(xyz 10% .2 0 / 50%)", "color-mix(in srgb, red, blue)", "light-dark(red, blue)", "rgb(from red r g b)", "rgb(1 2 3/4", "/* c */ red"]),
    ("background-color", &["yellow", "#ff0", "#FFFF00", "rgb(1,2,3)", "transparent", "inherit", "bogus", "rgba(0,0,0,.2)", "hsl(60 100% 50%)", "Yellow", "currentcolor", "var(--b)", "#12345678", "oklch(63.7% 0.237 25.331)", "light-dark(red, blue)", "color(srgb 1.5 0 0)"]),
    ("font-weight", &["bold", "BOLD", "bolder", "lighter", "normal", "400", "500", "600", "700", "800", "900", "100", "1", "1000", "1001", "0", "-1", "550", "550.5", "2.5", "inherit", "bogus", "bold !important", "700 ", "+700", "1e3", "x700"]),
    ("font-style", &["italic", "ITALIC", "oblique", "oblique 10deg", "oblique -10deg", "oblique 10", "normal", "inherit", "bogus", "italic oblique", "Oblique 14DEG"]),
    ("text-decoration", &["underline", "line-through", "underline line-through", "line-through underline", "none", "overline", "UNDERLINE", "underline red", "underline dotted", "underline wavy red", "red underline", "blink", "inherit", "bogus", "underline underline", "underline solid #f00", "underline 2px", "none underline", "line-through red wavy", "underline overline line-through"]),
    ("vertical-align", &["super", "sub", "SUPER", "middle", "baseline", "top", "text-top", "bottom", "5px", "50%", "0", "inherit", "bogus", "-2em", "sub !important"]),
    ("white-space", &["pre-wrap", "pre", "PRE", "nowrap", "normal", "pre-line", "break-spaces", "bogus", "inherit", "Pre-Wrap", "pre-wrap !important", "collapse", "normal !important", "nowrap preserve-breaks", "break-spaces nowrap", "("]),
    ("text-align", &["center", "CENTER", "left", "right", "justify", "start", "end", "match-parent", "bogus", "  right ", "center !important", "inherit", "justify-all", "-webkit-center"]),
    ("--table-padding", &["12px", "8", "8px", " 9px ", "", "x", "1e3", "-4", "0.5em", "VAR"]),
    ("--table-line-height", &["1.4", "2", "1.5em", "x", ".5"]),
    ("--table-border-color", &["#d0d0d0", "red", "RED", "rgb(0, 0, 0)", " #AbC "]),
    ("--table-border-width", &["1px", "2", "0", "x"]),
    ("--table-align", &["center", "left", "RIGHT", ""]),
    ("--table-valign", &["top", "middle", "bottom"]),
    ("--x", &["a", "  a  b ", "A", "'q'", "1px solid red"]),
    ("--Table-Padding", &["5px"]),
    ("width", &["50%", "100px", "auto"]),
    ("font-family", &["Arial", "'Foo Bar', serif", "\"A B\", monospace"]),
    ("font-size", &["12pt", "1em", "large"]),
    ("display", &["none", "block"]),
    ("background", &["yellow", "none", "url(x.png) red", "red, url(x.png)", "url(x.png), red", "0 0", "white none repeat scroll 0% 0%", "red blue", "underline", "inherit", "top left / cover red", "linear-gradient(red, blue)", "var(--b)"]),
    ("font", &["bold 12px Arial", "12px Arial", "italic 1em/2 \"A b\", serif", "700 80% A B", "inherit", "bold 12px", "caption", "small-caps bold large Arial", "bold bold 12px X", "oblique 10deg 12px X", "bold 12px X, 3", "var(--f)"]),
    ("all", &["unset", "red", "var(--x)", "inherit"]),
    ("text-decoration-line", &["underline", "none", "line-through"]),
    ("white-space-collapse", &["preserve", "collapse"]),
    ("text-wrap", &["nowrap", "wrap"]),
    ("margin", &["0", "0 auto"]),
    ("x", &["y"]),
    ("BACKGROUND-COLOR", &["yellow", "#FF0"]),
    ("Text-Decoration", &["Underline"]),
    ("COLOR", &["red"]),
    ("Font-Weight", &["bold"]),
    ("content", &["'a;b'", "\"x\""]),
    ("-webkit-text-fill-color", &["red"]),
    ("zzz", &["y"]),
];

/// A document with a `style` attribute on every kind of element whose style the editor reads: each
/// element has its own, so the parts of the document do not hide each other's differences.
pub fn styled(seed: u64, index: u64) -> String {
    let style = |i: u64| style_value(seed, index * 9 + i).replace('&', "&amp;").replace('"', "&quot;");
    format!(
        "<p style=\"{}\">a<span style=\"{}\">b \n c</span> <mark style=\"{}\">d</mark><b style=\"{}\">e</b></p>\
         <table style=\"{}\"><tr><td style=\"{}\">f</td><th style=\"{}\">g\th</th></tr></table><h2 style=\"{}\">i\n  j</h2><h3 style=\"{}\">k\n\tl</h3>",
        style(0), style(1), style(2), style(3), style(4), style(5), style(6), style(7), style(8)
    )
}

/// The value of a `style` attribute: one to four declarations, with capitals, extra spaces and
/// semicolons, comments.
fn style_value(seed: u64, index: u64) -> String {
    let mut r = Rng::new(seed.wrapping_add(0xC55_0F57) ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    r.next_u64();
    let mut s = String::new();
    for i in 0..(1 + r.up_to(4)) {
        if i > 0 {
            s.push_str(r.pick(&[";", "; ", ";;", " ; ", ";\n", ";\t"]));
        }
        let (name, values) = STYLE_VALUES[r.up_to(STYLE_VALUES.len())];
        let value = r.pick(values);
        let separator = r.pick(&[": ", ":", " : ", ":  ", ":\t"]);
        match r.up_to(30) {
            0 => s.push_str(&format!("/* c */{name}{separator}{value}")),
            1 => s.push_str(&format!("{name}{separator}{value} /* c */")),
            2 => s.push_str(&format!("{name}{separator}{value};{name}{separator}{}", r.pick(values))),
            3 => s.push_str(name),
            4 => s.push_str(&format!("{name}{separator}")),
            5 => s.push_str(&format!("{separator}{value}")),
            _ => s.push_str(&format!("{name}{separator}{value}")),
        }
    }
    if r.one_in(4) {
        s.push(';');
    }
    s
}

/// Hand-written cases, one for each corner.
pub const SPECIAL: &[&str] = &[
    "",
    " ",
    "\n",
    "a",
    "<p>a</p>",
    "  <p>a</p>",
    "\n\n<p>a</p>\n",
    "\u{feff}<p>a</p>",
    "<table><tr><td>1<td>2<tr><td>3</table>",
    "<table><thead><tr><th>a</th></tr></thead><tr><td>1</td></tr></table>",
    "<table>x<tr><td>1</td></tr></table>",
    "<table><b>x</b><tr><td>1</td></tr></table>",
    "<table><tbody>x<tr><td>1</td></tr></tbody></table>",
    "<table><caption>c</caption><colgroup><col width=\"50\"></colgroup><tr><td>1</td></tr></table>",
    "<p>a<br>",
    "<p>a<br><br>",
    "<p><br></p>",
    "<br>",
    "<br><br>x",
    "a<br>",
    "<p>a</p><br>",
    "<ul><li>a<ul><li>b</li></ul></li></ul>",
    "<ul><li>a</li><ul><li>b</li></ul></ul>",
    "<ul><ul><li>a</li></ul></ul>",
    "<ol><li>a</li><ol><li>b</li></ol><li>c</li></ol>",
    "<ul><li>a</li>text<li>b</li></ul>",
    "<ul><p>x</p></ul>",
    "<li>a</li>",
    "<p>a<p>b<p>c",
    "<p><div>a</div></p>",
    "<p><table><tr><td>a</td></tr></table></p>",
    "<a href=\"x\">a<a href=\"y\">b</a></a>",
    "<b>a<i>b</b>c</i>",
    "<b><p>x</p></b>",
    "<h1>a<h2>b</h2></h1>",
    "<pre>\nx\n</pre>",
    "<pre>\n\nx</pre>",
    "<pre><code>a\n  b</code></pre>",
    "<textarea>\n\nx</textarea>",
    "<script>alert(1)</script>",
    "<style>p{}</style><p>x",
    "<p>a</p><script>x</script><p>b</p>",
    "<img src=x onerror=alert(1)>",
    "<svg><script>alert(1)</script></svg>",
    "<svg><p>x</p></svg>",
    "<svg><foreignObject><p>x</p></foreignObject></svg>y",
    "<svg><a><b>x</b></a></svg>",
    "<math><mi><b>x</b></mi></math>y",
    "<math><annotation-xml encoding=\"text/html\"><p>x</p></annotation-xml></math>",
    "<math><mtext><table><mglyph><style><img src=x onerror=alert(1)></style></mglyph></table></mtext></math>",
    "<noscript><p title=\"</noscript><img src=x onerror=alert(1)>\"></noscript>",
    "<noscript>a<b>x</b></noscript>",
    "<noscript>&lt;b</noscript>",
    "<noembed><img src=x></noembed>",
    "<noframes>x</noframes>",
    "<template><p>x</p></template>y",
    "<template><template>a</template></template>",
    "<xmp><p>x</p></xmp>",
    "<iframe><p>x</p></iframe>",
    "<plaintext><p>x",
    "<title>a<b>c</title>x",
    "<textarea><b>x</b></textarea>",
    "<select><option>a</option><option>b</option></select>",
    "<math><annotation-xml></math>a",
    "<math><annotation-xml><b></math>a",
    "<div><math><annotation-xml></div>a</math>b",
    "<form><input name=nodeName></form>",
    "<form><p><img id=attributes>a</p></form>b",
    "<form><input type=image name=attributes>a</form>",
    "<form><input name=attributes></form>",
    "<form><input name=removeChild></form>",
    "<form><p>x</p></form>y",
    "<form><form>x</form></form>",
    "<input type=checkbox checked>",
    "<a name=\"cookie\">x</a>",
    "<a name=\"x\" id=\"cookie\">x</a>",
    "<div id=\"forms\">x</div>",
    "<a href=\"javascript:alert(1)\">x</a>",
    "<a href=\"jav&#x09;ascript:alert(1)\">x</a>",
    "<a href=\"&#14;javascript:alert(1)\">x</a>",
    "<a href=\"data:text/html,x\">x</a>",
    "<img src=\"data:image/png;base64,AAAA\">",
    "<img src=\"data:text/html,x\">",
    "<a title=\"x\" title=\"y\">z</a>",
    "<a TITLE=\"x\">z</a>",
    "<p style=\"font-weight: bold\">a</p>",
    "<span style=\"font-weight: bold\"><span>a</span></span>",
    "<span style=\"color: red\"><b>a</b><span>b</span></span>",
    "<span style=\"color: red\"><span style=\"color: blue\">a</span></span>",
    "<span style=\"color: red\"><div><span>a</span></div></span>",
    "<p>a\tb</p>",
    "<p>a&#9;b</p>",
    "<p>a&Tab;b</p>",
    "<h1>a\tb</h1>",
    "<li>a\tb</li>",
    "<ul><li>a\tb<ul><li>c</li></ul></li></ul>",
    "<td>a\tb</td>",
    "<table><tr><td>a\tb</td></tr></table>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\"><div>a\tb</div></li></ul>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\"><label></label><div>a\tb</div></li></ul>",
    "<pre>a\tb</pre>",
    "<p>a\tb\nc</p>",
    "<p>\na\tb\n<b>c</b>\n</p>",
    "<p>a\tb<ul><li>c</li></ul></p>",
    "<div>a\tb</div>",
    "<div>a\tb<p>c</p></div>",
    "<blockquote>a\tb</blockquote>",
    "<blockquote>a\tb<p>c</p></blockquote>",
    "a\tb",
    "<b>a\tb</b>",
    "<p style=\"color: red\">a\tb</p>",
    "<p style=\"white-space: pre-wrap\">a\tb</p>",
    "<p style=\"white-space: PRE\">a\tb</p>",
    "<p>a<code>b\tc</code></p>",
    "<p><template>a\tb</template></p>",
    "<p>a\tb<br>c</p>",
    "<p>a\t<br>c</p>",
    "<figure><img src=\"a.png\"><figcaption>a\tb</figcaption></figure>",
    "<dd>a\tb</dd>",
    "<img src=\"a.png\"><!-- img:{\"width\":50} -->",
    "<img src=\"a.png\" alt=\"x\"> <!--  img:{\"width\":50,\"widthPreset\":\"half\",\"caption\":\"a \\\"b\\\"\"}-->",
    "<img src=\"a.png\"><!-- img:{\"placeholder\":true,\"phWidth\":10,\"phHeight\":20} -->",
    "<img src=\"a.png\"><!-- img:{\"caption\":5} -->",
    "<img src=\"a.png\"><!-- img:null -->",
    "<img src=\"a.png\"><!-- img:[1] -->",
    "<img src=\"a.png\"><!-- img:{bad} -->",
    "<img src=\"a.png\"><!-- img:{\"width\":\"x\\ud800y\"} -->",
    "<img src=\"a.png\"><!-- img:{\"width\":[1,[2,null,3]]} -->",
    "<img src=\"a.png\"><!-- img:{\"width\":1e21,\"widthPreset\":{\"a\":1}} -->",
    "<img src=\"a>b.png\"><!-- img:{\"width\":1} -->",
    "<img src=\"a.png\">\n\n<!-- img:{\"width\":1} -->",
    "<img\nsrc=\"a.png\"><!-- img:{\"width\":1} -->",
    "<img src=\"a.png\"><!-- img:{\"width\":1}\n-->",
    "<img src=\"a.png\"><!-- img:{\"width\":1} --><!-- img:{\"width\":2} -->",
    "<img src=\"a.png\"><img src=\"b.png\"><!-- img:{\"width\":2} -->",
    "<img src=\"\">",
    "<img src=\"a.png\" src=\"b.png\">",
    "<img alt=\"x\" src=\"a b/c d.png\">",
    "<img src=\"../a.png\">",
    "<img src=\"/abs/a.png\">",
    "<img src=\"http://a.b/c.png\">",
    "<img src=\"HTTP://a.b/c.png\">",
    "<img src=\"C:\\a.png\">",
    "<img src=\"a&amp;b.png\">",
    "<img src=\"è.png\">",
    "<img src=\"a%20b.png\">", "<img src=\"Perch%C3%A9/a.png\">", "<img src=\"%C3%zz&amp;%41.png\">", "<img src=\"%F0%9F%98%80 &lt;è&gt;%2F..%5C&#39;.png\">",
    "<img src=\"a.png\"><img src=\"localfile://localhost/x.png\">",
    "<img data-x=\"src=&quot;a&quot;\" src=\"b.png\">",
    "<img src=\"a.png\" alt=\"1\"><img alt=\"2\" src=\"b.png\">",
    "<p>&lt;img src=\"a.png\"&gt;</p>",
    "<p>x</p><!-- img:{\"width\":1} -->",
    "<span data-type=\"math-inline\">x\ty</span>",
    "<div data-type=\"callout\"><p>a</p></div>",
    "<div data-type=\"callout\" data-callout-type=\"\">x</div>",
    "<div data-type=\"layout-row\"><div data-type=\"layout-column\">a</div><div data-type=\"layout-column\" data-width=\"30%\">b</div></div>",
    "<sup data-footnote-ref data-footnote-id=\"a\">3</sup>",
    "<sup data-footnote-ref>x</sup>",
    "<div data-footnote-content data-footnote-id=\"a\"><span class=\"lettera-footnote-text\">n</span><a class=\"lettera-footnote-back\"> 2. </a></div>",
    "<div data-footnote-content>x</div>",
    "<a href=\"x\" title=\"t\" target=\"_self\" class=\"c\">l</a>",
    "<a href=\"\">l</a>",
    "<a>l</a>",
    "<a href=\"javascript:x\">l</a>",
    "<a href=\"mailto:a@b.cc\">l</a>",
    "<a href=\"foo://x\">l</a>",
    "<mark data-color=\"#f00\">m</mark>",
    "<mark style=\"background-color: yellow\">m</mark>",
    "<mark>m</mark>",
    "<mark style=\"background-color: #FF0\" data-color=\"\">m</mark>",
    "<span style=\"color: #FF0000\">c</span>",
    "<span style=\"color: red; font-family: 'A'\">c</span>",
    "<span style=\"font-weight: 600\">c</span>",
    "<span style=\"font-style: italic\">c</span>",
    "<span style=\"text-decoration: underline line-through\">c</span>",
    "<span style=\"vertical-align: sub\">c</span>",
    "<span>x</span>",
    "<span style=\"\">x</span>",
    "<b style=\"font-weight: normal\">x</b>",
    "<span style=\"font-weight: 400\">x</span>",
    "<i style=\"font-style: normal\">x</i>",
    "<strong>a</strong><b>b</b><em>c</em><i>d</i><u>e</u><s>f</s><del>g</del><strike>h</strike><sup>i</sup><sub>j</sub><code>k</code>",
    "<p style=\"text-align: center\">a</p>",
    "<h2 style=\"text-align: right\">a</h2>",
    "<p style=\"text-align: bogus\">a</p>",
    "<p style=\"text-align: justify\">a</p>",
    "<table style=\"--table-padding: 12px; --table-line-height: 2; --table-border-color: red; --table-border-width: 3px; --table-align: center; --table-valign: middle\"><tr><td>a</td></tr></table>",
    "<table data-border-style=\"none\"><tr><td>a</td></tr></table>",
    "<table><tr><td style=\"background-color: #abc\">a</td><th style=\"background-color: yellow\">b</th></tr></table>",
    "<table><tr><td colspan=\"2\" rowspan=\"3\" colwidth=\"100,50\">a</td></tr></table>",
    "<table><colgroup><col width=\"120\"><col width=\"80\"></colgroup><tr><td>a</td><td>b</td></tr></table>",
    "<table><tr><td align=\"center\">a</td><td style=\"text-align: right\">b</td><td align=\"justify\">c</td></tr></table>",
    "<table><tr><td></td><td> </td><td>\n</td><td>&nbsp;</td><td><br></td><td><p></p></td></tr></table>",
    "<table><tr><th></th><th> </th><th>x</th></tr></table>",
    "<ol start=\"5\"><li>a</li></ol>",
    "<ol start=\"x\"><li>a</li></ol>",
    "<ol type=\"a\"><li>a</li></ol>",
    "<ol style=\"list-style-type: upper-roman\"><li>a</li></ol>",
    "<ol><li style=\"list-style-type: lower-alpha\">a</li></ol>",
    "<ol type=\"A\"><li>a</li></ol>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked></label><div><p>x</p></div></li><li data-type=\"taskItem\" data-checked=\"false\"><div><p>y</p></div></li></ul>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"\">z</li></ul>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\"><div>a</div><div>b</div></li></ul>",
    "<ul data-type=\"taskList\"><li>plain</li></ul>",
    "<pre><code class=\"language-js\">x</code></pre>",
    "<pre><code class=\"foo language-rust bar\">x</code></pre>",
    "<pre><code class=\"language-\">x</code></pre>",
    "<pre class=\"language-js\">x</pre>",
    "<pre>a\n\n\nb</pre>",
    "<pre>  a  </pre>",
    "<pre>\n</pre>",
    "<pre></pre>",
    "<div data-type=\"mermaid-diagram\"><pre><code>graph TD\nA-->B</code></pre></div>",
    "<div data-type=\"mermaid-diagram\"> </div>",
    "<div data-type=\"mermaid-diagram\">A\nB</div>",
    "<div data-type=\"math-block\">\\frac{a}{b}</div>",
    "<div data-type=\"math-block\"> </div>",
    "<span data-type=\"variable\" data-key=\"name\"></span>",
    "<span data-type=\"variable\"></span>",
    "<hr><hr/>",
    "<blockquote>a</blockquote>",
    "<blockquote><p>a</p><blockquote><p>b</p></blockquote></blockquote>",
    "<blockquote></blockquote>",
    "<h1></h1><h2> </h2>",
    "<p></p><p> </p><p>\n</p>",
    "<p>a</p>\n<p>b</p>\n",
    "<p>a</p> <p>b</p>",
    "<p>a</p>x<p>b</p>",
    "<div><p>a</p></div>",
    "<div>a<p>b</p>c</div>",
    "<div>a</div><div>b</div>",
    "<span>a</span><span>b</span>",
    "<span>a</span> <span>b</span>",
    "<p> a  <b> b </b>  c </p>",
    "<p>a <br> b</p>",
    "<p>a<br>\nb</p>",
    "<p>\n<br>a</p>",
    "<p>a<img src=\"x.png\">b</p>",
    "<p><img src=\"x.png\"></p>",
    "<img src=\"x.png\"><img src=\"y.png\">",
    "<figure><img src=\"a.png\"><figcaption>c</figcaption></figure>",
    "<label>l</label><input>",
    "<li>a</li><li>b</li>",
    "<tr><td>a</td></tr>",
    "<td>a</td>",
    "<th>a</th>",
    "<tbody><tr><td>a</td></tr></tbody>",
    "<caption>c</caption>",
    "<col>",
    "<nl><li>a</li></nl>",
    "<center>a</center>",
    "<font color=\"red\">a</font>",
    "<u>a</u><s>b</s><mark>c</mark>",
    "<body onload=alert(1)>a",
    "<html><head><title>t</title></head><body><p>x</p></body></html>",
    "<head><p>x</p></head>",
    "<frameset><frame></frameset>",
    "<html a=\"b\"><body c=\"d\">x",
    "x<body>y",
    "<!DOCTYPE html><p>a</p>",
    "<!-- c --><p>a</p>",
    "<p>a</p><!-- c -->",
    "<!--<img src=x onerror=alert(1)>-->",
    "<!--><img src=x onerror=alert(1)>-->",
    "<p>a<!-- <b> -->b</p>",
    "<p>a<!--x--!>b</p>",
    "<p>a<!-- x --!>b</p>",
    "<![CDATA[x]]><p>y</p>",
    "<svg><![CDATA[x]]></svg>",
    "<?xml version=\"1.0\"?><p>x</p>",
    "<p>a</p><?php echo 1 ?>",
    "<a href=\"x\"><div>block in a</div></a>",
    "<custom-tag>x</custom-tag>",
    "<custom-tag><b>x</b></custom-tag>",
    "<x-y><p>z</p></x-y>",
    "<unknown>x</unknown>",
    "<unknown>&lt;b</unknown>",
    "<unknown>&lt;b<!--x--></unknown>",
    "<unknown><!--x--></unknown>",
    "<unknown>a</unknown>b",
    "<unknown><b>a</b></unknown>",
    "<textarea>x</textarea>y",
    "<textarea>&lt;b</textarea>",
    "<title>&lt;b</title>",
    "<style>a<b</style>",
    "<script>a<b</script>",
    "<xmp>a<b</xmp>",
    "<noframes>a<b</noframes>",
    "<noscript>a<b</noscript>",
    "<br/>x",
    "<br></br>",
    "</br>",
    "</p>",
    "</div>x",
    "<p/>x",
    "<div/>x<p>y</p>",
    "<p>a</b>b</p>",
    "<b>a</p>b",
    "<table><tr><td><table><tr><td>x</td></tr></table></td></tr></table>",
    "<table><tr><td><p>a</p><p>b</p></td></tr></table>",
    "<table><tr><td>a<td>b</table>",
    "<select><option>a<option>b</select>",
    "<ruby>a<rt>b</rt></ruby>",
    "<details><summary>s</summary>d</details>",
    "<dl><dt>a</dt><dd>b</dd></dl>",
    "<audio src=\"a.mp3\"></audio>",
    "<video src=\"a.mp4\"><source src=\"b\"></video>",
    "<object data=\"x\"><param name=\"a\" value=\"b\"></object>",
    "<embed src=\"x\">",
    "<base href=\"http://a.b\">",
    "<link rel=\"stylesheet\" href=\"x\">",
    "<meta http-equiv=\"refresh\" content=\"0;url=x\">",
    "<button onclick=\"x\">b</button>",
    "<marquee>m</marquee>",
    "<a href=\"x\" onclick=\"y\" data-x=\"1\" aria-label=\"z\" class=\"c\" id=\"i\">a</a>",
    "<div class=\"a\" style=\"x\" title=\"t\" hidden>a</div>",
    "<div style=\"expression(alert(1))\">x</div>",
    "<div style=\"background:url(javascript:alert(1))\">x</div>",
    "<p title=\"&lt;/style&gt;\">x</p>",
    "<p title=\"</style>\">x</p>",
    "<p title=\"</script>\">x</p>",
    "<p title=\"--&gt;\">x</p>",
    "<p title=\"--!&gt;\">x</p>",
    "<p title=\"]&gt;\">x</p>",
    "<p title=\"&lt;/noscript&gt;&lt;img src=x onerror=alert(1)&gt;\">x</p>",
    "<p title=\"/&gt;\">x</p>",
    "<p title=\"  x  \">x</p>",
    "<p title=\"\tx\n\">x</p>",
    "<input value=\"  x  \">",
    "<input value=\"x\" type=\"text\" name=\"y\">",
    "<a href=\"  http://a.b  \">x</a>",
    "<a href=\"\u{a0}x\">x</a>",
    "<a href=\"x\u{a0}\">x</a>",
    "<a href=\"\u{2028}javascript:x\">x</a>",
    "<a href=\"\u{feff}javascript:x\">x</a>",
    "<a href=\"\u{1680}javascript:x\">x</a>",
    "<a href=\"\u{180e}javascript:x\">x</a>",
    "<a href=\"ja&#x0A;vascript:x\">x</a>",
    "<a href=\"a:b\">x</a>",
    "<a href=\"A:b\">x</a>",
    "<a href=\"ſ:b\">x</a>",
    "<a href=\"K:b\">x</a>",
    "<a href=\"x-y:b\">x</a>",
    "<a href=\"x_y:b\">x</a>",
    "<a href=\"9:b\">x</a>",
    "<a href=\".:b\">x</a>",
    "<a href=\"+:b\">x</a>",
    "<a href=\"a b:c\">x</a>",
    "<a href=\"a:\">x</a>",
    "<a href=\"xx\">x</a>",
    "<a href=\"x/y:z\">x</a>",
    "<a href=\"hTTp://x\">x</a>",
    "<a href=\"ftps:x\">x</a>",
    "<a href=\"matrix:x\">x</a>",
    "<a href=\"callto:x\">x</a>",
    "<a href=\"sms:x\">x</a>",
    "<a href=\"cid:x\">x</a>",
    "<a href=\"xmpp:x\">x</a>",
    "<a href=\"file:///x\">x</a>",
    "<a href=\"blob:x\">x</a>",
    "<a href=\"localfile://localhost/x\">x</a>",
    "<img src=\"localfile://localhost/x\">",
    "<img src=\"blob:x\">",
    "<img src=\"asset:x\">",
    "<img src=\"DATA:image/png;base64,AAAA\">",
    "<img src=\" data:image/png;base64,AAAA\">",
    "<a href=\"data:image/png;base64,AAAA\">x</a>",
    "<input src=\"data:image/png;base64,AAAA\">",
    "<td style=\"color:red\" colspan=2>x</td>",
    "<table><tr><td style=\"all: var(--x)\">a</td><td style=\"background-color: red; all: env(x)\">b</td><td style=\"all: inherit\">c</td></tr></table>",
    "<p style=\"white-space: normal !important; color: (\">a\tb</p>",
    "<h2 style=\"white-space: normal !important; color: '\">a\tb</h2>",
    "<p style=\"white-space: nowrap !important; text-align: center /* x\">a\tb</p>",
    "<p style=\"white-space: preserve-breaks nowrap\">a  b</p>",
    "<p style=\"white-space: break-spaces nowrap\">a  b</p>",
    "<ul><li>a</li><ul><li>b</li><ol><li>c</li></ol></ul></ul>",
];

/// A hand-written case, chosen by `index`.
pub fn special(index: u64) -> String {
    SPECIAL[usize::try_from(index).unwrap_or(0) % SPECIAL.len()].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seeds_give_same_documents() {
        for i in 0..200 {
            assert_eq!(from_soup(3, i), from_soup(3, i));
            assert_eq!(from_tree(3, i), from_tree(3, i));
            assert_eq!(from_deep(3, i), from_deep(3, i));
            assert_eq!(style_value(3, i), style_value(3, i));
        }
    }

    #[test]
    fn documents_are_not_all_equal() {
        let v: std::collections::BTreeSet<String> = (0..200).map(|i| from_soup(1, i)).collect();
        assert!(v.len() > 190);
        let v: std::collections::BTreeSet<String> = (0..200).map(|i| from_tree(1, i)).collect();
        assert!(v.len() > 150);
    }
}
