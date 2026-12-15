// Table cell text styles: colour, font, size, bold and italic in header and
// body cells.
#table(
  columns: (160pt, 220pt, 160pt),
  align: (left, left, right),
  table.header(
    [#text(fill: rgb("#305496"), font: "New Computer Modern", size: 14pt)[#strong[Header Bold]]],
    [#text(fill: rgb("#7030A0"), font: "New Computer Modern", size: 13pt)[#emph[Header Italic]]],
    [#text(fill: rgb("#375623"), font: "New Computer Modern", size: 12pt)[#strong[#emph[Header Both]]]],
  ),
  [#text(fill: rgb("#C00000"), font: "New Computer Modern", size: 11pt)[Body Red]],
  [#text(fill: rgb("#0070C0"), font: "New Computer Modern", size: 10pt)[Body Blue]],
  [#text(fill: rgb("#548235"), font: "New Computer Modern", size: 12pt)[Body Green]],
  // Body-row bold/italic cells: header-row runs are force-bolded by
  // `table.header(...)` semantics on every forward pass, so only body rows
  // can prove that explicit #strong / #emph survive the roundtrip.
  [#text(fill: rgb("#BF8F00"), font: "New Computer Modern", size: 11pt)[#strong[Body Bold]]],
  [#text(fill: rgb("#2E75B6"), font: "New Computer Modern", size: 10pt)[#emph[Body Italic]]],
  [#text(fill: rgb("#843C0C"), font: "New Computer Modern", size: 12pt)[#strong[#emph[Body Both]]]],
)
