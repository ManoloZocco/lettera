//! From RTF to the document.
//!
//! A lexer feeds a state machine (`Parser`); the font, style and list tables at the start of the file are
//! read first (`prelude`). Headings come from the style or from `\outlinelevel`, lists from the list
//! tables, never from how the text looks. Headers and footers, hidden text and what a tracked change has
//! deleted are left out.
//!
//! It is a port of the RTF reader of `anydoc` 0.2.5 (<https://github.com/firecrawl/anydoc>, MIT
//! license, see `THIRD-PARTY-LICENSES.md`), written to build the nodes of the Lettera schema directly.
//! Where the schema leaves out something that `anydoc` keeps, the comment says what happens to it.

mod lexer;
mod prelude;
mod table;
mod text;
mod write;

pub use self::write::write;

use std::rc::Rc;

use self::lexer::{Lexer, Token};
use self::prelude::{parse_prelude, Prelude};
use self::table::TableState;
use self::text::{codepage_encoding, TextDecoder};
use crate::import::fields::hyperlink_target;
use crate::import::flow::{Align, BlockStyle, Flow, Kind, ListKey, Paragraph};
use crate::import::inline::{clean_text, inlines_are_empty, Inline, Style};
use crate::import::numbering::{Counters, ListSource, MarkerKind, LIST_LEVELS};
use crate::import::{Error, Import, Imported};

/// How many groups the reader keeps the state of. Past that the groups still balance, but what they
/// change leaks out of them: a file that deep is not a document.
const MAX_DEPTH: usize = 4096;

/// Reads an RTF file.
///
/// The pictures come back with the document: they are named `img001.png`, `img002.jpeg`, ... and the
/// document refers to them as `<assets_dir>/<name>`; writing them is for the caller.
pub fn read(bytes: &[u8], assets_dir: &str) -> Result<Imported, Error> {
    // A byte order mark or a blank line before the first brace is not part of the document.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(bytes.len());
    let bytes = bytes.get(start..).unwrap_or(&[]);
    if !bytes.starts_with(b"{\\rtf") {
        return Err(Error::WrongFormat("RTF"));
    }
    // The code page has to be known before the font table is read.
    let default_encoding = scan_codepage(bytes);
    let prelude = parse_prelude(bytes, default_encoding);
    let mut parser = Parser::new(bytes, prelude, default_encoding, assets_dir);
    parser.run();
    parser.finish()
}

fn scan_codepage(bytes: &[u8]) -> &'static encoding_rs::Encoding {
    // `\ansicpg` is in the header, but producers put comments and other words before it: the
    // scan is linear and stops at the first one.
    let mut fallback = encoding_rs::WINDOWS_1252;
    let mut lexer = Lexer::new(bytes);
    while let Some(token) = lexer.next_token() {
        match token {
            Token::Word { name: "ansicpg", param: Some(cp) } => return codepage_encoding(cp.max(0) as u32),
            Token::Word { name: "mac", .. } => fallback = encoding_rs::MACINTOSH,
            _ => {}
        }
    }
    fallback
}

/// What the text bytes are routed to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Capture {
    /// To the paragraph, if the group is not suppressed.
    None,
    /// To the label of a list item (`\listtext`).
    ListText,
    /// To the instruction of a field.
    FieldInstr,
    /// The data of a picture.
    Pict,
    /// To the paragraph, even where the group would be suppressed: the text of an equation.
    Math,
    /// To the name (`\sn`) or the value (`\sv`) of a property of a shape or picture.
    PropName,
    PropValue,
}

