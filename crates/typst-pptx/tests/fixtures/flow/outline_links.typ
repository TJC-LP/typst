// A table of contents and references that jump to their slides: an agenda
// slide whose outline entries jump to each section's slide, references to
// a section and to a figure on other slides, and a reference to a figure
// on the slide it is on, which doesn't jump. The last heading's equation
// stays math in the agenda, without the jump the text around it keeps.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 24pt)
#set heading(numbering: "1.")
#show heading.where(level: 1): set block(below: 24pt)

#outline(title: [Agenda], depth: 1)

#pagebreak()

= Background <background>

The market grew while costs held steady. The numbers are in
@results, and the chart is @growth.

#pagebreak()

= Results <results>

#figure(
  rect(width: 320pt, height: 120pt, fill: rgb("#4472c4")),
  caption: [Revenue by quarter],
) <growth>

@growth shows the trend, which @background sets up.

#pagebreak()

= Next steps for $n + 1$ <next>

Ship the release, then review @results again.
