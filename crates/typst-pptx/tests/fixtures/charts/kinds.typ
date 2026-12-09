// One chart of each kind: stacked bars, line, pie, range bars, and a
// legend and data labels turned on with a number format.
#import "/deck.typ": chart
#set page(width: 960pt, height: 540pt, margin: 40pt)

= Chart kinds

#chart(40pt, 80pt, 420pt, 200pt, (
  ct: "bar", dir: "bar", grp: "stacked",
  cats: "North|South|West",
  ser: "Product~12~18~27||Services~5~7~9",
  sc: "1F77B4,FF7F0E",
  sl: 1, lgp: "r",
))
#chart(500pt, 80pt, 420pt, 200pt, (
  ct: "line",
  cats: "Jan|Feb|Mar|Apr",
  ser: "Orders~3~5~4~6",
  sdl: 1, lnf: "0.0",
  xat: "Month", yat: "Orders",
))
#chart(40pt, 300pt, 420pt, 200pt, (
  ct: "pie",
  cats: "Alpha|Beta|Gamma",
  ser: "Share~50~30~20",
  ttl: "Share of units",
))
#chart(500pt, 300pt, 420pt, 200pt, (
  ct: "range-bar",
  cats: "Low case|Base case|High case",
  // Each range as its base and its length.
  ser: "Base~10~14~18||Range~6~6~8",
))
