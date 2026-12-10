// Table borders from a function-form stroke: a wrapper-built table with a
// 0.5pt grey top rule on every row past the header and no vertical rules, so
// each cell's `<a:tcPr>` carries only `<a:lnT>`.
#set page(width: 960pt, height: 540pt, margin: 36pt)

= Stroked wrapper table fixture

#let ruled-table(columns: (), header: (), ..cells) = table(
  columns: columns,
  stroke: (x, y) => (
    top: if y == 0 { none } else { 0.5pt + rgb("#D9D9D9") },
    bottom: none,
    left: none,
    right: none,
  ),
  table.header(..header),
  ..cells,
)

#ruled-table(
  columns: (2fr, 1fr, 1fr),
  header: ([Metric], [FY24A], [FY25E]),
  [Revenue], [100], [110],
  [EBITDA], [30], [35],
)
