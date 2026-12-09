// A heading and a paragraph directly above a native table: their text
// boxes end above the table's frame.
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Quarterly table

A short lead paragraph before the table.

#table(
  columns: 2,
  stroke: 0.5pt + black,
  [Metric], [Value],
  [Revenue], [100],
)
