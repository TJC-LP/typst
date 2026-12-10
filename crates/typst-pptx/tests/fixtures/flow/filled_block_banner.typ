// Filled blocks: a banner above a table and one on its own; their text
// stays in the slide, once.
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 14pt)

= Banner Probe

#let data-table(name, ..cells) = layout(size => {
  block(fill: rgb("#1F3864"), width: 100%, inset: 6pt)[#text(fill: white, weight: "bold")[#name]]
  table(columns: 3, ..cells)
})

#data-table([Stand-Alone Transactions], [A], [B], [C], [1], [2], [3])

#v(20pt)
#block(fill: rgb("#1F3864"), width: 100%, inset: 6pt)[#text(fill: white, weight: "bold")[Control Banner]]
