// Run styles: colours in every colour form, font families, sizes, weights,
// italic, underline, strike-through and their combinations.
#set page(width: 960pt, height: 540pt, margin: 36pt)

#text(fill: rgb("#FF0000"))[Hex red] #text(fill: rgb(0, 128, 0))[Rgb green] #text(fill: blue)[Named blue] #text(fill: luma(50%))[Luma grey]

#text(font: "DejaVu Sans Mono")[Mono family] #text(font: "New Computer Modern")[Modern family]

#text(size: 24pt)[Big text] #text(size: 8pt)[Small text]

#underline[Underlined] #strike[Struck] *Bold* _Italic_ *_Bold italic_* #strike[*Struck bold*]

#text(fill: rgb("#0070C0"))[#underline[Blue underlined]]

A paragraph with *several* bold *segments* in the middle *of* plain text.

- A bullet with *bold* inside
