/**
 * The editor schema without the editor, for turning stored HTML into the
 * TipTap JSON the DOCX/ODT writers read. Mirrors the node and mark types
 * registered in TipTapEditor.tsx; behaviour-only extensions (placeholder,
 * typography, focus…) are left out because they add nothing to the schema.
 */
import { generateHTML, generateJSON, type Extensions, type JSONContent } from "@tiptap/core";
import Underline from "@tiptap/extension-underline";
import Link from "@tiptap/extension-link";
import Superscript from "@tiptap/extension-superscript";
import Subscript from "@tiptap/extension-subscript";
import TextAlign from "@tiptap/extension-text-align";
import TaskList from "@tiptap/extension-task-list";
import TaskItem from "@tiptap/extension-task-item";
import { TextStyle } from "@tiptap/extension-text-style";
import { Color } from "@tiptap/extension-color";
import { TableRow } from "@tiptap/extension-table-row";
import { ImageWithRelativeSrc } from "@/components/editor/extensions/ImageWithRelativeSrc";
import { LetteraStarterKit, LetteraHighlight } from "@/components/editor/extensions/MarkNesting";
import { Table } from "@/components/editor/extensions/Table";
import { TableCell } from "@/components/editor/extensions/TableCell";
import { TableHeader } from "@/components/editor/extensions/TableHeader";
import { MathBlock } from "@/components/editor/extensions/MathBlock";
import { MathInline } from "@/components/editor/extensions/MathInline";
import { MermaidDiagram } from "@/components/editor/extensions/MermaidDiagram";
import { Callout } from "@/components/editor/extensions/Callout";
import { FootnoteRef, FootnoteContent } from "@/components/editor/extensions/Footnote";
import { Variable } from "@/components/editor/extensions/Variable";
import { LayoutRow } from "@/components/editor/extensions/LayoutRow";
import { LayoutColumn } from "@/components/editor/extensions/LayoutColumn";
import type { DocNode } from "./export-document";

let extensions: Extensions | null = null;

function exportExtensions(): Extensions {
  extensions ??= [
    // The editor swaps StarterKit's code block for a highlighted one with the
    // same node name and HTML, so the plain one parses identically.
    LetteraStarterKit.configure({ link: false, underline: false }),
    Underline,
    LetteraHighlight.configure({ multicolor: true }),
    Link.configure({ openOnClick: false }),
    ImageWithRelativeSrc.configure({ inline: false, allowBase64: true }),
    Superscript,
    Subscript,
    TextAlign.configure({ types: ["heading", "paragraph"] }),
    TaskList,
    TaskItem.configure({ nested: true }),
    TextStyle,
    Color,
    Table,
    TableRow,
    TableCell,
    TableHeader,
    MathBlock,
    MathInline,
    MermaidDiagram,
    Callout,
    FootnoteRef,
    FootnoteContent,
    Variable,
    LayoutRow,
    LayoutColumn,
  ];
  return extensions;
}

export function htmlToExportJson(html: string): DocNode {
  return generateJSON(html, exportExtensions()) as DocNode;
}

/** The HTML that the editor would give for a document in its own JSON. */
export function exportJsonToHtml(json: JSONContent): string {
  return generateHTML(json, exportExtensions());
}