/// The state that a group opens with and restores at its end.
#[derive(Clone)]
struct CharState {
    style: Style,
    font: Option<i32>,
    /// How many bytes follow a `\uN` as its fallback (`\ucN`).
    uc_skip: u32,
    in_table: bool,
    /// The depth of the table (`\itapN`), from 1.
    itap: usize,
    ilvl: usize,
    ls: Option<i32>,
    /// The marker of a list in the format of Word 6 and WordPad (`\pnlvlblt`, `\pndec`).
    legacy_list: Option<MarkerKind>,
    outline: Option<u8>,
    /// The block that the style of the paragraph stands for.
    block: Option<BlockStyle>,
    /// The emphasis that the style itself gives, which a heading does not count as the author's.
    style_base: Style,
    align: Option<Align>,
    /// The group has no text of the document, but a group inside it can (the text of a shape).
    suppress: bool,
    /// The group has nothing of the document, whatever is inside it (a header, an index entry).
    muted: bool,
    /// Hidden text (`\v`).
    hidden: bool,
    /// Text that a tracked change has deleted (`\deleted`).
    deleted: bool,
    /// The address of the link that the text is in.
    link: Option<Rc<str>>,
    capture: Capture,
    /// Inside the description of a list in the format of Word 6 (`{\*\pn ...}`).
    in_pn: bool,
}

impl Default for CharState {
    fn default() -> Self {
        CharState {
            style: Style::default(),
            font: None,
            uc_skip: 1,
            in_table: false,
            itap: 1,
            ilvl: 0,
            ls: None,
            legacy_list: None,
            outline: None,
            block: None,
            style_base: Style::default(),
            align: None,
            suppress: false,
            muted: false,
            hidden: false,
            deleted: false,
            link: None,
            capture: Capture::None,
            in_pn: false,
        }
    }
}

struct FieldFrame {
    depth: usize,
    instr: String,
}

struct NoteFrame {
    depth: usize,
    start: usize,
}

/// A `\pict` being read: the data comes as hexadecimal digits, or as one `\binN`.
struct PictState {
    /// The depth of the group of the `\pict`. Its data is at that depth; the groups inside have properties.
    depth: usize,
    data: Vec<u8>,
    high: Option<u8>,
    binary: Option<Vec<u8>>,
    alt: String,
}

impl PictState {
    fn hex_digit(&mut self, b: u8) {
        let Some(digit) = char::from(b).to_digit(16) else { return };
        match self.high.take() {
            Some(h) => self.data.push((h << 4) | digit as u8),
            None => self.high = Some(digit as u8),
        }
    }
}

/// What is open at a moment: the fields, the notes, the label of the item, the picture.
#[derive(Default)]
struct Destinations {
    fields: Vec<FieldFrame>,
    note_frames: Vec<NoteFrame>,
    /// The label of the list item that the paragraph has (`\listtext`).
    listtext: Option<String>,
    pict: Option<PictState>,
    /// The property of a shape or picture that is being read.
    prop_name: String,
    prop_value: String,
}

/// The groups with nothing of the document in them: headers and footers by choice, the copies for old
/// readers (`\nonshppict`, `\shprslt`), the entries of an index or of a table of contents, the
/// information of the file, and data.
const MUTED_DESTINATIONS: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "header",
    "footer",
    "headerl",
    "headerr",
    "headerf",
    "footerl",
    "footerr",
    "footerf",
    "ftnsep",
    "ftnsepc",
    "aftnsep",
    "aftnsepc",
    "xmlnstbl",
    "themedata",
    "colorschememapping",
    "datastore",
    "latentstyles",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "filetbl",
    "revtbl",
    "datafield",
    "bkmkstart",
    "bkmkend",
    "annotation",
    "atnid",
    "atnauthor",
    "template",
    "defchp",
    "defpap",
    "panose",
    "falt",
    "objdata",
    "blipuid",
    "nonshppict",
    "shprslt",
    "xe",
    "tc",
    "tcn",
    "wgrffmtfilter",
    "pgdsctbl",
    "docvar",
    "background",
    "userprops",
    "operator",
    "author",
    "title",
    "subject",
    "keywords",
    "doccomm",
    "creatim",
    "revtim",
    "printim",
];

/// The variants of `\ul`: they all underline.
const UNDERLINE_WORDS: &[&str] = &[
    "ul", "uld", "uldb", "ulw", "ulth", "ulhwave", "ulwave", "uldash", "uldashd", "uldashdd", "ulldash", "ulthd",
    "ulthdash", "ulthldash", "ulthdashd", "ulthdashdd", "ulhair", "ulhairs",
];

