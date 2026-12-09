// The labels a deck template puts on what it draws, for the PowerPoint
// export's fixtures. Each function writes one of them the way
// `crates/typst-pptx/src/lib.rs` documents it:
//
// - `template(source)`: the deck's template, the bytes of a `.potx` or `.pptx`
//   file or a dictionary, as `metadata` labelled `pptx:template`
// - `layout(name)`: the layout the current slide goes on
// - `ph(name, ..)`: a placeholder's fill, placed where the placeholder is
// - `art(..)`: template art, which the master and layouts carry
// - `dtb(..)`: a direct text box, its geometry and switches in its label
//   (its `x` and `y` are on the slide: use it on pages without margins)
// - `chart(..)`: a chart's preview, its data and options in its label
// - `phb(key, value)`: a placeholder behaviour switch

#let _page-label(kind) = "pptx:slide:" + str(here().page()) + ":" + kind

/// A point length as the labels write it.
#let _pt(length) = str(length.pt())

/// An invisible marker carrying `name`.
#let _marker(name) = [#place(hide(box(width: 1pt, height: 1pt))) #label(name)]

#let template(source) = [#metadata(source) <pptx:template>]

#let layout(name) = context _marker(_page-label("layout:" + name))

#let phb(key, value) = _marker("pptx:phb:" + key + "=" + str(value))

#let ph(name, x, y, width, body, height: auto) = context [
  #place(top + left, dx: x, dy: y, box(width: width, height: height, body))
  #label(_page-label("ph:" + name))
]

#let art(body) = [#place(body) <pptx:art>]

#let _dtb-index = counter("pptx-fixture-dtb")

#let dtb(
  x,
  y,
  width,
  height,
  body,
  valign: "top",
  autofit: true,
  autostyle: true,
) = {
  _dtb-index.step()
  context {
    let fields = (
      "x=" + _pt(x),
      "y=" + _pt(y),
      "w=" + _pt(width),
      "h=" + _pt(height),
      "tv=" + valign,
      "af=" + if autofit { "1" } else { "0" },
      "as=" + if autostyle { "1" } else { "0" },
    )
    let kind = "dtb:" + str(_dtb-index.get().first()) + ":" + fields.join(";")
    [#place(top + left, dx: x, dy: y, box(width: width, height: height, body)) #label(_page-label(kind))]
  }
}

/// A chart preview at (`x`, `y`) in the page's content area: a flat
/// picture the export replaces with a native chart built from `fields`
/// (`key=value` pairs, see `crates/typst-pptx/src/chart.rs`).
#let _chart-index = counter("pptx-fixture-chart")

#let _preview = bytes(
  "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 3'>"
    + "<rect width='4' height='3' fill='#dddddd'/></svg>",
)

/// A chart field's value as the label writes it: `none` for a field left
/// unset, so the string "none" is `%6Eone`; `%` and `;` percent-escaped.
/// The fixtures write lists already joined with the separators (`|`, `||`,
/// `~`, `,`), which stay as they are.
#let _field(value) = {
  if value == none { return "none" }
  let text = str(value)
  if text == "none" { return "%6Eone" }
  text.replace("%", "%25").replace(";", "%3B")
}

#let chart(x, y, width, height, fields) = {
  _chart-index.step()
  context {
    let pairs = fields.pairs().map(((key, value)) => key + "=" + _field(value))
    let kind = "chart:" + str(_chart-index.get().first()) + ":" + pairs.join(";")
    place(top + left, dx: x, dy: y)[
      #image(_preview, format: "svg", width: width, height: height, fit: "stretch")
      #label(_page-label(kind))
    ]
  }
}
