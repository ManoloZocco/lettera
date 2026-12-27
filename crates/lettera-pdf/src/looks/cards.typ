#let (muted, accent, surface, rule) = if doc-dark {
  (rgb("#b4b4b4"), rgb("#8ec5ff"), rgb("#ffffff1f"), rgb("#ffffff59"))
} else {
  (rgb("#5f5f5f"), rgb("#0068c4"), rgb("#0000000f"), rgb("#00000040"))
}
#include-common
#set text(fill: doc-color, hyphenate: false)
#set par(justify: false)
#set page(fill: doc-fill)
#let quotation(body) = block(above: 1.5em, below: 1.5em, inset: (left: 1.1em), stroke: (left: 2.5pt + rule), plain(body))
#let divider = block(above: 1.8em, below: 1.8em, line(length: 100%, stroke: 0.6pt + rule))
#let note(number, body) = block(above: 0.5em, below: 0.5em, text(size: 0.78em, fill: muted, [#number. #body]))
#let strip(parts) = if parts != none {
  let (shown, font, number, left) = parts
  let number = if number != none { (text(font: doc-font, number),) } else { () }
  let shown = (box(width: 100%, clip: true, height: 100%, text(font: (font, ..doc-font), shown)),)
  let (columns, cells) = if number == () { ((1fr,), shown) } else if left { ((auto, 1fr), number + shown) } else { ((1fr, auto), shown + number) }
  set text(size: doc-strip.at(1), fill: doc-color.transparentize(18%), top-edge: "ascender", bottom-edge: "descender")
  grid(columns: columns, rows: 100%, column-gutter: doc-strip.at(2), align: horizon, ..cells)
}
// Another program divides the lines a little differently: a text that is just too long is made smaller. One that is
// much too long is cut, as on the screen.
#let fitted(body) = layout(room => {
  let tall = measure(block(width: room.width, body)).height
  let ratio = room.height / calc.max(tall, 0.1pt)
  if ratio < 1 and ratio > 0.85 { scale(ratio * 100%, origin: top + left, block(width: room.width, body)) } else { body }
})
#let mark = if doc-mark != none {
  let (shown, place-of, opacity) = doc-mark
  let side = if place-of == center { center + horizon } else { place-of }
  place(side, dx: if side.x == left { 12pt } else if side.x == right { -12pt } else { 0pt },
    dy: if side.y == top { 12pt } else if side.y == bottom { -12pt } else { 0pt },
    block(fill: black.transparentize((1 - 0.25 * opacity) * 100%), inset: (x: 8pt, y: 4pt), radius: 4pt,
      text(size: 12pt, font: doc-font, weight: "medium", tracking: 0.02em, fill: white.transparentize((1 - 0.85 * opacity) * 100%), shown)))
}
#let card(size, font, alignment, header, footer, starts-with-title, body) = page({
  let rows = ()
  let cells = ()
  if header != none { rows.push(doc-strip.at(0)); cells.push(strip(header)) }
  rows.push(1fr)
  cells.push(block(width: 100%, height: 100%, clip: true, fitted({
    set text(size: size, font: (font, ..doc-font))
    set par(justify: alignment == "justify", spacing: (doc-line-height - 1) * size + doc-gap)
    set align(if alignment == "center" { center } else if alignment == "right" { right } else { left })
    // As in the application, a line has half of its space above and half below.
    let half = (doc-line-height - 1) / 2 * size
    // The shape of a heading as in the application (`heading` in `lettera-editor/src/style.rs`): its size and the space
    // around it where the text is of 18, and the height of its lines.
    let title(tall, above, below, line, weight) = (it) => {
      let own = (line - 1) / 2 * tall / 18 * size
      block(
        above: above / 18 * size + own + half, below: below / 18 * size + own + half,
        { set par(leading: (line - 1) * 1em); text(size: tall / 18 * size, weight: weight, it.body) },
      )
    }
    show heading.where(level: 1): title(32, 40, 16, 1.3, "bold")
    show heading.where(level: 2): title(24, 32, 12, 1.35, "semibold")
    show heading.where(level: 3): title(20, 24, 8, 1.4, "semibold")
    show heading.where(level: 4): title(18, 32, 8, 1.556, "semibold")
    show heading.where(level: 5): title(18, 20, 8, 1.5, "semibold")
    show heading.where(level: 6): title(16.2, 20, 8, 1.5, "semibold")
    block(width: 100%, inset: (y: half), {
      // The space above a heading is there also at the start of a card, where Typst takes it away. There is no line of
      // text before it, that would have its own halves.
      if starts-with-title { v(-2 * half); block(height: 0pt, above: 0pt, below: 0pt) }
      body
    })
  })))
  if footer != none { rows.push(doc-strip.at(0)); cells.push(strip(footer)) }
  block(width: 100%, height: 100%, inset: doc-inset, grid(columns: 100%, rows: rows, row-gutter: doc-strip.at(2), ..cells))
  mark
})
