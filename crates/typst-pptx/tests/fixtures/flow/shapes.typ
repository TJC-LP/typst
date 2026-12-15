// Plain rectangles and lines stay native shapes; a circle, an ellipse and
// a rounded rectangle are drawn as pictures.
#set page(width: 960pt, height: 540pt, margin: 0pt)

#place(dx: 40pt, dy: 40pt, rect(width: 120pt, height: 60pt, fill: rgb("#4472C4")))
#place(dx: 200pt, dy: 40pt, line(length: 200pt, stroke: 2pt + rgb("#ED7D31")))
#place(dx: 40pt, dy: 200pt, circle(radius: 30pt, fill: rgb("#70AD47")))
#place(dx: 200pt, dy: 200pt, ellipse(width: 80pt, height: 40pt, fill: rgb("#FFC000")))
#place(dx: 400pt, dy: 200pt, rect(width: 100pt, height: 50pt, radius: 10pt, fill: rgb("#5B9BD5")))
