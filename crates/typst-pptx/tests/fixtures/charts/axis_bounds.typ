// Explicit value axis bounds, major unit and number format.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 40pt)

= Axis bounds

#chart(40pt, 100pt, 400pt, 280pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Net Revenue~480~495~512",
  ymin: 450, ymax: 520, yint: 10, ynf: "$#,##0",
))
