// A two-series column chart with a negative value: each series writes
// `<c:invertIfNegative>` in its schema position.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 36pt)

= Negative bars

#chart(36pt, 100pt, 600pt, 360pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Net Revenue~480~495~512||Gross Profit~300~\u{2212}120~340",
))
