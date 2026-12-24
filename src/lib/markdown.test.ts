import { describe, it, expect } from 'vitest';
import { markdownToHtml, htmlToMarkdown, sanitizeStoredHtml, resolveImagePaths, markdownToRichTab, startInParagraph } from './markdown';

// marked asks each block extension where it could start in the rest of the
// document, once per block: searching the whole rest made opening a novel
// quadratic (2,000 paragraphs, 0.9 MB: 428 ms instead of 43). A start past the
// first blank line cannot cut the paragraph being read, so the search stops there.
describe('startInParagraph', () => {
  it('finds the mark inside the current paragraph', () => {
    expect(startInParagraph('Testo\n::: layout-row\n', /:::/)).toBe(6);
  });

  it('does not look past the first blank line', () => {
    expect(startInParagraph('Testo\n\n::: layout-row\n', /:::/)).toBeUndefined();
    expect(startInParagraph('Testo\n   \n[^1]: nota', /\[\^[\w-]+\]:/)).toBeUndefined();
  });

  it('searches the whole text when there is no blank line', () => {
    expect(startInParagraph('a\nb\n[^1]: nota', /\[\^[\w-]+\]:/)).toBe(4);
  });
});

describe('a table inside a cell', () => {
  const table = (...rows: string[][]) =>
    `<table><tbody>${rows.map((row) => `<tr>${row.map((cell) => `<td>${cell}</td>`).join('')}</tr>`).join('')}</tbody></table>`;

  it('is written once, a line of the cell for each of its rows', () => {
    const inner = table(['<p>uno</p>', '<p>due</p>'], ['<p>tre</p>', table(['<p>quattro</p>'])]);
    const md = htmlToMarkdown(table([`<p>prima</p>${inner}`, '<p>accanto</p>'], ['<p>sotto</p>', '<p>a|b</p>']));
    expect(md.split('\n').slice(2).map((line) => line.replace(/ +/g, ' '))).toEqual([
      '| prima<br>uno \\| due<br>tre \\| quattro | accanto |',
      '| sotto | a\\|b |',
    ]);
    expect(htmlToMarkdown(markdownToHtml(md))).toBe(md);
  });
});

describe('sanitizeStoredHtml', () => {
  it('strips script elements from stored HTML documents', () => {
    const out = sanitizeStoredHtml('<p>ok</p><script>window.x=1</script>');
    expect(out).toContain('<p>ok</p>');
    expect(out.toLowerCase()).not.toContain('<script');
  });

  it('strips inline event-handler attributes', () => {
    const out = sanitizeStoredHtml('<img src="a.png" onerror="window.x=1">');
    expect(out.toLowerCase()).not.toContain('onerror');
  });

  it('preserves legitimate formatting and editor data attributes', () => {
    const out = sanitizeStoredHtml('<p data-text-align="center"><strong>hi</strong></p>');
    expect(out).toContain('<strong>hi</strong>');
    expect(out).toContain('data-text-align="center"');
  });

  it('returns empty string for blank input', () => {
    expect(sanitizeStoredHtml('   ')).toBe('');
  });
});

