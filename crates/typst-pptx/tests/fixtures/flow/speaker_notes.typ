// Speaker notes: each `metadata((t: "Note", v: ..))` labelled `pdfpc` (as
// Polylux's and Touying's `speaker-note` write it) becomes the notes of
// the slide it is on. The second slide has none; the third has two, which
// the deck joins with a blank line.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 24pt)

#let note(text) = [#metadata((t: "Note", v: text)) <pdfpc>]

= Opening

The plan for today.
#note("Welcome everyone.\nKeep the intro under two minutes.")

#pagebreak()

= Numbers

Revenue & costs, side by side.

#pagebreak()

= Close

Questions?
#note("Thank the team <all of them> & the reviewers.")
#note("Then open the floor.")
