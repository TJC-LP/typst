// A direct text box above a native table, both in the deck once.
#import "/deck.typ": dtb
#set page(width: 960pt, height: 540pt, margin: 0pt)
#set text(size: 16pt)

#dtb(36pt, 100pt, 400pt, 120pt, text(size: 12pt)[Echoline sentinel caption])

#pad(36pt)[
  = Overlap probe

  #v(120pt)

  #table(
    columns: 2,
    [Metric], [Value],
    [Deltaline], [42.5],
  )
]
