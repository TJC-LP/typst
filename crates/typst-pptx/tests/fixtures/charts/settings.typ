// Chart settings on every kind of chart: value axis bounds and legend
// position on a waterfall and range bars, series colours on a line chart,
// point colours on a column chart, and chart-wide text options on a pie.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 40pt)

= Bridge on a fixed scale

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "waterfall",
  cats: "Start|Price|Volume|End",
  // The derived series a waterfall is drawn from: 100, +30, -20, 110.
  ser: "Base~0~100~110~0||Increase~0~30~0~0||Decrease~0~0~20~0||Total~100~0~0~110",
  ymin: 80, ymax: 140, yint: 20,
  sl: 1, lgp: "b",
))

#pagebreak()

= Ranges on a fixed scale

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "range-bar",
  cats: "Low case|Base case|High case",
  ser: "Base~10~14~18||Range~6~6~8",
  ymin: 0, ymax: 40, yint: 5,
  sl: 1, lgp: "t",
))

#pagebreak()

= Line colours

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "line",
  cats: "Jan|Feb|Mar|Apr",
  ser: "House~84.5~85~85.5~86||Single~86~86.5~87.25~87.5",
  sc: "2E7D32,C62828",
  ymin: 82, ymax: 90, yint: 2,
))

#pagebreak()

= Point colours

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "bar", dir: "col", grp: "clustered",
  cats: "North|South|West",
  ser: "Sales~12~18~27",
  pc: "2E7D32,none,C62828",
))

#pagebreak()

= Chart text on a pie

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "pie",
  cats: "Alpha|Beta|Gamma",
  ser: "Share~50~30~20",
  ext: "{\"font\":\"Arial\",\"font-size\":14,\"text-color\":\"C62828\"}",
))

#pagebreak()

= Point colours a line chart doesn't take

#chart(40pt, 100pt, 600pt, 380pt, (
  ct: "line",
  cats: "Jan|Feb",
  ser: "Orders~3~5",
  pc: "C62828,none",
))