/// The number that a label starts with (`7.` is 7), if it starts with one.
fn leading_number(label: &str) -> Option<u64> {
    let digits: String = label.chars().take_while(char::is_ascii_digit).take(9).collect();
    digits.parse().ok()
}

/// The place of a paragraph in a list.
struct ListItem {
    key: ListKey,
    /// 0 for a bullet.
    number: u64,
    /// The text of the number, where it is not the plain `1.`: `1.1`, `(a)`.
    text: Option<String>,
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    /// The saved states of the groups that are open.
    stack: Vec<CharState>,
    /// How many open groups are beyond `MAX_DEPTH`: they have no saved state.
    overflow: usize,
    state: CharState,
    prelude: Prelude,
    decoder: TextDecoder,
    /// The font of the text that names none (`\deffN`).
    default_font: Option<i32>,

    /// The content of the paragraph that is open.
    inlines: Vec<Inline>,
    body: Flow,
    counters: Counters,
    table: TableState,
    dest: Destinations,
    import: Import,
}

impl<'a> Parser<'a> {
    fn new(bytes: &'a [u8], prelude: Prelude, default_encoding: &'static encoding_rs::Encoding, assets_dir: &str) -> Self {
        Parser {
            lexer: Lexer::new(bytes),
            stack: Vec::new(),
            overflow: 0,
            state: CharState::default(),
            prelude,
            decoder: TextDecoder::new(default_encoding),
            default_font: None,
            inlines: Vec::new(),
            body: Flow::default(),
            counters: Counters::default(),
            table: TableState::default(),
            dest: Destinations::default(),
            import: Import::new(assets_dir),
        }
    }

    /// How many groups are open.
    fn depth(&self) -> usize {
        self.stack.len() + self.overflow
    }

    fn run(&mut self) {
        while let Some(token) = self.lexer.next_token() {
            match token {
                Token::Open => {
                    self.flush_pending();
                    if self.stack.len() < MAX_DEPTH {
                        self.stack.push(self.state.clone());
                    } else {
                        self.overflow += 1;
                    }
                }
                Token::Close => {
                    self.flush_pending();
                    // The paragraph that the file ends in is closed while the state of its group is still there.
                    if self.depth() == 1 {
                        self.end_paragraph();
                    }
                    self.close_group();
                }
                Token::Word { name, param } => self.control_word(name, param),
                Token::Symbol(b) => self.control_symbol(b),
                Token::Hex(b) | Token::Byte(b) => {
                    if self.state.capture == Capture::Pict {
                        let depth = self.depth();
                        if let Some(pict) = self.dest.pict.as_mut().filter(|p| p.depth == depth) {
                            pict.hex_digit(b);
                        }
                    } else if self.accepts_text() {
                        self.decoder.byte(b);
                    }
                }
                Token::Bin(payload) => {
                    let depth = self.depth();
                    if let (Capture::Pict, Some(pict)) = (self.state.capture, self.dest.pict.as_mut()) {
                        if pict.depth == depth {
                            pict.binary = Some(payload.to_vec());
                        }
                    }
                }
            }
        }
        if self.depth() > 0 {
            self.import.losses.damaged = true;
        }
        self.flush_pending();
        self.finish_pict();
        // A file that is balanced has closed its last paragraph at its last brace.
        if self.depth() > 0 || !self.inlines.is_empty() {
            self.end_paragraph();
        }
    }

    fn close_group(&mut self) {
        if self.overflow > 0 {
            self.overflow -= 1;
        } else if let Some(previous) = self.stack.pop() {
            let closed = std::mem::replace(&mut self.state, previous);
            self.leave(closed);
        } else {
            self.import.losses.damaged = true;
        }
        let depth = self.depth();
        self.close_fields(depth);
        self.close_notes(depth);
        // The picture ends when the groups close back past its own; the groups inside it close before.
        if self.dest.pict.as_ref().is_some_and(|p| depth < p.depth) {
            self.finish_pict();
        }
    }

