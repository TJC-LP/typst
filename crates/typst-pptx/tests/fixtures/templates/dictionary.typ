// A dictionary template whose master has a solid background: the master
// carries it, and the art drawing it for the PDF is left out of the slide.
#import "/deck.typ": *

#template((
  slide-width: 960pt,
  slide-height: 540pt,
  master: (
    background: (type: "solid", fill: rgb("#1F3A5F")),
    fixed-shapes: (),
    footer: none,
  ),
  layouts: (
    "Title and Content": (
      placeholders: (
        title: (x: 72pt, y: 48pt, w: 816pt, h: 60pt, size: 28pt, fill: rgb("#FFFFFF")),
        body: (x: 72pt, y: 140pt, w: 816pt, h: 300pt, size: 14pt, fill: rgb("#FFFFFF")),
      ),
      fixed-shapes: (),
    ),
  ),
))

#set page(width: 960pt, height: 540pt, margin: 0pt)
#set text(fill: white)

#art(rect(width: 960pt, height: 540pt, fill: rgb("#1F3A5F")))
#layout("Title and Content")
#ph("title", 72pt, 48pt, 816pt, text(size: 28pt)[Background probe])
#ph("body", 72pt, 140pt, 816pt, {
  set text(size: 14pt)
  [
    - Alphaline bullet item
    - Bravoline bullet item
    - Charlieline bullet item
  ]
})
