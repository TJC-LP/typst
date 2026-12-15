// A body fill holding a list and a native table: it fills no placeholder,
// so the list is a text box and the table a table, where typst drew them.
#import "/templates/slides.typ": *
#show: deck

#title-and-content[List then table][
  #set text(size: 14pt)
  - First point about the quarter
  - Second point with more words in it
  - Third point
  - Fourth point on margins
  - Fifth point closing the list
  #table(
    columns: 3,
    stroke: 0.5pt + black,
    table.header([*Metric*], [*FY24*], [*FY25*]),
    [Revenue], [100], [120],
    [Margin], [20], [26],
  )
]