    /// What a group leaves to the one around it.
    fn leave(&mut self, closed: CharState) {
        // The description of a list is a group of its own, and holds for the paragraph that it is in.
        if closed.in_pn && !self.state.in_pn {
            self.state.legacy_list = closed.legacy_list;
        }
        if closed.capture == Capture::PropValue && self.state.capture != Capture::PropValue {
            let value = std::mem::take(&mut self.dest.prop_value);
            if let Some(pict) = self.dest.pict.as_mut().filter(|_| self.dest.prop_name == "wzDescription") {
                pict.alt = value;
            }
        }
    }

    /// Ends the fields opened deeper than `depth`.
    fn close_fields(&mut self, depth: usize) {
        while self.dest.fields.last().is_some_and(|f| f.depth > depth) {
            self.dest.fields.pop();
        }
    }

    /// Ends the notes opened deeper than `depth`: what they held is taken out of the paragraph and
    /// replaced by a reference.
    fn close_notes(&mut self, depth: usize) {
        while self.dest.note_frames.last().is_some_and(|f| f.depth > depth) {
            let Some(frame) = self.dest.note_frames.pop() else { break };
            let start = frame.start.min(self.inlines.len());
            let content: Vec<Inline> = self.inlines.drain(start..).collect();
            if !inlines_are_empty(&content) {
                let number = self.import.note(content);
                self.inlines.push(Inline::NoteRef(number));
            }
        }
    }

    /// True for the text that the document shows.
    fn visible(&self) -> bool {
        !self.state.suppress && !self.gone()
    }

    /// True where nothing is kept, not even in the groups inside.
    fn gone(&self) -> bool {
        self.state.muted || self.state.hidden || self.state.deleted
    }

    fn accepts_text(&self) -> bool {
        !self.gone() && (self.state.capture != Capture::None || !self.state.suppress)
    }

    fn control_symbol(&mut self, b: u8) {
        match b {
            b'~' => self.push_char('\u{a0}'),
            b'_' => self.push_char('-'),
            b'*' => {
                // The text of an equation is read; the groups in it that are marked as optional are
                // properties, which the words that follow name.
                if self.state.capture != Capture::Math {
                    self.state.suppress = true;
                }
            }
            b'\\' | b'{' | b'}' => self.push_char(char::from(b)),
            _ => {}
        }
    }

    /// Takes a control word to the part that knows it. A word that names a destination that is not
    /// kept silences its group.
    fn control_word(&mut self, word: &str, param: Option<i32>) {
        if self.math_control(word) || self.text_control(word, param) || self.table_control(word, param) {
            return;
        }
        if self.list_control(word, param) || self.object_control(word) {
            return;
        }
        if MUTED_DESTINATIONS.contains(&word) {
            self.flush_pending();
            self.state.muted = true;
        }
    }

