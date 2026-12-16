// See-through fills, strokes and text stay native shapes and runs with
// their alpha; rotated shapes, pictures and text are turned shapes, text
// boxes and pictures. What a turn can't keep (a skew, a reflection, a
// turn in a table) stays as typst drew it, reported.
#set page(width: 960pt, height: 540pt, margin: 0pt)
#set text(size: 16pt)

#let ink = rgb("#1F4E79")
#let red = rgb("#C00000")
#let green = rgb("#548235")
#let orange = rgb("#C55A11")
#let purple = rgb("#7030A0")

#place(dx: 40pt, dy: 24pt, text(size: 24pt)[See-through colours])

// Overlapping fills: each shows what is under it.
#place(dx: 40pt, dy: 90pt, rect(width: 180pt, height: 110pt, fill: rgb(192, 0, 0, 50%)))
#place(dx: 130pt, dy: 140pt, circle(radius: 60pt, fill: ink.transparentize(40%)))
#place(dx: 60pt, dy: 230pt, rect(
  width: 200pt,
  height: 60pt,
  fill: green.transparentize(70%),
  stroke: 6pt + orange.transparentize(50%),
))
#place(dx: 300pt, dy: 100pt, line(length: 220pt, stroke: 12pt + purple.transparentize(60%)))
#place(dx: 300pt, dy: 130pt, line(
  length: 220pt,
  stroke: (paint: rgb(0, 0, 0, 30%), thickness: 4pt, dash: "dashed"),
))
#place(dx: 300pt, dy: 160pt, block(
  width: 220pt,
  fill: rgb(255, 192, 0, 50%),
  inset: 10pt,
  radius: 8pt,
  stroke: 2pt + ink.transparentize(30%),
)[A rounded block, see-through.])
#place(dx: 300pt, dy: 240pt, text(fill: ink.transparentize(50%), size: 28pt)[Faint text])

#place(dx: 40pt, dy: 330pt, table(
  columns: (90pt, 90pt, 90pt),
  fill: (x, y) => if y == 0 { ink.transparentize(20%) } else { orange.transparentize(75%) },
  stroke: 1pt + rgb(0, 0, 0, 40%),
  [Region], [Units], [Share],
  [North], [120], [40%],
  [South], [180], [60%],
))

#place(dx: 560pt, dy: 24pt, text(size: 24pt)[Turned])

// Shapes, a picture and text, each rotated about its centre.
#place(dx: 580pt, dy: 100pt, rotate(30deg, rect(width: 120pt, height: 50pt, fill: green)))
#place(dx: 760pt, dy: 90pt, rotate(-15deg, block(
  width: 150pt,
  fill: rgb(255, 192, 0, 60%),
  inset: 8pt,
  radius: 6pt,
  stroke: 1.5pt + ink,
)[A turned block whose words wrap.]))
#place(dx: 580pt, dy: 210pt, rotate(45deg, image("/assets/image1.png", width: 90pt)))
#place(dx: 740pt, dy: 220pt, rotate(20deg, ellipse(width: 100pt, height: 50pt, fill: purple.transparentize(40%))))
#place(dx: 880pt, dy: 200pt, rotate(-90deg, reflow: true)[Up the side])
#place(dx: 800pt, dy: 470pt, rotate(15deg, rotate(30deg, line(length: 120pt, stroke: 4pt + red))))
#place(dx: 580pt, dy: 330pt, rotate(180deg)[Upside down])
#place(dx: 720pt, dy: 370pt, rotate(-20deg, scale(150%)[Grown and turned]))

// What can't turn: a skew, a reflection, a turn in a table cell.
#place(dx: 40pt, dy: 470pt, skew(ax: 20deg, rect(width: 90pt, height: 40pt, fill: orange)))
#place(dx: 200pt, dy: 480pt, scale(x: -100%)[Mirrored])
#place(dx: 340pt, dy: 460pt, table(columns: 2, [A], rotate(10deg)[B], [C], [D]))

#pagebreak()
#place(dx: 40pt, dy: 24pt, text(size: 24pt)[Turned in clipped boxes])

// Turned past the edges of a clipped box: cut where typst cuts it.
#place(dx: 100pt, dy: 100pt, box(clip: true, width: 100pt, height: 60pt, fill: yellow,
  rotate(30deg, rect(width: 200pt, height: 40pt, fill: ink))))
#place(dx: 400pt, dy: 100pt, box(clip: true, width: 100pt, height: 30pt, fill: yellow,
  rotate(20deg)[Words run long past the box]))

// Turned inside a clipped box: turned in the deck.
#place(dx: 100pt, dy: 300pt, box(clip: true, width: 160pt, height: 120pt, fill: yellow,
  pad(30pt, rotate(20deg, rect(width: 100pt, height: 40pt, fill: green)))))

// A turned frame inside its box that draws past it: cut too.
#place(dx: 400pt, dy: 300pt, box(clip: true, width: 120pt, height: 120pt, fill: yellow,
  pad(50pt, rotate(30deg, box(width: 20pt, height: 20pt,
    place(rect(width: 200pt, height: 10pt, fill: red)))))))

// Clipped inside a turned frame: what the clip cuts is a picture cut to
// it, turned with the frame.
#place(dx: 700pt, dy: 90pt, rotate(25deg,
  image("/assets/image1.png", width: 120pt, height: 60pt, fit: "cover")))
#place(dx: 720pt, dy: 240pt, rotate(20deg, box(clip: true, width: 80pt, height: 40pt,
  fill: yellow, circle(radius: 40pt, fill: purple))))
#place(dx: 720pt, dy: 380pt, rotate(20deg, box(clip: true, width: 80pt, height: 40pt,
  radius: 20pt, fill: yellow, rect(width: 100pt, height: 60pt, fill: purple))))
