// A template whose body layouts draw bullets themselves (`a:buChar` in
// their list style, at a hanging indent): a list whose markers are the
// template's takes them, writing none of its own.
#import "/deck.typ": template
#import "/templates/slides.typ": title-and-content

#template(read("/templates/basic-bullets.pptx", encoding: none))
#set page(width: 960pt, height: 540pt, margin: 0pt)

#title-and-content[Bullets the layout draws][
  - Alpha bullet
  - Beta bullet
    - Beta nested bullet
  - Gamma bullet
]