    /// Character and paragraph controls: text, formatting, paragraph and line breaks, special characters.
    fn text_control(&mut self, word: &str, param: Option<i32>) -> bool {
        let on = param != Some(0);
        match word {
            "u" => {
                if self.accepts_text() {
                    self.flush_pending();
                    if let Some(c) = self.decoder.unicode(param, self.state.uc_skip) {
                        self.push_text(c.to_string());
                    }
                }
            }
            "uc" => self.state.uc_skip = param.unwrap_or(1).max(0) as u32,
            "f" => {
                self.flush_pending();
                self.state.font = param;
            }
            "deff" => {
                self.default_font = param;
                self.state.font = param;
            }
            // `{\upr{...}{\*\ud{...}}}` holds the same text twice, for old readers and in Unicode.
            "upr" => self.state.suppress = true,
            "ud" => self.state.suppress = false,
            "v" => {
                self.flush_pending();
                self.state.hidden = on;
            }
            "deleted" => {
                self.flush_pending();
                self.state.deleted = on;
            }
            "b" => self.set_style(|s| s.bold = on),
            "i" => self.set_style(|s| s.italic = on),
            "strike" | "striked" => self.set_style(|s| s.strike = on),
            "ulnone" => self.set_style(|s| s.underline = false),
            // The number is a color, and 0 is none.
            "highlight" => self.set_style(|s| s.highlight = on),
            w if UNDERLINE_WORDS.contains(&w) => self.set_style(|s| s.underline = on),
            "super" => self.set_style(|s| {
                s.superscript = on;
                s.subscript &= !on;
            }),
            "sub" => self.set_style(|s| {
                s.subscript = on;
                s.superscript &= !on;
            }),
            "nosupersub" => self.set_style(|s| {
                s.superscript = false;
                s.subscript = false;
            }),
            // The raised or lowered text of LibreOffice: how many half-points, and none is back to the line.
            "up" => self.set_style(|s| {
                let raised = param.is_none_or(|n| n > 0);
                s.superscript = raised;
                s.subscript &= !raised;
            }),
            "dn" => self.set_style(|s| {
                let lowered = param.is_none_or(|n| n > 0);
                s.subscript = lowered;
                s.superscript &= !lowered;
            }),
            "plain" => {
                self.flush_pending();
                self.state.style = Style::default();
                self.state.hidden = false;
                self.state.font = self.default_font;
            }
            "s" => {
                // The style of the paragraph: its outline level makes a heading, and what it says
                // of bold and italic is what the heading has of its own.
                if let Some(def) = param.and_then(|id| self.prelude.styles.get(&id).copied()) {
                    self.flush_pending();
                    self.state.outline = def.outline;
                    self.state.block = def.block;
                    if let Some(bold) = def.bold {
                        self.state.style.bold = bold;
                    }
                    if let Some(italic) = def.italic {
                        self.state.style.italic = italic;
                    }
                    self.state.style_base = self.state.style;
                }
            }
            "qc" => self.state.align = Some(Align::Center),
            "qr" => self.state.align = Some(Align::Right),
            "ql" | "qj" | "qd" | "qt" => self.state.align = None,
            "par" | "sect" => {
                self.flush_pending();
                if self.structure() {
                    if self.dest.note_frames.is_empty() {
                        self.end_paragraph();
                    } else {
                        self.inlines.push(Inline::LineBreak);
                    }
                }
            }
            "pard" => {
                self.flush_pending();
                self.state.in_table = false;
                self.state.itap = 1;
                self.state.ilvl = 0;
                self.state.ls = None;
                self.state.legacy_list = None;
                self.state.outline = None;
                self.state.block = None;
                self.state.style_base = Style::default();
                self.state.align = None;
            }
            // `\page` and `\column` end no paragraph; the break is at least a break between the words.
            "line" | "lbr" | "page" | "column" => {
                self.flush_pending();
                if self.visible() {
                    self.inlines.push(Inline::LineBreak);
                }
            }
            "tab" | "enspace" | "emspace" | "qmspace" => self.push_char(' '),
            "emdash" => self.push_char('\u{2014}'),
            "endash" => self.push_char('\u{2013}'),
            "lquote" => self.push_char('\u{2018}'),
            "rquote" => self.push_char('\u{2019}'),
            "ldblquote" => self.push_char('\u{201c}'),
            "rdblquote" => self.push_char('\u{201d}'),
            "bullet" => self.push_char('\u{2022}'),
            _ => return false,
        }
        true
    }

    /// Table controls.
    fn table_control(&mut self, word: &str, param: Option<i32>) -> bool {
        match word {
            "intbl" => self.state.in_table = true,
            "itap" => {
                self.state.itap = param.unwrap_or(1).clamp(1, 8) as usize;
                if self.state.itap > 1 {
                    self.state.in_table = true;
                }
            }
            "trowd" => {
                if self.table_active() {
                    self.table.begin_row(self.state.itap);
                }
            }
            "trhdr" => {
                if self.table_active() {
                    self.table.mark_header_row(self.state.itap);
                }
            }
            "clmgf" => self.pending_cell_prop(|p| p.merge_first = true),
            "clmrg" => self.pending_cell_prop(|p| p.merge_cont = true),
            "clvmgf" => self.pending_cell_prop(|p| p.vmerge_first = true),
            "clvmrg" => self.pending_cell_prop(|p| p.vmerge_cont = true),
            "cellx" => {
                if self.table_active() {
                    self.table.declare_cell(self.state.itap, i64::from(param.unwrap_or(0)));
                }
            }
            "cell" => {
                self.flush_pending();
                if self.table_active() {
                    self.end_cell(1);
                }
            }
            "nestcell" => {
                self.flush_pending();
                if self.table_active() {
                    self.end_cell(self.state.itap.max(2));
                }
            }
            "row" => {
                self.flush_pending();
                if self.table_active() {
                    self.end_row(1);
                }
            }
            "nestrow" => {
                self.flush_pending();
                if self.table_active() {
                    self.end_row(self.state.itap.max(2));
                }
            }
            // The properties of a nested row come in a `{\*\nesttableprops ...}`: their `\trowd` and
            // `\cellx` still count.
            "nesttableprops" => self.state.suppress = false,
            _ => return false,
        }
        true
    }

