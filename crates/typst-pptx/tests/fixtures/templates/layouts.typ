// A deck on a template file: a slide on each of its layouts, every fill in
// the placeholder it names.
#import "/templates/slides.typ": *
#show: deck

#title-slide[Quarterly review][Prepared for the steering group]

#title-and-content[Highlights][
  - Revenue grew in every region
    - North led with *new accounts*
  - Costs held flat
+ Numbered follow-up
+ Second follow-up
]

#two-content[Before and after][
  Left column prose with _emphasis_.
][
  - Right bullet one
  - Right bullet two
]

#title-and-table[Results][
  #table(
    columns: 3,
    table.header([*Region*], [*FY24*], [*FY25*]),
    [North], [100], [120],
    [South], [80], [95],
  )
]

#title-and-picture[A picture][
  #image("/assets/image1.png", width: 300pt)
]
