// A single-series chart with its legend and data labels off, and one with
// its legend and data labels on.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 40pt)

= Default legend

#chart(40pt, 100pt, 400pt, 280pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Operating profit~12~18~27",
  ttl: "Example Co.",
  sl: 0, sdl: 0,
))

#pagebreak()

= Legend on, labels formatted

#chart(40pt, 100pt, 400pt, 280pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Operating profit~12~18~27",
  sl: 1, sdl: 1, lnf: "$#,##0",
))
