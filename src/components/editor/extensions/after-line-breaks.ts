import { InputRule } from "@tiptap/core";

/**
 * Makes rules work also after a line break (Shift+Enter). Those of `**bold**` or
 * of 1/2 take the space before the first sign, and a line break is a space that
 * is not in the text, so they never matched there.
 */
export function afterLineBreaks(rules: InputRule[] | undefined): InputRule[] {
  return (rules ?? []).map((rule) => {
    const { find } = rule;
    if (!(find instanceof RegExp)) return rule;
    return new InputRule({
      find: (text) => {
        const line = text.lastIndexOf("\n", text.length - 2) + 1;
        const match = find.exec(text.slice(line));
        return match && { index: line + match.index, text: match[0], replaceWith: match[match.length - 1] };
      },
      handler: rule.handler,
    });
  });
}
