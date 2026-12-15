// Typst's typographic quotes reach the deck as the characters typst drew,
// and `smartquote(enabled: false)` keeps straight ones.
#set page(width: 960pt, height: 540pt, margin: 36pt)

"Double quoted" and 'single quoted' text, it's here.

#table(columns: 1, ["Cell quote"])

#[
  #set smartquote(enabled: false)
  "Straight quotes" stay 'straight'.
]

#[
  #set smartquote(quotes: "«»")
  "Guillemets" here.
]
