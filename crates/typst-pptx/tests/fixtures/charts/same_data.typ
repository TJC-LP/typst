// Three charts with the same data and different options: each slide keeps
// its own chart part with its own options.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 40pt)

#let data = (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Net Revenue~480~495~512",
  ttl: "Net Revenue",
  sl: 0,
)

= Full view

#chart(40pt, 100pt, 400pt, 280pt, data)

#pagebreak()

= Zoomed view

#chart(40pt, 100pt, 400pt, 280pt, data + (ymin: 450, ymax: 520, yint: 10, ynf: "$#,##0"))

#pagebreak()

= Legend variant

#chart(40pt, 100pt, 400pt, 280pt, data + (sl: 1, lgp: "b"))
