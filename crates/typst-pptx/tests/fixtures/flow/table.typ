// Native-table export path: header row, cell fills, a colspan cell, and
// text-then-table flow on the default (no-template) pipeline.
#set page(width: 960pt, height: 540pt, margin: 36pt)

= Table fixture

#table(
  columns: (auto, 1fr, auto),
  stroke: 0.5pt + black,
  table.header([*Item*], [*Description*], [*Value*]),
  [Alpha], [First body row], [10],
  [Beta], [Second body row with a longer label], [20],
  table.cell(colspan: 2, fill: rgb("#EFF3FA"))[*Total*], [30],
)
