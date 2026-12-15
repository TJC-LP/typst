// Lists in a body placeholder whose layout draws no bullet at any level
// (`a:buNone`, as the template's layouts do), and the same list in a text
// box of its own.
#import "/templates/slides.typ": *
#show: deck

#title-and-content[Bullets in a placeholder][
  - Alpha bullet
  - Beta bullet
    - Beta nested bullet
  - Gamma bullet
]

#title-and-content[Numbers in a placeholder][
  + Alpha number
  + Beta number
  + Gamma number
]

#slide("Title and Content", {
  fill("title", frames.title, 28pt)[Bullets in a text box]
  place(dx: frames.body.x, dy: frames.body.y, box(width: frames.body.w, {
    set text(size: 18pt, fill: rgb("#1A1A1A"))
    set list(marker: [•])
    [
      - Alpha bullet
      - Beta bullet
        - Beta nested bullet
      - Gamma bullet
    ]
  }))
})

#title-and-content[Lists side by side][
  #grid(columns: (1fr, 1fr), [
    - Left first
    - Left second
  ], [
    - Right first
    - Right second
  ])
]