describe('markdownToHtml', () => {
  it('should correctly render legitimate Markdown', () => {
    const md = '# Title\n\n**Bold** and *italics*.';
    const html = markdownToHtml(md);
    expect(html).toContain('<h1>Title</h1>');
    expect(html).toContain('<strong>Bold</strong>');
    expect(html).toContain('<em>italics</em>');
  });

  it('should strip script tags from Markdown', () => {
    const md = 'Hello <script>alert("xss")</script>';
    const html = markdownToHtml(md);
    expect(html).not.toContain('<script>');
    expect(html).not.toContain('alert("xss")');
    expect(html).toBe('<p>Hello </p>\n');
  });

  it('should strip event handlers from Markdown HTML', () => {
    const md2 = '<img src="x" onerror="alert(1)">';
    const html = markdownToHtml(md2);
    expect(html).not.toContain('onerror');
    expect(html.trim()).toBe('<img src="x">');
  });

  it('should strip javascript: links from Markdown', () => {
    const md = '[Link](javascript:alert(1))';
    const html = markdownToHtml(md);
    expect(html).not.toContain('javascript:');
    // DOMPurify usually removes the href if it's invalid or sets it to about:blank/empty
    expect(html).not.toContain('href="javascript:');
  });

  it('should parse GFM task list checkboxes into TipTap taskItem markup', () => {
    const md = '- [x] Fatto\n- [ ] Da fare';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="taskList"');
    expect(html).toContain('data-type="taskItem"');
    expect(html).toContain('data-checked="true"');
    expect(html).toContain('data-checked="false"');
    expect(html).toContain('Fatto');
    expect(html).toContain('Da fare');
  });

  it('should parse checkboxes nested inside another list unchanged in nesting level', () => {
    const md = '1. Passo\n   - [x] Sotto-task fatto\n   - [ ] Sotto-task da fare';
    const html = markdownToHtml(md);
    const taskItemCount = (html.match(/data-type="taskItem"/g) || []).length;
    expect(taskItemCount).toBe(2);
    expect(html).toContain('data-checked="true"');
    expect(html).toContain('data-checked="false"');
  });

  it('should round-trip nested task checkboxes: MD → HTML → MD preserves checked state', () => {
    const md = '1. Passo\n   - [x] Sotto-task fatto\n   - [ ] Sotto-task da fare';
    const html = markdownToHtml(md);
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('[x] Sotto-task fatto');
    expect(backToMd).toContain('[ ] Sotto-task da fare');
  });

  it('should preserve custom extensions (callouts)', () => {
    const md = '> [!info]\n> This is a callout';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="callout"');
    expect(html).toContain('data-callout-type="info"');
    expect(html).toContain('This is a callout');
  });

  it('should parse callouts with a title after the type marker (Obsidian-style)', () => {
    const md = '> [!warning] Attenzione\n> Rischio di overflow.';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="callout"');
    expect(html).toContain('data-callout-type="warning"');
    expect(html).toContain('Attenzione');
    expect(html).toContain('Rischio di overflow.');
    // must not fall back to literal blockquote text
    expect(html).not.toContain('[!warning]');
  });

  it('should preserve custom extensions (math)', () => {
    const md = '$$\nE = mc^2\n$$';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="math-block"');
    expect(html).toContain('E = mc^2');
  });

  it('should parse superscript ^text^', () => {
    const md = 'E = mc^2^';
    const html = markdownToHtml(md);
    expect(html).toContain('<sup>2</sup>');
  });

  it('should parse subscript ~text~', () => {
    const md = 'H~2~O';
    const html = markdownToHtml(md);
    expect(html).toContain('<sub>2</sub>');
  });

  it('should not confuse subscript with strikethrough ~~text~~', () => {
    const md = '~~barrato~~';
    const html = markdownToHtml(md);
    expect(html).toContain('<del>barrato</del>');
    expect(html).not.toContain('<sub>');
  });

  it('should parse footnote definitions without double numbering', () => {
    const md = 'Testo[^1].\n\n[^1]: Questa è la nota.';
    const html = markdownToHtml(md);
    // Should contain footnote content div, not an ordered list
    expect(html).toContain('data-footnote-content');
    expect(html).not.toMatch(/<ol>/);
    expect(html).not.toMatch(/<li>/);
  });

  it('should parse footnotes with alphanumeric labels, not just digits', () => {
    const md = 'Testo di rischio[^rischio].\n\n[^rischio]: Nota di rischio alto.';
    const html = markdownToHtml(md);
    expect(html).toContain('data-footnote-ref');
    expect(html).toContain('data-footnote-content');
    expect(html).toContain('Nota di rischio alto.');
    // must not fall back to literal bracket text
    expect(html).not.toContain('[^rischio]');
    // the visible marker/back-ref must be a real sequential number, not the
    // raw label or NaN (TipTap's FootnoteRef parseHTML does parseInt() on it)
    expect(html).toContain('lettera-footnote-ref">1<');
    expect(html).toContain('lettera-footnote-back">1. <');
    expect(html).not.toContain('NaN');
  });

  it('should render inline formatting inside footnote definitions', () => {
    const md = 'Testo[^1].\n\n[^1]: Nota con **grassetto**, `codice` e [link](https://example.com).';
    const html = markdownToHtml(md);
    expect(html).toContain('<strong>grassetto</strong>');
    expect(html).toContain('<code>codice</code>');
    expect(html).toContain('<a href="https://example.com">link</a>');
    // must not leak literal markdown syntax
    expect(html).not.toContain('**grassetto**');
  });

  it('should preserve inline formatting in footnote definitions on export round-trip', () => {
    const md = 'Testo[^1].\n\n[^1]: Nota con **grassetto** e `codice`.';
    const html = markdownToHtml(md);
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('**grassetto**');
    expect(backToMd).toContain('`codice`');
  });

  it('should handle multiple footnotes', () => {
    const md = 'A[^1] e B[^2].\n\n[^1]: Prima nota.\n[^2]: Seconda nota.';
    const html = markdownToHtml(md);
    expect(html).toContain('data-footnote-id="fn-loaded-1"');
    expect(html).toContain('data-footnote-id="fn-loaded-2"');
    // Two footnote content blocks, not list items
    const fnContentCount = (html.match(/data-footnote-content/g) || []).length;
    // 2 refs + 2 defs = 4 occurrences of data-footnote
    expect(fnContentCount).toBeGreaterThanOrEqual(2);
  });

  it('should render inline formatting inside ==highlight==', () => {
    const md = '==testo con **grassetto** e *corsivo*==';
    const html = markdownToHtml(md);
    expect(html).toContain('<mark>');
    expect(html).toContain('<strong>grassetto</strong>');
    expect(html).toContain('<em>corsivo</em>');
  });

  it('should parse markdown tables to HTML tables', () => {
    const md = '| A | B |\n|---|---|\n| 1 | 2 |';
    const html = markdownToHtml(md);
    console.log('TABLE HTML:', html);
    expect(html).toContain('<table>');
    expect(html).toContain('<th>');
    expect(html).toContain('<td>');
  });

  it('should round-trip tables: MD → HTML → MD preserves pipe syntax', () => {
    const md = '| A | B |\n|---|---|\n| 1 | 2 |';
    const html = markdownToHtml(md);
    const backToMd = htmlToMarkdown(html);
    // Should contain pipe table syntax
    expect(backToMd).toContain('|');
    expect(backToMd).toContain('---');
    expect(backToMd).toContain('A');
    expect(backToMd).toContain('B');
    expect(backToMd).toContain('1');
    expect(backToMd).toContain('2');
    // Should re-parse to HTML table
    const html2 = markdownToHtml(backToMd);
    expect(html2).toContain('<table>');
  });

  it('should round-trip inline math: MD → HTML → MD preserves LaTeX', () => {
    const md = 'Formula $e^{i\\pi} + 1 = 0$ qui.';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="math-inline"');
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('$e^{i\\pi} + 1 = 0$');
  });

  it('should round-trip block math: MD → HTML → MD preserves LaTeX backslashes', () => {
    const md = '$$\n\\mathbf{F} = m\\mathbf{a}\n$$';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="math-block"');
    const backToMd = htmlToMarkdown(html);
    // Backslashes must survive
    expect(backToMd).toContain('\\mathbf{F}');
    expect(backToMd).toContain('\\mathbf{a}');
    expect(backToMd).toContain('$$');
  });

  it('should round-trip callouts: MD → HTML → MD preserves type and content', () => {
    const md = '> [!warning]\n> Testo con *corsivo* dentro.';
    const html = markdownToHtml(md);
    expect(html).toContain('data-callout-type="warning"');
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('[!warning]');
    expect(backToMd).toContain('Testo con');
  });

  it('should render inline formatting inside callouts', () => {
    const md = '> [!info]\n> Testo **grassetto**, *corsivo*, `codice` e $E = mc^2$.';
    const html = markdownToHtml(md);
    expect(html).toContain('<strong>grassetto</strong>');
    expect(html).toContain('<em>corsivo</em>');
    expect(html).toContain('<code>codice</code>');
    expect(html).toContain('data-type="math-inline"');
  });

  it('should round-trip mermaid blocks: MD → HTML → MD preserves diagram source', () => {
    const md = '```mermaid\ngraph TD\n  A --> B\n```';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="mermaid-diagram"');
    expect(html).toContain('graph TD');
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('```mermaid');
    expect(backToMd).toContain('A --> B');
  });

  it('should convert variable markdown syntax to HTML span', () => {
    const md = 'Ciao {{nome}}, come stai?';
    const html = markdownToHtml(md);
    expect(html).toContain('<span data-type="variable" data-key="nome"></span>');
  });

  it('should convert variable HTML span to markdown syntax', () => {
    const html = 'Ciao <span data-type="variable" data-key="nome">Artù</span>, come stai?';
    const md = htmlToMarkdown(html);
    expect(md.trim()).toBe('Ciao {{nome}}, come stai?');
  });

  it('should round-trip variables: MD -> HTML -> MD preserves syntax', () => {
    const md = 'Ciao {{nome}}, come stai?';
    const html = markdownToHtml(md);
    const backToMd = htmlToMarkdown(html);
    expect(backToMd.trim()).toBe('Ciao {{nome}}, come stai?');
  });

  it('should parse layout markdown blocks to HTML', () => {
    const md = '::: layout-row\n::: layout-column {width="50%"}\nLeft\n:::\n::: layout-column {width="50%"}\nRight\n:::\n:::';
    const html = markdownToHtml(md);
    expect(html).toContain('data-type="layout-row"');
    expect(html).toContain('data-type="layout-column"');
    expect(html).toContain('data-width="50%"');
    expect(html).toContain('Left');
    expect(html).toContain('Right');
  });

  it('should serialize layout HTML to markdown blocks', () => {
    const html = '<div data-type="layout-row"><div data-type="layout-column" data-width="40%"><p>Col A</p></div><div data-type="layout-column" data-width="60%"><p>Col B</p></div></div>';
    const md = htmlToMarkdown(html);
    expect(md).toContain('::: layout-row');
    expect(md).toContain('::: layout-column {width="40%"}');
    expect(md).toContain('Col A');
    expect(md).toContain('Col B');
  });

  it('should round-trip layout block syntax', () => {
    const md = '::: layout-row\n::: layout-column {width="50%"}\nLeft\n:::\n\n::: layout-column {width="50%"}\nRight\n:::\n:::';
    const html = markdownToHtml(md);
    const backToMd = htmlToMarkdown(html);
    expect(backToMd).toContain('::: layout-row');
    expect(backToMd).toContain('::: layout-column {width="50%"}');
  });
});

