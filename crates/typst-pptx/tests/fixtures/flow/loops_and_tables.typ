// Text from a loop and tables built from arrays and literals.
// Synthetic W1-campaign probe (the c031 verify-integrity family): loop-
// generated paragraphs followed by a spread-built table and a literal
// table. At the time this harness landed, conversion silently dropped
// the loop rows and the first table (exit 0) — `--verify` turns that
// into ERROR findings. Used by the #[ignore]d campaign probe in
// tests/verify_integrity.rs; un-ignore once the fix wave lands.
// All names and numbers are invented sentinels.
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Verify Probe

#let items = ("Alphaline", "Betaline", "Gammaline")
#for it in items [Loop row #it \ ]

#let data = (([Cell Adam], [1.25]), ([Cell Bravo], [2.50]))
#table(columns: 2, ..data.flatten())

#table(columns: 2, [Lit Charlie], [3.75])
