//! Pictures: image files, stored once each, and what has no `PowerPoint`
//! shape (curves, polygons, circles, rounded rectangles), drawn as a
//! picture where typst drew it. Rectangles and lines stay shapes.

mod support;

use support::{deck_fixture, elements, frame_pt};

#[test]
fn an_image_drawn_twice_is_stored_once() {
    let deck = deck_fixture("flow/images.typ");
    let slide = deck.slide(1);
    assert_eq!(slide.matches("<p:pic>").count(), 3, "{slide}");
    let media = deck.parts_under("ppt/media/");
    assert_eq!(media.len(), 2, "{media:?}");
    assert!(media.iter().any(|m| m.ends_with(".png")), "{media:?}");
    assert!(
        media.iter().any(|m| m.ends_with(".jpg") || m.ends_with(".jpeg")),
        "{media:?}"
    );
    let rels = deck.slide_rels(1);
    assert!(rels.contains("relationships/image"), "{rels}");
    // Each picture as large as typst drew it.
    let widths: Vec<f64> =
        elements(&slide, "p:pic").iter().map(|p| frame_pt(p).2).collect();
    assert_eq!(widths, [120.0, 60.0, 80.0]);
}

#[test]
fn curves_and_polygons_are_pictures() {
    let deck = deck_fixture("flow/vector_fallback.typ");
    let slide = deck.slide(1);
    let pictures = elements(&slide, "p:pic");
    assert_eq!(pictures.len(), 2, "{slide}");
    assert!(deck.parts_under("ppt/media/").iter().all(|m| m.ends_with(".png")));
    // The polygon's picture where typst drew it, at least its size.
    let (x, _, w, h) = frame_pt(&pictures[1]);
    assert!((x - 436.0).abs() < 2.0 && w >= 60.0 && h >= 50.0, "{}", pictures[1]);
    assert!(deck.all_text().contains("Body text beside a rasterized diagram."));
}

#[test]
fn rectangles_and_lines_stay_shapes() {
    let deck = deck_fixture("flow/shapes.typ");
    let slide = deck.slide(1);
    assert!(slide.contains(r#"<a:prstGeom prst="rect">"#), "{slide}");
    assert!(slide.contains("4472C4"), "{slide}");
    assert!(slide.contains(r#"prst="line""#) || slide.contains("<p:cxnSp>"), "{slide}");
    assert!(slide.contains("ED7D31"), "{slide}");
    // Circle, ellipse and rounded rectangle: pictures, or their preset
    // shapes; never lost.
    let drawn = elements(&slide, "p:pic").len()
        + slide.matches(r#"prst="ellipse""#).count()
        + slide.matches(r#"prst="roundRect""#).count();
    assert!(drawn >= 3, "{slide}");
}

#[test]
fn an_arc_of_a_huge_circle_keeps_the_part_on_the_slide() {
    // A circle 3600 pt across whose arc crosses the slide's bottom-right
    // corner, in a gradient (so a picture): drawn whole it would be too large
    // a picture. The part on the slide is drawn, at full resolution.
    let deck = support::deck_str(
        r##"
#set page(width: 960pt, height: 540pt, margin: 36pt)
Text beside the arc.
#place(
  bottom + right,
  dx: 3000pt,
  dy: 3000pt,
  circle(radius: 1800pt, stroke: 8pt + gradient.linear(rgb("#85B6F2"), rgb("#012169"))),
)
"##,
    );
    let dropped: Vec<_> = deck
        .report
        .issues
        .iter()
        .filter(|i| i.kind == typst_pptx::IssueKind::Dropped)
        .collect();
    assert!(dropped.is_empty(), "{dropped:?}");
    let drawn: Vec<_> = deck
        .report
        .issues
        .iter()
        .filter(|i| i.kind == typst_pptx::IssueKind::Rasterized)
        .collect();
    assert!(drawn.len() == 1 && !drawn[0].message.contains("dpi"), "{drawn:?}");
    let slide = deck.slide(1);
    let pictures = elements(&slide, "p:pic");
    assert_eq!(pictures.len(), 1, "{slide}");
    // The picture holds the part of the circle on the slide, inside it.
    let (x, y, w, h) = frame_pt(&pictures[0]);
    assert!(x >= 0.0 && y >= 0.0, "{}", pictures[0]);
    assert!(x + w <= 960.5 && y + h <= 540.5, "{}", pictures[0]);
    assert!(w > 0.0 && h > 0.0, "{}", pictures[0]);
}