describe('ordered list start', () => {
  it('keeps the number a list starts from, there and back', () => {
    const html = markdownToHtml('7. Sette\n8. Otto\n');
    expect(html).toContain('<ol start="7">');
    expect(htmlToMarkdown(html).trim()).toMatch(/^7\.\s+Sette\n8\.\s+Otto$/);
  });
});

describe('image placeholder round-trip', () => {
  it('serializes a placeholder image node to markdown with metadata comment', () => {
    const html = '<img src="" alt="" data-placeholder="true" data-ph-width="800" data-ph-height="450">';
    const md = htmlToMarkdown(html);
    expect(md).toContain('![]()');
    expect(md).toContain('"placeholder":true');
    expect(md).toContain('"phWidth":800');
    expect(md).toContain('"phHeight":450');
  });

  it('round-trips placeholder metadata through markdownToHtml + resolveImagePaths', () => {
    const md = '![]()<!-- img:{"placeholder":true,"phWidth":800,"phHeight":450} -->';
    const html = markdownToHtml(md);
    const resolved = resolveImagePaths(html, '/docs/mydoc');
    expect(resolved).toContain('data-placeholder="true"');
    expect(resolved).toContain('data-ph-width="800"');
    expect(resolved).toContain('data-ph-height="450"');
  });

  it('leaves remote https image srcs untouched by resolveImagePaths', () => {
    const md = '![alt](https://example.com/photo.png)';
    const html = markdownToHtml(md);
    const resolved = resolveImagePaths(html, '/docs/mydoc');
    expect(resolved).toContain('src="https://example.com/photo.png"');
    expect(resolved).not.toContain('data-relative-src');
  });

  it('still resolves relative asset paths to localfile:// URLs', () => {
    const md = '![alt](assets/photo.png)';
    const html = markdownToHtml(md);
    const resolved = resolveImagePaths(html, '/docs/mydoc');
    expect(resolved).toContain('localfile://');
    expect(resolved).toContain('data-relative-src="assets/photo.png"');
  });

  it.each([
    ['![x](Perché/foto.png)', 'Perch%C3%A9/foto.png'],
    ['![x](Perch%C3%A9/foto.png)', 'Perch%C3%A9/foto.png'],
    ['![x](<due parole.png>)', 'due%20parole.png'],
    ['![x](sale&pepe.png)', 'sale%26pepe.png'],
    ['![x](100%.png)', '100%25.png'],
  ])('finds the file of a relative image whatever its name: %s', (md, address) => {
    expect(resolveImagePaths(markdownToHtml(md), '/docs')).toContain(`src="localfile://localhost/docs/${address}"`);
  });

  it('writes the address of an image back as it was', () => {
    const md = '![x](Perch%C3%A9/due%20parole&altro.png)';
    expect(htmlToMarkdown(resolveImagePaths(markdownToHtml(md), '/docs'))).toBe(md);
  });

  it('regression: width/widthPreset/caption metadata survives markdownToHtml + resolveImagePaths (DOMPurify strips HTML comments, so the comment must be parsed before sanitizing, not after)', () => {
    const md = '![alt](assets/photo.png)<!-- img:{"width":80,"widthPreset":"wide","caption":"hello"} -->';
    const html = markdownToHtml(md);
    const resolved = resolveImagePaths(html, '/docs/mydoc');
    expect(resolved).toContain('data-width="80"');
    expect(resolved).toContain('data-width-preset="wide"');
    expect(resolved).toContain('data-caption="hello"');
  });
});

