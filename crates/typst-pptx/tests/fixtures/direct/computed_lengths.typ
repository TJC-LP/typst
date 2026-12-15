// Shapes placed at coordinates computed from dictionary fields, a function
// call and arithmetic land at exactly those offsets.
#set page(width: 960pt, height: 540pt, margin: 0pt)

#let geo = (ty: 100pt, xs: (36pt, 300pt))
#let f() = 200pt
#let shape(x, y, fill, body) = place(dx: x, dy: y, block(
  width: 120pt,
  height: 40pt,
  fill: fill,
  inset: 4pt,
  text(size: 10pt, fill: white, body),
))

#shape(geo.xs.at(0), geo.ty - 1.25pt, rgb("#054096"))[Dict Y]
#shape(36pt, f(), rgb("#89A9E3"))[Fn Y]
#shape(300pt, 300pt, rgb("#054096"))[Literal Z]
