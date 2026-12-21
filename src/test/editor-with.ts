import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";

/** An editor holding `html`, not mounted: for tests of what reads the live document. */
export function editorWith(html: string): Editor {
  return new Editor({ extensions: [StarterKit], content: html });
}
