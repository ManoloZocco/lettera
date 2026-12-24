import Link from "@tiptap/extension-link";
import { skipMarked } from "./paste-rules";

/**
 * TipTap's link, which turns the addresses in a pasted text into links, except
 * where there is one already: the text «esempio.it» of a link to a page of that
 * site would otherwise become a link to its home page.
 */
export const LetteraLink = Link.extend({
  addPasteRules() {
    return (this.parent?.() ?? []).map((rule) => skipMarked(rule, ["link"]));
  },
});