    /// List and outline controls.
    fn list_control(&mut self, word: &str, param: Option<i32>) -> bool {
        match word {
            "outlinelevel" => {
                if let Some(n) = param.filter(|n| (0..9).contains(n)) {
                    self.state.outline = Some((n + 1) as u8);
                }
            }
            "ilvl" => self.state.ilvl = (param.unwrap_or(0).max(0) as usize).min(LIST_LEVELS - 1),
            "ls" => self.state.ls = param,
            "listtext" | "pntext" => {
                self.flush_pending();
                self.state.capture = Capture::ListText;
                if self.dest.listtext.is_none() {
                    self.dest.listtext = Some(String::new());
                }
            }
            "pn" => self.state.in_pn = true,
            "pnlvlblt" => self.state.legacy_list = Some(MarkerKind::Bullet),
            "pnlvlbody" | "pndec" => self.state.legacy_list = Some(MarkerKind::Decimal),
            "pnlcltr" => self.state.legacy_list = Some(MarkerKind::LowerAlpha),
            "pnucltr" => self.state.legacy_list = Some(MarkerKind::UpperAlpha),
            "pnlcrm" => self.state.legacy_list = Some(MarkerKind::LowerRoman),
            "pnucrm" => self.state.legacy_list = Some(MarkerKind::UpperRoman),
            _ => return false,
        }
        true
    }

    /// Fields, footnotes and pictures.
    fn object_control(&mut self, word: &str) -> bool {
        match word {
            "field" => {
                self.flush_pending();
                if self.visible() {
                    self.dest.fields.push(FieldFrame { depth: self.depth(), instr: String::new() });
                }
            }
            "fldinst" => {
                self.flush_pending();
                if !self.dest.fields.is_empty() {
                    self.state.capture = Capture::FieldInstr;
                }
                self.state.suppress = true;
            }
            "fldrslt" => {
                self.flush_pending();
                self.state.capture = Capture::None;
                if self.visible() {
                    self.start_link();
                }
            }
            "footnote" if self.gone() => {}
            "footnote" => {
                self.flush_pending();
                self.state.link = None;
                self.state.suppress = false;
                self.state.capture = Capture::None;
                self.dest.note_frames.push(NoteFrame { depth: self.depth(), start: self.inlines.len() });
            }
            // `{\*\shppict {\pict ...}}` holds the picture to use; its `\nonshppict` copy stays silent.
            "shppict" => self.state.suppress = false,
            // The shape itself is silent, but `\shptxt` has the text of the shape and the property `pib`
            // its picture.
            "shpinst" | "sp" => self.state.suppress = true,
            "shptxt" => self.state.suppress = false,
            "sn" => {
                self.dest.prop_name.clear();
                self.state.capture = Capture::PropName;
            }
            "sv" => {
                self.flush_pending();
                self.dest.prop_value.clear();
                self.state.capture = Capture::PropValue;
                if self.dest.prop_name == "pib" {
                    self.state.suppress = false;
                }
            }
            // Likewise an object is silent, but `\result` is what it looks like.
            "object" => self.state.suppress = true,
            "result" => self.state.suppress = false,
            "pict" => {
                self.flush_pending();
                self.state.capture = Capture::Pict;
                // A picture in a silent group (a header, the filling of a shape) is not kept.
                self.dest.pict = self.visible().then(|| PictState {
                    depth: self.depth(),
                    data: Vec::new(),
                    high: None,
                    binary: None,
                    alt: String::new(),
                });
            }
            _ => return false,
        }
        true
    }

