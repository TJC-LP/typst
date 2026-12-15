// The template the template fixtures go on. Exporting this deck writes a
// master and a layout for each of the dictionary's names; the fixtures
// attach that `.pptx` file (`templates/basic.pptx`) as their template file.
// The tests and `tools/pptx-validate/export-fixtures.sh` export it first.
#import "/deck.typ": template
#import "/templates/frames.typ": frames

#let ph(frame, size, ..extra) = (
  x: frame.x,
  y: frame.y,
  w: frame.w,
  h: frame.h,
  size: size,
  fill: rgb("#1A1A1A"),
  ..extra.named(),
)

#template((
  slide-width: 960pt,
  slide-height: 540pt,
  master: (
    background: (type: "solid", fill: rgb("#FFFFFF")),
    fixed-shapes: (),
    footer: none,
  ),
  layouts: (
    "Title Slide": (
      placeholders: (
        title: ph(frames.cover-title, 40pt, bold: true),
        subtitle: ph(frames.cover-subtitle, 20pt),
      ),
      fixed-shapes: (),
    ),
    "Title and Content": (
      placeholders: (
        title: ph(frames.title, 28pt),
        body: ph(frames.body, 18pt),
      ),
      fixed-shapes: (),
    ),
    "Two Content": (
      placeholders: (
        title: ph(frames.title, 28pt),
        body: ph(frames.left, 16pt),
        body_2: ph(frames.right, 16pt),
      ),
      fixed-shapes: (),
    ),
    "Title and Table": (
      placeholders: (
        title: ph(frames.title, 28pt),
        table: ph(frames.body, 14pt),
      ),
      fixed-shapes: (),
    ),
    "Title and Picture": (
      placeholders: (
        title: ph(frames.title, 28pt),
        pic: ph(frames.body, 14pt),
      ),
      fixed-shapes: (),
    ),
  ),
))

#set page(width: 960pt, height: 540pt, margin: 48pt)

Template source.
