//! Direct text boxes (a `place` labelled with its geometry): each one's text
//! in one text box at that geometry, as typst set it. And shapes placed at
//! computed coordinates.

mod support;

use support::{deck_fixture, elements, frame_pt, paragraphs, shape_with, texts};

fn slide() -> String {
    deck_fixture("direct/text_boxes.typ").slide(1)
}

#[test]
fn blank_lines_stay_paragraphs_and_inner_sizes_apply() {
    let slide = slide();
    let shape = shape_with(&slide, "First paragraph sentence.");
    assert_eq!(frame_pt(&shape), (60.0, 40.0, 320.0, 120.0));
    let paras: Vec<String> =
        paragraphs(&shape).into_iter().filter(|p| !p.is_empty()).collect();
    assert_eq!(
        paras,
        [
            "First paragraph sentence.",
            "Second paragraph sentence.",
            "Third sized sentence."
        ]
    );
    let third = elements(&shape, "a:r")
        .into_iter()
        .find(|r| texts(r).contains("Third"))
        .unwrap();
    assert!(third.contains(r#"sz="2000""#), "{third}");
    let first = elements(&shape, "a:r")
        .into_iter()
        .find(|r| texts(r).contains("First"))
        .unwrap();
    assert!(first.contains(r#"sz="900""#), "{first}");
}

#[test]
fn a_wrapped_box_exports_its_argument() {
    let slide = slide();
    let shape = shape_with(&slide, "Example Co. expands capacity in Q3");
    assert_eq!(frame_pt(&shape), (60.0, 180.0, 300.0, 40.0));
    assert!(!texts(&slide).contains(" b "), "{slide}");
}

#[test]
fn spacing_stays_visible() {
    let slide = slide();
    let nbsp = texts(&shape_with(&slide, "inside box"));
    assert!(nbsp.contains("Gap\u{a0}$275mm inside box"), "{nbsp:?}");
    let spaced = texts(&shape_with(&slide, "spaced"));
    assert!(!spaced.contains("AlphaBeta"), "{spaced:?}");
    let tight = texts(&shape_with(&slide, "together"));
    assert!(tight.contains("TightKern together"), "{tight:?}");
}

#[test]
fn a_bold_span_keeps_weight_colour_and_size() {
    let slide = slide();
    let shape = shape_with(&slide, "remaining plain text");
    let alert = elements(&shape, "a:r")
        .into_iter()
        .find(|r| texts(r) == "ALERT:")
        .unwrap();
    assert!(alert.contains(r#"b="1""#), "{alert}");
    assert!(alert.contains("C00000") && alert.contains(r#"sz="1200""#), "{alert}");
    let plain = elements(&shape, "a:r")
        .into_iter()
        .find(|r| texts(r).contains("remaining"))
        .unwrap();
    assert!(!plain.contains(r#"b="1""#), "{plain}");
}

#[test]
fn an_empty_box_has_no_brackets() {
    let slide = slide();
    assert!(!texts(&slide).contains("[]"), "{slide}");
    assert!(texts(&slide).contains("Nonempty control"));
}

#[test]
fn leading_numbers_stay_as_typst_drew_them() {
    let slide = slide();
    // "7) " isn't list markup: literal text.
    let seventh = shape_with(&slide, "Seventh ranked item");
    assert_eq!(texts(&seventh), "7) Seventh ranked item");
    assert!(!seventh.contains("buAutoNum"), "{seventh}");
    // "3. " is an enum item: an auto-numbered paragraph.
    let third = shape_with(&slide, "Third ranked item");
    assert!(third.contains(r#"<a:buAutoNum type="arabicPeriod""#), "{third}");
    // `set enum(numbering: "a)")`: numbered a), at the box's 12 pt.
    let item = shape_with(&slide, "Item under enum set");
    assert!(item.contains(r#"<a:buAutoNum type="alphaLcParenR""#), "{item}");
    assert!(item.contains(r#"sz="1200""#), "{item}");
}

#[test]
fn computed_coordinates_land_exactly() {
    let slide = deck_fixture("direct/computed_lengths.typ").slide(1);
    let frames: Vec<(f64, f64, f64, f64)> =
        support::shapes(&slide).iter().map(|sp| frame_pt(sp)).collect();
    for (x, y) in [(36.0, 98.75), (36.0, 200.0), (300.0, 300.0)] {
        let found = frames.iter().any(|&(fx, fy, w, h)| {
            (fx - x).abs() < 0.01
                && (fy - y).abs() < 0.01
                && (w - 120.0).abs() < 0.01
                && (h - 40.0).abs() < 0.01
        });
        assert!(found, "a 120 × 40 pt shape at ({x}, {y}) in {frames:?}");
    }
    let text = texts(&slide);
    for label in ["Dict Y", "Fn Y", "Literal Z"] {
        assert!(text.contains(label), "{label} in {text}");
    }
}
