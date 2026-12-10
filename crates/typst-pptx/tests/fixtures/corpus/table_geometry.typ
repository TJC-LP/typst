// Table geometry: fixed `rows:` heights, a uniform stroke on every cell, an
// explicit cell fill, a header row and a colspan cell.
#table(
  columns: (160pt, 220pt, 160pt),
  rows: (30pt, 24pt, 24pt, 24pt),
  stroke: 2pt + rgb("#1F4E79"),
  table.header(
    [Region], [Product], [Total],
  ),
  [North], [Widgets], [1200],
  table.cell(fill: rgb("#FFE699"))[South], [Gadgets], [2400],
  table.cell(colspan: 2)[All regions], [3600],
)
