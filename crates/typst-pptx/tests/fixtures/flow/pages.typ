// Six pages, for exporting some of them (`typst compile --pages 1,3,5-6`):
// those pages become slides 1 to 4, in the document's order. The agenda's
// entries for the pages exported jump to their slides, and so do the
// references between them; the entries and references for pages 2 and 4,
// which aren't exported, keep their text without a jump. Each slide has
// its own page's speaker notes. Exported whole, every page is a slide and
// every link jumps.
#set page(width: 960pt, height: 540pt, margin: 48pt)
#set text(size: 24pt)
#set heading(numbering: "1.")
#show heading.where(level: 1): set block(below: 24pt)

#let note(text) = [#metadata((t: "Note", v: text)) <pdfpc>]
#let badge(n, color) = place(
  bottom + right,
  rect(width: 140pt, height: 56pt, radius: 6pt, fill: color)[
    #set align(center + horizon)
    #text(fill: white, weight: "bold")[Page #n]
  ],
)

#badge(1, rgb("#404040"))
#outline(title: [Agenda], depth: 1)
#note("Five sections; skip the ones not in this cut.")

#pagebreak()

#badge(2, rgb("#4472c4"))
= Background <background>

Where we started, and why. The numbers are in @results.
#note("Background: two minutes at most.")

#pagebreak()

#badge(3, rgb("#ed7d31"))
= Market <market>

Demand grew in every region. The risks are in @risks; the history is
in @background.
#note("Market: lead with the regional chart.")

#pagebreak()

#badge(4, rgb("#a5a5a5"))
= Results <results>

Revenue up, costs flat. What comes next is in @next.
#note("Results: the finance team has the detail.")

#pagebreak()

#badge(5, rgb("#c00000"))
= Risks <risks>

Supply is the one to watch, as @market shows.
#note("Risks: name an owner for each.")

#pagebreak()

#badge(6, rgb("#70ad47"))
= Next steps <next>

Ship in the spring; check @market and @results again in the summer.
#note("Next steps: ask for questions.")
