//! Reads a chart from the label the deck template puts on the preview it
//! draws for a chart: `pptx:slide:<page>:chart:<index>:<fields>`, the
//! chart's data and options as `key=value` fields joined by `;`. The
//! preview is a picture of the chart; the deck gets a native chart in its
//! place, built from these fields.
//!
//! The fields read here are the chart's data and kind:
//!
//! - `ct`, `dir`, `grp`: the chart type (`bar`, `line`, `pie`,
//!   `waterfall`, `range-bar`), the bars' direction (`col`, `bar`) and
//!   their grouping (`clustered`, `stacked`, ...)
//! - `cats`: the categories, joined by `|`
//! - `ser`: the series, joined by `||`; each its name and its values,
//!   joined by `~`
//! - `ttl`: the title, `xat` and `yat`: the axes' titles
//! - `sc`, `pc`: the series' colours and the first series' point colours,
//!   joined by `,` (`none` for one the chart picks)
//!
//! And its options:
//!
//! - data labels: `sdl` (shown, `1` or `0`), `lc` (colour), `lf` (what
//!   they say), `lfs` (size in pt), `lp` (position), `lnf` (number
//!   format), `lsk` (the points without one, by index, joined by `,`)
//! - the value axis: `ymin`, `ymax`, `yint` (bounds and major unit), `ynf`
//!   (number format), and `sg` (gridlines shown)
//! - `sl` (legend shown) and `lgp` (its position), `tlp` (where the
//!   category axis puts its labels)
//! - `ext`: the exact-layout options (plot area, fonts, per-point colours
//!   and labels, ...), percent-escaped JSON
//!
//! Names and text are percent-escaped (`%3B` for `;`, and so on); numbers
//! are as typst's `str` writes them, a negative one with U+2212.

use std::collections::HashMap;

use crate::model::{DslChartExtras, DslChartSeries, DslChartSpec};

/// Start of a chart label, after `pptx:slide:<page>:`.
const KIND: &str = "chart:";

/// The chart a label describes, and why its exact-layout options were
/// left out if they were; `None` for a label that isn't a chart's,
/// `Some(Err)` for one that is but can't be read.
pub(crate) fn from_label(
    label: &str,
) -> Option<Result<(DslChartSpec, Option<String>), String>> {
    let rest = label.strip_prefix(crate::walk::SLIDE_PREFIX)?;
    let (_page, rest) = rest.split_once(':')?;
    let rest = rest.strip_prefix(KIND)?;
    let (_index, fields) = rest.split_once(':').unwrap_or((rest, ""));
    Some(spec(&fields_of(fields)))
}

