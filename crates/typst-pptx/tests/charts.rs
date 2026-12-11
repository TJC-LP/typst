//! Native charts from chart previews: each preview's label becomes a chart
//! part with its data and options, where typst drew the preview.

mod support;

use support::{Deck, deck_fixture, elements, frame_pt};

fn chart_parts(deck: &Deck) -> Vec<String> {
    deck.parts_under("ppt/charts/chart")
        .into_iter()
        .filter(|p| p.ends_with(".xml"))
        .map(|p| deck.xml(p))
        .collect()
}

/// The chart part slide `n` shows (its first).
fn chart_of(deck: &Deck, n: usize) -> String {
    let rels = deck.slide_rels(n);
    let at = rels
        .find("../charts/")
        .unwrap_or_else(|| panic!("no chart on slide {n}: {rels}"));
    let name = rels[at + 3..].split('"').next().unwrap();
    deck.xml(&format!("ppt/{name}"))
}

/// The value axis (`c:valAx`) of a chart part.
fn value_axis(chart: &str) -> String {
    elements(chart, "c:valAx")
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{chart}"))
}

#[test]
fn a_chart_is_a_chart_part_where_its_preview_was() {
    let deck = deck_fixture("charts/negative_bars.typ");
    assert_eq!(deck.report.slides[0].charts, 1);
    assert_eq!(deck.report.slides[0].pictures, 0);
    let slide = deck.slide(1);
    assert!(!slide.contains("<p:pic>"), "{slide}");
    let frame = elements(&slide, "p:graphicFrame").into_iter().next().unwrap();
    assert!(frame.contains("drawingml/2006/chart"), "{frame}");
    assert_eq!(frame_pt(&frame), (72.0, 136.0, 600.0, 360.0));
    let types = deck.xml("[Content_Types].xml");
    assert!(
        types.contains(
            "application/vnd.openxmlformats-officedocument.drawingml.chart+xml"
        )
    );
}

