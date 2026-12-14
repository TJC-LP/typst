// Dashed and dotted strokes stay native shapes with their dashes, as long
// as typst draws them: a preset where one does, else the pattern as it is.
#set page(width: 960pt, height: 540pt, margin: 0pt)
#set text(size: 14pt)

#let named = (
  "dotted",
  "densely-dotted",
  "loosely-dotted",
  "dashed",
  "densely-dashed",
  "loosely-dashed",
  "dash-dotted",
)

#place(dx: 40pt, dy: 24pt, text(size: 24pt)[Dashed strokes])

#for (i, dash) in named.enumerate() {
  let y = 80pt + i * 34pt
  place(dx: 40pt, dy: y - 8pt, dash)
  place(dx: 200pt, dy: y, line(length: 260pt, stroke: (paint: rgb("#1F4E79"), thickness: 2pt, dash: dash)))
}

#place(dx: 40pt, dy: 330pt, [custom (8pt, 3pt, 2pt, 3pt)])
#place(dx: 260pt, dy: 338pt, line(length: 200pt, stroke: (paint: rgb("#C00000"), thickness: 2pt, dash: (8pt, 3pt, 2pt, 3pt))))

#place(dx: 40pt, dy: 370pt, [round dots])
#place(dx: 200pt, dy: 378pt, line(length: 260pt, stroke: (paint: rgb("#548235"), thickness: 4pt, cap: "round", dash: (0pt, 8pt))))

#place(dx: 40pt, dy: 410pt, [dashed, 6pt])
#place(dx: 200pt, dy: 418pt, line(length: 260pt, stroke: (paint: rgb("#1F4E79"), thickness: 6pt, dash: "dashed")))

#place(dx: 40pt, dy: 450pt, [densely-dash-dotted, 1pt])
#place(dx: 260pt, dy: 458pt, line(length: 200pt, stroke: (paint: rgb("#1F4E79"), thickness: 1pt, dash: "densely-dash-dotted")))

#place(dx: 520pt, dy: 80pt, rect(width: 160pt, height: 90pt, stroke: (paint: rgb("#1F4E79"), thickness: 2pt, dash: "dashed")))
#place(dx: 720pt, dy: 80pt, rect(width: 160pt, height: 90pt, fill: rgb("#DEEAF6"), stroke: (paint: rgb("#C55A11"), thickness: 2.5pt, dash: "dotted")))
#place(dx: 520pt, dy: 200pt, rect(width: 160pt, height: 90pt, stroke: (paint: rgb("#7030A0"), thickness: 2pt, dash: "dash-dotted")))
#place(dx: 720pt, dy: 200pt, rect(width: 160pt, height: 90pt, stroke: (paint: rgb("#C00000"), thickness: 1.5pt, dash: (6pt, 2pt, 1pt, 2pt))))

#place(dx: 520pt, dy: 330pt, table(
  columns: (120pt, 120pt),
  stroke: (paint: rgb("#404040"), thickness: 1pt, dash: "dashed"),
  [Region], [Sales],
  [North], [120],
  [South], [95],
))
