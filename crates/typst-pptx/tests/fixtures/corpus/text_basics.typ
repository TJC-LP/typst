= Text Basics

A first paragraph with *bold*, _italic_, #underline[underlined], and
#strike[struck-through] runs all in the same line.

A second paragraph follows. It contains an explicit \
hard line break and some inline `raw code`.

Escape characters render literally: \$ \# \\ \[ \] \* \_

#text(size: 14pt, fill: rgb("#444444"))[
  Smaller, gray text in its own styled span.
]

A final paragraph with mixed weight: regular, *bold word*, regular,
and #text(weight: "extrabold")[extra-bold].
