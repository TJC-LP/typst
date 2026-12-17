//! Pictures: image files, stored once each, and what has no `PowerPoint`
//! shape (curves, polygons, circles, rounded rectangles), drawn as a
//! picture where typst drew it. Rectangles and lines stay shapes.

mod support;

use support::{deck_fixture, elements, frame_pt, shape_with, shapes};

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
fn dashed_strokes_keep_their_dashes() {
    let deck = deck_fixture("flow/dashed_strokes.typ");
    let slide = deck.slide(1);
    // Every stroke is a shape of its own, none a picture.
    assert!(elements(&slide, "p:pic").is_empty(), "{slide}");
    let drawn = shapes(&slide);
    let lines_in = |color: &str| -> Vec<String> {
        drawn
            .iter()
            .filter(|sp| sp.contains(r#"prst="line""#) && sp.contains(color))
            .flat_map(|sp| elements(sp, "a:ln"))
            .collect()
    };
    let rect_in = |color: &str| -> String {
        let found: Vec<String> = drawn
            .iter()
            .filter(|sp| sp.contains(r#"prst="rect""#) && sp.contains(color))
            .flat_map(|sp| elements(sp, "a:ln"))
            .collect();
        assert_eq!(found.len(), 1, "one rectangle in {color}: {slide}");
        found[0].clone()
    };
    // A line's dash: its preset, or its own pattern's dash/gap pairs.
    let dash = |ln: &str| -> String {
        if let Some((_, rest)) = ln.split_once(r#"<a:prstDash val=""#) {
            return rest[..rest.find('"').unwrap()].to_string();
        }
        elements(ln, "a:ds")
            .iter()
            .map(|ds| {
                let attr = |name: &str| {
                    let (_, rest) = ds.split_once(&format!(r#"{name}=""#)).unwrap();
                    rest[..rest.find('"').unwrap()].to_string()
                };
                format!("{}/{}", attr("d"), attr("sp"))
            })
            .collect::<Vec<_>>()
            .join(" ")
    };

    // typst's named patterns, top to bottom, 2 pt wide, then "dashed" 6 pt
    // wide and "densely-dash-dotted" 1 pt wide: a preset where it draws
    // typst's lengths (in thousandths of a percent of the width), the
    // pattern as it is otherwise. The dash comes after the line's fill.
    let named = lines_in("1F4E79");
    let dashes: Vec<String> = named.iter().map(|ln| dash(ln)).collect();
    assert_eq!(
        dashes,
        [
            "sysDot",
            "100000/50000",
            "100000/200000",
            "150000/150000",
            "150000/100000",
            "150000/300000",
            "150000/100000 100000/100000",
            "50000/50000",
            "sysDashDot",
        ],
        "{slide}"
    );
    for (ln, width) in
        named.iter().zip(["25400"; 7].into_iter().chain(["76200", "12700"]))
    {
        assert!(
            ln.starts_with(&format!(r#"<a:ln w="{width}" cap="flat"><a:solidFill>"#)),
            "{ln}"
        );
        assert!(
            ln.contains("</a:solidFill><a:prstDash")
                || ln.contains("</a:solidFill><a:custDash"),
            "{ln}"
        );
    }

    // Any other pattern as it is, in line widths: (8pt, 3pt, 2pt, 3pt) on a
    // line 2 pt wide.
    let custom = lines_in("C00000");
    assert_eq!(custom.len(), 1, "{slide}");
    assert_eq!(dash(&custom[0]), "400000/150000 100000/150000");
    // Round dots 8 pt apart on a line 4 pt wide: a dot as long as the line
    // is wide, then a gap as long, PowerPoint's round dot.
    let dots = lines_in("548235");
    assert_eq!(dots.len(), 1, "{slide}");
    assert!(dots[0].contains(r#"cap="rnd""#), "{}", dots[0]);
    assert_eq!(dash(&dots[0]), "sysDot");

    // Rectangles: dashed, dotted over a fill (one shape), dash-dotted and
    // a pattern of their own.
    assert_eq!(dash(&rect_in("1F4E79")), "150000/150000");
    assert_eq!(dash(&rect_in("C55A11")), "100000/80000");
    assert!(
        drawn.iter().any(|sp| sp.contains("DEEAF6") && sp.contains("C55A11")),
        "{slide}"
    );
    assert_eq!(dash(&rect_in("7030A0")), "150000/100000 100000/100000");
    assert_eq!(dash(&rect_in("C00000")), "400000/133333 66667/133333");

    // The table's borders, 1 pt wide: every edge dashed, 3 pt on, 3 pt off.
    let table = &elements(&slide, "a:tbl")[0];
    let sides: Vec<String> = ["a:lnL", "a:lnR", "a:lnT", "a:lnB"]
        .iter()
        .flat_map(|tag| elements(table, tag))
        .filter(|side| !side.contains("<a:noFill/>"))
        .collect();
    assert!(!sides.is_empty(), "{table}");
    for side in &sides {
        assert_eq!(dash(side), "300000/300000", "{side}");
    }

    // Nothing is reported as drawn solid.
    assert!(
        deck.report
            .issues
            .iter()
            .all(|i| i.kind != typst_pptx::IssueKind::Stroke),
        "{:?}",
        deck.report.issues
    );
}

#[test]
fn dots_caps_and_direction_keep_typsts_dashes() {
    let deck = deck_fixture("flow/line_dots_direction.typ");
    let slide = deck.slide(1);
    // Every line is a shape, the one at 180° too.
    assert!(elements(&slide, "p:pic").is_empty(), "{slide}");
    let lines: Vec<String> = shapes(&slide)
        .into_iter()
        .filter(|sp| sp.contains(r#"prst="line""#))
        .collect();
    let in_color = |color: &str| -> Vec<&String> {
        lines.iter().filter(|sp| sp.contains(color)).collect()
    };
    let attr = |xml: &str, name: &str| -> String {
        let (_, rest) = xml.split_once(&format!(r#"{name}=""#)).unwrap();
        rest[..rest.find('"').unwrap()].to_string()
    };
    let dash = |sp: &str| -> String {
        if sp.contains("<a:prstDash") {
            return attr(sp, "<a:prstDash val");
        }
        elements(sp, "a:ds")
            .iter()
            .map(|ds| format!("{}/{}", attr(ds, "d"), attr(ds, "sp")))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let look = |sp: &str| -> String {
        if !sp.contains("<a:prstDash") && !sp.contains("<a:custDash") {
            return "solid".to_string();
        }
        format!("{} {}", attr(sp, "cap"), dash(sp))
    };

    // Round dots, a width long, the rest of the pattern the gap; dots as
    // far apart as they are wide, and "dotted" with round caps, have no
    // gap left, so they are solid. Round-capped dashes are a width longer
    // than typst's dash, square- and flat-capped ones as they are. A dot
    // whose caps overlap the next dash joins it.
    let capped: Vec<String> = in_color("548235")
        .into_iter()
        .chain(in_color("1F4E79"))
        .chain(in_color("7030A0").into_iter().take(1))
        .chain(in_color("C55A11"))
        .map(|sp| look(sp))
        .collect();
    assert_eq!(
        capped,
        [
            "rnd sysDot",
            "rnd 100000/200000",
            "solid",
            "solid",
            "rnd 300000/200000",
            "sq 200000/300000",
            "flat 200000/300000",
            "rnd 500000/200000 100000/200000",
            "rnd 550000/200000",
        ],
        "{slide}"
    );

    // The same pattern each way: a line drawn right to left, bottom to
    // top or up its slope is flipped both ways, so its dashes start where
    // typst starts them.
    let flipped = |sp: &str| sp.contains(r#"<a:xfrm flipH="1" flipV="1">"#);
    let red: Vec<(bool, (f64, f64, f64, f64))> = in_color("C00000")
        .into_iter()
        .map(|sp| (flipped(sp), frame_pt(sp)))
        .collect();
    assert_eq!(
        red,
        [
            (false, (520.0, 102.0, 250.0, 0.0)),
            (true, (520.0, 152.0, 250.0, 0.0)),
            (false, (560.0, 214.0, 0.0, 250.0)),
            (true, (620.0, 214.0, 0.0, 250.0)),
            (false, (690.0, 214.0, 200.0, 150.0)),
            (true, (730.0, 254.0, 200.0, 150.0)),
        ],
        "{slide}"
    );
    for sp in in_color("C00000") {
        assert_eq!(dash(sp), "400000/133333 66667/133333", "{sp}");
    }
    // A line at 180°: right to left, from 900 pt back to 640 pt.
    let back = in_color("7030A0")[1];
    assert!(flipped(back), "{back}");
    let (x, _, w, h) = frame_pt(back);
    assert!((x - 640.0).abs() < 0.01 && (w - 260.0).abs() < 0.01 && h == 0.0, "{back}");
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

#[test]
fn see_through_colours_keep_their_alpha() {
    let deck = deck_fixture("flow/see_through_and_turned.typ");
    let slide = deck.slide(1);
    // How opaque each colour is, in thousandths of a percent.
    let alpha = |color: &str, val: &str| {
        format!(r#"<a:srgbClr val="{color}"><a:alpha val="{val}"/></a:srgbClr>"#)
    };
    // Fills and strokes of shapes and lines, see-through, stay shapes.
    for (color, val) in [
        ("C00000", "50196"),
        ("1F4E79", "60000"),
        ("548235", "29804"),
        ("C55A11", "50196"),
        ("7030A0", "40000"),
        ("000000", "29804"),
        ("FFC000", "50196"),
    ] {
        let found = shapes(&slide).into_iter().any(|sp| sp.contains(&alpha(color, val)));
        assert!(found, "no shape in #{color} at {val}: {slide}");
    }
    // The rounded block's fill and stroke are one shape.
    let block = shapes(&slide)
        .into_iter()
        .find(|sp| {
            sp.contains(r#"prst="roundRect""#) && sp.contains(&alpha("FFC000", "50196"))
        })
        .expect("the see-through block");
    assert!(block.contains(&alpha("1F4E79", "69804")), "{block}");
    // Text, and a table's cell fills and borders.
    let faint = shape_with(&slide, "Faint text");
    assert!(faint.contains(&alpha("1F4E79", "50196")), "{faint}");
    let table = elements(&slide, "a:tbl").swap_remove(0);
    assert!(table.contains(&alpha("1F4E79", "80000")), "{table}");
    assert!(table.contains(&alpha("C55A11", "25098")), "{table}");
    assert!(table.contains(&alpha("000000", "40000")), "{table}");
    // None of it is reported as approximated.
    let fills: Vec<_> = deck
        .report
        .issues
        .iter()
        .filter(|i| {
            i.kind == typst_pptx::IssueKind::Fill || i.message.contains("translucent")
        })
        .collect();
    assert!(fills.is_empty(), "{fills:?}");
}

#[test]
fn rotated_content_is_turned_in_the_deck() {
    let deck = deck_fixture("flow/see_through_and_turned.typ");
    let slide = deck.slide(1);
    let rot = |xml: &str| -> Option<i64> {
        let (_, rest) = xml.split_once(r#"<a:xfrm rot=""#)?;
        Some(rest[..rest.find('"').unwrap()].parse().unwrap())
    };
    let close = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| {
        (a.0 - b.0).abs() < 0.5
            && (a.1 - b.1).abs() < 0.5
            && (a.2 - b.2).abs() < 0.5
            && (a.3 - b.3).abs() < 0.5
    };

    // A rectangle turned about its centre: upright where typst laid it
    // out, turned 30° clockwise.
    let rect = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"<a:srgbClr val="548235"/>"#))
        .expect("the turned rectangle");
    assert_eq!(rot(&rect), Some(1_800_000), "{rect}");
    assert!(close(frame_pt(&rect), (580.0, 100.0, 120.0, 50.0)), "{rect}");

    // The block: its fill and stroke one shape, its text a box, both
    // turned 15° back.
    let block = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"prst="roundRect""#) && rot(sp).is_some())
        .expect("the turned block");
    assert_eq!(rot(&block), Some(20_700_000), "{block}");
    let words = shape_with(&slide, "A turned block");
    assert_eq!(rot(&words), Some(20_700_000), "{words}");

    // The picture, the ellipse, the line turned twice, and text turned
    // a quarter back, half round, and turned while grown.
    let pictures = elements(&slide, "p:pic");
    let turned: Vec<_> = pictures.iter().filter_map(|p| rot(p)).collect();
    assert_eq!(turned, [2_700_000], "{slide}");
    let ellipse = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"prst="ellipse""#) && rot(sp).is_some())
        .expect("the turned ellipse");
    assert_eq!(rot(&ellipse), Some(1_200_000), "{ellipse}");
    assert!(close(frame_pt(&ellipse), (740.0, 220.0, 100.0, 50.0)), "{ellipse}");
    let line = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"prst="line""#) && sp.contains("C00000"))
        .expect("the turned line");
    assert_eq!(rot(&line), Some(2_700_000), "{line}");
    for (text, angle) in [
        ("Up the side", 16_200_000),
        ("Upside down", 10_800_000),
        ("Grown and turned", 20_400_000),
    ] {
        let sp = shape_with(&slide, text);
        assert_eq!(rot(&sp), Some(angle), "{sp}");
    }
    // Grown 150%: its text is set that much larger.
    assert!(shape_with(&slide, "Grown and turned").contains(r#"sz="2400""#));

    // What can't turn stays as typst drew it, reported: the skewed
    // rectangle a picture, the mirrored text upright, and the turned cell's
    // text in its upright cell.
    assert_eq!(pictures.len(), 2, "{slide}");
    assert_eq!(rot(&shape_with(&slide, "Mirrored")), None);
    let unturned: Vec<&str> = deck
        .report
        .issues
        .iter()
        .filter(|i| i.slide == 1 && i.message.contains("can't be turned"))
        .map(|i| i.message.as_str())
        .collect();
    assert_eq!(unturned.len(), 3, "{unturned:?}");
    assert!(
        unturned
            .iter()
            .any(|m| m.contains("\"B\"") && m.contains("in a table"))
    );
    assert!(
        unturned
            .iter()
            .any(|m| m.contains("Mirrored") && m.contains("reflected"))
    );
    assert!(unturned.iter().any(|m| m.contains("a shape") && m.contains("skewed")));
}

#[test]
fn turned_content_cut_by_a_clip_stays_cut() {
    let deck = deck_fixture("flow/see_through_and_turned.typ");
    let slide = deck.slide(2);
    let rot = |xml: &str| xml.contains(r#"<a:xfrm rot=""#);
    let on_slide_2 = |i: &&typst_pptx::Issue| i.slide == 2;

    // A bar turned past the edges of its clipped box: a picture cut to
    // the box, as typst cuts it, not the whole bar turned.
    let bar = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"<a:srgbClr val="1F4E79"/>"#) && rot(sp));
    assert!(bar.is_none(), "{slide}");
    let pictures = elements(&slide, "p:pic");
    let cut = pictures
        .iter()
        .map(|p| frame_pt(p))
        .find(|&(x, y, w, h)| x >= 99.5 && y >= 99.5 && x + w <= 200.5 && y + h <= 160.5);
    assert!(cut.is_some(), "{pictures:?}");

    // Turned text running past its clipped box keeps today's warning.
    let issues: Vec<_> = deck.report.issues.iter().filter(on_slide_2).collect();
    assert!(
        issues.iter().any(|i| {
            i.message.contains("clipped frame") && i.message.contains("Words run")
        }),
        "{issues:?}"
    );

    // A turned rectangle inside its clipped box is turned in the deck.
    let inside = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"<a:srgbClr val="548235"/>"#))
        .expect("the turned rectangle inside the box");
    assert!(rot(&inside), "{inside}");

    // A turned frame that fits its clipped box but draws past it: a
    // picture cut to the box too.
    let spill = shapes(&slide)
        .into_iter()
        .find(|sp| sp.contains(r#"<a:srgbClr val="C00000"/>"#));
    assert!(spill.is_none(), "{slide}");
    let cut = pictures.iter().map(|p| frame_pt(p)).find(|&(x, y, w, h)| {
        x >= 399.5 && y >= 299.5 && x + w <= 520.5 && y + h <= 420.5
    });
    assert!(cut.is_some(), "{pictures:?}");
    let pictured = issues
        .iter()
        .filter(|i| {
            i.message
                .contains("can't be turned in the deck (it is in a clipped frame)")
        })
        .count();
    assert_eq!(pictured, 3, "{issues:?}");

    // Clipped inside a turned frame (a cover image, a circle in a box, a
    // rectangle in a rounded box): nothing drawn larger than its clip, a
    // turned picture the clip's size for each, and no warning that the
    // deck shows all of it.
    let right = |&(x, _, _, _): &(f64, f64, f64, f64)| x >= 650.0;
    let larger = |&(_, _, w, h): &(f64, f64, f64, f64)| w > 120.5 || h > 60.5;
    for sp in shapes(&slide) {
        let frame = frame_pt(&sp);
        if right(&frame) {
            assert!(!sp.contains(r#"<a:srgbClr val="7030A0"/>"#), "{sp}");
            assert!(!larger(&frame), "{sp}");
        }
    }
    let turned: Vec<_> = pictures
        .iter()
        .filter(|p| rot(p))
        .map(|p| frame_pt(p))
        .filter(right)
        .collect();
    assert!(!turned.iter().any(larger), "{turned:?}");
    let sized = |w: f64, h: f64| {
        turned
            .iter()
            .filter(|f| (f.2 - w).abs() < 0.5 && (f.3 - h).abs() < 0.5)
            .count()
    };
    assert_eq!(sized(120.0, 60.0), 1, "{turned:?}");
    assert_eq!(sized(80.0, 40.0), 2, "{turned:?}");
    assert!(
        !issues.iter().any(|i| i.message.contains("shows all of it")
            && (i.message.contains("an image") || i.message.contains("a shape"))),
        "{issues:?}"
    );
    let cut = issues
        .iter()
        .filter(|i| {
            i.message.contains("turned") && i.message.contains("a clipped frame cuts")
        })
        .count();
    assert_eq!(cut, 3, "{issues:?}");
}
