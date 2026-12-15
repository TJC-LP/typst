// Slides on the template in `templates/basic.typ`: each fill placed and
// labelled where its placeholder is, in the placeholder's text style.
#import "/deck.typ": *
#import "/templates/frames.typ": frames

#let deck(body) = {
  template(read("/templates/basic.pptx", encoding: none))
  set page(width: 960pt, height: 540pt, margin: 0pt)
  body
}

#let fill(name, frame, size, body) = ph(
  name,
  frame.x,
  frame.y,
  frame.w,
  height: frame.h,
  {
    set text(size: size, fill: rgb("#1A1A1A"))
    set list(marker: [•])
    body
  },
)

/// One slide: its layout and its fills, then a page break.
#let slide(layout-name, body) = {
  pagebreak(weak: true)
  layout(layout-name)
  body
}

#let title-slide(title, subtitle) = slide("Title Slide", {
  fill("title", frames.cover-title, 40pt, strong(title))
  fill("subtitle", frames.cover-subtitle, 20pt, subtitle)
})

#let title-and-content(title, body) = slide("Title and Content", {
  fill("title", frames.title, 28pt, title)
  fill("body", frames.body, 18pt, body)
})

#let two-content(title, left, right) = slide("Two Content", {
  fill("title", frames.title, 28pt, title)
  fill("body", frames.left, 16pt, left)
  fill("body_2", frames.right, 16pt, right)
})

#let title-and-table(title, table) = slide("Title and Table", {
  fill("title", frames.title, 28pt, title)
  fill("table", frames.body, 14pt, table)
})

#let title-and-picture(title, picture) = slide("Title and Picture", {
  fill("title", frames.title, 28pt, title)
  fill("pic", frames.body, 14pt, picture)
})