fn spec(fields: &HashMap<&str, &str>) -> Result<(DslChartSpec, Option<String>), String> {
    let chart_type =
        string(fields, "ct").ok_or("the label carries no chart data (`ct`)")?;
    let series_colors = colors(fields, "sc").unwrap_or_default();
    // Each in its point's place: `None` for one the chart picks.
    let point_colors: Option<Vec<Option<String>>> =
        colors(fields, "pc").filter(|colors| colors.iter().any(Option::is_some));
    let series: Vec<DslChartSeries> = series(fields, "ser")
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, (name, values))| DslChartSeries {
            name,
            values,
            color: series_colors.get(i).cloned().flatten(),
            colors: if i == 0 { point_colors.clone() } else { None },
        })
        .collect();
    if series.is_empty() {
        return Err(format!("the {chart_type} chart has no series"));
    }
    let (extras, why) = match fields.get("ext").filter(|v| **v != "none") {
        None => (None, None),
        Some(value) => match serde_json::from_slice(&decode_bytes(value)) {
            Ok(extras) => (Some(rounded(extras)), None),
            Err(err) => {
                (None, Some(format!("its exact-layout options can't be read ({err})")))
            }
        },
    };
    // Point colours colour a pie's slices and a bar chart's first series.
    let why_no_points = (point_colors.is_some()
        && !matches!(chart_type.as_str(), "pie" | "bar" | "column"))
    .then(|| format!("{chart_type} charts do not take point colours (`pc`)"));
    let why_points = if matches!(chart_type.as_str(), "bar" | "column") {
        bar_point_color_issues(point_colors.as_deref(), series[0].values.len())
    } else {
        None
    };
    let why = [why, why_no_points, why_points]
        .into_iter()
        .flatten()
        .reduce(|why, more| format!("{why}; {more}"));
    let float = |key: &str| number(fields.get(key)?);
    let switch = |key: &str| fields.get(key) != Some(&"0");
    let spec = DslChartSpec {
        chart_type,
        direction: string(fields, "dir").unwrap_or_default(),
        grouping: string(fields, "grp").unwrap_or_default(),
        series,
        categories: categories(fields, "cats").unwrap_or_default(),
        title: string(fields, "ttl"),
        x_axis_title: string(fields, "xat"),
        y_axis_title: string(fields, "yat"),
        label_color: string(fields, "lc"),
        label_format: string(fields, "lf"),
        label_font_size_pt: float("lfs"),
        label_position: string(fields, "lp"),
        label_number_format: string(fields, "lnf"),
        y_min: float("ymin"),
        y_max: float("ymax"),
        y_interval: float("yint"),
        y_number_format: string(fields, "ynf"),
        legend_position: string(fields, "lgp"),
        tick_label_pos: string(fields, "tlp"),
        label_skip: indices(fields, "lsk"),
        show_labels: switch("sdl"),
        show_legend: switch("sl"),
        show_gridlines: switch("sg"),
        extras,
        ..DslChartSpec::default()
    };
    Ok((spec, why))
}

/// What a bar chart's builder leaves out of its first series' point
/// colours (`pc`), as `point-colors` would report it: the entries past its
/// last point, and colours a chart can't take (not bare `RRGGBB` hex or a
/// theme colour name).
fn bar_point_color_issues(
    colors: Option<&[Option<String>]>,
    points: usize,
) -> Option<String> {
    let colors = colors?;
    let mut issues = Vec::new();
    if colors.len() > points {
        issues.push(format!(
            "it has {} point colours (`pc`) for {points} points; the extra ones are ignored",
            colors.len()
        ));
    }
    for (point, color) in colors.iter().take(points).enumerate() {
        if let Some(color) = color
            && !crate::input::chart_builder::is_chart_color(color)
        {
            issues.push(format!(
                "point colour (`pc`) \"{color}\" for point {point} is not an RRGGBB hex \
                 colour without a leading '#' or a theme colour name, and is skipped"
            ));
        }
    }
    (!issues.is_empty()).then(|| issues.join("; "))
}

/// The exact-layout options with the plot area's lengths to a ten
/// thousandth of a point: typst's conversion of a length to points leaves
/// noise in the last digits, which would show in the plot area's fractions.
fn rounded(mut extras: DslChartExtras) -> DslChartExtras {
    if let Some(area) = &mut extras.plot_area {
        let round = |v: &mut f64| *v = (*v * 10_000.0).round() / 10_000.0;
        round(&mut area.x);
        round(&mut area.y);
        round(&mut area.width);
        round(&mut area.height);
    }
    extras
}

/// Brings a plot area that ends past its chart by no more than rounding
/// does (the chart's size and the plot area's are each rounded, to a
/// thousandth and a ten-thousandth of a point) back inside it, so that the
/// chart keeps its exact-layout options.
pub(crate) fn fit_plot_area(spec: &mut DslChartSpec) {
    const ROUNDING: f64 = 0.002;
    let (width, height) = (spec.width_pt, spec.height_pt);
    let Some(area) = spec.extras.as_mut().and_then(|e| e.plot_area.as_mut()) else {
        return;
    };
    for (origin, size, frame) in
        [(area.x, &mut area.width, width), (area.y, &mut area.height, height)]
    {
        let over = origin + *size - frame;
        if over > 0.0 && over <= ROUNDING {
            *size = frame - origin;
        }
    }
}

