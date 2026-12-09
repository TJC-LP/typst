// Direct text boxes and a shape with text on a template slide.
#import "/templates/slides.typ": *
#show: deck

#title-and-content[Direct elements probe][]

#dtb(100pt, 200pt, 300pt, 40pt, text(size: 11pt)[Hello direct world])

#place(dx: 100pt, dy: 260pt, block(
  width: 200pt,
  height: 40pt,
  fill: rgb("#DEE7F9"),
  inset: 6pt,
  text(size: 10pt)[Shape text],
))

#dtb(500pt, 200pt, 300pt, 120pt, valign: "middle", autofit: false, autostyle: false)[
  - A list in a direct text box
  - Without the template's list style
]
