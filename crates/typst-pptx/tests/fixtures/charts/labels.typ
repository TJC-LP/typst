// Data label and axis controls: tick label position, labels skipped by
// index, a value axis number format, on a column chart and a waterfall.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 36pt)

= Chart label controls

#chart(36pt, 100pt, 400pt, 280pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "FY22|FY23|FY24",
  ser: "Net Revenue~480~495~512",
  sdl: 1, tlp: "low", lsk: "1", ynf: "$#,##0",
))

#pagebreak()

= Bridge

#chart(36pt, 100pt, 400pt, 280pt, (
  ct: "waterfall",
  cats: "Start|Price|Volume|End",
  // The derived series a waterfall is drawn from: 100, +30, -20, 110.
  ser: "Base~0~100~110~0||Increase~0~30~0~0||Decrease~0~0~20~0||Total~100~0~0~110",
  sdl: 1, tlp: "none", lsk: "1", ynf: "$#,##0",
))
