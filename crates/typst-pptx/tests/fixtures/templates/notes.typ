// Speaker notes on a deck on a template file: the notes slides use the
// deck's own notes master, whatever the template has.
#import "/templates/slides.typ": *
#show: deck

#let note(text) = [#metadata((t: "Note", v: text)) <pdfpc>]

#title-slide[Quarterly review][Prepared for the steering group]
#note("Start with the headline number.")

#title-and-content[Highlights][
  - Revenue grew in every region
  - Costs held flat
]
#note("Two points only.\nSkip the regional detail.")