// Cases found by the headless stress test (scripts/editor-stress).
describe('nested content round-trip', () => {
  it('keeps a nested task list inside its parent task on save', () => {
    const md = '- [ ] Principale\n  - [x] Figlia\n    - [ ] Nipote\n- [x] Seconda';
    const back = htmlToMarkdown(markdownToHtml(md));
    expect(back).toMatch(/^- \[ \] Principale\n\n? {2}- \[x\] Figlia\n\n? {4}- \[ \] Nipote\n- \[x\] Seconda$/m);
    const again = markdownToHtml(back);
    expect(again.match(/data-type="taskList"/g)).toHaveLength(3);
  });

  it('parses a callout holding several paragraphs, a list and code', () => {
    const md = '> [!note]\n> Primo.\n>\n> Secondo.\n>\n> - uno\n>   - annidato\n>\n> ```js\n> x();\n> ```';
    const html = markdownToHtml(md);
    expect(html.match(/data-type="callout"/g)).toHaveLength(1);
    expect(html).not.toContain('<blockquote');
    expect(html).toMatch(/data-type="callout"[^>]*><p>Primo\.<\/p>\s*<p>Secondo\.<\/p>/);
    expect(html).toMatch(/<ul>\s*<li>uno\s*<ul>\s*<li>annidato<\/li>/);
    expect(html).toContain('<pre><code class="language-js">x();');
    const back = htmlToMarkdown(html);
    expect(back).toContain('> [!note]\n> Primo.\n>\n> Secondo.');
    expect(markdownToHtml(back).match(/data-type="callout"/g)).toHaveLength(1);
  });

  it('keeps a callout title on its own line before a list', () => {
    const html = markdownToHtml('> [!tip] Consiglio\n> - uno\n> - due\n');
    expect(html).toMatch(
      /data-type="callout"[^>]*><p><strong>Consiglio<\/strong><\/p>\s*<ul>\s*<li>uno<\/li>\s*<li>due<\/li>\s*<\/ul>/,
    );
  });

  it('keeps a code block after a callout title', () => {
    const html = markdownToHtml('> [!note] Titolo\n> ```js\n> let x = 1;\n> ```\n');
    expect(html).toContain('<pre><code class="language-js">let x = 1;');
  });

  it('reads a callout that has only a title', () => {
    const html = markdownToHtml('> [!tip] Solo titolo');
    expect(html).toMatch(/data-type="callout"[^>]*><p><strong>Solo titolo<\/strong><\/p>\s*<\/div>/);
  });

  it('saves a titled callout to Markdown that stays the same', () => {
    const once = htmlToMarkdown(markdownToHtml('> [!tip] Consiglio\n> - uno\n> - due\n'));
    expect(once).toContain('**Consiglio**');
    expect(htmlToMarkdown(markdownToHtml(once))).toBe(once);
  });

  it('accepts GitHub-style uppercase callout types', () => {
    expect(markdownToHtml('> [!NOTE]\n> Testo')).toContain('data-callout-type="note"');
  });

  it('does not read dollar prices as inline math', () => {
    const html = markdownToHtml('Costa 5$ oggi e 10$ domani.');
    expect(html).not.toContain('math-inline');
    expect(html).toContain('5$ oggi e 10$ domani');
    expect(markdownToHtml('Sia $x$ e $\\frac{1}{2}$.').match(/data-type="math-inline"/g)).toHaveLength(2);
  });

  it('escapes a pipe inside a table cell on save', () => {
    const md = '| A | B |\n| --- | --- |\n| uno \\| due | tre |';
    const html = markdownToHtml(md);
    expect(html).toContain('uno | due');
    const back = htmlToMarkdown(html);
    expect(back).toContain('uno \\| due');
    expect(markdownToHtml(back).match(/<td>/g)).toHaveLength(2);
  });

  it('keeps a variable that is the only content of a mark or a cell', () => {
    expect(htmlToMarkdown(markdownToHtml('In grassetto: **{{titolo}}**.'))).toBe('In grassetto: **{{titolo}}**.');
    const table = '| A |\n| --- |\n| {{autore}} |';
    expect(htmlToMarkdown(markdownToHtml(table))).toContain('{{autore}}');
  });

  it('keeps the line breaks of a multi-line math block', () => {
    const md = '$$\n\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}\n$$';
    expect(htmlToMarkdown(markdownToHtml(md)).trim()).toBe(md);
  });
});

describe('markdownToRichTab', () => {
  it('sets the frontmatter aside and renders the body', () => {
    const rich = markdownToRichTab('---\ntitle: Nota\n---\n\n# Titolo', '/notes/doc.md');
    expect(rich.frontmatter).toBe('---\ntitle: Nota\n---');
    expect(rich.content).toContain('<h1>Titolo</h1>');
    expect(rich.content).not.toContain('title: Nota');
  });

  it('has no frontmatter field when the document has none', () => {
    const rich = markdownToRichTab('# Titolo', '/notes/doc.md');
    expect(rich).not.toHaveProperty('frontmatter');
    expect(rich.content).toContain('<h1>Titolo</h1>');
  });

  it('resolves relative image paths against the folder of the document', () => {
    const rich = markdownToRichTab('![logo](img/logo.png)', '/notes/doc.md');
    expect(rich.content).toContain('src="localfile://localhost/notes/img/logo.png"');
  });
});
