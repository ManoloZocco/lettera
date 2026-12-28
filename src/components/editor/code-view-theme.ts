import { EditorView } from "@codemirror/view";
import { HighlightStyle } from "@codemirror/language";
import { tags as t } from "@lezer/highlight";

/** Syntax colours from the same `--syn-*` tokens as code blocks, so both themes match. */
export const codeViewHighlightStyle = HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.modifier, t.definitionKeyword], color: "var(--syn-keyword)" },
  { tag: [t.string, t.special(t.string), t.regexp, t.attributeValue], color: "var(--syn-string)" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--syn-number)" },
  { tag: [t.typeName, t.className, t.standard(t.variableName), t.namespace], color: "var(--syn-builtin)" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "var(--syn-function)" },
  { tag: [t.variableName, t.propertyName, t.attributeName, t.labelName], color: "var(--syn-variable)" },
  { tag: [t.meta, t.processingInstruction, t.heading, t.tagName, t.angleBracket], color: "var(--syn-meta)" },
  { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], color: "var(--syn-comment, var(--muted-foreground))", fontStyle: "italic" },
  { tag: t.invalid, color: "var(--destructive)" },
]);

export const codeViewTheme = EditorView.theme({
  "&": {
    height: "100%",
    backgroundColor: "var(--background)",
    color: "var(--foreground)",
    fontSize: "13px",
  },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55" },
  ".cm-content": { caretColor: "var(--foreground)", padding: "12px 0" },
  ".cm-gutters": {
    backgroundColor: "var(--background)",
    color: "var(--muted-foreground)",
    border: "none",
    paddingLeft: "8px",
  },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--foreground) 4%, transparent)" },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--foreground)" },
  "&.cm-focused .cm-cursor": { borderLeftColor: "var(--foreground)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "color-mix(in srgb, var(--primary) 25%, transparent)",
  },
  ".cm-panels": { backgroundColor: "var(--popover)", color: "var(--foreground)" },
  // Without `&` those of CodeMirror win, that are for a light page whatever the theme.
  "& .cm-panels-top": { borderBottom: "1px solid var(--border)" },
  "& .cm-panels-bottom": { borderTop: "1px solid var(--border)" },
  "& .cm-textfield": {
    backgroundColor: "var(--background)",
    color: "var(--foreground)",
    border: "1px solid var(--border)",
    borderRadius: "4px",
  },
  "& .cm-textfield::placeholder": { color: "var(--muted-foreground)" },
  "& .cm-button": {
    backgroundImage: "none",
    backgroundColor: "color-mix(in srgb, var(--foreground) 10%, transparent)",
    color: "var(--foreground)",
    border: "1px solid var(--border)",
    borderRadius: "4px",
    "&:active": { backgroundImage: "none", backgroundColor: "color-mix(in srgb, var(--foreground) 20%, transparent)" },
  },
  "& .cm-panel.cm-search [name=close], & .cm-dialog-close": { color: "var(--muted-foreground)" },
  ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--primary) 20%, transparent)" },
});
