#set document(title: doc-title)
#set page(width: doc-paper.at(0), height: doc-paper.at(1), margin: doc-margin, footer: if doc-numbers != none {
  context align(doc-numbers, text(size: 0.8em, fill: muted, counter(page).display()))
})
// As high as a line of the application, whatever the font is.
#set text(size: doc-size, lang: doc-lang, top-edge: 0.75em, bottom-edge: -0.25em, costs: (widow: 200%, orphan: 200%))
#set par(leading: (doc-line-height - 1) * 1em)
#set list(marker: ([•], [◦], [▪]), indent: 0.4em, body-indent: 0.6em)
#set enum(indent: 0.4em, body-indent: 0.6em)
#set footnote.entry(separator: line(length: 25%, stroke: 0.5pt + rule), gap: 0.5em)
#show footnote.entry: set text(size: 0.95em)
#show footnote.entry: set par(leading: 0.3em, first-line-indent: 0pt)
#show link: set text(fill: accent)
#show raw: set text(font: "JetBrains Mono", size: 1em, ligatures: false)
#show raw.where(block: true): it => block(
  width: 100%, fill: surface, inset: (x: 0.9em, y: 0.8em), radius: 4pt,
  { set par(leading: 0.35em, justify: false); text(size: 0.95em, it) },
)
#show raw.where(block: false): box.with(fill: surface, inset: (x: 0.25em), outset: (y: 0.05em), radius: 2pt)
// The letters of the formulas are smaller than those of the text.
#show math.equation: set text(font: "New Computer Modern Math", size: 1.1em)
#set highlight(fill: rgb("#ffe89a"), radius: 1.5pt)
#let plain(body) = { set par(first-line-indent: 0pt); body }
#let picture(name, width, caption) = {
  let body = if name != none { block(clip: true, radius: 3pt, image(name, width: width)) }
  let caption = if caption != none { text(size: 0.85em, fill: muted, style: "italic", caption) }
  align(center, block(breakable: false, above: 1.4em, below: 1.4em, stack(spacing: 0.6em, ..(body, caption).filter(it => it != none))))
}
#let callout(color, body) = block(
  width: 100%, fill: color.lighten(93%), stroke: (left: 2.5pt + color), inset: (x: 1em, y: 0.8em), radius: (right: 3pt), plain(body),
)
#let task(done, body) = grid(
  columns: (1.1em, 1fr), column-gutter: 0.4em,
  align(center, box(width: 0.75em, height: 0.75em, baseline: 0.02em, radius: 1.5pt, stroke: 0.7pt + muted,
    if done { place(center + horizon, text(size: 0.75em, weight: "bold", sym.checkmark)) })),
  if done { text(fill: muted, body) } else { body },
)
#let columns-row(shares, ..columns) = block(above: 1.2em, below: 1.2em, {
  set par(first-line-indent: 0pt, justify: false)
  grid(columns: shares, column-gutter: 1.5em, ..columns)
})
#let formula(body) = align(center, block(above: 1.4em, below: 1.4em, body))
// One that is wider than the page is made smaller.
#let equation(body) = formula(layout(room => {
  let width = measure(body).width
  if width > room.width { scale(room.width / width * 100%, reflow: true, body) } else { body }
}))
#let cells(stroke-color, stroke-width, borders, padding, columns, ..rest) = {
  set par(first-line-indent: 0pt, justify: false, leading: 0.35em)
  let line = stroke-width + stroke-color
  show: block.with(above: 1.4em, below: 1.4em)
  table(
    columns: columns, inset: padding,
    stroke: if borders == "none" { none } else if borders == "horizontal" { (x: none, y: line) } else { line },
    ..rest,
  )
}
