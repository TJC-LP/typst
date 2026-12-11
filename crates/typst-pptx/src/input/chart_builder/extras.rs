//! Exact-layout chart options.
//!
//! A slot-based chart builder measures its plot rectangle, label text and
//! fills itself, so the exported chart must say exactly that and leave
//! nothing to `PowerPoint`'s own layout. These options are carried in
//! `DslChartSpec::extras`; with none of them set the chart builder never
//! calls into this module and every chart exports as before.
//!
//! - chart-wide: a manual inner plot area, a chart-wide text style,
//!   `autoTitleDeleted`, and no fill, line or rounded corners on the frame;
//! - axes: the value axis deleted, the category axis reversed;
//! - bars: `gapWidth` and `overlap`;
//! - per point: fills (`c:dPt`), static label text and deleted labels
//!   (`c:dLbl`), and a label colour per series.

use drawingml_charts::ast::{
    AxisCrosses, BodyProperties, CategoryAxis, ChartSpace, DataLabel, DataLabelPosition,
    DataLabelText, DataLabels, DataPoint, Fill, FontReference, Layout, LayoutMode,
    Orientation, ParagraphProperties, RunProperties, Series, ShapeProperties,
    SolidFillDef, TextParagraph, TextProperties, TextRun, TextWrap, ValueAxis,
};

use super::{
    DEFAULT_DATA_LABEL_FONT_SIZE_PT, chart_color_spec, font_size_hundredths,
    invisible_series_properties, is_chart_color,
};
use crate::model::{DslChartExtras, DslChartSpec, DslPlotArea, DslPointOverride};

/// Slack for plot-area bounds, in points: the Typst side converts lengths
/// with float arithmetic, so a plot area flush with the frame edge may land
/// a hair past it.
const PLOT_AREA_TOLERANCE_PT: f64 = 1e-6;

/// Largest chart font size `DrawingML` accepts (`ST_TextFontSize`, 4000pt).
const MAX_FONT_SIZE_PT: f64 = 4000.0;

/// Smallest chart font size `DrawingML` accepts (`ST_TextFontSize`, 1pt).
const MIN_FONT_SIZE_PT: f64 = 1.0;

// =============================================================================
// Validation
// =============================================================================

/// Validate the exact-layout options against the chart they ride on.
///
/// The Typst package checks the same rules with the same wording, so these
/// errors only fire for hand-written labels or directives.
pub(super) fn validate_extras(spec: &DslChartSpec) -> Result<(), String> {
    let Some(extras) = spec.extras.as_ref() else {
        return Ok(());
    };
    validate_chart_type_support(&spec.chart_type, extras)?;
    validate_stacked_label_position(spec)?;
    if let Some(area) = &extras.plot_area {
        validate_plot_area(area, spec.width_pt, spec.height_pt)?;
    }
    validate_text_style(extras)?;
    validate_bar_geometry(extras)?;
    if let Some(colors) = &extras.series_label_colors {
        if colors.len() > spec.series.len() {
            return Err(format!(
                "series-label-colors has entries for {} series; the chart has {}",
                colors.len(),
                spec.series.len()
            ));
        }
        for (series, color) in colors.iter().enumerate() {
            if let Some(color) = color {
                validate_color(
                    color,
                    &format!("series-label-colors for series {series}"),
                )?;
            }
        }
    }
    validate_point_overrides(spec, extras.point_colors.as_deref(), "point-colors")?;
    validate_point_overrides(spec, extras.point_labels.as_deref(), "point-labels")?;
    validate_point_label_text(spec, extras)
}

/// Names of the options a chart's extras set, in wire order.
fn authored_option_names(extras: &DslChartExtras) -> Vec<&'static str> {
    [
        ("plot-area", extras.plot_area.is_some()),
        ("font", extras.font.is_some()),
        ("font-size", extras.font_size_pt.is_some()),
        ("text-color", extras.text_color.is_some()),
        ("auto-title", extras.auto_title.is_some()),
        ("show-value-axis", extras.show_value_axis.is_some()),
        ("reverse-categories", extras.reverse_categories.is_some()),
        ("gap-width", extras.gap_width.is_some()),
        ("overlap", extras.overlap.is_some()),
        ("frame", extras.frame.is_some()),
        ("point-colors", extras.point_colors.is_some()),
        ("point-labels", extras.point_labels.is_some()),
        ("series-label-colors", extras.series_label_colors.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, set)| set.then_some(name))
    .collect()
}

/// Whether a chart type takes an option.
///
/// Bar and column charts take every option. The chart-wide options (plot
/// area, text style, auto title, frame) apply to every chart type; the axis
/// options to the types with axes. Waterfall and range-bar charts are
/// stacked bars over an invisible base series, so they take a gap width
/// and a label colour per series but not an overlap, which would unstack
/// them, or per-point overrides, whose series are the derived ones; a
/// range-bar chart's categories are reversed already.
fn chart_type_takes(chart_type: &str, option: &str) -> bool {
    match option {
        "plot-area" | "font" | "font-size" | "text-color" | "auto-title" | "frame" => {
            true
        }
        "show-value-axis" => chart_type != "pie",
        "reverse-categories" => {
            matches!(chart_type, "bar" | "column" | "line" | "waterfall")
        }
        "gap-width" | "series-label-colors" => {
            matches!(chart_type, "bar" | "column" | "waterfall" | "range-bar")
        }
        _ => matches!(chart_type, "bar" | "column"),
    }
}

/// Rejects the options a chart type doesn't take.
fn validate_chart_type_support(
    chart_type: &str,
    extras: &DslChartExtras,
) -> Result<(), String> {
    let unsupported: Vec<&str> = authored_option_names(extras)
        .into_iter()
        .filter(|name| !chart_type_takes(chart_type, name))
        .collect();
    if unsupported.is_empty() {
        Ok(())
    } else {
        Err(format!("{chart_type} charts do not take {}", unsupported.join(", ")))
    }
}

/// Stacked bars take only centred, inside-end and inside-base labels in
/// `PowerPoint`, which repairs a chart whose labels there are outside-end.
/// Only charts with exact-layout options are checked: a chart without them
/// keeps exporting as before.
fn validate_stacked_label_position(spec: &DslChartSpec) -> Result<(), String> {
    let stacked = matches!(spec.grouping.as_str(), "stacked" | "percentStacked");
    if stacked && spec.label_position.as_deref() == Some("outside") {
        return Err(format!(
            "label-position \"outside\" can't be used with grouping \"{}\": PowerPoint \
             offers only centre, inside end and inside base labels on stacked bars and \
             repairs outside-end ones; use label-position \"inside\", \"center\" or \
             \"inside-base\", or the clustered form with overlap 100",
            spec.grouping
        ));
    }
    Ok(())
}

fn validate_plot_area(
    area: &DslPlotArea,
    width_pt: f64,
    height_pt: f64,
) -> Result<(), String> {
    for (name, value) in
        [("x", area.x), ("y", area.y), ("width", area.width), ("height", area.height)]
    {
        if !value.is_finite() {
            return Err(format!("plot-area {name} must be a finite length, got {value}"));
        }
    }
    if area.width <= 0.0 || area.height <= 0.0 {
        return Err(format!(
            "plot-area width and height must be positive, got {}pt × {}pt",
            area.width, area.height
        ));
    }
    if width_pt <= 0.0 || height_pt <= 0.0 {
        return Err(format!(
            "plot-area needs a chart with a positive size, got {width_pt}pt × {height_pt}pt"
        ));
    }
    let checks = [
        ("x", area.x, "width", area.width, width_pt),
        ("y", area.y, "height", area.height, height_pt),
    ];
    for (origin_name, origin, size_name, size, frame) in checks {
        if origin < -PLOT_AREA_TOLERANCE_PT
            || origin + size > frame + PLOT_AREA_TOLERANCE_PT
        {
            return Err(format!(
                "plot-area must lie inside the {width_pt}pt × {height_pt}pt chart; got \
                 {origin_name} {origin}pt + {size_name} {size}pt = {}pt",
                origin + size
            ));
        }
    }
    Ok(())
}

