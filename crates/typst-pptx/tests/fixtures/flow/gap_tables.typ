// Tables with gaps between their cells (`column-gutter`, `row-gutter`,
// `gutter`): each is a `PowerPoint` table, its gaps thin empty columns and
// rows with no fill and no lines, so its cells stand apart as typst drew
// them. The last table breaks across two pages, its header repeated on
// the second, and spans cells across its gaps. The last slide's table has
// pictures and a shape in its cells, laid over the table where typst drew
// them, a caption below one of them in a centred cell.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 20pt)

= Columns apart

#table(
  columns: (200pt, 160pt, 160pt, 160pt),
  column-gutter: 14pt,
  stroke: 1pt + rgb("#1f3864"),
  fill: (x, y) => if y == 0 { rgb("#dce6f2") },
  table.header([*Region*], [*Q1*], [*Q2*], [*Q3*]),
  [North], [120], [135], [150],
  [South], [98], [104], [111],
  table.cell(colspan: 2, fill: rgb("#fbe5d6"))[*Two columns, one cell*], [*233*], [*261*],
)

#pagebreak()

= Rows apart

#table(
  columns: (220pt, 1fr, 120pt),
  row-gutter: 10pt,
  stroke: (x, y) => (bottom: 2pt + rgb("#c55a11")),
  align: (left, left, right),
  [*Step*], [*What happens*], [*Days*],
  table.cell(rowspan: 2, fill: rgb("#fff2cc"))[Plan], [Agree the scope], [3],
  [Write the brief], [2],
  [Build], [Make the first version], [10],
)

#pagebreak()

= Both, with merged cells

#table(
  columns: (150pt, 150pt, 150pt, 1fr),
  gutter: 8pt,
  stroke: 0.75pt + rgb("#385723"),
  fill: (x, y) => if y == 0 { rgb("#385723") } else if calc.odd(y) { rgb("#e2f0d9") },
  table.header(
    text(fill: white)[*Team*],
    text(fill: white)[*Lead*],
    text(fill: white)[*Size*],
    text(fill: white)[*Notes*],
  ),
  table.cell(rowspan: 3)[Platform], [Ada], [6], [Owns the build],
  [Grace], [4], [Release tooling],
  table.cell(colspan: 2)[Shared with Data], [Two people part time],
  [Data], [Edsger], [5], [Pipelines and reports],
  [Design], [Barbara], [3], [Brand and slides],
  table.cell(colspan: 3)[*All teams: 18 people*], [Across four groups],
  ..range(1, 11).map(i => ([Guild #i], [Member #i], [#(i + 1)], [Meets weekly])).flatten(),
)

#pagebreak()

= Pictures in cells

#table(
  columns: (180pt, 1fr),
  column-gutter: 12pt,
  row-gutter: 6pt,
  stroke: 1pt + rgb("#7f7f7f"),
  align: horizon,
  image("/assets/image1.png", height: 60pt), [A picture on its own in a cell],
  [The cell below has a shape], rect(width: 80pt, height: 40pt, radius: 4pt, fill: rgb("#4472c4")),
  table.cell(align: horizon + center)[#image("/assets/image2.png", height: 50pt) A caption below],
  [In a centred cell, a picture and its caption \ stay apart in a row \ made taller \ by this text \ on five lines],
)
