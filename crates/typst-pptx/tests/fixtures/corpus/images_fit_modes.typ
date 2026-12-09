= Image Fit Modes

A paragraph introduces the first image, which uses default sizing:

#image("/assets/image1.png", width: 180pt)

A short caption-like paragraph follows the image.

Two side-by-side images at the same size for visual comparison:

#grid(
  columns: (1fr, 1fr),
  column-gutter: 12pt,
  image("/assets/image1.png", width: 140pt, height: 100pt, fit: "cover"),
  image("/assets/image2.png", width: 140pt, height: 100pt, fit: "contain"),
)

A third image with explicit stretch fit:

#image("/assets/image2.png", width: 220pt, height: 60pt, fit: "stretch")

A closing paragraph after all images to exercise text-image-text flow ordering.
