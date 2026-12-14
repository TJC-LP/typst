// Links inside the document: an agenda whose items jump to two later slides
// by their labels, and a link back to the agenda from each of those, one by
// its label and one by a position on its page. Each link jumps to the slide
// its target is on.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 24pt)

= Agenda <agenda>

- #link(<results>)[Results]
- #link(<next-steps>)[Next steps]

#pagebreak()

= Background

Some context before the results.

#pagebreak()

= Results <results>

Revenue grew in every quarter.

#link(<agenda>)[Back to the agenda]

#pagebreak()

= Next steps <next-steps>

Ship the release.

#link((page: 1, x: 0pt, y: 0pt))[Back to the agenda]