    /// Equations. The reader keeps their text and nothing of their structure: `\mmath` starts one, the
    /// groups of properties (`\mrPr`, `\mctrlPr`, ...) are skipped, and so is the picture that follows.
    fn math_control(&mut self, word: &str) -> bool {
        match word {
            "mmath" => {
                if self.visible() {
                    self.flush_pending();
                    self.state.capture = Capture::Math;
                    self.import.losses.equations = true;
                }
                true
            }
            "mmathPict" => {
                self.flush_pending();
                self.state.capture = Capture::None;
                self.state.suppress = true;
                true
            }
            _ if self.state.capture == Capture::Math && word.starts_with('m') && word.ends_with("Pr") => {
                self.flush_pending();
                self.state.capture = Capture::None;
                self.state.suppress = true;
                true
            }
            _ => false,
        }
    }

    /// The instruction of the innermost field is complete: if it is a link, the group is its text.
    fn start_link(&mut self) {
        // The instruction is read once: a field has one result.
        let instr = self.dest.fields.last_mut().map(|f| std::mem::take(&mut f.instr)).unwrap_or_default();
        if let Some(href) = hyperlink_target(&instr) {
            self.state.link = self.import.losses.link(&href);
        }
    }

    /// A picture ends.
    fn finish_pict(&mut self) {
        let Some(pict) = self.dest.pict.take() else { return };
        let data = pict.binary.unwrap_or(pict.data);
        if !data.is_empty() {
            let in_note = !self.dest.note_frames.is_empty();
            let picture = if in_note { Some(Import::note_picture()) } else { self.import.picture(data, &pict.alt) };
            self.inlines.extend(picture);
        }
    }

    /// True where the marks of paragraphs, cells and rows count: also those that are hidden or deleted,
    /// because what follows them is still in another paragraph or cell.
    fn structure(&self) -> bool {
        !self.state.suppress && !self.state.muted
    }

    /// Table controls act outside footnotes.
    fn table_active(&self) -> bool {
        self.structure() && self.dest.note_frames.is_empty()
    }

    fn pending_cell_prop(&mut self, f: impl FnOnce(&mut table::CellProp)) {
        if self.table_active() {
            f(self.table.pending_prop(self.state.itap));
        }
    }

    fn set_style(&mut self, f: impl FnOnce(&mut Style)) {
        self.flush_pending();
        f(&mut self.state.style);
    }

    fn push_char(&mut self, c: char) {
        if !self.accepts_text() || self.decoder.skip_char() {
            return;
        }
        self.flush_pending();
        self.push_text(c.to_string());
    }

    fn flush_pending(&mut self) {
        if !self.decoder.has_pending() {
            return;
        }
        let encoding = self.state.font.and_then(|f| self.prelude.fonts.get(&f).copied());
        if let Some(text) = self.decoder.take_pending(encoding) {
            self.push_text(text);
        }
    }

    fn push_text(&mut self, text: String) {
        let text = clean_text(&text);
        if text.is_empty() {
            return;
        }
        match self.state.capture {
            Capture::ListText => {
                if let Some(label) = &mut self.dest.listtext {
                    label.push_str(&text);
                }
            }
            Capture::FieldInstr => {
                if let Some(field) = self.dest.fields.last_mut() {
                    field.instr.push_str(&text);
                }
            }
            // The data of a picture is read as bytes, not as text.
            Capture::Pict => {}
            Capture::PropName => self.dest.prop_name.push_str(&text),
            Capture::PropValue => self.dest.prop_value.push_str(&text),
            Capture::Math => self.push_run(&text),
            Capture::None => {
                if self.visible() {
                    self.push_run(&text);
                }
            }
        }
    }

    fn push_run(&mut self, text: &str) {
        self.import.text(&mut self.inlines, text, self.state.style, self.state.link.as_ref());
    }

