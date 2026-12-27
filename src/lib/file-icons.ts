import {
  File,
  FileText,
  FileImage,
  FileCode,
  FileSpreadsheet,
  type LucideIcon,
} from "lucide-react";
import { getExtension } from "@/lib/path-utils";
import { TEXT_DOCUMENT_EXTENSIONS } from "@/lib/document-formats";

const IMAGE_EXTENSIONS = new Set([
  "jpg", "jpeg", "png", "gif", "webp", "avif", "svg", "bmp", "ico",
]);

const CODE_EXTENSIONS = new Set([
  "html", "htm", "xml", "json", "css", "js", "ts", "tsx", "jsx",
]);

const SPREADSHEET_EXTENSIONS = new Set(["csv", "xlsx", "xls"]);

const DOC_EXTENSIONS = new Set(["docx", "doc", "odt", "rtf", "pdf"]);

export function getFileIcon(filename: string): LucideIcon {
  const ext = getExtension(filename);
  if (TEXT_DOCUMENT_EXTENSIONS.includes(ext)) return FileText;
  if (IMAGE_EXTENSIONS.has(ext)) return FileImage;
  if (DOC_EXTENSIONS.has(ext)) return FileText;
  if (CODE_EXTENSIONS.has(ext)) return FileCode;
  if (SPREADSHEET_EXTENSIONS.has(ext)) return FileSpreadsheet;
  return File;
}

export function isImageFile(filename: string): boolean {
  return IMAGE_EXTENSIONS.has(getExtension(filename));
}

/**
 * Whether Lettera has a view for the file. Every file has one now: images,
 * documents, imports, and everything else in the code view.
 */
export function isOpenable(_filename: string): boolean {
  return true;
}
