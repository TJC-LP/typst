// Escaped markup characters and XML special characters reach the deck as
// literal text: in a heading, a paragraph, a list, a styled span and a
// table cell.
#set page(width: 960pt, height: 540pt, margin: 36pt)

= Price \$100 \# 1

Costs \$5 \& more: \* \_ \[x\] \\ and \<tags\> & "quotes".

- Item with \$9.99
- Item with a < b > c

#text(fill: red)[Styled \$42]

#table(columns: 2, [\$1,000], [A & B])