    /// Takes the paragraph that ends here.
    fn take_paragraph(&mut self) -> Paragraph {
        let inlines = std::mem::take(&mut self.inlines);
        let label = self.dest.listtext.take().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty());
        let kind = if let Some(style) = self.state.block {
            Kind::Block(style)
        } else if inlines_are_empty(&inlines) {
            Kind::Text
        } else {
            // A numbered heading counts in its list.
            let item = self.list_item(label.as_deref());
            match (self.state.outline, item) {
                (Some(level), item) => Kind::Heading {
                    level,
                    base: self.state.style_base,
                    number: item.filter(|i| i.key.marker.ordered()).map(|i| i.text.unwrap_or_else(|| i.key.marker.label(i.number))),
                },
                (None, Some(item)) => Kind::Item { level: self.state.ilvl, key: item.key, number: item.number },
                (None, None) => Kind::Text,
            }
        };
        Paragraph { kind, align: self.state.align, inlines }
    }

    fn end_paragraph(&mut self) {
        let paragraph = self.take_paragraph();
        if self.state.in_table {
            self.table.paragraph(self.state.itap, paragraph);
        } else {
            self.flush_top_table();
            self.body.paragraph(paragraph);
        }
    }

    /// Takes the table that has ended at the top level into the body.
    fn flush_top_table(&mut self) {
        self.close_open_rows();
        if let Some(table) = self.table.take_table(1) {
            self.body.block(table);
        }
    }

    /// The place of the paragraph in a list, if it is in one: `label` is what the file shows for it.
    fn list_item(&mut self, label: Option<&str>) -> Option<ListItem> {
        let level = self.state.ilvl;
        let shown = label.and_then(leading_number);
        if let Some(ls) = self.state.ls {
            let source = ListSource::Numbered(ls);
            if let Some(list) = self.prelude.lists.get(&ls) {
                let marker = list.levels.get(level)?.marker?;
                let (number, text) =
                    if marker.ordered() { self.counters.next_labeled(source, level, list)? } else { (0, None) };
                return Some(ListItem { key: ListKey { source, marker }, number, text });
            }
            // No list table behind the `\ls`: it is a numbered list if the label is a number.
            let marker = if shown.is_some() { MarkerKind::Decimal } else { MarkerKind::Bullet };
            return Some(ListItem { key: ListKey { source, marker }, number: shown.unwrap_or(0), text: None });
        }
        if let Some(marker) = self.state.legacy_list {
            // In the lists of Word 6 the label has the number.
            let source = ListSource::Unnumbered;
            let number = match shown {
                _ if !marker.ordered() => 0,
                Some(n) => {
                    self.counters.set(source, level, n);
                    n
                }
                None => self.counters.next(source, level, 1),
            };
            return Some(ListItem { key: ListKey { source, marker }, number, text: None });
        }
        // A label with no list says that it is a list paragraph (some producers leave out the `\ls`).
        label.map(|label| {
            let marker = if shown.is_some() { MarkerKind::Decimal } else { MarkerKind::Bullet };
            let key = ListKey { source: ListSource::LabelOnly, marker };
            ListItem { key, number: shown.unwrap_or(0), text: Some(label.to_owned()) }
        })
    }

    fn end_cell(&mut self, depth: usize) {
        let paragraph = self.take_paragraph();
        self.table.end_cell(depth, paragraph);
    }

    fn end_row(&mut self, depth: usize) {
        if self.table.has_pending_cell(depth) || !inlines_are_empty(&self.inlines) {
            self.end_cell(depth);
        }
        self.table.end_row(depth);
    }

    /// A row that has begun and has no `\row` is closed, and so are the tables nested in its cells: a file
    /// that is cut short, or a table that is followed by a paragraph outside it, keeps what it has.
    fn close_open_rows(&mut self) {
        for depth in (1..=self.table.depth()).rev() {
            if self.table.has_partial_row(depth) {
                self.end_row(depth);
            }
        }
        self.table.collapse_nested();
    }

    fn finish(mut self) -> Result<Imported, Error> {
        self.flush_top_table();
        self.import.finish(self.body.into_blocks())
    }
}
