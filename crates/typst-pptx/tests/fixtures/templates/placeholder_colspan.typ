// A table placeholder filled with a table of colspan band rows, and one
// whose single cell spans twenty rows.
#import "/templates/slides.typ": *
#show: deck

#title-and-table[Placeholder colspan][
  #table(
    columns: 3,
    table.cell(colspan: 3, fill: rgb("#1F3864"), text(fill: white)[Band one]),
    [A1], [B1], [C1],
    table.cell(colspan: 3, fill: rgb("#1F3864"), text(fill: white)[Band two]),
    [A2], [B2], [C2],
  )
]

#title-and-table[Placeholder long rowspan][
  #table(
    columns: 1,
    table.cell(rowspan: 20, fill: rgb("#DCE6F1"))[One cell spans twenty rows],
  )
]
