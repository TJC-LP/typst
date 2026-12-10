= Mixed Table Content

#table(
  columns: (auto, 1fr, auto, auto),
  align: (left, left, right, right),
  stroke: 0.5pt + black,
  table.header(
    [*Symbol*], [*Description*], [*Value*], [*Delta*],
  ),
  [AAPL], [Apple Inc.], [\$192.50], [+1.2%],
  [MSFT], [Microsoft Corporation with a longer descriptive label], [\$415.10], [+0.4%],
  [GOOGL], [Alphabet Inc. (Class A)], [\$172.88], [-0.3%],
  table.cell(colspan: 3, align: right)[*Portfolio total*], [+0.43%],
)

#v(12pt)

A short paragraph between two tables to exercise text-then-table-then-text flow.

#v(8pt)

#table(
  columns: 3,
  align: center,
  stroke: none,
  fill: (col, row) => if calc.rem(row, 2) == 0 { luma(245) } else { white },
  [*Q1*], [*Q2*], [*Q3*],
  [12], [18], [24],
  [45], [52], [61],
  [88], [96], [104],
)