/// A list of indices joined by `,`; `None` when missing, empty or any
/// entry doesn't read.
fn indices(fields: &HashMap<&str, &str>, key: &str) -> Option<Vec<usize>> {
    let value = *fields.get(key)?;
    if value == "none" || value.is_empty() {
        return None;
    }
    value.split(',').map(|i| i.parse().ok()).collect()
}

fn fields_of(payload: &str) -> HashMap<&str, &str> {
    payload.split(';').filter_map(|field| field.split_once('=')).collect()
}

/// A text field: `None` when missing or `none`.
pub(crate) fn string(fields: &HashMap<&str, &str>, key: &str) -> Option<String> {
    let value = *fields.get(key)?;
    (value != "none").then(|| decode(value))
}

/// A number as typst's `str` writes it, with U+2212 for its minus sign.
pub(crate) fn number(value: &str) -> Option<f64> {
    value
        .replace('\u{2212}', "-")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// A list of colours, `none` for one the chart picks.
fn colors(fields: &HashMap<&str, &str>, key: &str) -> Option<Vec<Option<String>>> {
    let value = *fields.get(key)?;
    (value != "none")
        .then(|| value.split(',').map(|c| (c != "none").then(|| decode(c))).collect())
}

/// Categories, joined by `|` (a `|` in a name is escaped).
fn categories(fields: &HashMap<&str, &str>, key: &str) -> Option<Vec<String>> {
    let value = *fields.get(key)?;
    if value == "none" || value.is_empty() {
        return None;
    }
    Some(split_unescaped_pipe(value).iter().map(|c| decode(c)).collect())
}

/// Series: `name~v1~v2||name~v1~v2`. A value that doesn't read is 0.
fn series(fields: &HashMap<&str, &str>, key: &str) -> Option<Vec<(String, Vec<f64>)>> {
    let value = *fields.get(key)?;
    if value == "none" || value.is_empty() {
        return None;
    }
    Some(
        value
            .split("||")
            .filter(|s| !s.is_empty())
            .map(|entry| {
                let mut parts = entry.split('~');
                let name = parts.next().map(decode).unwrap_or_default();
                (name, parts.map(|v| number(v).unwrap_or(0.0)).collect())
            })
            .collect(),
    )
}

/// Splits at each `|` not escaped as `\|`.
fn split_unescaped_pipe(input: &str) -> Vec<String> {
    let mut out = vec![];
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            current.push('|');
            chars.next();
        } else if c == '|' {
            out.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    out.push(current);
    out
}

/// Decodes `%XX` escapes, reading the result as UTF-8. A `%` without two
/// hex digits after it stays as it is.
pub(crate) fn decode(value: &str) -> String {
    String::from_utf8_lossy(&decode_bytes(value)).into_owned()
}

pub(crate) fn decode_bytes(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            )
        {
            out.push(high * 16 + low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_chart() {
        let spec = from_label(
            "pptx:slide:2:chart:0:ttl=Revenue%3A%20FY;sc=1f77b4,none;pc=none;ct=bar;dir=col;\
             grp=clustered;cats=2024|2025%7C26|A\\|B;ser=Sales~1.5~\u{2212}2||Cost~3~4",
        )
        .unwrap()
        .unwrap()
        .0;
        assert_eq!(spec.chart_type, "bar");
        assert_eq!(spec.direction, "col");
        assert_eq!(spec.grouping, "clustered");
        assert_eq!(spec.title.as_deref(), Some("Revenue: FY"));
        assert_eq!(spec.categories, ["2024", "2025|26", "A|B"]);
        assert_eq!(spec.series.len(), 2);
        assert_eq!(spec.series[0].values, [1.5, -2.0]);
        assert_eq!(spec.series[0].color.as_deref(), Some("1f77b4"));
        assert_eq!(spec.series[1].name, "Cost");
        assert_eq!(spec.series[1].color, None);
        assert_eq!(spec.series[0].colors, None);
    }

    #[test]
    fn a_pie_chart_with_point_colours() {
        let spec = from_label(
            "pptx:slide:1:chart:3:ttl=none;sc=none;pc=aa0000,00bb00;ct=pie;dir=col;grp=clustered;\
             cats=A|B;ser=Data~60~40",
        )
        .unwrap()
        .unwrap()
        .0;
        assert_eq!(spec.title, None);
        assert_eq!(
            spec.series[0].colors.as_deref(),
            Some(&[Some("aa0000".to_string()), Some("00bb00".to_string())][..])
        );
    }

    #[test]
    fn a_point_the_chart_colours_keeps_its_place() {
        let label = |pc: &str| {
            format!(
                "pptx:slide:1:chart:3:ttl=none;sc=none;pc={pc};ct=pie;cats=A|B|C;ser=Data~1~2~3"
            )
        };
        let spec = from_label(&label("none,ff0000")).unwrap().unwrap().0;
        assert_eq!(
            spec.series[0].colors.as_deref(),
            Some(&[None, Some("ff0000".to_string())][..])
        );
        // The second slice is red, the first the chart's own colour.
        let xml = crate::input::chart_builder::build_chart_xml(&spec).unwrap();
        let xml = String::from_utf8(xml).unwrap();
        assert_eq!(xml.matches("<c:dPt>").count(), 1, "{xml}");
        assert!(xml.contains(r#"<c:dPt><c:idx val="1"/>"#), "{xml}");
        // Only colours the chart picks: none of the label's.
        let spec = from_label(&label("none,none")).unwrap().unwrap().0;
        assert_eq!(spec.series[0].colors, None);
    }

    #[test]
    fn point_colours_on_a_chart_that_takes_none_are_reported() {
        let label = |ct: &str, ser: &str| {
            format!("pptx:slide:1:chart:0:ct={ct};cats=A|B;ser={ser};pc=ff0000,none")
        };
        let (_, why) = from_label(&label("line", "S~1~2")).unwrap().unwrap();
        assert_eq!(why.as_deref(), Some("line charts do not take point colours (`pc`)"));
        let (_, why) = from_label(&label("range-bar", "Base~1~2||Range~1~1"))
            .unwrap()
            .unwrap();
        assert_eq!(
            why.as_deref(),
            Some("range-bar charts do not take point colours (`pc`)")
        );
        for ct in ["bar", "pie"] {
            let (_, why) = from_label(&label(ct, "S~1~2")).unwrap().unwrap();
            assert_eq!(why, None, "{ct}");
        }
    }

    #[test]
    fn bar_point_colours_a_chart_cant_take_are_reported_and_left_out() {
        let label = |pc: &str| {
            format!(
                "pptx:slide:1:chart:0:ct=bar;cats=N|S|W;ser=X~12~\u{2212}18~27;pc={pc}"
            )
        };
        let xml = |spec: &DslChartSpec| {
            String::from_utf8(crate::input::chart_builder::build_chart_xml(spec).unwrap())
                .unwrap()
        };

        // A colour that isn't hex or a theme name is skipped, not written.
        let (spec, why) = from_label(&label("red,none,none")).unwrap().unwrap();
        assert_eq!(
            why.as_deref(),
            Some(
                "point colour (`pc`) \"red\" for point 0 is not an RRGGBB hex colour \
                 without a leading '#' or a theme colour name, and is skipped"
            )
        );
        let out = xml(&spec);
        assert!(!out.contains("val=\"red\""), "{out}");
        assert!(!out.contains("<c:dPt>"), "{out}");

        // Entries past the last point are ignored; the others still apply.
        let (spec, why) = from_label(&label("FF0000,none,00FF00,0000FF,accent2"))
            .unwrap()
            .unwrap();
        assert_eq!(
            why.as_deref(),
            Some(
                "it has 5 point colours (`pc`) for 3 points; the extra ones are ignored"
            )
        );
        let out = xml(&spec);
        assert_eq!(out.matches("<c:dPt>").count(), 2, "{out}");
        assert!(out.contains("FF0000") && out.contains("00FF00"), "{out}");
        assert!(!out.contains("0000FF") && !out.contains("accent2"), "{out}");
        assert!(!out.contains("<c:idx val=\"3\"/>"), "{out}");
    }

    #[test]
    fn a_plot_area_past_its_chart_by_rounding_fits_it() {
        // A 12 cm chart, its plot area flush with its right edge: the chart's
        // width rounds down, the plot area's end up.
        let label = "pptx:slide:1:chart:0:ttl=none;ct=bar;cats=A;ser=S~1;\
             ext=%7B%22plot-area%22%3A%7B%22x%22%3A40%2C%22y%22%3A10%2C%22width%22%3A300.1574803%2C%22height%22%3A100%7D%7D";
        let mut spec = from_label(label).unwrap().unwrap().0;
        spec.width_pt = 340.157;
        spec.height_pt = 200.0;
        assert!(crate::input::chart_builder::build_chart_space(&spec).is_err());
        fit_plot_area(&mut spec);
        let area = spec.extras.as_ref().unwrap().plot_area.unwrap();
        assert!((area.x + area.width - 340.157).abs() < 1e-9, "{area:?}");
        crate::input::chart_builder::build_chart_space(&spec).unwrap();
        // A plot area well outside its chart stays as it is.
        spec.width_pt = 300.0;
        fit_plot_area(&mut spec);
        assert!(crate::input::chart_builder::build_chart_space(&spec).is_err());
    }

    #[test]
    fn a_charts_options() {
        let (spec, why) = from_label(
            "pptx:slide:1:chart:0:ttl=none;lc=ffffff;lf=value;lfs=9.5;lp=inside;\
             lnf=0.0%25;ymin=\u{2212}10.0;ymax=none;yint=5.0;ynf=%24%23%2C%23%230;lgp=b;tlp=%6Eone;\
             lsk=0,2;sdl=0;sl=1;sg=0;ext=%7B%22point-colors%22%3A%5B%5B%22012169%22%5D%5D%7D;\
             ct=bar;cats=A;ser=S~1;xat=Fiscal%20year;yat=none",
        )
        .unwrap()
        .unwrap();
        assert_eq!(why, None);
        assert_eq!(spec.x_axis_title.as_deref(), Some("Fiscal year"));
        assert_eq!(spec.y_axis_title, None);
        assert_eq!(spec.label_color.as_deref(), Some("ffffff"));
        assert_eq!(spec.label_format.as_deref(), Some("value"));
        assert_eq!(spec.label_font_size_pt, Some(9.5));
        assert_eq!(spec.label_position.as_deref(), Some("inside"));
        assert_eq!(spec.label_number_format.as_deref(), Some("0.0%"));
        assert_eq!(
            (spec.y_min, spec.y_max, spec.y_interval),
            (Some(-10.0), None, Some(5.0))
        );
        assert_eq!(spec.y_number_format.as_deref(), Some("$#,##0"));
        assert_eq!(spec.legend_position.as_deref(), Some("b"));
        // The word `none`, its first letter escaped, isn't an unset field.
        assert_eq!(spec.tick_label_pos.as_deref(), Some("none"));
        assert_eq!(spec.label_skip, Some(vec![0, 2]));
        assert!(!spec.show_labels && spec.show_legend && !spec.show_gridlines);
        assert!(spec.extras.is_some());

        // Options that don't read leave the chart without them.
        let (spec, why) =
            from_label("pptx:slide:1:chart:0:ext=%7Bnope;ct=bar;cats=A;ser=S~1")
                .unwrap()
                .unwrap();
        assert!(spec.extras.is_none() && why.is_some());
    }

    #[test]
    fn labels_that_arent_charts() {
        assert!(from_label("pptx:slide:1:ph:title").is_none());
        assert!(from_label("pptx:art").is_none());
        // A chart's label without its data, or without series.
        assert!(from_label("pptx:slide:1:chart:0:ttl=none").unwrap().is_err());
        assert!(from_label("pptx:slide:1:chart:0:ct=bar;cats=A").unwrap().is_err());
    }
}
