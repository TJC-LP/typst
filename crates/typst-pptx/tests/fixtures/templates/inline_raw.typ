// Inline raw text in placeholder fills: backtick spans and `#raw` in a body
// paragraph, a list item and a title.
#import "/templates/slides.typ": *
#show: deck

#title-and-content[Inline `raw` probe][
  Run `cargo build` before `cargo test` finishes.

  - Install with `pip install example` today
  - Then call #raw("make wasm") again
]