fn validate_text_style(extras: &DslChartExtras) -> Result<(), String> {
    if let Some(font) = &extras.font
        && font.trim().is_empty()
    {
        return Err("font must be a font family name, got an empty string".to_string());
    }
    if let Some(size) = extras.font_size_pt
        && !(MIN_FONT_SIZE_PT..=MAX_FONT_SIZE_PT).contains(&size)
    {
        return Err(format!(
            "font-size must be from {MIN_FONT_SIZE_PT}pt to {MAX_FONT_SIZE_PT}pt, got {size}pt"
        ));
    }
    if let Some(color) = &extras.text_color {
        validate_color(color, "text-color")?;
    }
    Ok(())
}

fn validate_bar_geometry(extras: &DslChartExtras) -> Result<(), String> {
    if let Some(gap) = extras.gap_width
        && !(0..=500).contains(&gap)
    {
        return Err(format!("gap-width must be an integer from 0 to 500, got {gap}"));
    }
    if let Some(overlap) = extras.overlap
        && !(-100..=100).contains(&overlap)
    {
        return Err(format!(
            "overlap must be an integer from -100 to 100, got {overlap}"
        ));
    }
    Ok(())
}

/// A colour is bare `RRGGBB` hex, as the package writes it, or a theme
/// scheme name. The value goes into `a:srgbClr val` as is, so a leading `#`
/// (not hex) is rejected rather than written.
fn validate_color(color: &str, what: &str) -> Result<(), String> {
    if is_chart_color(color) {
        Ok(())
    } else {
        Err(format!(
            "{what} must be an RRGGBB hex colour without a leading '#' or a theme colour \
             name (accent1, tx1, ...), got \"{color}\""
        ))
    }
}

