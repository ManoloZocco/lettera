import { DOMSerializer, Fragment, type Node as ProseMirrorNode } from "@tiptap/pm/model";

/**
 * The HTML of the editor's document, the same string as editor.getHTML(),
 * built block by block. ProseMirror nodes never change: an edit replaces the
 * blocks it touches and keeps the others, so their HTML stays valid. After a
 * keystroke in a novel only the paragraph being written is serialized again,
 * instead of the whole book (about 20 ms at 150,000 words on a MacBook Air M1).
 *
 * renderHTML in Lettera's extensions depends only on the node and its
 * attributes, which is what makes the cache safe.
 */
const blockHtml = new WeakMap<ProseMirrorNode, string>();
let scratch: HTMLElement | null = null;

function container(): HTMLElement {
  // A document of its own, as TipTap's getHTML uses: images in it never load.
  scratch ??= document.implementation.createHTMLDocument().createElement("div");
  return scratch;
}

export function documentHtml(doc: ProseMirrorNode): string {
  const serializer = DOMSerializer.fromSchema(doc.type.schema);
  let html = "";
  doc.forEach((block) => {
    let part = blockHtml.get(block);
    if (part === undefined) {
      const box = container();
      box.appendChild(serializer.serializeFragment(Fragment.from(block)));
      part = box.innerHTML;
      box.replaceChildren();
      blockHtml.set(block, part);
    }
    html += part;
  });
  return html;
}
