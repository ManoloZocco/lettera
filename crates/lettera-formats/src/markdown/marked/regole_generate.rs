// @generated da scripts/marked/regole.ts (`bun run marked:regole`). Non modificare a mano.
//
// Le espressioni regolari di marked già espanse (grammatica GFM: `Lexer.rules.block.gfm`,
// `Lexer.rules.inline.gfm`, `tokenizer.rules.other`), con i flag con cui marked le crea.

use super::regole::Regola;

pub(super) const BLOCK_BLOCKQUOTE: Regola = Regola { nome: "block.blockquote", sorgente: r"^( {0,3}> ?(([^\n]+(?:\n(?! {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)| {0,3}#{1,6}(?:\s|$)| {0,3}>| {0,3}(?:`{3,}(?=[^`\n]*\n)|~{3,})[^\n]*\n| {0,3}(?:[*+-]|1[.)])[ \t]|<\/?(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?: +|\n|\/?>)|<(?:script|pre|style|textarea|!--)| +\n)[^\n]+)*)|[^\n]*)(?:\n|$))+", flag: "" };
pub(super) const BLOCK_CODE: Regola = Regola { nome: "block.code", sorgente: r"^((?: {4}| {0,3}\t)[^\n]+(?:\n(?:[ \t]*(?:\n|$))*)?)+", flag: "" };
pub(super) const BLOCK_DEF: Regola = Regola { nome: "block.def", sorgente: r#"^ {0,3}\[((?!\s*\])(?:\\[\s\S]|[^\[\]\\])+)\]: *(?:\n[ \t]*)?([^<\s][^\s]*|<.*?>)(?:(?: +(?:\n[ \t]*)?| *\n[ \t]*)((?:"(?:\\"?|[^"\\])*"|'[^'\n]*(?:\n[^'\n]+)*\n?'|\([^()]*\))))? *(?:\n+|$)"#, flag: "" };
pub(super) const BLOCK_FENCES: Regola = Regola { nome: "block.fences", sorgente: r"^ {0,3}(`{3,}(?=[^`\n]*(?:\n|$))|~{3,})([^\n]*)(?:\n|$)(?:|([\s\S]*?)(?:\n|$))(?: {0,3}\1[~`]* *(?=\n|$)|$)", flag: "" };
pub(super) const BLOCK_HEADING: Regola = Regola { nome: "block.heading", sorgente: r"^ {0,3}(#{1,6})(?=\s|$)(.*)(?:\n+|$)", flag: "" };
pub(super) const BLOCK_HR: Regola = Regola { nome: "block.hr", sorgente: r"^ {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)", flag: "" };
pub(super) const BLOCK_HTML: Regola = Regola { nome: "block.html", sorgente: r#"^ {0,3}(?:<(script|pre|style|textarea)[\s>][\s\S]*?(?:<\/\1>[^\n]*\n+|$)|<!--(?:-?>|[\s\S]*?(?:-->|$))[^\n]*(\n+|$)|<\?[\s\S]*?(?:\?>\n*|$)|<![A-Z][\s\S]*?(?:>\n*|$)|<!\[CDATA\[[\s\S]*?(?:\]\]>\n*|$)|<\/?(address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?: +|\n|\/?>)[\s\S]*?(?:(?:\n[ 	]*)+\n|$)|<(?!script|pre|style|textarea)([a-z][\w-]*)(?: +[a-zA-Z:_][\w.:-]*(?: *= *"[^"\n]*"| *= *'[^'\n]*'| *= *[^\s"'=<>`]+)?)*? *\/?>(?=[ \t]*(?:\n|$))[\s\S]*?(?:(?:\n[ 	]*)+\n|$)|<\/(?!script|pre|style|textarea)[a-z][\w-]*\s*>(?=[ \t]*(?:\n|$))[\s\S]*?(?:(?:\n[ 	]*)+\n|$))"#, flag: "i" };
pub(super) const BLOCK_LHEADING: Regola = Regola { nome: "block.lheading", sorgente: r"^(?! {0,3}(?:[*+-]|\d{1,9}[.)]) |(?: {4}| {0,3}\t)| {0,3}(?:`{3,}|~{3,})| {0,3}>| {0,3}#{1,6}| {0,3}<[^\n>]+>\n| {0,3}\|?(?:[:\- ]*\|)+[\:\- ]*\n)((?:.|\n(?!\s*?\n| {0,3}(?:[*+-]|\d{1,9}[.)]) |(?: {4}| {0,3}\t)| {0,3}(?:`{3,}|~{3,})| {0,3}>| {0,3}#{1,6}| {0,3}<[^\n>]+>\n| {0,3}\|?(?:[:\- ]*\|)+[\:\- ]*\n))+?)\n {0,3}(=+|-+) *(?:\n+|$)", flag: "" };
pub(super) const BLOCK_LIST: Regola = Regola { nome: "block.list", sorgente: r"^( {0,3}(?:[*+-]|\d{1,9}[.)]))([ \t][^\n]+?)?(?:\n|$)", flag: "" };
pub(super) const BLOCK_NEWLINE: Regola = Regola { nome: "block.newline", sorgente: r"^(?:[ \t]*(?:\n|$))+", flag: "" };
pub(super) const BLOCK_PARAGRAPH: Regola = Regola { nome: "block.paragraph", sorgente: r"^([^\n]+(?:\n(?! {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)| {0,3}#{1,6}(?:\s|$)| {0,3}>| {0,3}(?:`{3,}(?=[^`\n]*\n)|~{3,})[^\n]*\n| {0,3}(?:[*+-]|1[.)])[ \t]|<\/?(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?: +|\n|\/?>)|<(?:script|pre|style|textarea|!--)| *([^\n ].*)\n {0,3}((?:\| *)?:?-+:? *(?:\| *:?-+:? *)*(?:\| *)?)(?:\n((?:(?! *\n| {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)| {0,3}#{1,6}(?:\s|$)| {0,3}>|(?: {4}| {0,3}	)[^\n]| {0,3}(?:`{3,}(?=[^`\n]*\n)|~{3,})[^\n]*\n| {0,3}(?:[*+-]|1[.)])[ \t]|<\/?(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?: +|\n|\/?>)|<(?:script|pre|style|textarea|!--)).*(?:\n|$))*)\n*|$)| +\n)[^\n]+)*)", flag: "" };
pub(super) const BLOCK_TABLE: Regola = Regola { nome: "block.table", sorgente: r"^ *([^\n ].*)\n {0,3}((?:\| *)?:?-+:? *(?:\| *:?-+:? *)*(?:\| *)?)(?:\n((?:(?! *\n| {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)| {0,3}#{1,6}(?:\s|$)| {0,3}>|(?: {4}| {0,3}	)[^\n]| {0,3}(?:`{3,}(?=[^`\n]*\n)|~{3,})[^\n]*\n| {0,3}(?:[*+-]|1[.)])[ \t]|<\/?(?:address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul)(?: +|\n|\/?>)|<(?:script|pre|style|textarea|!--)).*(?:\n|$))*)\n*|$)", flag: "" };
pub(super) const BLOCK_TEXT: Regola = Regola { nome: "block.text", sorgente: r"^[^\n]+", flag: "" };

pub(super) const INLINE_BACKPEDAL: Regola = Regola { nome: "inline._backpedal", sorgente: r#"(?:[^?!.,:;*_'"~()&]+|\([^)]*\)|&(?![a-zA-Z0-9]+;$)|[?!.,:;*_'"~)]+(?!$))+"#, flag: "" };
pub(super) const INLINE_ANY_PUNCTUATION: Regola = Regola { nome: "inline.anyPunctuation", sorgente: r"\\([\p{P}\p{S}])", flag: "gu" };
pub(super) const INLINE_AUTOLINK: Regola = Regola { nome: "inline.autolink", sorgente: r"^<([a-zA-Z][a-zA-Z0-9+.-]{1,31}:[^\s\x00-\x1f<>]*|[a-zA-Z0-9.!#$%&'*+/=?_`{|}~-]+(@)[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)+(?![-_]))>", flag: "" };
pub(super) const INLINE_BLOCK_SKIP: Regola = Regola { nome: "inline.blockSkip", sorgente: r"\[(?:[^\[\]`]|(?<a>`+)[^`]+\k<a>(?!`))*?\]\((?:\\[\s\S]|[^\\\(\)]|\((?:\\[\s\S]|[^\\\(\)])*\))*\)|(?<!`)()(?<b>`+)[^`]+\k<b>(?!`)|<(?! )[^<>]*?>", flag: "g" };
pub(super) const INLINE_BR: Regola = Regola { nome: "inline.br", sorgente: r"^( {2,}|\\)\n(?!\s*$)", flag: "" };
pub(super) const INLINE_CODE: Regola = Regola { nome: "inline.code", sorgente: r"^(`+)([^`]|[^`][\s\S]*?[^`])\1(?!`)", flag: "" };
pub(super) const INLINE_DEL: Regola = Regola { nome: "inline.del", sorgente: r"^(~~?)(?=[^\s~])((?:\\[\s\S]|[^\\])*?(?:\\[\s\S]|[^\s~\\]))\1(?=[^~]|$)", flag: "" };
pub(super) const INLINE_DEL_LDELIM: Regola = Regola { nome: "inline.delLDelim", sorgente: r"^~~?(?:((?!~)[\p{P}\p{S}])|[^\s~])", flag: "u" };
pub(super) const INLINE_DEL_RDELIM: Regola = Regola { nome: "inline.delRDelim", sorgente: r"^[^~]+(?=[^~])|(?!~)[\p{P}\p{S}](~~?)(?=[\s]|$)|[^\s\p{P}\p{S}](~~?)(?!~)(?=[\s\p{P}\p{S}]|$)|(?!~)[\s\p{P}\p{S}](~~?)(?=[^\s\p{P}\p{S}])|[\s](~~?)(?!~)(?=[\p{P}\p{S}])|(?!~)[\p{P}\p{S}](~~?)(?!~)(?=[\p{P}\p{S}])|[^\s\p{P}\p{S}](~~?)(?=[^\s\p{P}\p{S}])", flag: "gu" };
pub(super) const INLINE_EM_STRONG_LDELIM: Regola = Regola { nome: "inline.emStrongLDelim", sorgente: r"^(?:\*+(?:((?!\*)(?!~)[\p{P}\p{S}])|([^\s*]))?)|^_+(?:((?!_)(?!~)[\p{P}\p{S}])|([^\s_]))?", flag: "u" };
pub(super) const INLINE_EM_STRONG_RDELIM_AST: Regola = Regola { nome: "inline.emStrongRDelimAst", sorgente: r"^[^_*]*?__[^_*]*?\*[^_*]*?(?=__)|[^*]+(?=[^*])|(?!\*)(?!~)[\p{P}\p{S}](\*+)(?=[\s]|$)|(?:[^\s\p{P}\p{S}]|~)(\*+)(?!\*)(?=(?!~)[\s\p{P}\p{S}]|$)|(?!\*)(?!~)[\s\p{P}\p{S}](\*+)(?=(?:[^\s\p{P}\p{S}]|~))|[\s](\*+)(?!\*)(?=(?!~)[\p{P}\p{S}])|(?!\*)(?!~)[\p{P}\p{S}](\*+)(?!\*)(?=(?!~)[\p{P}\p{S}])|(?:[^\s\p{P}\p{S}]|~)(\*+)(?=(?:[^\s\p{P}\p{S}]|~))", flag: "gu" };
pub(super) const INLINE_EM_STRONG_RDELIM_UND: Regola = Regola { nome: "inline.emStrongRDelimUnd", sorgente: r"^[^_*]*?\*\*[^_*]*?_[^_*]*?(?=\*\*)|[^_]+(?=[^_])|(?!_)[\p{P}\p{S}](_+)(?=[\s]|$)|[^\s\p{P}\p{S}](_+)(?!_)(?=[\s\p{P}\p{S}]|$)|(?!_)[\s\p{P}\p{S}](_+)(?=[^\s\p{P}\p{S}])|[\s](_+)(?!_)(?=[\p{P}\p{S}])|(?!_)[\p{P}\p{S}](_+)(?!_)(?=[\p{P}\p{S}])", flag: "gu" };
pub(super) const INLINE_ESCAPE: Regola = Regola { nome: "inline.escape", sorgente: r##"^\\([!"#$%&'()*+,\-./:;<=>?@\[\]\\^_`{|}~])"##, flag: "" };
pub(super) const INLINE_LINK: Regola = Regola { nome: "inline.link", sorgente: r#"^!?\[((?:\[(?:\\[\s\S]|[^\[\]\\])*\]|\\[\s\S]|`+(?!`)[^`]*?`+(?!`)|``+(?=\])|[^\[\]\\`])*?)\]\(\s*(<(?:\\.|[^\n<>\\])+>|[^ \t\n\x00-\x1f]*)(?:(?:[ \t]+(?:\n[ \t]*)?|\n[ \t]*)("(?:\\"?|[^"\\])*"|'(?:\\'?|[^'\\])*'|\((?:\\\)?|[^)\\])*\)))?\s*\)"#, flag: "" };
pub(super) const INLINE_NOLINK: Regola = Regola { nome: "inline.nolink", sorgente: r"^!?\[((?!\s*\])(?:\\[\s\S]|[^\[\]\\])+)\](?:\[\])?", flag: "" };
pub(super) const INLINE_PUNCTUATION: Regola = Regola { nome: "inline.punctuation", sorgente: r"^((?![*_])[\s\p{P}\p{S}])", flag: "u" };
pub(super) const INLINE_REFLINK: Regola = Regola { nome: "inline.reflink", sorgente: r"^!?\[((?:\[(?:\\[\s\S]|[^\[\]\\])*\]|\\[\s\S]|`+(?!`)[^`]*?`+(?!`)|``+(?=\])|[^\[\]\\`])*?)\]\[((?!\s*\])(?:\\[\s\S]|[^\[\]\\])+)\]", flag: "" };
pub(super) const INLINE_REFLINK_SEARCH: Regola = Regola { nome: "inline.reflinkSearch", sorgente: r"!?\[((?:\[(?:\\[\s\S]|[^\[\]\\])*\]|\\[\s\S]|`+(?!`)[^`]*?`+(?!`)|``+(?=\])|[^\[\]\\`])*?)\]\[((?!\s*\])(?:\\[\s\S]|[^\[\]\\])+)\]|!?\[((?!\s*\])(?:\\[\s\S]|[^\[\]\\])+)\](?:\[\])?(?!\()", flag: "g" };
pub(super) const INLINE_TAG: Regola = Regola { nome: "inline.tag", sorgente: r#"^<!--(?:-?>|[\s\S]*?-->)|^<\/[a-zA-Z][\w:-]*\s*>|^<[a-zA-Z][\w-]*(?:\s+[a-zA-Z:_][\w.:-]*(?:\s*=\s*"[^"]*"|\s*=\s*'[^']*'|\s*=\s*[^\s"'=<>`]+)?)*?\s*\/?>|^<\?[\s\S]*?\?>|^<![a-zA-Z]+\s[\s\S]*?>|^<!\[CDATA\[[\s\S]*?\]\]>"#, flag: "" };
pub(super) const INLINE_TEXT: Regola = Regola { nome: "inline.text", sorgente: r"^([`~]+|[^`~])(?:(?= {2,}\n)|(?=[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]+@)|[\s\S]*?(?:(?=[\\<!\[`*~_]|\b_|[hH][tT][tT][pP][sS]?|[fF][tT][pP]:\/\/|www\.|$)|[^ ](?= {2,}\n)|[^a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-](?=[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]+@)))", flag: "" };
pub(super) const INLINE_URL: Regola = Regola { nome: "inline.url", sorgente: r"^((?:[hH][tT][tT][pP][sS]?|[fF][tT][pP]):\/\/|www\.)(?:[a-zA-Z0-9\-]+\.?)+[^\s<]*|^[A-Za-z0-9._+-]+(@)[a-zA-Z0-9-_]+(?:\.[a-zA-Z0-9-_]*[a-zA-Z0-9])+(?![-_])", flag: "" };

pub(super) const OTHER_CODE_REMOVE_INDENT: Regola = Regola { nome: "other.codeRemoveIndent", sorgente: r"^(?: {1,4}| {0,3}\t)", flag: "gm" };
pub(super) const OTHER_OUTPUT_LINK_REPLACE: Regola = Regola { nome: "other.outputLinkReplace", sorgente: r"\\([\[\]])", flag: "g" };
pub(super) const OTHER_INDENT_CODE_COMPENSATION: Regola = Regola { nome: "other.indentCodeCompensation", sorgente: r"^(\s+)(?:```)", flag: "" };
pub(super) const OTHER_BEGINNING_SPACE: Regola = Regola { nome: "other.beginningSpace", sorgente: r"^\s+", flag: "" };
pub(super) const OTHER_ENDING_HASH: Regola = Regola { nome: "other.endingHash", sorgente: r"#$", flag: "" };
pub(super) const OTHER_STARTING_SPACE_CHAR: Regola = Regola { nome: "other.startingSpaceChar", sorgente: r"^ ", flag: "" };
pub(super) const OTHER_ENDING_SPACE_CHAR: Regola = Regola { nome: "other.endingSpaceChar", sorgente: r" $", flag: "" };
pub(super) const OTHER_NON_SPACE_CHAR: Regola = Regola { nome: "other.nonSpaceChar", sorgente: r"[^ ]", flag: "" };
pub(super) const OTHER_NEW_LINE_CHAR_GLOBAL: Regola = Regola { nome: "other.newLineCharGlobal", sorgente: r"\n", flag: "g" };
pub(super) const OTHER_TAB_CHAR_GLOBAL: Regola = Regola { nome: "other.tabCharGlobal", sorgente: r"\t", flag: "g" };
pub(super) const OTHER_MULTIPLE_SPACE_GLOBAL: Regola = Regola { nome: "other.multipleSpaceGlobal", sorgente: r"\s+", flag: "g" };
pub(super) const OTHER_BLANK_LINE: Regola = Regola { nome: "other.blankLine", sorgente: r"^[ \t]*$", flag: "" };
pub(super) const OTHER_DOUBLE_BLANK_LINE: Regola = Regola { nome: "other.doubleBlankLine", sorgente: r"\n[ \t]*\n[ \t]*$", flag: "" };
pub(super) const OTHER_BLOCKQUOTE_START: Regola = Regola { nome: "other.blockquoteStart", sorgente: r"^ {0,3}>", flag: "" };
pub(super) const OTHER_BLOCKQUOTE_SETEXT_REPLACE: Regola = Regola { nome: "other.blockquoteSetextReplace", sorgente: r"\n {0,3}((?:=+|-+) *)(?=\n|$)", flag: "g" };
pub(super) const OTHER_BLOCKQUOTE_SETEXT_REPLACE2: Regola = Regola { nome: "other.blockquoteSetextReplace2", sorgente: r"^ {0,3}>[ \t]?", flag: "gm" };
pub(super) const OTHER_LIST_REPLACE_NESTING: Regola = Regola { nome: "other.listReplaceNesting", sorgente: r"^ {1,4}(?=( {4})*[^ ])", flag: "g" };
pub(super) const OTHER_LIST_IS_TASK: Regola = Regola { nome: "other.listIsTask", sorgente: r"^\[[ xX]\] +\S", flag: "" };
pub(super) const OTHER_LIST_REPLACE_TASK: Regola = Regola { nome: "other.listReplaceTask", sorgente: r"^\[[ xX]\] +", flag: "" };
pub(super) const OTHER_LIST_TASK_CHECKBOX: Regola = Regola { nome: "other.listTaskCheckbox", sorgente: r"\[[ xX]\]", flag: "" };
pub(super) const OTHER_ANY_LINE: Regola = Regola { nome: "other.anyLine", sorgente: r"\n.*\n", flag: "" };
pub(super) const OTHER_HREF_BRACKETS: Regola = Regola { nome: "other.hrefBrackets", sorgente: r"^<(.*)>$", flag: "" };
pub(super) const OTHER_TABLE_DELIMITER: Regola = Regola { nome: "other.tableDelimiter", sorgente: r"[:|]", flag: "" };
pub(super) const OTHER_TABLE_ALIGN_CHARS: Regola = Regola { nome: "other.tableAlignChars", sorgente: r"^\||\| *$", flag: "g" };
pub(super) const OTHER_TABLE_ROW_BLANK_LINE: Regola = Regola { nome: "other.tableRowBlankLine", sorgente: r"\n[ \t]*$", flag: "" };
pub(super) const OTHER_TABLE_ALIGN_RIGHT: Regola = Regola { nome: "other.tableAlignRight", sorgente: r"^ *-+: *$", flag: "" };
pub(super) const OTHER_TABLE_ALIGN_CENTER: Regola = Regola { nome: "other.tableAlignCenter", sorgente: r"^ *:-+: *$", flag: "" };
pub(super) const OTHER_TABLE_ALIGN_LEFT: Regola = Regola { nome: "other.tableAlignLeft", sorgente: r"^ *:-+ *$", flag: "" };
pub(super) const OTHER_START_ATAG: Regola = Regola { nome: "other.startATag", sorgente: r"^<a ", flag: "i" };
pub(super) const OTHER_END_ATAG: Regola = Regola { nome: "other.endATag", sorgente: r"^<\/a>", flag: "i" };
pub(super) const OTHER_START_PRE_SCRIPT_TAG: Regola = Regola { nome: "other.startPreScriptTag", sorgente: r"^<(pre|code|kbd|script)(\s|>)", flag: "i" };
pub(super) const OTHER_END_PRE_SCRIPT_TAG: Regola = Regola { nome: "other.endPreScriptTag", sorgente: r"^<\/(pre|code|kbd|script)(\s|>)", flag: "i" };
pub(super) const OTHER_START_ANGLE_BRACKET: Regola = Regola { nome: "other.startAngleBracket", sorgente: r"^<", flag: "" };
pub(super) const OTHER_END_ANGLE_BRACKET: Regola = Regola { nome: "other.endAngleBracket", sorgente: r">$", flag: "" };
pub(super) const OTHER_PEDANTIC_HREF_TITLE: Regola = Regola { nome: "other.pedanticHrefTitle", sorgente: r#"^([^'"]*[^\s])\s+(['"])(.*)\2"#, flag: "" };
pub(super) const OTHER_UNICODE_ALPHA_NUMERIC: Regola = Regola { nome: "other.unicodeAlphaNumeric", sorgente: r"[\p{L}\p{N}]", flag: "u" };
pub(super) const OTHER_ESCAPE_TEST: Regola = Regola { nome: "other.escapeTest", sorgente: r#"[&<>"']"#, flag: "" };
pub(super) const OTHER_ESCAPE_REPLACE: Regola = Regola { nome: "other.escapeReplace", sorgente: r#"[&<>"']"#, flag: "g" };
pub(super) const OTHER_ESCAPE_TEST_NO_ENCODE: Regola = Regola { nome: "other.escapeTestNoEncode", sorgente: r#"[<>"']|&(?!(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);)"#, flag: "" };
pub(super) const OTHER_ESCAPE_REPLACE_NO_ENCODE: Regola = Regola { nome: "other.escapeReplaceNoEncode", sorgente: r#"[<>"']|&(?!(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);)"#, flag: "g" };
pub(super) const OTHER_CARET: Regola = Regola { nome: "other.caret", sorgente: r"(^|[^\[])\^", flag: "g" };
pub(super) const OTHER_PERCENT_DECODE: Regola = Regola { nome: "other.percentDecode", sorgente: r"%25", flag: "g" };
pub(super) const OTHER_FIND_PIPE: Regola = Regola { nome: "other.findPipe", sorgente: r"\|", flag: "g" };
pub(super) const OTHER_SPLIT_PIPE: Regola = Regola { nome: "other.splitPipe", sorgente: r" \|", flag: "" };
pub(super) const OTHER_SLASH_PIPE: Regola = Regola { nome: "other.slashPipe", sorgente: r"\\\|", flag: "g" };
pub(super) const OTHER_CARRIAGE_RETURN: Regola = Regola { nome: "other.carriageReturn", sorgente: r"\r\n|\r", flag: "g" };
pub(super) const OTHER_SPACE_LINE: Regola = Regola { nome: "other.spaceLine", sorgente: r"^ +$", flag: "gm" };
pub(super) const OTHER_NOT_SPACE_START: Regola = Regola { nome: "other.notSpaceStart", sorgente: r"^\S*", flag: "" };
pub(super) const OTHER_ENDING_NEWLINE: Regola = Regola { nome: "other.endingNewline", sorgente: r"\n$", flag: "" };

