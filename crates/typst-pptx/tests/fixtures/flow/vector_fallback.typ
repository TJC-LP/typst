// Vector fallback: a curve and a polygon have no preset geometry, so each is
// drawn as a PNG picture, next to plain text on the same slide.
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 18pt)

= Vector fallback probe

Body text beside a rasterized diagram.

#place(dx: 60pt, dy: 120pt, curve(
  stroke: 2pt + blue,
  curve.move((0pt, 0pt)),
  curve.line((80pt, 60pt)),
  curve.quad((120pt, 0pt), (160pt, 60pt)),
))

#place(dx: 400pt, dy: 120pt, polygon(
  fill: rgb("#34A798"),
  (0pt, 0pt),
  (60pt, 0pt),
  (30pt, 50pt),
))