#[test]
fn negative_values_invert_if_negative() {
    let chart = chart_of(&deck_fixture("charts/negative_bars.typ"), 1);
    assert!(chart.contains("<c:barChart>") && chart.contains(r#"<c:barDir val="col"/>"#));
    assert_eq!(elements(&chart, "c:ser").len(), 2);
    for ser in elements(&chart, "c:ser") {
        assert!(ser.contains("<c:invertIfNegative"), "{ser}");
    }
    assert!(chart.contains("<c:v>-120</c:v>"), "{chart}");
    assert!(
        chart.contains("Gross Profit") && chart.contains("<c:v>FY23</c:v>"),
        "{chart}"
    );
}

#[test]
fn label_skip_tick_labels_and_number_format() {
    let deck = deck_fixture("charts/labels.typ");
    assert_eq!(deck.slide_count(), 2);
    let charts: Vec<usize> = deck.report.slides.iter().map(|s| s.charts).collect();
    assert_eq!(charts, [1, 1], "{:?}", deck.report.issues);
    let bar = chart_of(&deck, 1);
    // The second point's label deleted; the others shown.
    let dlbls = elements(&bar, "c:dLbls").into_iter().next().unwrap();
    assert!(dlbls.contains(r#"<c:idx val="1"/><c:delete val="1"/>"#), "{dlbls}");
    assert!(dlbls.contains(r#"<c:showVal val="1"/>"#), "{dlbls}");
    assert!(bar.contains(r#"<c:tickLblPos val="low"/>"#), "{bar}");
    assert!(value_axis(&bar).contains(r#"formatCode="$#,##0""#), "{bar}");

    let waterfall = chart_of(&deck, 2);
    assert!(value_axis(&waterfall).contains(r#"formatCode="$#,##0""#), "{waterfall}");
    assert!(waterfall.contains("<c:v>Volume</c:v>"), "{waterfall}");
}

/// `tick-label-pos: "none"` hides the category axis labels. A label writes
/// that value as `tlp=%6Eone`, since a bare `none` is a field left unset.
#[test]
fn tick_labels_can_be_hidden() {
    let waterfall = chart_of(&deck_fixture("charts/labels.typ"), 2);
    assert!(waterfall.contains(r#"<c:tickLblPos val="none"/>"#), "{waterfall}");
}

#[test]
fn explicit_value_axis_bounds() {
    let chart = chart_of(&deck_fixture("charts/axis_bounds.typ"), 1);
    let axis = value_axis(&chart);
    assert!(axis.contains(r#"<c:min val="450"/>"#), "{axis}");
    assert!(axis.contains(r#"<c:max val="520"/>"#), "{axis}");
    assert!(axis.contains(r#"<c:majorUnit val="10"/>"#), "{axis}");
    assert!(axis.contains(r#"formatCode="$#,##0""#), "{axis}");
}

/// Charts with the same data and different options keep a part each,
/// with their own options.
#[test]
fn same_data_different_options_keep_their_own_parts() {
    let deck = deck_fixture("charts/same_data.typ");
    let parts = chart_parts(&deck);
    assert_eq!(parts.len(), 3);
    let (full, zoomed, legend) =
        (chart_of(&deck, 1), chart_of(&deck, 2), chart_of(&deck, 3));
    assert!(!value_axis(&full).contains("<c:min "), "{full}");
    assert!(value_axis(&zoomed).contains(r#"<c:min val="450"/>"#), "{zoomed}");
    assert!(legend.contains(r#"<c:legendPos val="b"/>"#), "{legend}");
    assert!(!full.contains("<c:legend>"), "{full}");
}

#[test]
fn legend_and_data_label_defaults() {
    let deck = deck_fixture("charts/legend_defaults.typ");
    let plain = chart_of(&deck, 1);
    assert!(!plain.contains("<c:legend>"), "{plain}");
    assert!(plain.contains("Example Co."), "{plain}");
    let labelled = chart_of(&deck, 2);
    assert!(labelled.contains("<c:legend>"), "{labelled}");
    let dlbls = elements(&labelled, "c:dLbls").into_iter().next().unwrap();
    assert!(dlbls.contains(r#"<c:showVal val="1"/>"#), "{dlbls}");
    assert!(dlbls.contains(r#"formatCode="$#,##0""#), "{dlbls}");
}

#[test]
fn every_kind_of_chart() {
    let deck = deck_fixture("charts/kinds.typ");
    assert_eq!(deck.report.slides[0].charts, 4, "{:?}", deck.report.issues);
    let parts = chart_parts(&deck).join("\n");
    // Stacked horizontal bars with their colours and a legend on the right.
    assert!(parts.contains(r#"<c:barDir val="bar"/>"#), "{parts}");
    assert!(parts.contains(r#"<c:grouping val="stacked"/>"#), "{parts}");
    assert!(parts.contains(r#"<a:srgbClr val="1F77B4"/>"#), "{parts}");
    assert!(parts.contains(r#"<c:legendPos val="r"/>"#), "{parts}");
    // A line chart with axis titles and number-formatted labels.
    assert!(parts.contains("<c:lineChart>"), "{parts}");
    assert!(parts.contains("Month") && parts.contains(r#"formatCode="0.0""#), "{parts}");
    // A pie with its title.
    assert!(
        parts.contains("<c:pieChart>") && parts.contains("Share of units"),
        "{parts}"
    );
    // Range bars: two series.
    assert!(parts.contains("Low case") && parts.contains("High case"), "{parts}");
    // A chart part each.
    assert_eq!(chart_parts(&deck).len(), 4);
}

/// Chart settings reach every kind of chart that can carry them, and one
/// that can't is reported.
#[test]
fn chart_settings_on_every_kind() {
    let deck = deck_fixture("charts/settings.typ");
    let charts: Vec<usize> = deck.report.slides.iter().map(|s| s.charts).collect();
    assert_eq!(charts, [1, 1, 1, 1, 1, 1], "{:?}", deck.report.issues);

    // Waterfall and range bars: their value axis bounds and major unit, and
    // their legend where it was put.
    for (slide, min, max, unit, legend) in
        [(1, "80", "140", "20", "b"), (2, "0", "40", "5", "t")]
    {
        let chart = chart_of(&deck, slide);
        let axis = value_axis(&chart);
        assert!(axis.contains(&format!(r#"<c:min val="{min}"/>"#)), "{axis}");
        assert!(axis.contains(&format!(r#"<c:max val="{max}"/>"#)), "{axis}");
        assert!(axis.contains(&format!(r#"<c:majorUnit val="{unit}"/>"#)), "{axis}");
        assert!(chart.contains(&format!(r#"<c:legendPos val="{legend}"/>"#)), "{chart}");
    }

    // Line series: their colours on their lines.
    let line = chart_of(&deck, 3);
    let series = elements(&line, "c:ser");
    for (ser, color) in series.iter().zip(["2E7D32", "C62828"]) {
        let sp_pr = elements(ser, "c:spPr").into_iter().next().unwrap();
        assert!(
            sp_pr.contains(&format!(
                r#"<a:ln w="28575"><a:solidFill><a:srgbClr val="{color}"/>"#
            )),
            "{ser}"
        );
    }

    // Column chart: the first and third bars in their own colours.
    let column = chart_of(&deck, 4);
    let points = elements(&column, "c:dPt");
    assert_eq!(points.len(), 2, "{column}");
    assert!(points[0].contains(r#"<c:idx val="0"/>"#) && points[0].contains("2E7D32"));
    assert!(points[1].contains(r#"<c:idx val="2"/>"#) && points[1].contains("C62828"));

    // Pie: the chart-wide text options.
    let pie = chart_of(&deck, 5);
    assert!(
        pie.contains(r#"<a:defRPr sz="1400"><a:solidFill><a:srgbClr val="C62828"/></a:solidFill><a:latin typeface="Arial"/>"#),
        "{pie}"
    );

    // Line chart point colours: reported, not dropped silently.
    let line = chart_of(&deck, 6);
    assert!(!line.contains("<c:dPt>"), "{line}");
    assert!(
        deck.report.issues.iter().any(|issue| issue.slide == 6
            && issue.message.contains("line charts do not take point colours")),
        "{:?}",
        deck.report.issues
    );
}
