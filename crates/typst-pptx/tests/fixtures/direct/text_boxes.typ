// Direct text boxes: each one's text in one text box at its geometry.
// - blank-line paragraphs stay separate paragraphs, and an inner
//   `#set text(size:)` reaches the paragraph it styles
// - a box wrapped in a helper function exports the argument's content
// - a no-break space and `#h(10pt)` stay visible spacing; a negative `#h`
//   adds no space
// - a bold span keeps its weight, colour and size
// - an empty box exports no literal brackets
// - an authored "3. " or "7) " prefix stays literal text
#import "/deck.typ": dtb
#set page(width: 960pt, height: 540pt, margin: 0pt)

#dtb(60pt, 40pt, 320pt, 120pt, text(size: 9pt)[First paragraph sentence.

Second paragraph sentence.

#set text(size: 20pt)
Third sized sentence.])

#let intro(b) = dtb(60pt, 180pt, 300pt, 40pt, text(size: 10pt, b))
#intro([Example Co. expands capacity in Q3])

#dtb(60pt, 240pt, 220pt, 16pt, text(size: 9pt)[Gap~\$275mm inside box])
#dtb(60pt, 270pt, 220pt, 16pt, text(size: 9pt)[Alpha#h(10pt)Beta spaced])
#dtb(60pt, 300pt, 220pt, 16pt, text(size: 9pt)[Tight#h(-2pt)Kern together])

#dtb(500pt, 40pt, 320pt, 24pt, text(size: 9pt)[#text(fill: rgb("#C00000"), weight: "bold", size: 12pt)[ALERT:] remaining plain text])

#dtb(500pt, 100pt, 100pt, 16pt, text(size: 9pt)[])
#dtb(500pt, 130pt, 150pt, 16pt, text(size: 9pt)[Nonempty control])

#dtb(500pt, 170pt, 220pt, 16pt, text(size: 10pt)[3. Third ranked item])
#dtb(500pt, 200pt, 220pt, 16pt, text(size: 10pt)[7) Seventh ranked item])
#dtb(500pt, 240pt, 300pt, 40pt, text(size: 12pt)[
  #set enum(numbering: "a)")
  + Item under enum set
])
