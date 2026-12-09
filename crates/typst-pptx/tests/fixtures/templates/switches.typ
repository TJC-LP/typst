// Placeholder behaviour switches: shrink-on-overflow (`af`) and the
// template's list style (`as`) turned off in a fill.
#import "/templates/slides.typ": *
#show: deck

#title-and-content[Switches on][
  - The template's bullets
  - Shrink on overflow
]

#title-and-content[Switches off #phb("af", 0)][
  #phb("af", 0)
  #phb("as", 0)
  - Typst's own bullets
  - No shrink on overflow
]
