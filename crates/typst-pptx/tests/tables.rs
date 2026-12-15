//! Native tables: geometry, borders, fills, spans, header rows and cell
//! text styles, and text next to a table.

mod support;

use support::{deck_fixture, deck_str, elements, frame_pt, shape_with, texts};

/// The table cells (`a:tc`) of slide `xml`, in order.
fn cells(xml: &str) -> Vec<String> {
    elements(xml, "a:tc")
}

fn cell_with(xml: &str, text: &str) -> String {
    cells(xml)
        .into_iter()
        .find(|tc| texts(tc) == text)
        .unwrap_or_else(|| panic!("no cell {text:?} in {xml}"))
}

/// A value of the attribute `name` on every `<tag` in `xml`.
fn attrs(xml: &str, tag: &str, name: &str) -> Vec<i64> {
    xml.split(&format!("<{tag} "))
        .skip(1)
        .filter_map(|rest| {
            let rest = &rest[..rest.find('>').unwrap()];
            let key = format!("{name}=\"");
            let start = rest.find(&key)? + key.len();
            rest[start..].split('"').next()?.parse().ok()
        })
        .collect()
}

#[test]
fn geometry_rows_columns_strokes_fills_and_spans() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n#include \"/corpus/table_geometry.typ\"\n",
    );
    let slide = deck.slide(1);
    assert_eq!(slide.matches("<a:tbl>").count(), 1, "{slide}");
    // Columns 160, 220, 160 pt; rows 30, 24, 24, 24 pt.
    assert_eq!(attrs(&slide, "a:gridCol", "w"), [2032000, 2794000, 2032000]);
    assert_eq!(attrs(&slide, "a:tr", "h"), [381000, 304800, 304800, 304800]);
    // A 2 pt #1F4E79 stroke on the cells' edges.
    let north = cell_with(&slide, "North");
    assert!(north.contains(r#"<a:lnL w="25400""#), "{north}");
    assert!(north.contains(r#"<a:srgbClr val="1F4E79"/>"#), "{north}");
    // The explicit fill.
    assert!(cell_with(&slide, "South").contains(r#"<a:srgbClr val="FFE699"/>"#));
    // The colspan: a cell spanning two columns, then a merged one.
    let all = cell_with(&slide, "All regions");
    assert!(all.contains(r#"gridSpan="2""#), "{all}");
    assert!(slide.contains(r#"<a:tc hMerge="1">"#), "{slide}");
    // The header row.
    assert!(slide.contains(r#"<a:tblPr firstRow="1""#), "{slide}");
}

#[test]
fn header_row_fills_and_text_styles() {
    let slide = deck_fixture("flow/table.typ").slide(1);
    assert!(slide.contains(r#"firstRow="1""#), "{slide}");
    let item = cell_with(&slide, "Item");
    assert!(item.contains(r#"b="1""#), "{item}");
    let total = cell_with(&slide, "Total");
    assert!(total.contains(r#"gridSpan="2""#) && total.contains("EFF3FA"), "{total}");
}

/// A function stroke that draws only a rule above each row past the
/// header: those edges are 0.5 pt #D9D9D9, and no vertical edge is drawn.
#[test]
fn a_function_stroke_draws_only_the_rules_it_returns() {
    let slide = deck_fixture("flow/table_stroke_fn.typ").slide(1);
    let edge = |cell: &str, side: &str| -> String {
        let at = cell
            .find(&format!("<a:{side} "))
            .unwrap_or_else(|| panic!("{side} in {cell}"));
        let end = at + cell[at..].find(&format!("</a:{side}>")).unwrap();
        cell[at..end].to_string()
    };
    let rule = r#"w="6350"><a:solidFill><a:srgbClr val="D9D9D9"/>"#;
    let revenue = cell_with(&slide, "Revenue");
    assert!(edge(&revenue, "lnT").contains(rule), "{revenue}");
    for cell in [cell_with(&slide, "Metric"), revenue] {
        for side in ["lnL", "lnR"] {
            assert!(edge(&cell, side).contains("<a:noFill/>"), "{side} in {cell}");
        }
    }
    // The header has no rule above it.
    assert!(edge(&cell_with(&slide, "Metric"), "lnT").contains("<a:noFill/>"));
}

#[test]
fn cell_text_styles() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n#include \"/corpus/table_text_styles.typ\"\n",
    );
    let slide = deck.slide(1);
    let red = cell_with(&slide, "Body Red");
    assert!(red.contains("C00000") && red.contains(r#"sz="1100""#), "{red}");
    assert!(red.contains(r#"typeface="NewComputerModern"#), "{red}");
    assert!(cell_with(&slide, "Body Bold").contains(r#"b="1""#));
    assert!(cell_with(&slide, "Body Italic").contains(r#"i="1""#));
    let both = cell_with(&slide, "Body Both");
    assert!(both.contains(r#"b="1""#) && both.contains(r#"i="1""#), "{both}");
    assert!(cell_with(&slide, "Header Italic").contains("7030A0"));
}

#[test]
fn cell_formatting_and_hyperlinks() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n\
         #table(columns: 2, [*Bold* cell], [_Italic_ cell], [#underline[Under]], \
         [#link(\"https://example.com/cell\")[Linked]])\n",
    );
    let slide = deck.slide(1);
    let bold = cell_with(&slide, "Bold cell");
    assert!(
        elements(&bold, "a:r")
            .iter()
            .any(|r| texts(r) == "Bold" && r.contains(r#"b="1""#))
    );
    let italic = cell_with(&slide, "Italic cell");
    assert!(italic.contains(r#"i="1""#), "{italic}");
    assert!(cell_with(&slide, "Under").contains(r#"u="sng""#));
    assert!(cell_with(&slide, "Linked").contains("<a:hlinkClick"));
    assert!(deck.slide_rels(1).contains("https://example.com/cell"));
}

/// Text above a table: the heading and paragraph keep their sizes, and
/// their boxes end above the table's frame.
#[test]
fn text_then_table() {
    let slide = deck_fixture("flow/text_then_table.typ").slide(1);
    let table = &elements(&slide, "p:graphicFrame")[0];
    let (_, table_top, _, _) = frame_pt(table);
    for text in ["Quarterly table", "A short lead paragraph before the table."] {
        let shape = shape_with(&slide, text);
        let (_, y, _, h) = frame_pt(&shape);
        assert!(y + h <= table_top + 0.5, "{text}: {y} + {h} > {table_top}");
    }
    let lead = shape_with(&slide, "A short lead paragraph");
    assert!(lead.contains(r#"sz="1600""#), "{lead}");
}

/// Tables built from arrays and literals, and text from a loop, all once.
#[test]
fn loops_and_tables() {
    let deck = deck_fixture("flow/loops_and_tables.typ");
    let slide = deck.slide(1);
    assert_eq!(slide.matches("<a:tbl>").count(), 2, "{slide}");
    let text = deck.all_text();
    for word in ["Alphaline", "Betaline", "Gammaline", "Cell Adam", "2.50", "Lit Charlie"]
    {
        assert_eq!(text.matches(word).count(), 1, "{word} in {text}");
    }
}

/// Filled blocks above and away from a table: their text once each, white
/// on the fill.
#[test]
fn filled_block_banners() {
    let deck = deck_fixture("flow/filled_block_banner.typ");
    let text = deck.all_text();
    for banner in ["Stand-Alone Transactions", "Control Banner"] {
        assert_eq!(text.matches(banner).count(), 1, "{banner} in {text}");
        let shape = shape_with(&deck.slide(1), banner);
        assert!(shape.contains("FFFFFF"), "{shape}");
    }
    assert!(deck.slide(1).contains("1F3864"));
}

/// A direct text box above a table: both in the deck, once.
#[test]
fn text_over_a_table() {
    let deck = deck_fixture("flow/text_over_table.typ");
    let text = deck.all_text();
    assert_eq!(text.matches("Echoline sentinel caption").count(), 1, "{text}");
    assert_eq!(text.matches("Deltaline").count(), 1, "{text}");
    assert_eq!(deck.slide(1).matches("<a:tbl>").count(), 1);
}

/// A table that breaks across pages is a table on each slide, with the
/// header rows repeated.
#[test]
fn a_table_across_pages_repeats_its_header() {
    let rows = (1..=40).map(|i| format!("[Row {i}], [{i}],")).collect::<String>();
    let deck = deck_str(&format!(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n\
         #table(columns: 2, table.header([*Name*], [*Value*]), {rows})\n"
    ));
    assert!(deck.slide_count() >= 2);
    for n in 1..=deck.slide_count() {
        let slide = deck.slide(n);
        assert_eq!(slide.matches("<a:tbl>").count(), 1, "slide {n}");
        assert!(cell_with(&slide, "Name").contains(r#"b="1""#), "slide {n}");
    }
    let text = deck.all_text();
    for i in 1..=40 {
        assert!(text.contains(&format!("Row {i}\n")), "Row {i}");
    }
}
