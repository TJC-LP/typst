// Hyperlinks: a bare link, a link inside a paragraph, and a second link with
// the same text elsewhere. Each is written once, with its own target.
#set page(width: 960pt, height: 540pt, margin: 36pt)

#link("https://example.com/docs")[Read the docs]

Before the link #link("https://example.com/guide")[the guide] after the link.

#link("https://example.com/other")[the guide]

#link("https://example.com/?q=Tom & Jerry")[Search]
