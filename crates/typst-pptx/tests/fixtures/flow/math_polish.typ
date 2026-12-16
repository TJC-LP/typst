// Equations as PowerPoint math, polished: operators beside units and at
// an equation's start keep typst's spaces, a sign after one too, in a
// display fraction's parts as well; a fraction of fractions at the
// start of a line keeps the text's size; an equation in a link and a link
// in an equation keep their link (a clear shape over the math goes
// there), a fraction that jumps to another slide stays stacked, and one
// that links to its own slide has no shape over it; and
// an equation typst breaks across pages shows each page's rows on its
// slide.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 24pt)
#show heading: set block(below: 24pt)

= Operators beside units

Water $= 18 "g" times 16 = 288 "g"$ for one cup.

Yield $= 1.35% times 288 "g" div 18 "g" = 21.6%$ at most.

Loss: $"profit" = -3$, $"net" = -"cost" + "gain"$, $"total" = sum x$.

$ "posterior odds" = "likelihood ratio" times "prior odds" $

$ a &= b + "c" \ &= d $

$ "cost" = ("price" times "qty") / "units" $

#pagebreak()

= Fractions of fractions

$(1/2)/(3/4)$ of a cup starts this line.

- $(a/b)/(c/d)$ starts this item.

#table(
  columns: 2,
  inset: 10pt,
  [$(1/2)/(3/4)$], [in a cell],
  [$1/(1/2)$], [nested below],
)

#pagebreak()

= Links <links>

See #link(<rows>)[$1/2$] for the rows that go on.

- Back to #link(<links>)[$a/b$] on this slide.

$ E = m #link("https://en.wikipedia.org/wiki/Speed_of_light")[$c^2$] $

#link("https://example.com")[$ a / b + 1 $]

#pagebreak()

= Rows across slides <rows>

#show math.equation: set block(breakable: true)

#v(150pt)

$ f(x) &= (x + 1)^2 \
  &= x^2 + 2 x + 1 \
  &= x (x + 2) + 1 \
  &= x^2 + x + x + 1 \
  &= (x^2 + x) + (x + 1) \
  &= x (x + 1) + (x + 1) \
  &= (x + 1)(x + 1) $
