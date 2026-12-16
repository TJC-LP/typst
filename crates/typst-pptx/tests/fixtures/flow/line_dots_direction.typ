// Round dots and the dashes of round- and square-capped strokes keep
// typst's lengths, and a dashed line drawn right to left or bottom to top
// starts its pattern at the end typst starts it.
#set page(width: 960pt, height: 540pt, margin: 0pt)
#set text(size: 14pt)

#let ink = rgb("#1F4E79")
#let green = rgb("#548235")
#let red = rgb("#C00000")
#let purple = rgb("#7030A0")
#let orange = rgb("#C55A11")

#place(dx: 40pt, dy: 24pt, text(size: 24pt)[Dots, caps and direction])

// Caps: each row a line 220 pt long.
#let capped = (
  ([round dots, 4pt], green, 4pt, "round", (0pt, 8pt)),
  ([round dots, 2pt], green, 2pt, "round", (0pt, 6pt)),
  ([round dots, touching], green, 3pt, "round", (0pt, 3pt)),
  ([dotted, round cap], green, 3pt, "round", "dotted"),
  ([round dashes], ink, 3pt, "round", (6pt, 9pt)),
  ([square dashes], ink, 3pt, "square", (6pt, 9pt)),
  ([flat dashes], ink, 3pt, "butt", (6pt, 9pt)),
  ([round dash-dot], purple, 2pt, "round", (8pt, 6pt, 0pt, 6pt)),
  ([dash, overlapping dot], orange, 2pt, "round", (8pt, 6pt, 0pt, 1pt)),
)

#for (i, (label, paint, thickness, cap, dash)) in capped.enumerate() {
  let y = 86pt + i * 40pt
  place(dx: 40pt, dy: y - 8pt, label)
  place(dx: 240pt, dy: y, line(
    length: 220pt,
    stroke: (paint: paint, thickness: thickness, cap: cap, dash: dash),
  ))
}

// Direction: the same pattern drawn both ways. The lines are 250 pt long,
// not a whole number of 22 pt patterns, so each ends on a part of one.
#let pattern = (paint: red, thickness: 3pt, dash: (12pt, 4pt, 2pt, 4pt))
#place(dx: 520pt, dy: 78pt, [left to right])
#place(dx: 520pt, dy: 92pt, line(start: (0pt, 10pt), end: (250pt, 10pt), stroke: pattern))
#place(dx: 520pt, dy: 128pt, [right to left])
#place(dx: 520pt, dy: 142pt, line(start: (250pt, 10pt), end: (0pt, 10pt), stroke: pattern))

#place(dx: 520pt, dy: 190pt, [down, up])
#place(dx: 560pt, dy: 214pt, line(start: (0pt, 0pt), end: (0pt, 250pt), stroke: pattern))
#place(dx: 620pt, dy: 214pt, line(start: (0pt, 250pt), end: (0pt, 0pt), stroke: pattern))

#place(dx: 690pt, dy: 190pt, [down and up the slope])
#place(dx: 690pt, dy: 214pt, line(start: (0pt, 0pt), end: (200pt, 150pt), stroke: pattern))
#place(dx: 730pt, dy: 254pt, line(start: (200pt, 150pt), end: (0pt, 0pt), stroke: pattern))
#place(dx: 520pt, dy: 486pt, [angle: 180deg])
#place(dx: 900pt, dy: 494pt, line(length: 260pt, angle: 180deg, stroke: (paint: purple, thickness: 4pt, cap: "round", dash: (0pt, 9pt, 10pt, 9pt))))