/// Shape checks shared by `point-colors` and `point-labels`: at most one
/// entry per series, and one entry per point in each.
fn validate_point_overrides(
    spec: &DslChartSpec,
    overrides: Option<&[Option<Vec<DslPointOverride>>]>,
    what: &str,
) -> Result<(), String> {
    let Some(overrides) = overrides else {
        return Ok(());
    };
    if overrides.len() > spec.series.len() {
        return Err(format!(
            "{what} has entries for {} series; the chart has {}",
            overrides.len(),
            spec.series.len()
        ));
    }
    for (series_idx, (entries, series)) in overrides.iter().zip(&spec.series).enumerate()
    {
        let Some(entries) = entries else { continue };
        if entries.len() != series.values.len() {
            return Err(format!(
                "{what} for series {series_idx} has {} entries; the series has {} points",
                entries.len(),
                series.values.len()
            ));
        }
        if what == "point-colors" {
            for (point, entry) in entries.iter().enumerate() {
                if let DslPointOverride::Value(color) = entry {
                    validate_color(
                        color,
                        &format!("{what} series {series_idx} point {point}"),
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// Static label text is one non-empty line, and a point can't both be in
/// `label-skip` and carry text.
fn validate_point_label_text(
    spec: &DslChartSpec,
    extras: &DslChartExtras,
) -> Result<(), String> {
    let Some(labels) = extras.point_labels.as_deref() else {
        return Ok(());
    };
    let skips = spec.label_skip.as_deref().unwrap_or_default();
    for (series_idx, entries) in labels.iter().enumerate() {
        let Some(entries) = entries else { continue };
        for (point, entry) in entries.iter().enumerate() {
            let DslPointOverride::Value(text) = entry else {
                continue;
            };
            if text.is_empty() {
                return Err(format!(
                    "point-labels series {series_idx} point {point} is empty text; use none to \
                     delete a label"
                ));
            }
            if text.chars().any(char::is_control) {
                return Err(format!(
                    "point-labels series {series_idx} point {point} must be one line of text \
                     without control characters, got {text:?}"
                ));
            }
            if skips.contains(&point) {
                return Err(format!(
                    "point {point} is in label-skip and has point-labels text in series \
                     {series_idx}; use one"
                ));
            }
        }
    }
    Ok(())
}

// =============================================================================
// Chart-wide options
// =============================================================================

/// Apply the chart-wide options: manual plot area, chart text style,
/// `autoTitleDeleted` and the frame chrome.
pub(super) fn apply_chart_wide_extras(spec: &DslChartSpec, chart_space: &mut ChartSpace) {
    let Some(extras) = spec.extras.as_ref() else {
        return;
    };
    if let Some(area) = &extras.plot_area {
        chart_space.chart.plot_area.layout = Some(plot_area_layout(area, spec));
    }
    chart_space.text_properties = chart_text_properties(extras);
    if extras.auto_title == Some(false) {
        chart_space.chart.auto_title_deleted = true;
    }
    if extras.frame == Some(false) {
        chart_space.rounded_corners = Some(false);
        chart_space.shape_properties = Some(invisible_series_properties());
        chart_space.chart.plot_area.shape_properties =
            Some(invisible_series_properties());
    }
}

/// The inner plot rectangle as fractions of the chart frame.
///
/// `LayoutMode::Factor` serializes as `layoutTarget inner` with `xMode` and
/// `yMode` `edge`, so `x`/`y` are the plot's top-left corner and `w`/`h` its
/// size; the values are Rust's shortest round-trip floats.
fn plot_area_layout(area: &DslPlotArea, spec: &DslChartSpec) -> Layout {
    Layout {
        mode: LayoutMode::Factor,
        x: Some(area.x / spec.width_pt),
        y: Some(area.y / spec.height_pt),
        w: Some(area.width / spec.width_pt),
        h: Some(area.height / spec.height_pt),
    }
}

/// Run properties from an optional size, colour and latin font.
fn run_properties(
    size_pt: Option<f64>,
    color: Option<&str>,
    font: Option<&str>,
) -> RunProperties {
    RunProperties {
        sz: size_pt.and_then(font_size_hundredths),
        solid_fill: color.map(|color| SolidFillDef { color: chart_color_spec(color) }),
        latin: font.map(|font| FontReference {
            typeface: Some(font.to_string()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The chart-wide `c:txPr` (latin font, size, colour), or `None` when no
/// text option is authored.
fn chart_text_properties(extras: &DslChartExtras) -> Option<TextProperties> {
    if extras.font.is_none()
        && extras.font_size_pt.is_none()
        && extras.text_color.is_none()
    {
        return None;
    }
    Some(TextProperties {
        paragraphs: vec![TextParagraph {
            properties: Some(ParagraphProperties {
                def_rpr: Some(run_properties(
                    extras.font_size_pt,
                    extras.text_color.as_deref(),
                    extras.font.as_deref(),
                )),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    })
}

// =============================================================================
// Axes and bar geometry
// =============================================================================

/// Apply value-axis deletion, category reversal and the chart-wide font
/// size on the axis titles.
///
/// Reversing the categories (`maxMin`) moves the value axis to the far end
/// of the category axis, so it crosses at `max` to stay on its usual side,
/// as `range-bar-chart` does.
pub(super) fn apply_axis_extras(
    spec: &DslChartSpec,
    cat_axis: &mut CategoryAxis,
    val_axis: &mut ValueAxis,
) {
    let Some(extras) = spec.extras.as_ref() else {
        return;
    };
    if extras.show_value_axis == Some(false) {
        val_axis.delete = true;
    }
    if extras.reverse_categories == Some(true) {
        cat_axis.scaling.orientation = Orientation::MaxMin;
        val_axis.crosses = AxisCrosses::Max;
    }
    // An axis title's run carries its own size, which the chart-wide `txPr`
    // can't reach, so the chart-wide size goes on the titles too.
    if let Some(size) = extras.font_size_pt.and_then(font_size_hundredths) {
        cat_axis.title_font_size = Some(size);
        val_axis.title_font_size = Some(size);
    }
}

/// The authored `gapWidth`, or `default`.
pub(super) fn gap_width(spec: &DslChartSpec, default: u16) -> u16 {
    spec.extras
        .as_ref()
        .and_then(|extras| extras.gap_width)
        .and_then(|gap| u16::try_from(gap).ok())
        .unwrap_or(default)
}

/// The authored `overlap`, or `default`.
pub(super) fn overlap(spec: &DslChartSpec, default: i8) -> i8 {
    spec.extras
        .as_ref()
        .and_then(|extras| extras.overlap)
        .and_then(|overlap| i8::try_from(overlap).ok())
        .unwrap_or(default)
}

// =============================================================================
// Labels
// =============================================================================

/// How a chart's data labels are drawn: the explicit `label-*` options, then
/// the chart-wide text options, then the 8pt default.
pub(super) struct LabelStyle<'a> {
    pub(super) color: Option<&'a str>,
    pub(super) size_pt: f64,
    pub(super) font: Option<&'a str>,
}

pub(super) fn label_style(spec: &DslChartSpec) -> LabelStyle<'_> {
    let extras = spec.extras.as_ref();
    LabelStyle {
        color: spec.label_color.as_deref().or_else(|| {
            let extras = extras?;
            extras.text_color.as_deref()
        }),
        size_pt: spec
            .label_font_size_pt
            .or_else(|| {
                let extras = extras?;
                extras.font_size_pt
            })
            .unwrap_or(DEFAULT_DATA_LABEL_FONT_SIZE_PT),
        font: extras.and_then(|extras| extras.font.as_deref()),
    }
}

/// The authored label colour of one series, if any.
pub(super) fn series_label_color(spec: &DslChartSpec, series_idx: usize) -> Option<&str> {
    spec.extras
        .as_ref()?
        .series_label_colors
        .as_ref()?
        .get(series_idx)?
        .as_deref()
}

/// The per-point overrides of one series in `point-colors`/`point-labels`.
fn series_overrides(
    overrides: Option<&[Option<Vec<DslPointOverride>>]>,
    series_idx: usize,
) -> Option<&[DslPointOverride]> {
    overrides?.get(series_idx)?.as_deref()
}

/// Apply per-point fills, per-point labels and series label colours to the
/// bar series of a chart whose chart-level labels are `chart_labels`.
pub(super) fn apply_series_extras(
    spec: &DslChartSpec,
    series: &mut [Series],
    chart_labels: Option<&DataLabels>,
) {
    let Some(extras) = spec.extras.as_ref() else {
        return;
    };
    for (series_idx, ser) in series.iter_mut().enumerate() {
        if let Some(fills) = series_overrides(extras.point_colors.as_deref(), series_idx)
        {
            ser.data_points = point_fill_data_points(fills, ser.invert_if_negative);
        }
        ser.data_labels = series_data_labels(spec, chart_labels, series_idx);
    }
}

/// `c:dPt` entries for a series' point colours as a chart label gives them
/// (`None` for a point that keeps the series fill).
pub(super) fn point_color_data_points(
    colors: &[Option<String>],
    invert_if_negative: bool,
) -> Vec<DataPoint> {
    let fills: Vec<DslPointOverride> = colors
        .iter()
        .map(|color| {
            color.clone().map_or(DslPointOverride::Auto, DslPointOverride::Value)
        })
        .collect();
    point_fill_data_points(&fills, invert_if_negative)
}

/// `c:dPt` entries for the non-auto fills of one series. Bar points carry
/// the series' `invertIfNegative` (`0`) so a negative bar keeps its fill.
fn point_fill_data_points(
    fills: &[DslPointOverride],
    invert_if_negative: bool,
) -> Vec<DataPoint> {
    fills
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let fill = match entry {
                DslPointOverride::Auto => return None,
                DslPointOverride::Off => Fill::NoFill,
                DslPointOverride::Value(color) => {
                    Fill::Solid(SolidFillDef { color: chart_color_spec(color) })
                }
            };
            Some(DataPoint {
                idx: point_index(idx),
                invert_if_negative: Some(invert_if_negative),
                shape_properties: Some(ShapeProperties {
                    fill: Some(fill),
                    ..Default::default()
                }),
                ..Default::default()
            })
        })
        .collect()
}

#[allow(clippy::cast_possible_truncation)] // validated: max 10,000 points
const fn point_index(idx: usize) -> u32 {
    idx as u32
}

/// A series-level `c:dLbls` for a series with point labels or its own label
/// colour, or `None` to let the series use the chart-level labels.
///
/// A series-level `c:dLbls` replaces the chart-level one for that series,
/// so it repeats the chart-level settings and the `label-skip` deletes. With
/// labels off chart-wide, only the static-text points get a label.
fn series_data_labels(
    spec: &DslChartSpec,
    chart_labels: Option<&DataLabels>,
    series_idx: usize,
) -> Option<DataLabels> {
    let extras = spec.extras.as_ref()?;
    let overrides = series_overrides(extras.point_labels.as_deref(), series_idx);
    let color = series_label_color(spec, series_idx);
    if overrides.is_none() && (color.is_none() || chart_labels.is_none()) {
        return None;
    }

    let style = label_style(spec);
    let series_color = color;
    let color = series_color.or(style.color);
    let mut labels = chart_labels.map_or_else(
        // Labels off chart-wide: every show flag off, so only the
        // static-text points below are drawn.
        || DataLabels {
            position: super::label_position(
                spec.label_position.as_deref(),
                super::ChartLabelKind::Bar,
            ),
            ..Default::default()
        },
        |chart_labels| {
            let mut labels = chart_labels.clone();
            if series_color.is_some() {
                labels.text_properties =
                    super::label_text_properties(color, Some(style.size_pt), style.font);
            }
            labels
        },
    );

    let points = spec.series.get(series_idx).map_or(0, |series| series.values.len());
    labels.data_label = (0..points)
        .filter_map(|point| {
            point_data_label(
                spec,
                overrides.and_then(|entries| entries.get(point)),
                point,
                chart_labels.is_some(),
                &labels,
                color,
            )
        })
        .collect();
    Some(labels)
}

/// The `c:dLbl` override of one point, if it needs one.
fn point_data_label(
    spec: &DslChartSpec,
    entry: Option<&DslPointOverride>,
    point: usize,
    labels_on: bool,
    labels: &DataLabels,
    color: Option<&str>,
) -> Option<DataLabel> {
    let skipped = spec.label_skip.as_ref().is_some_and(|skips| skips.contains(&point));
    match entry {
        Some(DslPointOverride::Value(text)) => {
            Some(static_data_label(spec, point, text, labels, color))
        }
        Some(DslPointOverride::Off) if labels_on => Some(deleted_data_label(point)),
        Some(DslPointOverride::Auto) | None if labels_on && skipped => {
            Some(deleted_data_label(point))
        }
        _ => None,
    }
}

fn deleted_data_label(point: usize) -> DataLabel {
    DataLabel {
        idx: point_index(point),
        delete: Some(true),
        ..Default::default()
    }
}

/// A static-text label: the exact string in a `c:rich` run carrying the
/// label's size, colour and font, at the chart's label position, with
/// `showVal` on so `PowerPoint` draws it. The text body is `wrap="none"`
/// (Office's "Wrap text in shape" off): the label is one line as typed, and
/// `LibreOffice` otherwise breaks a range like "$1.8–2.0M" at its dash.
fn static_data_label(
    spec: &DslChartSpec,
    point: usize,
    text: &str,
    labels: &DataLabels,
    color: Option<&str>,
) -> DataLabel {
    let style = label_style(spec);
    DataLabel {
        idx: point_index(point),
        tx: Some(DataLabelText::Rich(TextProperties {
            body_properties: Some(BodyProperties {
                wrap: Some(TextWrap::None),
                ..Default::default()
            }),
            paragraphs: vec![TextParagraph {
                runs: vec![TextRun {
                    properties: Some(run_properties(
                        Some(style.size_pt),
                        color,
                        style.font,
                    )),
                    text: text.to_string(),
                }],
                ..Default::default()
            }],
            ..Default::default()
        })),
        position: (labels.position != DataLabelPosition::BestFit)
            .then_some(labels.position),
        show_legend_key: Some(false),
        show_val: Some(true),
        show_cat_name: Some(false),
        show_ser_name: Some(false),
        show_percent: Some(false),
        show_bubble_size: Some(false),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::build_chart_xml;
    use crate::model::{
        DslChartExtras, DslChartSeries, DslChartSpec, DslPlotArea, DslPointOverride,
    };

    use DslPointOverride::{Auto, Off, Value};

    fn text(value: &str) -> DslPointOverride {
        Value(value.to_string())
    }

    fn series(name: &str, values: &[f64]) -> DslChartSeries {
        DslChartSeries {
            name: name.to_string(),
            values: values.to_vec(),
            color: None,
            colors: None,
        }
    }

    /// A designed bar chart: four bars, a
    /// highlight, a muted baseline and one range, drawn as a clustered
    /// overlap-100 pair (high end pale behind, low end solid in front).
    fn builder_spec(extras: DslChartExtras) -> DslChartSpec {
        DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "bar".to_string(),
            grouping: "clustered".to_string(),
            series: vec![
                series("High", &[6.3, 8.9, 7.6, 11.8]),
                series("Low", &[6.3, 8.9, 7.1, 11.8]),
            ],
            categories: ["Vendor A", "Vendor B", "Vendor C", "Status quo"]
                .map(String::from)
                .to_vec(),
            width_pt: 352.8,
            height_pt: 168.0,
            label_position: Some("outside".to_string()),
            y_min: Some(0.0),
            y_max: Some(14.0),
            show_legend: false,
            show_gridlines: false,
            extras: Some(extras),
            ..Default::default()
        }
    }

    fn all_options() -> DslChartExtras {
        DslChartExtras {
            plot_area: Some(DslPlotArea {
                x: 120.0,
                y: 4.0,
                width: 180.0,
                height: 160.0,
            }),
            font: Some("Arial".to_string()),
            font_size_pt: Some(12.0),
            text_color: Some("262626".to_string()),
            auto_title: Some(false),
            show_value_axis: Some(false),
            reverse_categories: Some(true),
            gap_width: Some(60),
            overlap: Some(100),
            frame: Some(false),
            point_colors: Some(vec![
                Some(vec![
                    text("4472C4"),
                    text("DAE3F3"),
                    text("DAE3F3"),
                    text("DBDBDB"),
                ]),
                Some(vec![
                    text("4472C4"),
                    text("8FAADC"),
                    text("8FAADC"),
                    text("A6A6A6"),
                ]),
            ]),
            point_labels: Some(vec![
                Some(vec![
                    text("$1.2M"),
                    text("$2.4M"),
                    text("$7.1\u{2013}7.6M"),
                    text("$3.1M"),
                ]),
                Some(vec![Off, Off, Off, Off]),
            ]),
            series_label_colors: None,
        }
    }

    fn xml(spec: &DslChartSpec) -> String {
        String::from_utf8(build_chart_xml(spec).expect("chart should build")).unwrap()
    }

    fn error(spec: &DslChartSpec) -> String {
        build_chart_xml(spec).expect_err("chart should be rejected")
    }

    /// The `n`th (0-based) `<c:ser>` section of a chart.
    fn ser_section(xml: &str, n: usize) -> &str {
        let start = xml.match_indices("<c:ser>").nth(n).expect("series").0;
        let end = start + xml[start..].find("</c:ser>").expect("series end");
        &xml[start..end]
    }

    fn section<'a>(xml: &'a str, open: &str, close: &str) -> &'a str {
        let start = xml.find(open).unwrap_or_else(|| panic!("{open} in {xml}"));
        let end = start + xml[start..].find(close).expect("close");
        &xml[start..end]
    }

    /// `CT_*` child sequences (local names) of the elements these options
    /// write. A child absent from a sequence is skipped; the rest must
    /// appear in schema order. This is the repair-dialog class of bug that
    /// the Open XML SDK gate also catches, checked without .NET.
    const SCHEMA_SEQUENCES: &[(&str, &[&str])] = &[
        (
            "chartSpace",
            &[
                "date1904",
                "lang",
                "roundedCorners",
                "style",
                "clrMapOvr",
                "pivotSource",
                "protection",
                "chart",
                "spPr",
                "txPr",
                "externalData",
                "printSettings",
                "userShapes",
                "extLst",
            ],
        ),
        (
            "chart",
            &[
                "title",
                "autoTitleDeleted",
                "pivotFmts",
                "view3D",
                "floor",
                "sideWall",
                "backWall",
                "plotArea",
                "legend",
                "plotVisOnly",
                "dispBlanksAs",
                "showDLblsOverMax",
                "extLst",
            ],
        ),
        (
            "plotArea",
            &["layout", "barChart", "catAx", "valAx", "dTable", "spPr", "extLst"],
        ),
        (
            "manualLayout",
            &[
                "layoutTarget",
                "xMode",
                "yMode",
                "wMode",
                "hMode",
                "x",
                "y",
                "w",
                "h",
                "extLst",
            ],
        ),
        (
            "barChart",
            &[
                "barDir",
                "grouping",
                "varyColors",
                "ser",
                "dLbls",
                "gapWidth",
                "overlap",
                "serLines",
                "axId",
                "extLst",
            ],
        ),
        (
            "ser",
            &[
                "idx",
                "order",
                "tx",
                "spPr",
                "invertIfNegative",
                "pictureOptions",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "shape",
                "extLst",
            ],
        ),
        (
            "dPt",
            &[
                "idx",
                "invertIfNegative",
                "marker",
                "bubble3D",
                "explosion",
                "spPr",
                "pictureOptions",
                "extLst",
            ],
        ),
        (
            "dLbls",
            &[
                "dLbl",
                "delete",
                "numFmt",
                "spPr",
                "txPr",
                "dLblPos",
                "showLegendKey",
                "showVal",
                "showCatName",
                "showSerName",
                "showPercent",
                "showBubbleSize",
                "separator",
                "showLeaderLines",
                "leaderLines",
                "extLst",
            ],
        ),
        (
            "dLbl",
            &[
                "idx",
                "delete",
                "layout",
                "tx",
                "numFmt",
                "spPr",
                "txPr",
                "dLblPos",
                "showLegendKey",
                "showVal",
                "showCatName",
                "showSerName",
                "showPercent",
                "showBubbleSize",
                "separator",
                "extLst",
            ],
        ),
        ("catAx", AXIS_SEQUENCE),
        ("valAx", AXIS_SEQUENCE),
        ("scaling", &["logBase", "orientation", "max", "min", "extLst"]),
        ("txPr", &["bodyPr", "lstStyle", "p"]),
        ("rich", &["bodyPr", "lstStyle", "p"]),
        ("rPr", &["ln", "noFill", "solidFill", "latin", "ea", "cs"]),
        ("defRPr", &["ln", "noFill", "solidFill", "latin", "ea", "cs"]),
    ];

    /// `CT_CatAx` and `CT_ValAx` share this order for the children written.
    const AXIS_SEQUENCE: &[&str] = &[
        "axId",
        "scaling",
        "delete",
        "axPos",
        "majorGridlines",
        "minorGridlines",
        "title",
        "numFmt",
        "majorTickMark",
        "minorTickMark",
        "tickLblPos",
        "spPr",
        "txPr",
        "crossAx",
        "crosses",
        "crossesAt",
        "crossBetween",
        "auto",
        "lblAlgn",
        "lblOffset",
        "majorUnit",
        "minorUnit",
        "extLst",
    ];

    fn schema_sequence(parent: &str) -> Option<&'static [&'static str]> {
        SCHEMA_SEQUENCES
            .iter()
            .find(|(name, _)| *name == parent)
            .map(|(_, sequence)| *sequence)
    }

    fn assert_schema_order(xml: &str) {
        let doc = roxmltree::Document::parse(xml).expect("well-formed chart XML");
        for node in doc.descendants().filter(roxmltree::Node::is_element) {
            let parent = node.tag_name().name();
            let Some(sequence) = schema_sequence(parent) else {
                continue;
            };
            let mut last = 0;
            for child in node.children().filter(roxmltree::Node::is_element) {
                let name = child.tag_name().name();
                let Some(pos) = sequence.iter().position(|entry| *entry == name) else {
                    continue;
                };
                assert!(pos >= last, "<{name}> is out of CT_{parent} order in:\n{xml}");
                last = pos;
            }
            if parent == "dLbl"
                && node.children().any(|c| c.tag_name().name() == "delete")
            {
                let names: Vec<_> = node
                    .children()
                    .filter(roxmltree::Node::is_element)
                    .map(|c| c.tag_name().name())
                    .collect();
                assert_eq!(
                    names,
                    ["idx", "delete"],
                    "a deleted dLbl is idx + delete only"
                );
            }
        }
    }

    /// With every option unset the builder never touches the chart, so an
    /// empty `extras` exports exactly like no `extras`.
    #[test]
    fn empty_extras_build_the_same_xml_as_none() {
        let with_empty = builder_spec(DslChartExtras::default());
        let without = DslChartSpec { extras: None, ..with_empty.clone() };
        assert_eq!(xml(&with_empty), xml(&without));
    }

    /// Every option together is well-formed and in schema order.
    #[test]
    fn builder_chart_with_every_option_is_in_schema_order() {
        assert_schema_order(&xml(&builder_spec(all_options())));
    }

    /// `plot-area` (points in the chart's frame) becomes an inner manual
    /// layout in fractions of the frame, before the bar chart.
    #[test]
    fn plot_area_writes_inner_manual_layout_fractions() {
        let xml = xml(&builder_spec(DslChartExtras {
            plot_area: Some(DslPlotArea { x: 60.0, y: 0.0, width: 292.8, height: 168.0 }),
            ..Default::default()
        }));
        assert!(
            xml.contains(
                "<c:plotArea><c:layout><c:manualLayout><c:layoutTarget val=\"inner\"/>\
                 <c:xMode val=\"edge\"/><c:yMode val=\"edge\"/>\
                 <c:x val=\"0.17006802721088435\"/><c:y val=\"0\"/>\
                 <c:w val=\"0.8299319727891157\"/><c:h val=\"1\"/></c:manualLayout></c:layout>\
                 <c:barChart>"
            ),
            "{xml}"
        );
    }

    #[test]
    fn plot_area_outside_the_frame_or_empty_is_rejected() {
        let outside = builder_spec(DslChartExtras {
            plot_area: Some(DslPlotArea { x: 40.0, y: 0.0, width: 320.0, height: 100.0 }),
            ..Default::default()
        });
        assert_eq!(
            error(&outside),
            "Failed to build chart 'untitled': plot-area must lie inside the 352.8pt × 168pt \
             chart; got x 40pt + width 320pt = 360pt"
        );
        let empty = builder_spec(DslChartExtras {
            plot_area: Some(DslPlotArea { x: 0.0, y: 0.0, width: 0.0, height: 100.0 }),
            ..Default::default()
        });
        assert!(error(&empty).contains("plot-area width and height must be positive"));
    }

    /// The chart-wide text style is a `c:txPr` on the chart space, and data
    /// labels fall back to its size and colour instead of the 8pt default.
    #[test]
    fn chart_text_style_writes_chart_space_txpr_and_label_fallback() {
        let xml = xml(&builder_spec(DslChartExtras {
            font: Some("Arial".to_string()),
            font_size_pt: Some(12.0),
            text_color: Some("262626".to_string()),
            ..Default::default()
        }));
        let style = "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"1200\">\
                     <a:solidFill><a:srgbClr val=\"262626\"/></a:solidFill>\
                     <a:latin typeface=\"Arial\"/></a:defRPr></a:pPr></a:p></c:txPr>";
        assert!(
            xml.ends_with(&format!("</c:chart>{style}</c:chartSpace>")),
            "chart-wide txPr must follow c:chart:\n{xml}"
        );
        let labels = section(&xml, "</c:ser><c:dLbls>", "</c:dLbls>");
        assert!(labels.contains(style), "labels use the chart text style:\n{labels}");
        assert!(!xml.contains("sz=\"800\""), "{xml}");
    }

    /// Explicit `label-font-size`/`label-color` still win over the chart
    /// text style.
    #[test]
    fn explicit_label_style_wins_over_chart_text_style() {
        let spec = DslChartSpec {
            label_font_size_pt: Some(9.0),
            label_color: Some("FFFFFF".to_string()),
            ..builder_spec(DslChartExtras {
                font_size_pt: Some(12.0),
                text_color: Some("262626".to_string()),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        let labels = section(&xml, "</c:ser><c:dLbls>", "</c:dLbls>");
        assert!(
            labels.contains(
                "<a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/>"
            ),
            "{labels}"
        );
    }

    #[test]
    fn auto_title_and_value_axis_can_be_deleted() {
        let xml = xml(&builder_spec(DslChartExtras {
            auto_title: Some(false),
            show_value_axis: Some(false),
            ..Default::default()
        }));
        assert!(
            xml.contains("<c:chart><c:autoTitleDeleted val=\"1\"/><c:plotArea>"),
            "{xml}"
        );
        let val_ax = section(&xml, "<c:valAx>", "</c:valAx>");
        assert!(val_ax.contains("<c:delete val=\"1\"/>"), "{val_ax}");
        assert!(!val_ax.contains("majorGridlines"), "{val_ax}");
        let cat_ax = section(&xml, "<c:catAx>", "</c:catAx>");
        assert!(cat_ax.contains("<c:delete val=\"0\"/>"), "{cat_ax}");
    }

    /// The value axis and its gridlines are independent switches.
    #[test]
    fn deleted_value_axis_keeps_authored_gridlines() {
        let spec = DslChartSpec {
            show_gridlines: true,
            ..builder_spec(DslChartExtras {
                show_value_axis: Some(false),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        let val_ax = section(&xml, "<c:valAx>", "</c:valAx>");
        assert!(
            val_ax
                .contains("<c:delete val=\"1\"/><c:axPos val=\"b\"/><c:majorGridlines/>"),
            "{val_ax}"
        );
    }

    #[test]
    fn label_positions_map_to_dlblpos() {
        for (position, expected) in [
            ("center", "ctr"),
            ("inside-base", "inBase"),
            ("inside", "inEnd"),
            ("outside", "outEnd"),
        ] {
            let spec = DslChartSpec {
                label_position: Some(position.to_string()),
                extras: None,
                ..builder_spec(DslChartExtras::default())
            };
            let xml = xml(&spec);
            assert!(
                xml.contains(&format!("<c:dLblPos val=\"{expected}\"/>")),
                "{position}: {xml}"
            );
        }
    }

    /// `point-colors`: a colour writes a `c:dPt` solid fill with
    /// `invertIfNegative 0`, `none` writes no fill, `auto` writes nothing.
    #[test]
    fn point_colors_write_data_points() {
        let xml = xml(&builder_spec(DslChartExtras {
            point_colors: Some(vec![Some(vec![
                text("4472C4"),
                Off,
                Auto,
                text("accent2"),
            ])]),
            ..Default::default()
        }));
        let ser = ser_section(&xml, 0);
        assert!(
            ser.contains(
                "<c:invertIfNegative val=\"0\"/><c:dPt><c:idx val=\"0\"/>\
                 <c:invertIfNegative val=\"0\"/><c:spPr><a:solidFill><a:srgbClr val=\"4472C4\"/>\
                 </a:solidFill></c:spPr></c:dPt><c:dPt><c:idx val=\"1\"/>\
                 <c:invertIfNegative val=\"0\"/><c:spPr><a:noFill/></c:spPr></c:dPt><c:dPt>\
                 <c:idx val=\"3\"/><c:invertIfNegative val=\"0\"/><c:spPr><a:solidFill>\
                 <a:schemeClr val=\"accent2\"/></a:solidFill></c:spPr></c:dPt><c:cat>"
            ),
            "{ser}"
        );
        assert!(!ser_section(&xml, 1).contains("<c:dPt>"), "series 1 has no overrides");
    }

    /// `point-labels`: text is a static `c:rich` label at the chart's label
    /// position, `none` deletes, `auto` keeps the series' own label, and a
    /// `label-skip` index stays deleted in the series-level labels.
    #[test]
    fn point_labels_write_static_text_and_deletes() {
        let spec = DslChartSpec {
            label_skip: Some(vec![3]),
            ..builder_spec(DslChartExtras {
                font_size_pt: Some(12.0),
                point_labels: Some(vec![Some(vec![text("$1.2M"), Off, Auto, Auto])]),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        let ser = ser_section(&xml, 0);
        let labels = section(ser, "<c:dLbls>", "</c:dLbls>");
        assert!(
            labels.starts_with(
                "<c:dLbls><c:dLbl><c:idx val=\"0\"/><c:tx><c:rich><a:bodyPr wrap=\"none\"/><a:lstStyle/>\
                 <a:p><a:r><a:rPr sz=\"1200\"/><a:t>$1.2M</a:t></a:r></a:p></c:rich></c:tx>\
                 <c:dLblPos val=\"outEnd\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/>\
                 <c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/>\
                 <c:showBubbleSize val=\"0\"/></c:dLbl>\
                 <c:dLbl><c:idx val=\"1\"/><c:delete val=\"1\"/></c:dLbl>\
                 <c:dLbl><c:idx val=\"3\"/><c:delete val=\"1\"/></c:dLbl><c:txPr>"
            ),
            "{labels}"
        );
        assert!(labels.contains("<c:showVal val=\"1\"/><c:showCatName"), "{labels}");
        // Series 1 keeps the chart-level labels (no series-level dLbls).
        assert!(!ser_section(&xml, 1).contains("<c:dLbls>"));
    }

    /// Static label text shows even with chart labels off: the series-level
    /// labels are all off and only the text points carry `showVal`.
    #[test]
    fn point_label_text_shows_with_labels_off() {
        let spec = DslChartSpec {
            show_labels: false,
            ..builder_spec(DslChartExtras {
                point_labels: Some(vec![Some(vec![
                    Auto,
                    Off,
                    text("$7.1\u{2013}7.6M"),
                    Auto,
                ])]),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        let ser = ser_section(&xml, 0);
        let labels = section(ser, "<c:dLbls>", "</c:dLbls>");
        assert_eq!(labels.matches("<c:dLbl>").count(), 1, "{labels}");
        assert!(labels.contains("<a:t>$7.1\u{2013}7.6M</a:t>"), "{labels}");
        assert!(
            labels.ends_with(
                "</c:dLbl><c:dLblPos val=\"outEnd\"/><c:showLegendKey val=\"0\"/>\
                 <c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/>\
                 <c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/>"
            ),
            "{labels}"
        );
        // No chart-level labels when they are off.
        assert!(!xml.contains("</c:ser><c:dLbls>"), "{xml}");
    }

    #[test]
    fn point_label_text_in_label_skip_is_rejected() {
        let spec = DslChartSpec {
            label_skip: Some(vec![2]),
            ..builder_spec(DslChartExtras {
                point_labels: Some(vec![Some(vec![Auto, Auto, text("x"), Auto])]),
                ..Default::default()
            })
        };
        assert!(
            error(&spec).ends_with(
                "point 2 is in label-skip and has point-labels text in series 0; use one"
            ),
            "{}",
            error(&spec)
        );
    }

    #[test]
    fn point_overrides_must_match_the_series() {
        let short = builder_spec(DslChartExtras {
            point_colors: Some(vec![None, Some(vec![Auto, Auto, Auto])]),
            ..Default::default()
        });
        assert!(
            error(&short).ends_with(
                "point-colors for series 1 has 3 entries; the series has 4 points"
            ),
            "{}",
            error(&short)
        );
        let too_many = builder_spec(DslChartExtras {
            point_labels: Some(vec![None, None, None]),
            ..Default::default()
        });
        assert!(
            error(&too_many)
                .ends_with("point-labels has entries for 3 series; the chart has 2")
        );
        let too_many_colors = builder_spec(DslChartExtras {
            series_label_colors: Some(vec![None, None, Some("FFFFFF".to_string())]),
            ..Default::default()
        });
        assert!(
            error(&too_many_colors).ends_with(
                "series-label-colors has entries for 3 series; the chart has 2"
            ),
            "{}",
            error(&too_many_colors)
        );
        let bad_color = builder_spec(DslChartExtras {
            point_colors: Some(vec![Some(vec![text("navy"), Auto, Auto, Auto])]),
            ..Default::default()
        });
        assert!(
            error(&bad_color).contains("point-colors series 0 point 0 must be an RRGGBB")
        );
        let two_lines = builder_spec(DslChartExtras {
            point_labels: Some(vec![Some(vec![text("a\nb"), Auto, Auto, Auto])]),
            ..Default::default()
        });
        assert!(error(&two_lines).contains("must be one line of text"));
        let empty = builder_spec(DslChartExtras {
            point_labels: Some(vec![Some(vec![text(""), Auto, Auto, Auto])]),
            ..Default::default()
        });
        assert!(error(&empty).contains("is empty text; use none to delete a label"));
    }

    /// The design's builder chart: a clustered overlap-100 range (pale high
    /// end behind, solid low end in front) with labels only on the high
    /// series, reversed categories, and every chrome option off.
    #[test]
    fn clustered_overlap_range_composition() {
        let xml = xml(&builder_spec(all_options()));
        assert!(xml.contains("<c:grouping val=\"clustered\"/>"), "{xml}");
        assert!(
            xml.contains("<c:gapWidth val=\"60\"/><c:overlap val=\"100\"/>"),
            "{xml}"
        );
        let high = ser_section(&xml, 0);
        assert!(
            high.contains("<c:v>7.6</c:v>")
                && high.contains("<a:t>$7.1\u{2013}7.6M</a:t>")
        );
        assert_eq!(high.matches("<c:tx><c:rich>").count(), 4, "{high}");
        let low = ser_section(&xml, 1);
        assert!(low.contains("<c:v>7.1</c:v>"));
        assert_eq!(low.matches("<c:delete val=\"1\"/>").count(), 4, "{low}");
        assert!(low.contains("<a:srgbClr val=\"A6A6A6\"/>"), "{low}");
    }

    /// The stacked form: series 0 is the low end, series 1 the span with its
    /// own fills, labels only on the span (inside end, which stacked bars
    /// allow).
    #[test]
    fn stacked_range_composition() {
        let spec = DslChartSpec {
            grouping: "stacked".to_string(),
            series: vec![
                series("Low", &[6.3, 8.9, 7.1, 11.8]),
                series("Span", &[0.0, 0.0, 0.5, 0.0]),
            ],
            label_position: Some("inside".to_string()),
            ..builder_spec(DslChartExtras {
                point_colors: Some(vec![
                    Some(vec![
                        text("4472C4"),
                        text("8FAADC"),
                        text("8FAADC"),
                        text("A6A6A6"),
                    ]),
                    Some(vec![Auto, Auto, text("DAE3F3"), Auto]),
                ]),
                point_labels: Some(vec![
                    Some(vec![text("$1.2M"), text("$2.4M"), Off, text("$3.1M")]),
                    Some(vec![Off, Off, text("$7.1\u{2013}7.6M"), Off]),
                ]),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        assert!(xml.contains("<c:grouping val=\"stacked\"/>"));
        assert!(xml.contains("<c:overlap val=\"100\"/>"), "stacked keeps overlap 100");
        let span = ser_section(&xml, 1);
        assert!(
            span.contains(
                "<a:t>$7.1\u{2013}7.6M</a:t></a:r></a:p></c:rich></c:tx><c:dLblPos val=\"inEnd\"/>"
            ),
            "{span}"
        );
        assert_schema_order(&xml);
    }

    #[test]
    fn reverse_categories_reverses_axis_and_crosses_at_max() {
        let xml = xml(&builder_spec(DslChartExtras {
            reverse_categories: Some(true),
            ..Default::default()
        }));
        let cat_ax = section(&xml, "<c:catAx>", "</c:catAx>");
        assert!(
            cat_ax.contains("<c:scaling><c:orientation val=\"maxMin\"/></c:scaling>")
        );
        let val_ax = section(&xml, "<c:valAx>", "</c:valAx>");
        assert!(val_ax.contains("<c:crosses val=\"max\"/>"), "{val_ax}");
    }

    #[test]
    fn gap_width_and_overlap_are_validated() {
        let xml = xml(&builder_spec(DslChartExtras {
            gap_width: Some(0),
            overlap: Some(-100),
            ..Default::default()
        }));
        assert!(xml.contains("<c:gapWidth val=\"0\"/><c:overlap val=\"-100\"/>"));
        let gap =
            builder_spec(DslChartExtras { gap_width: Some(600), ..Default::default() });
        assert!(
            error(&gap).ends_with("gap-width must be an integer from 0 to 500, got 600")
        );
        let lap =
            builder_spec(DslChartExtras { overlap: Some(101), ..Default::default() });
        assert!(
            error(&lap).ends_with("overlap must be an integer from -100 to 100, got 101")
        );
    }

    /// `frame: none`: square corners, and no fill or line on the chart space
    /// or the plot area.
    #[test]
    fn frame_none_removes_fill_line_and_rounded_corners() {
        let xml = xml(&builder_spec(DslChartExtras {
            frame: Some(false),
            ..Default::default()
        }));
        let invisible = "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>";
        assert!(xml.contains("<c:roundedCorners val=\"0\"/><c:chart>"), "{xml}");
        assert!(xml.contains(&format!("</c:valAx>{invisible}</c:plotArea>")), "{xml}");
        assert!(xml.contains(&format!("</c:chart>{invisible}</c:chartSpace>")), "{xml}");
    }

    /// The chart-wide font size reaches the axis titles, whose runs carry
    /// their own size; without it they keep the 9pt default.
    #[test]
    fn font_size_reaches_axis_titles() {
        let titled = |extras| DslChartSpec {
            x_axis_title: Some("Quarter".to_string()),
            y_axis_title: Some("$M".to_string()),
            ..builder_spec(extras)
        };
        let sized = xml(&titled(DslChartExtras {
            font_size_pt: Some(20.0),
            ..Default::default()
        }));
        assert!(sized.contains("<a:rPr sz=\"2000\"/><a:t>Quarter</a:t>"), "{sized}");
        assert!(sized.contains("<a:rPr sz=\"2000\"/><a:t>$M</a:t>"), "{sized}");
        let default_size =
            xml(&titled(DslChartExtras { gap_width: Some(60), ..Default::default() }));
        assert!(
            default_size.contains("<a:rPr sz=\"900\"/><a:t>Quarter</a:t>"),
            "{default_size}"
        );
        assert!(
            default_size.contains("<a:rPr sz=\"900\"/><a:t>$M</a:t>"),
            "{default_size}"
        );
    }

    /// A label colour per series rides a series-level `c:dLbls`.
    #[test]
    fn series_label_colors_override_one_series() {
        let xml = xml(&builder_spec(DslChartExtras {
            series_label_colors: Some(vec![None, Some("FFFFFF".to_string())]),
            ..Default::default()
        }));
        assert!(!ser_section(&xml, 0).contains("<c:dLbls>"));
        let ser = ser_section(&xml, 1);
        assert!(
            ser.contains("<c:dLbls><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"800\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/>"),
            "{ser}"
        );
    }

    /// A column chart with a negative value: the point keeps its own fill
    /// (`invertIfNegative 0` on the series and the point) and its static
    /// label.
    #[test]
    fn negative_column_keeps_its_fill_and_label() {
        let spec = DslChartSpec {
            direction: "column".to_string(),
            series: vec![series("EBITDA", &[4.2, -1.3, 2.8])],
            categories: ["FY24", "FY25", "FY26"].map(String::from).to_vec(),
            tick_label_pos: Some("low".to_string()),
            y_min: Some(-2.0),
            y_max: Some(5.0),
            ..builder_spec(DslChartExtras {
                plot_area: Some(DslPlotArea {
                    x: 0.0,
                    y: 20.0,
                    width: 352.8,
                    height: 128.0,
                }),
                point_colors: Some(vec![Some(vec![Auto, text("A6A6A6"), Auto])]),
                point_labels: Some(vec![Some(vec![
                    text("$4.2M"),
                    text("($1.3M)"),
                    text("$2.8M"),
                ])]),
                ..Default::default()
            })
        };
        let xml = xml(&spec);
        let ser = ser_section(&xml, 0);
        assert!(
            ser.contains("<c:dPt><c:idx val=\"1\"/><c:invertIfNegative val=\"0\"/><c:spPr><a:solidFill><a:srgbClr val=\"A6A6A6\"/>"),
            "{ser}"
        );
        assert!(ser.contains("<a:t>($1.3M)</a:t>"), "{ser}");
        assert!(xml.contains("<c:barDir val=\"col\"/>"));
        assert!(
            section(&xml, "<c:catAx>", "</c:catAx>")
                .contains("<c:tickLblPos val=\"low\"/>")
        );
        assert_schema_order(&xml);
    }

    #[test]
    fn extras_are_rejected_where_they_do_not_apply() {
        let line = DslChartSpec {
            chart_type: "line".to_string(),
            ..builder_spec(DslChartExtras {
                font: Some("Arial".to_string()),
                overlap: Some(100),
                ..Default::default()
            })
        };
        assert!(
            error(&line).ends_with("line charts do not take overlap"),
            "{}",
            error(&line)
        );
        let waterfall = DslChartSpec {
            chart_type: "waterfall".to_string(),
            series: vec![
                series("Base", &[0.0, 100.0, 0.0]),
                series("Increase", &[0.0, 30.0, 0.0]),
                series("Decrease", &[0.0, 0.0, 0.0]),
                series("Total", &[100.0, 0.0, 130.0]),
            ],
            categories: ["FY23", "Price", "FY24"].map(String::from).to_vec(),
            ..builder_spec(DslChartExtras {
                series_label_colors: Some(vec![
                    None,
                    Some("00B050".to_string()),
                    None,
                    None,
                ]),
                ..Default::default()
            })
        };
        let xml = xml(&waterfall);
        let increase = ser_section(&xml, 1);
        assert!(
            increase.contains(
                "<a:defRPr sz=\"800\"><a:solidFill><a:srgbClr val=\"00B050\"/>"
            ),
            "{increase}"
        );
        assert!(!ser_section(&xml, 2).contains("00B050"));
        let with_points = DslChartSpec {
            extras: Some(DslChartExtras {
                frame: Some(false),
                point_colors: Some(vec![None]),
                ..Default::default()
            }),
            ..waterfall
        };
        assert!(
            error(&with_points).ends_with("waterfall charts do not take point-colors"),
            "{}",
            error(&with_points)
        );
        let range_bar = DslChartSpec {
            chart_type: "range-bar".to_string(),
            series: vec![series("Base", &[1.0, 2.0]), series("Range", &[3.0, 4.0])],
            categories: ["A", "B"].map(String::from).to_vec(),
            ..builder_spec(DslChartExtras {
                reverse_categories: Some(true),
                overlap: Some(0),
                ..Default::default()
            })
        };
        assert!(
            error(&range_bar)
                .ends_with("range-bar charts do not take reverse-categories, overlap"),
            "{}",
            error(&range_bar)
        );
        let pie = DslChartSpec {
            chart_type: "pie".to_string(),
            series: vec![series("Share", &[1.0, 2.0])],
            categories: ["A", "B"].map(String::from).to_vec(),
            ..builder_spec(DslChartExtras {
                show_value_axis: Some(false),
                ..Default::default()
            })
        };
        assert!(
            error(&pie).ends_with("pie charts do not take show-value-axis"),
            "{}",
            error(&pie)
        );
    }

    /// The chart-wide options (plot area, text style, auto title, frame)
    /// reach every chart type, and the axis and bar options every type
    /// that has axes or bars.
    #[test]
    fn chart_wide_options_reach_every_chart_type() {
        let chart_wide = DslChartExtras {
            plot_area: Some(DslPlotArea {
                x: 20.0,
                y: 10.0,
                width: 300.0,
                height: 140.0,
            }),
            font: Some("Arial".to_string()),
            font_size_pt: Some(12.0),
            text_color: Some("262626".to_string()),
            auto_title: Some(false),
            frame: Some(false),
            ..Default::default()
        };
        let line = DslChartSpec {
            chart_type: "line".to_string(),
            label_position: None,
            ..builder_spec(DslChartExtras {
                show_value_axis: Some(false),
                reverse_categories: Some(true),
                ..chart_wide.clone()
            })
        };
        let pie = DslChartSpec {
            chart_type: "pie".to_string(),
            series: vec![series("Share", &[1.0, 2.0])],
            categories: ["A", "B"].map(String::from).to_vec(),
            label_position: None,
            ..builder_spec(chart_wide.clone())
        };
        let waterfall = DslChartSpec {
            chart_type: "waterfall".to_string(),
            grouping: String::new(),
            series: vec![
                series("Base", &[0.0, 100.0, 0.0]),
                series("Increase", &[0.0, 30.0, 0.0]),
                series("Decrease", &[0.0, 0.0, 0.0]),
                series("Total", &[100.0, 0.0, 130.0]),
            ],
            categories: ["FY23", "Price", "FY24"].map(String::from).to_vec(),
            label_position: None,
            ..builder_spec(DslChartExtras {
                show_value_axis: Some(false),
                reverse_categories: Some(true),
                gap_width: Some(80),
                ..chart_wide.clone()
            })
        };
        let range_bar = DslChartSpec {
            chart_type: "range-bar".to_string(),
            grouping: String::new(),
            series: vec![series("Base", &[1.0, 2.0]), series("Range", &[3.0, 4.0])],
            categories: ["A", "B"].map(String::from).to_vec(),
            label_position: None,
            ..builder_spec(DslChartExtras {
                show_value_axis: Some(false),
                gap_width: Some(80),
                series_label_colors: Some(vec![None, Some("00B050".to_string())]),
                ..chart_wide
            })
        };
        for spec in [&line, &pie, &waterfall, &range_bar] {
            let xml = xml(spec);
            let kind = &spec.chart_type;
            assert!(xml.contains("<c:layoutTarget val=\"inner\"/>"), "{kind}: {xml}");
            assert!(
                xml.contains("<a:defRPr sz=\"1200\"><a:solidFill><a:srgbClr val=\"262626\"/></a:solidFill><a:latin typeface=\"Arial\"/>"),
                "{kind}: {xml}"
            );
            assert!(xml.contains("<c:autoTitleDeleted val=\"1\"/>"), "{kind}: {xml}");
            assert!(xml.contains("<c:roundedCorners val=\"0\"/>"), "{kind}: {xml}");
            assert_schema_order(&xml);
        }
        for spec in [&line, &waterfall, &range_bar] {
            let xml = xml(spec);
            let value_axis = section(&xml, "<c:valAx>", "</c:valAx>");
            assert!(value_axis.contains("<c:delete val=\"1\"/>"), "{value_axis}");
        }
        for spec in [&line, &waterfall] {
            let xml = xml(spec);
            let category_axis = section(&xml, "<c:catAx>", "</c:catAx>");
            assert!(
                category_axis.contains("<c:orientation val=\"maxMin\"/>"),
                "{category_axis}"
            );
        }
        for spec in [&waterfall, &range_bar] {
            assert!(
                xml(spec).contains("<c:gapWidth val=\"80\"/>"),
                "{}",
                spec.chart_type
            );
        }
        let range_bar_labels = DslChartSpec { show_labels: true, ..range_bar };
        assert!(
            ser_section(&xml(&range_bar_labels), 1)
                .contains("<a:srgbClr val=\"00B050\"/>")
        );
    }

    /// Outside-end labels on stacked bars make `PowerPoint` repair the chart,
    /// so a stacked chart with exact-layout options rejects them; the same
    /// chart without options keeps its old output.
    #[test]
    fn stacked_bars_with_extras_reject_outside_labels() {
        for grouping in ["stacked", "percentStacked"] {
            let spec = DslChartSpec {
                grouping: grouping.to_string(),
                ..builder_spec(DslChartExtras {
                    point_labels: Some(vec![
                        None,
                        Some(vec![Off, Off, text("$7.1\u{2013}7.6M"), Off]),
                    ]),
                    ..Default::default()
                })
            };
            assert!(
                error(&spec).ends_with(&format!(
                    "label-position \"outside\" can't be used with grouping \"{grouping}\": \
                     PowerPoint offers only centre, inside end and inside base labels on \
                     stacked bars and repairs outside-end ones; use label-position \"inside\", \
                     \"center\" or \"inside-base\", or the clustered form with overlap 100"
                )),
                "{}",
                error(&spec)
            );
            let inside = DslChartSpec {
                label_position: Some("inside".to_string()),
                ..spec.clone()
            };
            assert!(xml(&inside).contains("<c:dLblPos val=\"inEnd\"/>"));
            let plain = DslChartSpec { extras: None, ..spec };
            assert!(xml(&plain).contains("<c:dLblPos val=\"outEnd\"/>"));
        }
    }

    /// The package writes bare hex; a `#` would land in `a:srgbClr val` and
    /// fail the schema, so a hand-written label with one is rejected.
    #[test]
    fn hash_prefixed_colors_are_rejected() {
        let cases = [
            (
                DslChartExtras {
                    text_color: Some("#262626".to_string()),
                    ..Default::default()
                },
                "text-color",
            ),
            (
                DslChartExtras {
                    point_colors: Some(vec![Some(vec![
                        text("#4472C4"),
                        Auto,
                        Auto,
                        Auto,
                    ])]),
                    ..Default::default()
                },
                "point-colors series 0 point 0",
            ),
            (
                DslChartExtras {
                    series_label_colors: Some(vec![Some("#FFFFFF".to_string())]),
                    ..Default::default()
                },
                "series-label-colors for series 0",
            ),
        ];
        for (extras, what) in cases {
            let message = error(&builder_spec(extras));
            assert!(
                message.contains(&format!(
                    "{what} must be an RRGGBB hex colour without a leading '#'"
                )),
                "{message}"
            );
        }
        let lower = xml(&builder_spec(DslChartExtras {
            text_color: Some("26262a".to_string()),
            ..Default::default()
        }));
        assert!(lower.contains("<a:srgbClr val=\"26262a\"/>"), "{lower}");
    }

    #[test]
    fn colors_and_fonts_are_validated() {
        let bad = builder_spec(DslChartExtras {
            text_color: Some("12345".to_string()),
            ..Default::default()
        });
        assert!(error(&bad).contains("text-color must be an RRGGBB hex colour"));
        let tiny = builder_spec(DslChartExtras {
            font_size_pt: Some(0.5),
            ..Default::default()
        });
        assert!(
            error(&tiny).ends_with("font-size must be from 1pt to 4000pt, got 0.5pt")
        );
        let blank = builder_spec(DslChartExtras {
            font: Some("  ".to_string()),
            ..Default::default()
        });
        assert!(error(&blank).contains("font must be a font family name"));
    }
}
