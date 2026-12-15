//! DSL chart builder: converts `DslChartSpec` to `DrawingML` XML.
//!
//! This module handles the conversion from the DSL chart specification
//! (extracted from package directives) to a typed `DrawingML` chart AST and,
//! when needed, serialized chart XML for PPTX embedding.

use crate::input::position::{DslChartSeries, DslChartSpec};
use drawingml_charts::ast::{
    Axis, AxisData, AxisPosition, BarChart, BarDirection, CategoryAxis, Chart, ChartKind,
    ChartSpace, ChartTitle, ColorSpec, DataLabel, DataLabelNumberFormat,
    DataLabelPosition, DataLabels, DataPoint, Fill, Grouping, Legend, LegendEntry,
    LegendPosition, LineProperties, Marker, MarkerSymbol, NumberFormat, NumericData,
    NumericLiteral, NumericPoint, ParagraphProperties, PieChart, PlotArea, RunProperties,
    Scaling, Series, SeriesText, ShapeProperties, SolidFillDef, StringLiteral,
    StringPoint, TextParagraph, TextProperties, TickLabelPosition, ValueAxis,
};
use drawingml_charts::serializer::serialize_chart_xml;

mod extras;

// =============================================================================
// Chart Layout Constants
// =============================================================================

/// Default gap between bar groups as percentage of bar width.
/// 150 = 150% of bar width, creating balanced visual spacing between groups.
/// This is the `PowerPoint` default for clustered bar/column charts.
const DEFAULT_GAP_WIDTH: u16 = 150;

/// Width of a line chart's series lines: 2.25pt in EMUs, `PowerPoint`'s
/// own default for a line series.
const LINE_SERIES_WIDTH_EMU: u32 = 28_575;

/// Gap width for waterfall charts. Bridges read best with tight gaps
/// (Office's native waterfall uses a similarly narrow spacing).
const WATERFALL_GAP_WIDTH: u16 = 50;

/// Default waterfall segment colors (Office waterfall palette).
const WATERFALL_POSITIVE_COLOR: &str = "4472C4";
const WATERFALL_NEGATIVE_COLOR: &str = "ED7D31";
const WATERFALL_TOTAL_COLOR: &str = "A5A5A5";

/// Default fill for the visible range-bar span series.
const RANGE_BAR_SPAN_COLOR: &str = "4472C4";

/// Default number-format body for waterfall/range-bar data labels when the
/// Typst API does not provide `label-number-format`.
const SEGMENT_LABEL_DEFAULT_FORMAT: &str = "#,##0.##";

/// Bar overlap for clustered charts (0 = no overlap).
/// Bars in the same category sit side-by-side without overlapping.
const CLUSTERED_OVERLAP: i8 = 0;

/// Bar overlap for stacked charts (100 = full stacking).
/// Bars stack directly on top of each other with no gap.
const STACKED_OVERLAP: i8 = 100;

/// Default font size for native chart data labels when the Typst API does not
/// provide `label-font-size`.
const DEFAULT_DATA_LABEL_FONT_SIZE_PT: f64 = 8.0;

// =============================================================================
// Validation Constants
// =============================================================================

/// Maximum number of series per chart (prevents resource exhaustion).
const MAX_SERIES: usize = 100;

/// Maximum number of data points per series.
const MAX_DATA_POINTS: usize = 10_000;

/// Maximum number of categories.
const MAX_CATEGORIES: usize = 10_000;

// =============================================================================
// Validation
// =============================================================================

/// Validate chart spec to prevent resource exhaustion and integer overflow.
///
/// With these limits enforced, all usize-to-u32 casts in series building
/// are guaranteed safe (max values well under `u32::MAX` of ~4 billion).
fn validate_spec(spec: &DslChartSpec) -> Result<(), String> {
    // A zero-series chart serializes as an empty plot (e.g. a <c:barChart>
    // with no <c:ser>), which PowerPoint renders as a blank frame — silent
    // content loss. Upstream extraction drops such specs with a diagnostic;
    // this backstop keeps any future path loud instead of empty.
    if spec.series.is_empty() {
        return Err("chart requires at least one series".to_string());
    }
    if spec.series.len() > MAX_SERIES {
        return Err(format!(
            "Too many series: {} (max {})",
            spec.series.len(),
            MAX_SERIES
        ));
    }
    if spec.categories.len() > MAX_CATEGORIES {
        return Err(format!(
            "Too many categories: {} (max {})",
            spec.categories.len(),
            MAX_CATEGORIES
        ));
    }
    for (i, s) in spec.series.iter().enumerate() {
        if s.values.len() > MAX_DATA_POINTS {
            return Err(format!(
                "Series {} has too many data points: {} (max {})",
                i,
                s.values.len(),
                MAX_DATA_POINTS
            ));
        }
    }
    validate_axis_options(spec)?;
    extras::validate_extras(spec)
}

/// Validate authored value-axis options.
///
/// Rejects values that would produce chart XML `PowerPoint` refuses to open
/// (`c:majorUnit` must be strictly positive) or that indicate an authoring
/// error (inverted bounds, non-finite values).
fn validate_axis_options(spec: &DslChartSpec) -> Result<(), String> {
    for (name, value) in
        [("y-min", spec.y_min), ("y-max", spec.y_max), ("y-interval", spec.y_interval)]
    {
        if let Some(value) = value
            && !value.is_finite()
        {
            return Err(format!("{name} must be a finite number, got {value}"));
        }
    }
    if let Some(interval) = spec.y_interval
        && interval <= 0.0
    {
        return Err(format!("y-interval must be positive, got {interval}"));
    }
    if let (Some(min), Some(max)) = (spec.y_min, spec.y_max)
        && min >= max
    {
        return Err(format!(
            "y-min must be less than y-max, got y-min {min} and y-max {max}"
        ));
    }
    if let Some(pos) = spec.tick_label_pos.as_deref()
        && !matches!(pos, "next-to" | "high" | "low" | "none")
    {
        return Err(format!(
            "tick-label-pos must be one of \"next-to\", \"high\", \"low\", or \"none\", \
             got \"{pos}\""
        ));
    }
    if let Some(skips) = &spec.label_skip {
        let max_len = spec
            .series
            .iter()
            .map(|series| series.values.len())
            .max()
            .unwrap_or(0);
        for &idx in skips {
            if idx >= max_len {
                return Err(format!(
                    "label-skip index {idx} is out of range \
                     (the longest series has {max_len} data points)"
                ));
            }
        }
    }
    Ok(())
}

// =============================================================================
// Shared Helpers
// =============================================================================

/// A font size in points as `DrawingML` hundredths of a point (`sz`).
fn font_size_hundredths(size_pt: f64) -> Option<u32> {
    let hundredths = (size_pt * 100.0).round();
    (hundredths.is_finite() && hundredths >= 0.0)
        .then(|| format!("{hundredths:.0}").parse::<u32>().ok())
        .flatten()
}

/// Build `TextProperties` for data label color (shared across all chart types).
///
/// Sets the default run font color to the given sRGB or scheme color. This
/// controls the color of data labels on bars, lines, and pie slices. `font`
/// adds a latin typeface (the chart-wide `font`).
fn label_text_properties(
    color: Option<&str>,
    font_size_pt: Option<f64>,
    font: Option<&str>,
) -> Option<TextProperties> {
    if color.is_none() && font_size_pt.is_none() && font.is_none() {
        return None;
    }

    Some(TextProperties {
        paragraphs: vec![TextParagraph {
            properties: Some(ParagraphProperties {
                def_rpr: Some(RunProperties {
                    solid_fill: color
                        .map(|color| SolidFillDef { color: chart_color_spec(color) }),
                    sz: font_size_pt.and_then(font_size_hundredths),
                    latin: font.map(|font| drawingml_charts::ast::FontReference {
                        typeface: Some(font.to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    })
}

#[derive(Clone, Copy)]
enum ChartLabelKind {
    Bar,
    Line,
    Pie,
}

fn label_position(position: Option<&str>, kind: ChartLabelKind) -> DataLabelPosition {
    match position {
        Some("inside") => match kind {
            ChartLabelKind::Bar | ChartLabelKind::Line => DataLabelPosition::InsideEnd,
            ChartLabelKind::Pie => DataLabelPosition::Center,
        },
        Some("outside") => DataLabelPosition::OutsideEnd,
        // Centred and inside-base labels on bars (stacked bars
        // offer only these and inside-end in PowerPoint). Line and pie
        // charts keep treating these strings as best-fit, as before.
        Some("center") if matches!(kind, ChartLabelKind::Bar) => {
            DataLabelPosition::Center
        }
        Some("inside-base") if matches!(kind, ChartLabelKind::Bar) => {
            DataLabelPosition::InsideBase
        }
        None if matches!(kind, ChartLabelKind::Line) => DataLabelPosition::Top,
        _ => DataLabelPosition::BestFit,
    }
}

fn label_number_format(
    spec: &DslChartSpec,
    use_percent_default: bool,
) -> Option<DataLabelNumberFormat> {
    spec.label_number_format
        .as_ref()
        .map(|format| DataLabelNumberFormat {
            format_code: format.clone(),
            source_linked: false,
        })
        .or_else(|| {
            use_percent_default.then(|| DataLabelNumberFormat {
                format_code: "0%".to_string(),
                source_linked: false,
            })
        })
}

/// Per-point deleted-label overrides from an authored `label-skip:` list.
///
/// Chart-level semantics: the 0-based indices apply to every
/// series of the chart. Each entry emits `<c:dLbl><c:idx/><c:delete/></c:dLbl>`
/// while the series' remaining labels stay on.
///
/// The package already normalizes the list (sorted, deduplicated), but a
/// hand-authored directive bypasses it — so the indices are sorted and
/// deduplicated again here: one `<c:dLbl>` per distinct point, in idx order.
fn skipped_data_labels(spec: &DslChartSpec) -> Vec<DataLabel> {
    spec.label_skip.as_ref().map_or_else(Vec::new, |skips| {
        let mut indices = skips.clone();
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .map(|idx| DataLabel {
                #[allow(clippy::cast_possible_truncation)] // validated: max 10,000 points
                idx: idx as u32,
                delete: Some(true),
                ..Default::default()
            })
            .collect()
    })
}

/// Map an authored `tick-label-pos:` value onto the category axis position.
///
/// Unrecognized values are rejected upstream by `validate_axis_options`;
/// absent values keep the OOXML `nextTo` default.
fn category_tick_label_position(value: Option<&str>) -> TickLabelPosition {
    match value {
        Some("high") => TickLabelPosition::High,
        Some("low") => TickLabelPosition::Low,
        Some("none") => TickLabelPosition::None,
        _ => TickLabelPosition::NextTo,
    }
}

fn build_data_labels(spec: &DslChartSpec, kind: ChartLabelKind) -> Option<DataLabels> {
    if !spec.show_labels || spec.label_format.as_deref() == Some("none") {
        return None;
    }

    let style = extras::label_style(spec);
    let mut data_labels = DataLabels {
        text_properties: label_text_properties(
            style.color,
            Some(style.size_pt),
            style.font,
        ),
        position: label_position(spec.label_position.as_deref(), kind),
        data_label: skipped_data_labels(spec),
        ..Default::default()
    };

    match kind {
        ChartLabelKind::Bar | ChartLabelKind::Line => {
            match spec.label_format.as_deref() {
                Some("category") => data_labels.show_cat_name = true,
                Some("percent") => {
                    data_labels.show_val = true;
                    data_labels.number_format = label_number_format(spec, true);
                }
                Some("category-percent") => {
                    data_labels.show_cat_name = true;
                    data_labels.show_val = true;
                    data_labels.number_format = label_number_format(spec, true);
                }
                _ => {
                    data_labels.show_val = true;
                    data_labels.number_format = label_number_format(spec, false);
                }
            }
        }
        ChartLabelKind::Pie => match spec.label_format.as_deref() {
            Some("value") => {
                data_labels.show_val = true;
                data_labels.number_format = label_number_format(spec, false);
            }
            Some("category") => data_labels.show_cat_name = true,
            Some("percent") => {
                data_labels.show_percent = true;
                data_labels.number_format = label_number_format(spec, true);
            }
            _ => {
                data_labels.show_cat_name = true;
                data_labels.show_percent = true;
                data_labels.number_format = label_number_format(spec, true);
            }
        },
    }

    Some(data_labels)
}

/// Whether a colour can go into a chart as is: bare `RRGGBB` hex or a
/// theme colour name (`accent1`, `tx1`, ...).
pub(crate) fn is_chart_color(color: &str) -> bool {
    (color.len() == 6 && color.bytes().all(|byte| byte.is_ascii_hexdigit()))
        || normalize_scheme_color_name(color).is_some()
}

fn chart_color_spec(color: &str) -> ColorSpec {
    normalize_scheme_color_name(color).map_or_else(
        || ColorSpec::Srgb { val: color.to_string(), modifiers: vec![] },
        |scheme| ColorSpec::Scheme { val: scheme.to_string(), modifiers: vec![] },
    )
}

fn normalize_scheme_color_name(color: &str) -> Option<&'static str> {
    match color.trim().to_ascii_lowercase().as_str() {
        "accent1" => Some("accent1"),
        "accent2" => Some("accent2"),
        "accent3" => Some("accent3"),
        "accent4" => Some("accent4"),
        "accent5" => Some("accent5"),
        "accent6" => Some("accent6"),
        "dk1" => Some("dk1"),
        "dk2" => Some("dk2"),
        "lt1" => Some("lt1"),
        "lt2" => Some("lt2"),
        "tx1" => Some("tx1"),
        "tx2" => Some("tx2"),
        "bg1" => Some("bg1"),
        "bg2" => Some("bg2"),
        "hlink" => Some("hlink"),
        "folhlink" => Some("folHlink"),
        "phclr" => Some("phClr"),
        _ => None,
    }
}

/// Build value-axis scaling with explicit authored bounds.
///
/// Explicit `<c:min>`/`<c:max>` values are always emitted when authored:
/// renderers disagree on auto-scaling defaults (`LibreOffice` fits the data
/// range while `PowerPoint` anchors at zero), so authored bounds are the only
/// way to get deterministic axes across viewers.
fn value_axis_scaling(spec: &DslChartSpec) -> Scaling {
    Scaling {
        min: spec.y_min,
        max: spec.y_max,
        ..Default::default()
    }
}

/// Build the value-axis number format (`<c:numFmt>`).
///
/// An authored `y-format` always wins; percent-stacked bar charts fall back
/// to `0%` so the axis reads as percentages.
fn value_axis_number_format(
    spec: &DslChartSpec,
    percent_default: bool,
) -> Option<NumberFormat> {
    spec.y_number_format
        .as_ref()
        .map(|format| NumberFormat { format_code: format.clone(), source_linked: false })
        .or_else(|| {
            percent_default.then(|| NumberFormat {
                format_code: "0%".to_string(),
                source_linked: false,
            })
        })
}

/// Resolve an authored legend position, falling back to the chart-type default.
///
/// Accepts OOXML codes (`b`/`r`/`t`/`l`/`tr`) and their spelled-out forms;
/// unrecognized values keep the default (right for bar/line, bottom for pie).
fn legend_position(value: Option<&str>, default: LegendPosition) -> LegendPosition {
    match value {
        Some("b" | "bottom") => LegendPosition::Bottom,
        Some("l" | "left") => LegendPosition::Left,
        Some("r" | "right") => LegendPosition::Right,
        Some("t" | "top") => LegendPosition::Top,
        Some("tr" | "top-right") => LegendPosition::TopRight,
        _ => default,
    }
}

/// Build a `ChartTitle` from optional title text (shared across all chart types).
///
/// Returns `None` if the title is `None` or empty/whitespace-only.
fn build_chart_title(title: Option<&str>) -> Option<ChartTitle> {
    let text = title?;
    if text.trim().is_empty() {
        None
    } else {
        Some(ChartTitle { text: Some(text.to_string()), ..Default::default() })
    }
}

// =============================================================================
// Public API
// =============================================================================

/// Build `DrawingML` chart XML from a DSL chart specification.
///
/// # Arguments
/// * `spec` - The DSL chart specification from Typst metadata
///
/// # Returns
/// XML bytes for the chart, or an error message
///
/// # Errors
/// Returns an error if the chart spec is invalid or serialization fails.
pub fn build_chart_xml(spec: &DslChartSpec) -> Result<Vec<u8>, String> {
    let chart_title = spec.title.as_deref().unwrap_or("untitled");
    let chart_space = build_chart_space(spec)
        .map_err(|e| format!("Failed to build chart '{chart_title}': {e}"))?;
    serialize_chart_xml(&chart_space)
        .map_err(|e| format!("Failed to serialize chart '{chart_title}': {e}"))
}

/// Build a typed `ChartSpace` AST from a DSL chart specification.
///
/// This is the preferred forward-path entrypoint. Serialization should happen
/// at the PPTX writer edge rather than here.
///
/// # Errors
///
/// Returns an error if the chart type is unsupported or the spec is invalid.
pub fn build_chart_space(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    validate_spec(spec)?;
    match spec.chart_type.as_str() {
        "bar" | "column" => build_bar_chart(spec),
        "line" => build_line_chart(spec),
        "pie" => build_pie_chart(spec),
        "waterfall" => build_waterfall_chart(spec),
        "range-bar" => build_range_bar_chart(spec),
        _ => Err(format!("Unsupported chart type: {}", spec.chart_type)),
    }
}

/// Scheme color names for series (cycles through accent1-accent6).
const ACCENT_SCHEME_COLORS: &[&str] =
    &["accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];

/// Build a legend from series names.
///
/// Creates a legend entry for each series, positioned to the right of the
/// chart unless the spec authors a `legend-pos`.
fn build_legend(spec: &DslChartSpec) -> Option<Legend> {
    if !spec.show_legend || spec.series.is_empty() {
        return None;
    }

    let entries: Vec<LegendEntry> = spec
        .series
        .iter()
        .enumerate()
        .map(|(idx, _)| LegendEntry {
            #[allow(clippy::cast_possible_truncation)] // validated: max 100 series
            idx: idx as u32,
            delete: false,
            text_properties: None,
        })
        .collect();

    Some(Legend {
        position: legend_position(spec.legend_position.as_deref(), LegendPosition::Right),
        legend_entries: entries,
        ..Default::default()
    })
}

/// Build a bar/column chart.
#[allow(clippy::unnecessary_wraps)]
fn build_bar_chart(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    let direction = match spec.direction.as_str() {
        "bar" => BarDirection::Bar,
        _ => BarDirection::Column,
    };

    let grouping = match spec.grouping.as_str() {
        "stacked" => Grouping::Stacked,
        "percentStacked" => Grouping::PercentStacked,
        _ => Grouping::Clustered,
    };

    let data_labels = build_data_labels(spec, ChartLabelKind::Bar);

    // Build series with colors, then any per-point fills and labels.
    let mut series: Vec<Series> = spec
        .series
        .iter()
        .enumerate()
        .map(|(idx, s)| build_series_with_color(idx, s, &spec.categories))
        .collect();
    // The first series' point colours, as on a pie chart; exact-layout
    // `point-colors` for that series replace them. One per point at most,
    // and only colours a chart can take (the label reader reports the rest).
    if let (Some(first), Some(dsl_first)) = (series.first_mut(), spec.series.first())
        && let Some(colors) = dsl_first.colors.as_deref()
    {
        let colors: Vec<Option<String>> = colors
            .iter()
            .take(dsl_first.values.len())
            .map(|color| color.clone().filter(|color| is_chart_color(color)))
            .collect();
        first.data_points =
            extras::point_color_data_points(&colors, first.invert_if_negative);
    }
    extras::apply_series_extras(spec, &mut series, data_labels.as_ref());

    // For stacked charts, bars stack directly on top of each other
    let overlap = match grouping {
        Grouping::Stacked | Grouping::PercentStacked => STACKED_OVERLAP,
        _ => CLUSTERED_OVERLAP,
    };

    let bar_chart = BarChart {
        direction,
        grouping,
        series,
        gap_width: extras::gap_width(spec, DEFAULT_GAP_WIDTH),
        overlap: extras::overlap(spec, overlap),
        axis_ids: (1, 2),
        data_labels,
        ..Default::default()
    };

    let (cat_axis_position, val_axis_position, cat_axis_title, val_axis_title) =
        match direction {
            BarDirection::Bar => (
                AxisPosition::Left,
                AxisPosition::Bottom,
                spec.y_axis_title.clone(),
                spec.x_axis_title.clone(),
            ),
            BarDirection::Column => (
                AxisPosition::Bottom,
                AxisPosition::Left,
                spec.x_axis_title.clone(),
                spec.y_axis_title.clone(),
            ),
        };

    // Build axes with titles from spec
    let mut cat_axis = CategoryAxis {
        id: 1,
        position: cat_axis_position,
        cross_ax: 2,
        title: cat_axis_title,
        tick_lbl_pos: category_tick_label_position(spec.tick_label_pos.as_deref()),
        ..Default::default()
    };

    let mut val_axis = ValueAxis {
        id: 2,
        position: val_axis_position,
        cross_ax: 1,
        scaling: value_axis_scaling(spec),
        title: val_axis_title,
        major_gridlines: spec.show_gridlines,
        // Percent-stacked charts default the axis format to percentages.
        number_format: value_axis_number_format(
            spec,
            matches!(grouping, Grouping::PercentStacked),
        ),
        major_unit: spec.y_interval,
        ..Default::default()
    };
    extras::apply_axis_extras(spec, &mut cat_axis, &mut val_axis);

    let mut chart_space = ChartSpace {
        chart: Chart {
            title: build_chart_title(spec.title.as_deref()),
            plot_area: PlotArea {
                charts: vec![ChartKind::Bar(bar_chart)],
                axes: vec![Axis::Category(cat_axis), Axis::Value(Box::new(val_axis))],
                ..Default::default()
            },
            legend: build_legend(spec),
            ..Default::default()
        },
        ..Default::default()
    };
    extras::apply_chart_wide_extras(spec, &mut chart_space);
    Ok(chart_space)
}

/// Build a line chart.
#[allow(clippy::unnecessary_wraps)]
fn build_line_chart(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    use drawingml_charts::ast::LineChart;

    let series = spec
        .series
        .iter()
        .enumerate()
        .map(|(idx, s)| build_line_series(idx, s, &spec.categories))
        .collect();

    let data_labels = build_data_labels(spec, ChartLabelKind::Line);

    let line_chart = LineChart {
        grouping: Grouping::Standard,
        series,
        axis_ids: (1, 2),
        data_labels,
        ..Default::default()
    };

    // Build axes with titles from spec
    let mut cat_axis = CategoryAxis {
        id: 1,
        position: AxisPosition::Bottom,
        cross_ax: 2,
        title: spec.x_axis_title.clone(),
        tick_lbl_pos: category_tick_label_position(spec.tick_label_pos.as_deref()),
        ..Default::default()
    };

    let mut val_axis = ValueAxis {
        id: 2,
        position: AxisPosition::Left,
        cross_ax: 1,
        scaling: value_axis_scaling(spec),
        title: spec.y_axis_title.clone(),
        major_gridlines: spec.show_gridlines,
        number_format: value_axis_number_format(spec, false),
        major_unit: spec.y_interval,
        ..Default::default()
    };
    extras::apply_axis_extras(spec, &mut cat_axis, &mut val_axis);

    let mut chart_space = ChartSpace {
        chart: Chart {
            title: build_chart_title(spec.title.as_deref()),
            plot_area: PlotArea {
                charts: vec![ChartKind::Line(line_chart)],
                axes: vec![Axis::Category(cat_axis), Axis::Value(Box::new(val_axis))],
                ..Default::default()
            },
            legend: build_legend(spec),
            ..Default::default()
        },
        ..Default::default()
    };
    extras::apply_chart_wide_extras(spec, &mut chart_space);
    Ok(chart_space)
}

/// Build a pie chart.
///
/// Pie charts differ from bar/line charts:
/// - Single series with one value per category (slice)
/// - `vary_colors: true` so each slice gets a different color
/// - No axes
/// - Per-point colors via `DataPoint` entries (not per-series fill)
fn build_pie_chart(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    if spec.series.is_empty() {
        return Err("Pie chart requires at least one series".to_string());
    }

    let dsl_series = &spec.series[0];
    let mut series = build_series(0, dsl_series, &spec.categories);

    // For pie charts, color each slice individually via DataPoint entries
    #[allow(clippy::cast_possible_truncation)] // validated: max 10,000 data points
    if let Some(ref point_colors) = dsl_series.colors {
        series.data_points = point_colors
            .iter()
            .enumerate()
            .filter_map(|(idx, color)| Some((idx, color.as_deref()?)))
            .map(|(idx, color)| DataPoint {
                idx: idx as u32,
                shape_properties: Some(ShapeProperties {
                    fill: Some(Fill::Solid(SolidFillDef {
                        color: chart_color_spec(color),
                    })),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect();
    }

    // Don't set series-level fill — let vary_colors handle per-slice coloring
    series.shape_properties = None;

    let data_labels = build_data_labels(spec, ChartLabelKind::Pie);

    let pie_chart = PieChart {
        vary_colors: true,
        series: vec![series],
        data_labels,
        first_slice_angle: 0,
    };

    // Build legend with one entry per data point (category), positioned at
    // the bottom unless the spec authors a `legend-pos`.
    let legend = build_pie_legend(spec);

    let mut chart_space = ChartSpace {
        chart: Chart {
            title: build_chart_title(spec.title.as_deref()),
            plot_area: PlotArea {
                charts: vec![ChartKind::Pie(pie_chart)],
                axes: vec![], // Pie charts have no axes
                ..Default::default()
            },
            legend,
            ..Default::default()
        },
        ..Default::default()
    };
    extras::apply_chart_wide_extras(spec, &mut chart_space);
    Ok(chart_space)
}

/// Build a legend for pie charts.
///
/// Pie charts need one legend entry per data point (category/slice),
/// not per series. Positioned at the bottom (standard for pie charts)
/// unless the spec authors a `legend-pos`.
fn build_pie_legend(spec: &DslChartSpec) -> Option<Legend> {
    if !spec.show_legend || spec.categories.is_empty() {
        return None;
    }

    #[allow(clippy::cast_possible_truncation)] // validated: max 10,000 categories
    let entries: Vec<LegendEntry> = (0..spec.categories.len())
        .map(|idx| LegendEntry {
            idx: idx as u32,
            delete: false,
            text_properties: None,
        })
        .collect();

    Some(Legend {
        position: legend_position(
            spec.legend_position.as_deref(),
            LegendPosition::Bottom,
        ),
        legend_entries: entries,
        ..Default::default()
    })
}

// =============================================================================
// Waterfall / range-bar charts
//
// Both are encoded as classic stacked bar charts with an invisible base
// series — the pre-2016 encoding that opens cleanly in PowerPoint AND
// LibreOffice (the modern chartex waterfall breaks LibreOffice). The
// Base/Increase/Decrease/Total (waterfall) and Base/Range (range-bar) series
// are derived upstream (lib.typ or dsl_chart_metadata.rs); this module only
// assembles the chart.
// =============================================================================

/// Shape properties for an invisible spacer series: no fill, no outline.
fn invisible_series_properties() -> ShapeProperties {
    ShapeProperties {
        fill: Some(Fill::NoFill),
        line: Some(drawingml_charts::ast::LineProperties {
            fill: Some(Fill::NoFill),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Shape properties with a solid fill from an authored color or a default.
fn solid_series_properties(color: Option<&str>, default_color: &str) -> ShapeProperties {
    ShapeProperties {
        fill: Some(Fill::Solid(SolidFillDef {
            color: chart_color_spec(color.unwrap_or(default_color)),
        })),
        ..Default::default()
    }
}

/// Per-series data labels for visible waterfall/range-bar segments.
///
/// Centered value labels with a zero-suppressing number format so the padded
/// zero entries of the sibling series stay unlabeled. `sign_prefix` carries an
/// explicit literal sign (waterfall increase/decrease labels).
fn segment_data_labels(
    spec: &DslChartSpec,
    series_idx: usize,
    sign_prefix: Option<&str>,
) -> Option<DataLabels> {
    if !spec.show_labels {
        return None;
    }
    let style = extras::label_style(spec);
    let color = extras::series_label_color(spec, series_idx).or(style.color);

    let body = spec
        .label_number_format
        .as_deref()
        .unwrap_or(SEGMENT_LABEL_DEFAULT_FORMAT);
    let format_code = sign_prefix
        .map_or_else(|| format!("{body};;"), |prefix| format!("\"{prefix}\"{body};;"));

    Some(DataLabels {
        text_properties: label_text_properties(color, Some(style.size_pt), style.font),
        position: DataLabelPosition::Center,
        show_val: true,
        number_format: Some(DataLabelNumberFormat { format_code, source_linked: false }),
        data_label: skipped_data_labels(spec),
        ..Default::default()
    })
}

/// Legend that hides the invisible base series (entry 0) and keeps the rest,
/// positioned to the right of the chart unless the spec authors a
/// `legend-pos`.
fn build_stacked_composite_legend(spec: &DslChartSpec) -> Option<Legend> {
    let series_count = spec.series.len();
    if !spec.show_legend || series_count == 0 {
        return None;
    }

    #[allow(clippy::cast_possible_truncation)] // validated: max 100 series
    let entries = (0..series_count)
        .map(|idx| LegendEntry {
            idx: idx as u32,
            delete: idx == 0,
            text_properties: None,
        })
        .collect();

    Some(Legend {
        position: legend_position(spec.legend_position.as_deref(), LegendPosition::Right),
        legend_entries: entries,
        ..Default::default()
    })
}

/// Build a waterfall chart from derived Base/Increase/Decrease/Total series.
///
/// Expects `spec.series` in exactly that order (as derived by
/// `waterfall-chart(...)`). Emits a stacked column chart whose base series is
/// transparent; labels ride the visible series only, with explicit +/- signs.
fn build_waterfall_chart(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    if spec.series.len() != 4 {
        return Err(format!(
            "Waterfall chart requires derived Base/Increase/Decrease/Total series (got {} series)",
            spec.series.len()
        ));
    }

    let defaults =
        [WATERFALL_POSITIVE_COLOR, WATERFALL_NEGATIVE_COLOR, WATERFALL_TOTAL_COLOR];
    let sign_prefixes = [Some("+"), Some("-"), None];

    let mut series: Vec<Series> = Vec::with_capacity(4);
    let mut base = build_series(0, &spec.series[0], &spec.categories);
    base.shape_properties = Some(invisible_series_properties());
    series.push(base);

    for (offset, dsl_series) in spec.series[1..].iter().enumerate() {
        let mut visible = build_series(offset + 1, dsl_series, &spec.categories);
        visible.shape_properties =
            Some(solid_series_properties(dsl_series.color.as_deref(), defaults[offset]));
        visible.data_labels =
            segment_data_labels(spec, offset + 1, sign_prefixes[offset]);
        series.push(visible);
    }

    let bar_chart = BarChart {
        direction: BarDirection::Column,
        grouping: Grouping::Stacked,
        series,
        gap_width: extras::gap_width(spec, WATERFALL_GAP_WIDTH),
        overlap: STACKED_OVERLAP,
        axis_ids: (1, 2),
        data_labels: None, // labels ride the visible series only
        ..Default::default()
    };

    let mut cat_axis = CategoryAxis {
        id: 1,
        position: AxisPosition::Bottom,
        cross_ax: 2,
        title: spec.x_axis_title.clone(),
        tick_lbl_pos: category_tick_label_position(spec.tick_label_pos.as_deref()),
        ..Default::default()
    };

    let mut val_axis = ValueAxis {
        id: 2,
        position: AxisPosition::Left,
        cross_ax: 1,
        scaling: value_axis_scaling(spec),
        title: spec.y_axis_title.clone(),
        major_gridlines: spec.show_gridlines,
        number_format: value_axis_number_format(spec, false),
        major_unit: spec.y_interval,
        ..Default::default()
    };
    extras::apply_axis_extras(spec, &mut cat_axis, &mut val_axis);

    let mut chart_space = ChartSpace {
        chart: Chart {
            title: build_chart_title(spec.title.as_deref()),
            plot_area: PlotArea {
                charts: vec![ChartKind::Bar(bar_chart)],
                axes: vec![Axis::Category(cat_axis), Axis::Value(Box::new(val_axis))],
                ..Default::default()
            },
            legend: build_stacked_composite_legend(spec),
            ..Default::default()
        },
        ..Default::default()
    };
    extras::apply_chart_wide_extras(spec, &mut chart_space);
    Ok(chart_space)
}

/// Build a horizontal range-bar chart from derived Base/Range series.
///
/// Expects `spec.series` as [base = min(start, end), span = |end - start|]
/// (as derived by `range-bar-chart(...)`). Emits a stacked horizontal bar
/// chart with a transparent base series; the category axis is reversed
/// (`maxMin`, value axis crossing at max) so the first category reads at the
/// top like the hand-rolled fleet recipes.
fn build_range_bar_chart(spec: &DslChartSpec) -> Result<ChartSpace, String> {
    if spec.series.len() != 2 {
        return Err(format!(
            "Range-bar chart requires derived Base/Range series (got {} series)",
            spec.series.len()
        ));
    }

    let mut base = build_series(0, &spec.series[0], &spec.categories);
    base.shape_properties = Some(invisible_series_properties());

    let mut span = build_series(1, &spec.series[1], &spec.categories);
    span.shape_properties = Some(solid_series_properties(
        spec.series[1].color.as_deref(),
        RANGE_BAR_SPAN_COLOR,
    ));
    span.data_labels = segment_data_labels(spec, 1, None);

    let bar_chart = BarChart {
        direction: BarDirection::Bar,
        grouping: Grouping::Stacked,
        series: vec![base, span],
        gap_width: extras::gap_width(spec, DEFAULT_GAP_WIDTH),
        overlap: STACKED_OVERLAP,
        axis_ids: (1, 2),
        data_labels: None,
        ..Default::default()
    };

    // Horizontal bars: category axis on the left, value axis on the bottom.
    // Reverse the category order (first category at top) and pin the value
    // axis at the visual bottom by crossing at the category maximum — the
    // canonical OOXML pattern for Gantt-style charts.
    let mut cat_axis = CategoryAxis {
        id: 1,
        position: AxisPosition::Left,
        cross_ax: 2,
        title: spec.y_axis_title.clone(),
        scaling: drawingml_charts::ast::Scaling {
            orientation: drawingml_charts::ast::Orientation::MaxMin,
            ..Default::default()
        },
        tick_lbl_pos: category_tick_label_position(spec.tick_label_pos.as_deref()),
        ..Default::default()
    };

    let mut val_axis = ValueAxis {
        id: 2,
        position: AxisPosition::Bottom,
        cross_ax: 1,
        scaling: value_axis_scaling(spec),
        title: spec.x_axis_title.clone(),
        major_gridlines: spec.show_gridlines,
        number_format: value_axis_number_format(spec, false),
        major_unit: spec.y_interval,
        crosses: drawingml_charts::ast::AxisCrosses::Max,
        ..Default::default()
    };
    extras::apply_axis_extras(spec, &mut cat_axis, &mut val_axis);

    let mut chart_space = ChartSpace {
        chart: Chart {
            title: build_chart_title(spec.title.as_deref()),
            plot_area: PlotArea {
                charts: vec![ChartKind::Bar(bar_chart)],
                axes: vec![Axis::Category(cat_axis), Axis::Value(Box::new(val_axis))],
                ..Default::default()
            },
            legend: build_stacked_composite_legend(spec),
            ..Default::default()
        },
        ..Default::default()
    };
    extras::apply_chart_wide_extras(spec, &mut chart_space);
    Ok(chart_space)
}

/// A series' colour: the authored one, or the theme accents in turn.
fn series_color_spec(idx: usize, series: &DslChartSeries) -> ColorSpec {
    series.color.as_ref().map_or_else(
        || {
            // Default: cycle through theme accent colors (accent1-accent6)
            let scheme_color = ACCENT_SCHEME_COLORS[idx % ACCENT_SCHEME_COLORS.len()];
            ColorSpec::Scheme { val: scheme_color.to_string(), modifiers: vec![] }
        },
        |color| chart_color_spec(color),
    )
}

/// Build a series with scheme color fill.
fn build_series_with_color(
    idx: usize,
    series: &DslChartSeries,
    categories: &[String],
) -> Series {
    let mut ser = build_series(idx, series, categories);
    ser.shape_properties = Some(ShapeProperties {
        fill: Some(Fill::Solid(SolidFillDef { color: series_color_spec(idx, series) })),
        ..Default::default()
    });
    ser
}

/// Build a line series in its colour.
///
/// A line is drawn with the series' outline (`a:ln`), not its fill: with
/// only a fill, `PowerPoint` draws the line in the theme's accent colours.
/// The markers (left to the viewer's automatic symbol) take the colour as
/// well, filled and outlined.
fn build_line_series(
    idx: usize,
    series: &DslChartSeries,
    categories: &[String],
) -> Series {
    let mut ser = build_series(idx, series, categories);
    let fill = Fill::Solid(SolidFillDef { color: series_color_spec(idx, series) });
    ser.shape_properties = Some(ShapeProperties {
        line: Some(LineProperties {
            w: Some(LINE_SERIES_WIDTH_EMU),
            fill: Some(fill.clone()),
            ..Default::default()
        }),
        ..Default::default()
    });
    ser.marker = Some(Marker {
        symbol: MarkerSymbol::Auto,
        size: None,
        shape_properties: Some(ShapeProperties {
            fill: Some(fill.clone()),
            line: Some(LineProperties { fill: Some(fill), ..Default::default() }),
            ..Default::default()
        }),
    });
    ser
}

/// Build a series from DSL data.
fn build_series(idx: usize, series: &DslChartSeries, categories: &[String]) -> Series {
    // Build inline category literals (no external workbook reference)
    #[allow(clippy::cast_possible_truncation)] // validated: max 10,000 categories/points
    let cat_ref = (!categories.is_empty()).then(|| {
        AxisData::StringLit(StringLiteral {
            pt_count: categories.len() as u32,
            points: categories
                .iter()
                .enumerate()
                .map(|(i, cat)| StringPoint { idx: i as u32, value: cat.clone() })
                .collect(),
        })
    });

    // Build inline value literals (no external workbook reference)
    #[allow(clippy::cast_possible_truncation)] // validated: max 10,000 data points
    let val_ref = NumericData::Literal(NumericLiteral {
        format_code: Some("General".to_string()),
        pt_count: series.values.len() as u32,
        points: series
            .values
            .iter()
            .enumerate()
            .map(|(i, &val)| NumericPoint {
                idx: i as u32,
                value: val,
                format_code: None,
            })
            .collect(),
    });

    #[allow(clippy::cast_possible_truncation)] // validated: max 100 series
    Series {
        idx: idx as u32,
        order: idx as u32,
        tx: Some(SeriesText::Value(series.name.clone())),
        cat: cat_ref,
        val: Some(val_ref),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_spec() -> DslChartSpec {
        DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            series: vec![
                DslChartSeries {
                    name: "Revenue".to_string(),
                    values: vec![100.0, 150.0, 200.0],
                    color: None,
                    colors: None,
                },
                DslChartSeries {
                    name: "Profit".to_string(),
                    values: vec![80.0, 120.0, 160.0],
                    color: None,
                    colors: None,
                },
            ],
            categories: vec!["Q1".to_string(), "Q2".to_string(), "Q3".to_string()],
            title: Some("Quarterly Performance".to_string()),
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        }
    }

    fn verify_bar_chart_structure(xml: &str) {
        assert!(xml.contains("<c:chartSpace"));
        assert!(xml.contains("<c:barChart>"));
        assert!(xml.contains("<c:barDir val=\"col\""));
        assert!(xml.contains("<c:grouping val=\"clustered\""));
    }

    fn verify_bar_chart_series_and_categories(xml: &str) {
        assert!(xml.contains("<c:tx>"));
        assert!(xml.contains("Revenue"));
        assert!(xml.contains("Profit"));
        assert!(xml.contains("Q1"));
        assert!(xml.contains("Q2"));
        assert!(xml.contains("Q3"));
    }

    fn verify_bar_chart_inline_values(xml: &str) {
        assert!(xml.contains("<c:numLit>"), "Series should use inline numeric literals");
        assert!(xml.contains("<c:v>100</c:v>"), "Should contain Revenue Q1 value");
        assert!(xml.contains("<c:v>160</c:v>"), "Should contain Profit Q3 value");
    }

    fn verify_bar_chart_axes_and_legend(xml: &str) {
        assert!(xml.contains("<c:catAx>"));
        assert!(xml.contains("<c:valAx>"));
        assert!(xml.contains("<c:legend>"), "Chart should include a legend");
        assert!(
            xml.contains("<c:legendPos val=\"r\""),
            "Legend should be positioned on the right"
        );
    }

    #[test]
    fn build_bar_chart_produces_valid_xml() {
        let spec = create_test_spec();
        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        verify_bar_chart_structure(&xml_str);
        verify_bar_chart_series_and_categories(&xml_str);
        verify_bar_chart_inline_values(&xml_str);
        verify_bar_chart_axes_and_legend(&xml_str);
    }

    #[test]
    fn build_line_chart_produces_valid_xml() {
        let spec = DslChartSpec {
            chart_type: "line".to_string(),
            direction: String::new(),
            grouping: "standard".to_string(),
            series: vec![DslChartSeries {
                name: "Trend".to_string(),
                values: vec![10.0, 20.0, 30.0],
                color: None,
                colors: None,
            }],
            categories: vec!["Jan".to_string(), "Feb".to_string(), "Mar".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:lineChart>"));
        assert!(xml_str.contains("Trend"));

        // Verify legend is present for line charts too
        assert!(xml_str.contains("<c:legend>"), "Line chart should include a legend");
        assert!(
            xml_str.contains("<c:dLblPos val=\"t\""),
            "Line chart data labels should default above points to avoid overlapping the line"
        );
    }

    #[test]
    fn build_bar_chart_axis_titles_use_compact_run_size() {
        let mut spec = create_test_spec();
        spec.x_axis_title = Some("Quarter".to_string());
        spec.y_axis_title = Some("$M".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            xml_str.contains("<a:rPr sz=\"900\"/><a:t>Quarter</a:t>"),
            "X-axis title should use compact 9pt rich text sizing: {xml_str}"
        );
        assert!(
            xml_str.contains("<a:rPr sz=\"900\"/><a:t>$M</a:t>"),
            "Y-axis title should use compact 9pt rich text sizing: {xml_str}"
        );
    }

    #[test]
    fn build_bar_chart_without_gridlines_omits_major_gridlines() {
        let mut spec = create_test_spec();
        spec.show_gridlines = false;

        let chart_space = build_chart_space(&spec).expect("Should build chart space");
        let value_axis = chart_space
            .chart
            .plot_area
            .axes
            .iter()
            .find_map(|axis| match axis {
                Axis::Value(axis) => Some(axis),
                _ => None,
            })
            .expect("bar chart should include a value axis");
        assert!(
            !value_axis.major_gridlines,
            "value axis should disable major gridlines when authored off: {value_axis:#?}"
        );

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        assert!(
            !xml_str.contains("<c:majorGridlines"),
            "Bar chart XML should omit majorGridlines when disabled: {xml_str}"
        );
    }

    #[test]
    fn build_line_chart_without_gridlines_omits_major_gridlines() {
        let mut spec = DslChartSpec {
            chart_type: "line".to_string(),
            direction: String::new(),
            grouping: "standard".to_string(),
            series: vec![DslChartSeries {
                name: "Trend".to_string(),
                values: vec![10.0, 20.0, 30.0],
                color: None,
                colors: None,
            }],
            categories: vec!["Jan".to_string(), "Feb".to_string(), "Mar".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };
        spec.show_gridlines = false;

        let chart_space = build_chart_space(&spec).expect("Should build chart space");
        let value_axis = chart_space
            .chart
            .plot_area
            .axes
            .iter()
            .find_map(|axis| match axis {
                Axis::Value(axis) => Some(axis),
                _ => None,
            })
            .expect("line chart should include a value axis");
        assert!(
            !value_axis.major_gridlines,
            "value axis should disable major gridlines when authored off: {value_axis:#?}"
        );

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        assert!(
            !xml_str.contains("<c:majorGridlines"),
            "Line chart XML should omit majorGridlines when disabled: {xml_str}"
        );
    }

    #[test]
    fn build_pie_chart_produces_valid_xml() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Market Share".to_string(),
                values: vec![40.0, 25.0, 20.0, 15.0],
                color: None,
                colors: None,
            }],
            categories: vec![
                "Segment A".to_string(),
                "Segment B".to_string(),
                "Segment C".to_string(),
                "Other".to_string(),
            ],
            title: Some("Revenue by Segment".to_string()),
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        // Verify pie chart structure
        assert!(xml_str.contains("<c:pieChart>"));
        assert!(xml_str.contains("<c:varyColors val=\"1\""));
        assert!(xml_str.contains("Revenue by Segment"));
        assert!(xml_str.contains("<c:v>40</c:v>"));

        // Pie charts must NOT have axes
        assert!(!xml_str.contains("<c:catAx>"));
        assert!(!xml_str.contains("<c:valAx>"));

        // Verify first slice angle
        assert!(xml_str.contains("<c:firstSliceAng"));

        // Verify data labels show category name and percentage
        assert!(
            xml_str.contains("<c:showCatName val=\"1\""),
            "Should show category names"
        );
        assert!(xml_str.contains("<c:showPercent val=\"1\""), "Should show percentages");

        // Verify legend is present and positioned at the bottom
        assert!(xml_str.contains("<c:legend>"), "Pie chart should include a legend");
        assert!(
            xml_str.contains("<c:legendPos val=\"b\""),
            "Pie chart legend should be positioned at the bottom"
        );
    }

    #[test]
    fn build_pie_chart_with_custom_colors() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![60.0, 40.0],
                color: None,
                colors: Some(vec![
                    Some("4472C4".to_string()),
                    Some("5B9BD5".to_string()),
                ]),
            }],
            categories: vec!["A".to_string(), "B".to_string()],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:pieChart>"));
        // Verify per-point colors are emitted as data points
        assert!(xml_str.contains("4472C4"), "First slice color should be present");
        assert!(xml_str.contains("5B9BD5"), "Second slice color should be present");
    }

    #[test]
    fn pie_chart_requires_series() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![],
            categories: vec![],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("requires at least one series"));
    }

    #[test]
    fn build_pie_chart_with_label_color() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![60.0, 40.0],
                color: None,
                colors: None,
            }],
            categories: vec!["A".to_string(), "B".to_string()],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FFFFFF".to_string()),
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:pieChart>"));
        // Verify label color is applied via text properties in data labels
        assert!(
            xml_str.contains("<c:txPr>"),
            "Data labels should have text properties for label color"
        );
        assert!(
            xml_str.contains("<a:defRPr"),
            "Text properties should include default run properties"
        );
        assert!(
            xml_str.contains("FFFFFF"),
            "Label color hex should be present in chart XML"
        );
    }

    #[test]
    fn build_pie_chart_without_legend_omits_legend_xml() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![44.0, 33.0, 23.0],
                color: None,
                colors: None,
            }],
            categories: vec![
                "Made Up North".to_string(),
                "Made Up South".to_string(),
                "Made Up West".to_string(),
            ],
            title: Some("Compact Mix".to_string()),
            width_pt: 116.0,
            height_pt: 96.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FFFFFF".to_string()),
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: false,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            !xml_str.contains("<c:legend>"),
            "Pie chart XML should omit legend when disabled: {xml_str}"
        );
    }

    #[test]
    fn build_pie_chart_without_labels_omits_data_labels_xml() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![44.0, 33.0, 23.0],
                color: None,
                colors: None,
            }],
            categories: vec![
                "Made Up North".to_string(),
                "Made Up South".to_string(),
                "Made Up West".to_string(),
            ],
            title: Some("Compact Mix".to_string()),
            width_pt: 116.0,
            height_pt: 96.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FFFFFF".to_string()),
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: false,
            show_legend: false,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            !xml_str.contains("<c:dLbls>"),
            "Pie chart XML should omit data labels when disabled: {xml_str}"
        );
    }

    #[test]
    fn unsupported_chart_type_returns_error() {
        let spec = DslChartSpec {
            chart_type: "radar".to_string(),
            direction: String::new(),
            grouping: String::new(),
            // Non-empty so the zero-series validation doesn't
            // preempt the unsupported-type error under test.
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![1.0],
                color: None,
                colors: None,
            }],
            categories: vec!["A".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Unsupported chart type"));
    }

    #[test]
    fn horizontal_bar_chart_uses_bar_direction() {
        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "bar".to_string(), // Horizontal bars
            grouping: "clustered".to_string(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![50.0, 75.0],
                color: None,
                colors: None,
            }],
            categories: vec!["A".to_string(), "B".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:barDir val=\"bar\""));

        let cat_ax_start =
            xml_str.find("<c:catAx>").expect("Category axis should be present");
        let cat_ax_end = xml_str[cat_ax_start..]
            .find("</c:catAx>")
            .map(|idx| cat_ax_start + idx)
            .expect("Category axis should close");
        let cat_ax_section = &xml_str[cat_ax_start..cat_ax_end];
        assert!(
            cat_ax_section.contains("c:axPos val=\"l\""),
            "Category axis should be on the left for horizontal bars"
        );

        let val_ax_start =
            xml_str.find("<c:valAx>").expect("Value axis should be present");
        let val_ax_end = xml_str[val_ax_start..]
            .find("</c:valAx>")
            .map(|idx| val_ax_start + idx)
            .expect("Value axis should close");
        let val_ax_section = &xml_str[val_ax_start..val_ax_end];
        assert!(
            val_ax_section.contains("c:axPos val=\"b\""),
            "Value axis should be at the bottom for horizontal bars"
        );
    }

    #[test]
    fn stacked_grouping_is_supported() {
        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "stacked".to_string(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![50.0],
                color: None,
                colors: None,
            }],
            categories: vec!["X".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:grouping val=\"stacked\""));
    }

    #[test]
    fn percent_stacked_has_percentage_number_format() {
        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "percentStacked".to_string(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![50.0],
                color: None,
                colors: None,
            }],
            categories: vec!["X".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:grouping val=\"percentStacked\""));
        // Verify value axis has percentage number format
        assert!(
            xml_str.contains("<c:numFmt formatCode=\"0%\""),
            "Percent stacked chart should have 0% number format on value axis"
        );
    }

    #[test]
    fn chart_title_with_special_characters_is_xml_escaped() {
        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories: vec!["A".to_string()],
            series: vec![DslChartSeries {
                name: "Test <script>".to_string(),
                values: vec![100.0],
                color: None,
                colors: None,
            }],
            title: Some("Revenue & Profit <2024>".to_string()),
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart");
        let xml_str = String::from_utf8(xml).unwrap();

        // Verify special characters are escaped (& becomes &amp;, < becomes &lt;, > becomes &gt;)
        assert!(
            xml_str.contains("&amp;") || xml_str.contains("Revenue &amp; Profit"),
            "Ampersand should be escaped in: {xml_str}"
        );
        assert!(
            xml_str.contains("&lt;") || xml_str.contains("&lt;2024&gt;"),
            "Angle brackets should be escaped"
        );
        // Raw <script> tag should never appear unescaped
        assert!(!xml_str.contains("<script>"), "Raw angle brackets should be escaped");
    }

    #[test]
    fn excel_column_labels_are_correct() {
        // Test the internal function by creating charts with many series
        // and verifying the column references in the output

        // Single letter columns (A-Z correspond to indices 1-26)
        fn excel_column_label(index: usize) -> String {
            let mut n = index;
            let mut chars = Vec::new();
            while n > 0 {
                let rem = (n - 1) % 26;
                let rem =
                    u8::try_from(rem).expect("excel column remainder should fit in u8");
                chars.push(char::from(b'A' + rem));
                n = (n - 1) / 26;
            }
            chars.iter().rev().collect()
        }

        // Single letter columns
        assert_eq!(excel_column_label(1), "A");
        assert_eq!(excel_column_label(2), "B");
        assert_eq!(excel_column_label(26), "Z");

        // Multi-letter columns
        assert_eq!(excel_column_label(27), "AA");
        assert_eq!(excel_column_label(28), "AB");
        assert_eq!(excel_column_label(52), "AZ");
        assert_eq!(excel_column_label(53), "BA");
        assert_eq!(excel_column_label(702), "ZZ");
        assert_eq!(excel_column_label(703), "AAA");
    }

    #[test]
    fn many_series_use_inline_literals() {
        // Create a chart with 27 series to verify all are serialized correctly
        let series: Vec<DslChartSeries> = (0..27)
            .map(|i| DslChartSeries {
                name: format!("Series{i}"),
                values: vec![f64::from(i)],
                color: None,
                colors: None,
            })
            .collect();

        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories: vec!["Cat".to_string()],
            series,
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart with many series");
        let xml_str = String::from_utf8(xml).unwrap();

        // All series should use inline literals, not Sheet1 references
        assert!(
            !xml_str.contains("Sheet1!"),
            "Should not contain external workbook references"
        );
        assert!(xml_str.contains("Series0"), "First series name should be present");
        assert!(xml_str.contains("Series26"), "Last series name should be present");
        // Verify inline values for first and last series
        assert!(xml_str.contains("<c:v>0</c:v>"), "First series value should be 0");
        assert!(xml_str.contains("<c:v>26</c:v>"), "Last series value should be 26");
    }

    #[test]
    fn validation_rejects_too_many_series() {
        let series: Vec<DslChartSeries> = (0..101)
            .map(|i| DslChartSeries {
                name: format!("Series{i}"),
                values: vec![1.0],
                color: None,
                colors: None,
            })
            .collect();

        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories: vec!["A".to_string()],
            series,
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Too many series"));
    }

    #[test]
    fn validation_rejects_too_many_categories() {
        let categories: Vec<String> = (0..10_001).map(|i| format!("Cat{i}")).collect();

        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories,
            series: vec![DslChartSeries {
                name: "Series".to_string(),
                values: vec![1.0],
                color: None,
                colors: None,
            }],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Too many categories"));
    }

    #[test]
    fn validation_rejects_too_many_data_points() {
        let values: Vec<f64> = (0..10_001).map(f64::from).collect();

        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories: vec!["A".to_string()],
            series: vec![DslChartSeries {
                name: "Series".to_string(),
                values,
                color: None,
                colors: None,
            }],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("too many data points"));
    }

    #[test]
    fn validation_accepts_maximum_allowed_series() {
        // 100 series should be accepted (the maximum)
        let series: Vec<DslChartSeries> = (0..100)
            .map(|i| DslChartSeries {
                name: format!("Series{i}"),
                values: vec![1.0],
                color: None,
                colors: None,
            })
            .collect();

        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "clustered".to_string(),
            categories: vec!["A".to_string()],
            series,
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let result = build_chart_xml(&spec);
        assert!(result.is_ok(), "100 series should be accepted");
    }

    #[test]
    fn build_bar_chart_with_label_color() {
        let spec = DslChartSpec {
            chart_type: "bar".to_string(),
            direction: "column".to_string(),
            grouping: "stacked".to_string(),
            series: vec![DslChartSeries {
                name: "Revenue".to_string(),
                values: vec![100.0, 200.0],
                color: None,
                colors: None,
            }],
            categories: vec!["Q1".to_string(), "Q2".to_string()],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FFFFFF".to_string()),
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:barChart>"));
        assert!(
            xml_str.contains("<c:txPr>"),
            "Bar chart data labels should have text properties for label color"
        );
        assert!(
            xml_str.contains("<a:defRPr"),
            "Text properties should include default run properties"
        );
        assert!(
            xml_str.contains("FFFFFF"),
            "Label color hex should be present in bar chart XML"
        );
    }

    #[test]
    fn build_line_chart_with_label_color() {
        let spec = DslChartSpec {
            chart_type: "line".to_string(),
            direction: String::new(),
            grouping: "standard".to_string(),
            series: vec![DslChartSeries {
                name: "Trend".to_string(),
                values: vec![10.0, 20.0, 30.0],
                color: None,
                colors: None,
            }],
            categories: vec!["Jan".to_string(), "Feb".to_string(), "Mar".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FF0000".to_string()),
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build line chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:lineChart>"));
        assert!(
            xml_str.contains("<c:txPr>"),
            "Line chart data labels should have text properties for label color"
        );
        assert!(
            xml_str.contains("FF0000"),
            "Label color hex should be present in line chart XML"
        );
    }

    #[test]
    fn build_bar_chart_without_label_color_uses_default_label_font_size() {
        let spec = create_test_spec(); // label_color: None

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:barChart>"));
        let dlbls_start =
            xml_str.find("<c:dLbls>").expect("Data labels should be present");
        let dlbls_end = xml_str[dlbls_start..]
            .find("</c:dLbls>")
            .map(|idx| dlbls_start + idx)
            .expect("Data labels should close");
        let dlbls_section = &xml_str[dlbls_start..dlbls_end];
        assert!(
            dlbls_section.contains("<c:txPr>"),
            "Data labels should have text properties for default label font sizing"
        );
        assert!(
            dlbls_section.contains("a:defRPr sz=\"800\""),
            "Data labels should default to an 8pt font size"
        );
    }

    // =========================================================================
    // Waterfall / range-bar
    // =========================================================================

    fn segment_series(
        name: &str,
        values: Vec<f64>,
        color: Option<&str>,
    ) -> DslChartSeries {
        DslChartSeries {
            name: name.to_string(),
            values,
            color: color.map(str::to_string),
            colors: None,
        }
    }

    /// Derived series for values (100, +30, -20, 110) with totals at 0 and 3.
    fn waterfall_test_spec() -> DslChartSpec {
        DslChartSpec {
            chart_type: "waterfall".to_string(),
            direction: "col".to_string(),
            grouping: "stacked".to_string(),
            series: vec![
                segment_series("Base", vec![0.0, 100.0, 110.0, 0.0], None),
                segment_series("Increase", vec![0.0, 30.0, 0.0, 0.0], None),
                segment_series("Decrease", vec![0.0, 0.0, 20.0, 0.0], None),
                segment_series("Total", vec![100.0, 0.0, 0.0, 110.0], None),
            ],
            categories: vec![
                "Start".to_string(),
                "Price".to_string(),
                "Volume".to_string(),
                "End".to_string(),
            ],
            title: Some("Made Up Bridge".to_string()),
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        }
    }

    fn range_bar_test_spec() -> DslChartSpec {
        DslChartSpec {
            chart_type: "range-bar".to_string(),
            direction: "bar".to_string(),
            grouping: "stacked".to_string(),
            series: vec![
                segment_series("Base", vec![1.0, 3.0], None),
                segment_series("Range", vec![3.0, 6.0], None),
            ],
            categories: vec!["Phase A".to_string(), "Phase B".to_string()],
            title: None,
            width_pt: 400.0,
            height_pt: 240.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: false,
            show_legend: false,
            show_gridlines: true,
            ..Default::default()
        }
    }

    /// Slice the XML into per-series `<c:ser>...</c:ser>` sections.
    fn ser_sections(xml: &str) -> Vec<&str> {
        let mut sections = Vec::new();
        let mut rest = xml;
        while let Some(start) = rest.find("<c:ser>") {
            let after = &rest[start..];
            let end =
                after.find("</c:ser>").expect("ser should close") + "</c:ser>".len();
            sections.push(&after[..end]);
            rest = &after[end..];
        }
        sections
    }

    #[test]
    fn build_waterfall_chart_emits_stacked_bar_with_transparent_base() {
        let xml =
            build_chart_xml(&waterfall_test_spec()).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:barChart>"));
        assert!(xml_str.contains("<c:barDir val=\"col\""));
        assert!(xml_str.contains("<c:grouping val=\"stacked\""));
        assert!(xml_str.contains("<c:overlap val=\"100\""));
        assert!(xml_str.contains("<c:gapWidth val=\"50\""));

        let sers = ser_sections(&xml_str);
        assert_eq!(sers.len(), 4, "waterfall should emit exactly four series");

        // Base series is fully transparent (fill + outline) and unlabeled.
        assert!(sers[0].contains("Base"));
        assert!(
            sers[0].contains("<a:noFill/>"),
            "base series should carry a transparent fill: {}",
            sers[0]
        );
        assert!(
            !sers[0].contains("<c:dLbls>"),
            "base series should not carry data labels: {}",
            sers[0]
        );

        // Visible series carry the Office waterfall default fills.
        assert!(sers[1].contains("Increase") && sers[1].contains("4472C4"));
        assert!(sers[2].contains("Decrease") && sers[2].contains("ED7D31"));
        assert!(sers[3].contains("Total") && sers[3].contains("A5A5A5"));
    }

    #[test]
    fn build_waterfall_chart_encodes_floating_bases_and_delta_magnitudes() {
        let xml =
            build_chart_xml(&waterfall_test_spec()).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let sers = ser_sections(&xml_str);

        // Base floats the deltas on the running total (0, 100, 110, 0).
        assert!(sers[0].contains("<c:pt idx=\"1\"><c:v>100</c:v></c:pt>"));
        assert!(sers[0].contains("<c:pt idx=\"2\"><c:v>110</c:v></c:pt>"));

        // Positive delta rides the increase series; the negative delta's
        // MAGNITUDE rides the decrease series (its sign is carried by the
        // lowered base and the label prefix).
        assert!(sers[1].contains("<c:pt idx=\"1\"><c:v>30</c:v></c:pt>"));
        assert!(sers[2].contains("<c:pt idx=\"2\"><c:v>20</c:v></c:pt>"));

        // Totals plot from zero.
        assert!(sers[3].contains("<c:pt idx=\"0\"><c:v>100</c:v></c:pt>"));
        assert!(sers[3].contains("<c:pt idx=\"3\"><c:v>110</c:v></c:pt>"));
    }

    #[test]
    fn build_waterfall_chart_signs_labels_and_hides_zero_segments() {
        let xml =
            build_chart_xml(&waterfall_test_spec()).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let sers = ser_sections(&xml_str);

        // Increase/decrease labels carry explicit signs; every visible label
        // format hides the padded zero entries via an empty zero section.
        assert!(
            sers[1].contains("formatCode=\"&quot;+&quot;#,##0.##;;\""),
            "increase labels should carry a literal plus sign: {}",
            sers[1]
        );
        assert!(
            sers[2].contains("formatCode=\"&quot;-&quot;#,##0.##;;\""),
            "decrease labels should carry a literal minus sign: {}",
            sers[2]
        );
        assert!(
            sers[3].contains("formatCode=\"#,##0.##;;\""),
            "total labels should hide zero segments: {}",
            sers[3]
        );

        for ser in &sers[1..] {
            assert!(ser.contains("<c:dLblPos val=\"ctr\""));
            assert!(ser.contains("<c:showVal val=\"1\""));
        }

        // Labels ride the visible series only — no chart-level dLbls.
        assert_eq!(xml_str.matches("<c:dLbls>").count(), 3);
    }

    #[test]
    fn build_waterfall_chart_hides_base_legend_entry() {
        let xml =
            build_chart_xml(&waterfall_test_spec()).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:legend>"));
        assert!(
            xml_str.contains("<c:legendEntry><c:idx val=\"0\"/><c:delete val=\"1\"/>"),
            "base series legend entry should be deleted: {xml_str}"
        );
    }

    #[test]
    fn build_waterfall_chart_honors_authored_colors_and_number_format() {
        let mut spec = waterfall_test_spec();
        spec.series[1].color = Some("0B6623".to_string());
        spec.series[2].color = Some("C00000".to_string());
        spec.series[3].color = Some("1F3864".to_string());
        spec.label_number_format = Some("0.0".to_string());

        let xml = build_chart_xml(&spec).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let sers = ser_sections(&xml_str);

        assert!(sers[1].contains("0B6623"));
        assert!(sers[2].contains("C00000"));
        assert!(sers[3].contains("1F3864"));
        assert!(sers[1].contains("formatCode=\"&quot;+&quot;0.0;;\""));
        assert!(sers[2].contains("formatCode=\"&quot;-&quot;0.0;;\""));
    }

    #[test]
    fn waterfall_chart_requires_derived_series_shape() {
        let mut spec = waterfall_test_spec();
        spec.series.truncate(2);

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Base/Increase/Decrease/Total"));
    }

    #[test]
    fn build_range_bar_chart_emits_horizontal_stacked_bar_with_transparent_base() {
        let xml =
            build_chart_xml(&range_bar_test_spec()).expect("Should build range-bar XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:barChart>"));
        assert!(xml_str.contains("<c:barDir val=\"bar\""));
        assert!(xml_str.contains("<c:grouping val=\"stacked\""));
        assert!(xml_str.contains("<c:overlap val=\"100\""));

        let sers = ser_sections(&xml_str);
        assert_eq!(sers.len(), 2, "range-bar should emit exactly two series");
        assert!(sers[0].contains("Base") && sers[0].contains("<a:noFill/>"));
        assert!(sers[1].contains("Range") && sers[1].contains("4472C4"));

        // Base carries the range starts; the span series carries end - start.
        assert!(sers[0].contains("<c:pt idx=\"0\"><c:v>1</c:v></c:pt>"));
        assert!(sers[0].contains("<c:pt idx=\"1\"><c:v>3</c:v></c:pt>"));
        assert!(sers[1].contains("<c:pt idx=\"0\"><c:v>3</c:v></c:pt>"));
        assert!(sers[1].contains("<c:pt idx=\"1\"><c:v>6</c:v></c:pt>"));

        // Labels default off for range bars (span magnitudes mislead).
        assert!(!xml_str.contains("<c:dLbls>"));
        assert!(!xml_str.contains("<c:legend>"));
    }

    #[test]
    fn build_range_bar_chart_reverses_categories_and_pins_value_axis() {
        let xml =
            build_chart_xml(&range_bar_test_spec()).expect("Should build range-bar XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        let cat_ax_start =
            xml_str.find("<c:catAx>").expect("Category axis should be present");
        let cat_ax_end =
            cat_ax_start + xml_str[cat_ax_start..].find("</c:catAx>").unwrap();
        let cat_ax = &xml_str[cat_ax_start..cat_ax_end];
        assert!(
            cat_ax.contains("<c:orientation val=\"maxMin\""),
            "first category should render at the top: {cat_ax}"
        );
        assert!(cat_ax.contains("c:axPos val=\"l\""));

        let val_ax_start =
            xml_str.find("<c:valAx>").expect("Value axis should be present");
        let val_ax_end =
            val_ax_start + xml_str[val_ax_start..].find("</c:valAx>").unwrap();
        let val_ax = &xml_str[val_ax_start..val_ax_end];
        assert!(
            val_ax.contains("<c:crosses val=\"max\""),
            "value axis should cross at the category maximum (visual bottom): {val_ax}"
        );
        assert!(val_ax.contains("c:axPos val=\"b\""));
    }

    #[test]
    fn build_range_bar_chart_with_labels_and_legend_enabled() {
        let mut spec = range_bar_test_spec();
        spec.show_labels = true;
        spec.show_legend = true;

        let xml = build_chart_xml(&spec).expect("Should build range-bar XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let sers = ser_sections(&xml_str);

        assert!(!sers[0].contains("<c:dLbls>"));
        assert!(sers[1].contains("<c:dLbls>"));
        assert!(sers[1].contains("formatCode=\"#,##0.##;;\""));
        assert!(
            xml_str.contains("<c:legendEntry><c:idx val=\"0\"/><c:delete val=\"1\"/>"),
            "base series legend entry should be deleted: {xml_str}"
        );
    }

    #[test]
    fn range_bar_chart_requires_derived_series_shape() {
        let mut spec = range_bar_test_spec();
        spec.series.push(segment_series("Extra", vec![1.0], None));

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Base/Range"));
    }

    #[test]
    fn pie_chart_percent_only_labels_emit_authored_format_controls() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![44.0, 33.0, 23.0],
                color: None,
                colors: Some(vec![
                    Some("3366CC".to_string()),
                    Some("DC3912".to_string()),
                    Some("FF9900".to_string()),
                ]),
            }],
            categories: vec![
                "Made Up Alpha".to_string(),
                "Made Up Beta".to_string(),
                "Made Up Gamma".to_string(),
            ],
            title: Some("Compact Mix".to_string()),
            width_pt: 116.0,
            height_pt: 96.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: Some("FFFFFF".to_string()),
            label_format: Some("percent".to_string()),
            label_font_size_pt: Some(5.0),
            label_position: Some("outside".to_string()),
            label_number_format: Some("0.0%".to_string()),
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: false,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:dLblPos val=\"outEnd\""));
        assert!(xml_str.contains("<c:numFmt formatCode=\"0.0%\" sourceLinked=\"0\""));
        assert!(xml_str.contains("<c:showPercent val=\"1\""));
        assert!(!xml_str.contains("<c:showCatName val=\"1\""));
        assert!(!xml_str.contains("<c:showVal val=\"1\""));
        assert!(xml_str.contains("a:defRPr sz=\"500\""));
    }

    // ------------------------------------------------------------------
    // Explicit axis bounds / interval / format + legend position
    // ------------------------------------------------------------------

    fn value_axis_section(xml: &str) -> &str {
        let start = xml.find("<c:valAx>").expect("value axis should be present");
        let end = xml[start..]
            .find("</c:valAx>")
            .map(|idx| start + idx)
            .expect("value axis should close");
        &xml[start..end]
    }

    #[test]
    fn bar_chart_axis_bounds_emit_explicit_scaling_and_major_unit() {
        let mut spec = create_test_spec();
        spec.y_min = Some(450.0);
        spec.y_max = Some(520.0);
        spec.y_interval = Some(10.0);

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        // Explicit values must always be emitted: LibreOffice auto-scales
        // while PowerPoint zero-anchors when no explicit min is present.
        assert!(
            val_ax.contains("<c:min val=\"450\""),
            "value axis should carry explicit c:min: {val_ax}"
        );
        assert!(
            val_ax.contains("<c:max val=\"520\""),
            "value axis should carry explicit c:max: {val_ax}"
        );
        assert!(
            val_ax.contains("<c:majorUnit val=\"10\""),
            "value axis should carry explicit c:majorUnit: {val_ax}"
        );
    }

    #[test]
    fn line_chart_axis_bounds_emit_explicit_scaling_and_major_unit() {
        let spec = DslChartSpec {
            chart_type: "line".to_string(),
            direction: String::new(),
            grouping: "standard".to_string(),
            series: vec![DslChartSeries {
                name: "Net Revenue".to_string(),
                values: vec![480.0, 495.0, 512.0],
                color: None,
                colors: None,
            }],
            categories: vec!["FY22".to_string(), "FY23".to_string(), "FY24".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: Some(450.0),
            y_max: Some(520.0),
            y_interval: Some(17.5),
            y_number_format: None,
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build line chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(val_ax.contains("<c:min val=\"450\""));
        assert!(val_ax.contains("<c:max val=\"520\""));
        assert!(val_ax.contains("<c:majorUnit val=\"17.5\""));
    }

    #[test]
    fn bar_chart_partial_axis_bounds_emit_only_authored_values() {
        let mut spec = create_test_spec();
        spec.y_min = Some(450.0);

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(
            val_ax.contains("<c:min val=\"450\""),
            "authored y-min should be emitted: {val_ax}"
        );
        assert!(
            !val_ax.contains("<c:max val="),
            "unauthored y-max should stay automatic: {val_ax}"
        );
        assert!(
            !val_ax.contains("<c:majorUnit"),
            "unauthored y-interval should stay automatic: {val_ax}"
        );
    }

    #[test]
    fn bar_chart_default_axis_omits_explicit_scaling() {
        let spec = create_test_spec();

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(!val_ax.contains("<c:min val="));
        assert!(!val_ax.contains("<c:max val="));
        assert!(!val_ax.contains("<c:majorUnit"));
    }

    #[test]
    fn bar_chart_y_format_emits_value_axis_number_format() {
        let mut spec = create_test_spec();
        spec.y_number_format = Some("$#,##0".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(
            val_ax.contains("<c:numFmt formatCode=\"$#,##0\" sourceLinked=\"0\""),
            "value axis should carry the authored number format: {val_ax}"
        );
    }

    #[test]
    fn line_chart_y_format_emits_value_axis_number_format() {
        let spec = DslChartSpec {
            chart_type: "line".to_string(),
            direction: String::new(),
            grouping: "standard".to_string(),
            series: vec![DslChartSeries {
                name: "Margin".to_string(),
                values: vec![0.31, 0.34, 0.36],
                color: None,
                colors: None,
            }],
            categories: vec!["FY22".to_string(), "FY23".to_string(), "FY24".to_string()],
            title: None,
            width_pt: 300.0,
            height_pt: 200.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: Some("0%".to_string()),
            legend_position: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build line chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(
            val_ax.contains("<c:numFmt formatCode=\"0%\" sourceLinked=\"0\""),
            "value axis should carry the authored number format: {val_ax}"
        );
    }

    #[test]
    fn authored_y_format_overrides_percent_stacked_default() {
        let mut spec = create_test_spec();
        spec.grouping = "percentStacked".to_string();
        spec.y_number_format = Some("0.0%".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(
            val_ax.contains("<c:numFmt formatCode=\"0.0%\" sourceLinked=\"0\""),
            "authored y-format should win over the percent-stacked default: {val_ax}"
        );
        assert!(
            !val_ax.contains("formatCode=\"0%\""),
            "the percent-stacked default should not also be emitted: {val_ax}"
        );
    }

    #[test]
    fn bar_chart_legend_position_bottom_emits_legend_pos_b() {
        let mut spec = create_test_spec();
        spec.legend_position = Some("b".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            xml_str.contains("<c:legendPos val=\"b\""),
            "authored legend-pos should be emitted: {xml_str}"
        );
        assert!(!xml_str.contains("<c:legendPos val=\"r\""));
    }

    #[test]
    fn bar_chart_legend_position_accepts_spelled_out_values() {
        let mut spec = create_test_spec();
        spec.legend_position = Some("top".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:legendPos val=\"t\""));
    }

    #[test]
    fn bar_chart_unrecognized_legend_position_falls_back_to_right() {
        let mut spec = create_test_spec();
        spec.legend_position = Some("diagonal".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(xml_str.contains("<c:legendPos val=\"r\""));
    }

    #[test]
    fn pie_chart_legend_position_right_overrides_bottom_default() {
        let spec = DslChartSpec {
            chart_type: "pie".to_string(),
            direction: String::new(),
            grouping: String::new(),
            series: vec![DslChartSeries {
                name: "Data".to_string(),
                values: vec![60.0, 40.0],
                color: None,
                colors: None,
            }],
            categories: vec!["A".to_string(), "B".to_string()],
            title: None,
            width_pt: 400.0,
            height_pt: 300.0,
            x_axis_title: None,
            y_axis_title: None,
            label_color: None,
            label_format: None,
            label_font_size_pt: None,
            label_position: None,
            label_number_format: None,
            y_min: None,
            y_max: None,
            y_interval: None,
            y_number_format: None,
            legend_position: Some("r".to_string()),
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            ..Default::default()
        };

        let xml = build_chart_xml(&spec).expect("Should build pie chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            xml_str.contains("<c:legendPos val=\"r\""),
            "authored pie legend-pos should override the bottom default: {xml_str}"
        );
    }

    #[test]
    fn validation_rejects_non_positive_y_interval() {
        let mut spec = create_test_spec();
        spec.y_interval = Some(0.0);

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("y-interval must be positive"));
    }

    #[test]
    fn validation_rejects_inverted_axis_bounds() {
        let mut spec = create_test_spec();
        spec.y_min = Some(100.0);
        spec.y_max = Some(50.0);

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("y-min must be less than y-max"));
    }

    #[test]
    fn validation_rejects_non_finite_axis_bounds() {
        let mut spec = create_test_spec();
        spec.y_min = Some(f64::NAN);

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("y-min must be a finite number"));
    }

    #[test]
    fn negative_axis_bounds_are_emitted_verbatim() {
        let mut spec = create_test_spec();
        spec.y_min = Some(-25.0);
        spec.y_max = Some(25.0);

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let val_ax = value_axis_section(&xml_str);

        assert!(val_ax.contains("<c:min val=\"-25\""));
        assert!(val_ax.contains("<c:max val=\"25\""));
    }

    // =========================================================================
    // Category-axis tick labels + label-skip
    // =========================================================================

    fn category_axis_section(xml: &str) -> &str {
        let start = xml.find("<c:catAx>").expect("category axis should be present");
        let end = xml[start..]
            .find("</c:catAx>")
            .map(|idx| start + idx)
            .expect("category axis should close");
        &xml[start..end]
    }

    #[test]
    fn bar_chart_tick_label_pos_low_emits_category_axis_position() {
        let mut spec = create_test_spec();
        spec.tick_label_pos = Some("low".to_string());

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let cat_ax = category_axis_section(&xml_str);

        assert!(
            cat_ax.contains("<c:tickLblPos val=\"low\"/>"),
            "category axis should carry the authored tick label position: {cat_ax}"
        );
    }

    #[test]
    fn bar_chart_defaults_category_tick_labels_next_to_axis() {
        let xml =
            build_chart_xml(&create_test_spec()).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let cat_ax = category_axis_section(&xml_str);

        assert!(
            cat_ax.contains("<c:tickLblPos val=\"nextTo\"/>"),
            "unauthored tick-label-pos should keep the nextTo default: {cat_ax}"
        );
    }

    #[test]
    fn validation_rejects_unknown_tick_label_pos() {
        let mut spec = create_test_spec();
        spec.tick_label_pos = Some("sideways".to_string());

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            err.contains("tick-label-pos") && err.contains("sideways"),
            "error should name the option and the bad value: {err}"
        );
    }

    #[test]
    fn bar_chart_label_skip_emits_deleted_dlbl_per_series() {
        let mut spec = create_test_spec();
        spec.label_skip = Some(vec![1]);

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        // Chart-level semantics: the skip applies to every series. The chart
        // has two series sharing one chart-level dLbls block — the deleted
        // override rides that block.
        assert!(
            xml_str.contains("<c:dLbl><c:idx val=\"1\"/><c:delete val=\"1\"/></c:dLbl>"),
            "label-skip index should emit a deleted dLbl override: {xml_str}"
        );
        assert!(
            xml_str.contains("<c:showVal val=\"1\""),
            "the series' remaining labels must stay on: {xml_str}"
        );
    }

    #[test]
    fn validation_rejects_out_of_range_label_skip_index() {
        let mut spec = create_test_spec();
        // Longest series has 3 data points → valid indices are 0..=2.
        spec.label_skip = Some(vec![3]);

        let result = build_chart_xml(&spec);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            err.contains("label-skip index 3") && err.contains("3 data points"),
            "error should name the bad index and the series length: {err}"
        );
    }

    #[test]
    fn label_skip_last_valid_index_is_accepted() {
        let mut spec = create_test_spec();
        spec.label_skip = Some(vec![2]);

        let xml = build_chart_xml(&spec).expect("in-range label-skip index should build");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        assert!(
            xml_str.contains("<c:dLbl><c:idx val=\"2\"/><c:delete val=\"1\"/></c:dLbl>")
        );
    }

    #[test]
    fn label_skip_indices_are_sorted_and_deduplicated() {
        let mut spec = create_test_spec();
        // Unsorted with a duplicate: a hand-authored directive bypasses the
        // package-side normalization, so the builder must normalize too.
        spec.label_skip = Some(vec![2, 0, 2]);

        let xml = build_chart_xml(&spec).expect("Should build bar chart XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        let dlbls_start =
            xml_str.find("<c:dLbls>").expect("data labels should be present");
        let dlbls = &xml_str[dlbls_start..];
        assert!(
            dlbls.starts_with(
                "<c:dLbls>\
                 <c:dLbl><c:idx val=\"0\"/><c:delete val=\"1\"/></c:dLbl>\
                 <c:dLbl><c:idx val=\"2\"/><c:delete val=\"1\"/></c:dLbl>"
            ),
            "deleted dLbl overrides should lead the block in ascending idx order: {dlbls}"
        );
        assert_eq!(
            xml_str.matches("<c:dLbl>").count(),
            2,
            "duplicate label-skip indices should collapse to one override each: {xml_str}"
        );
    }

    #[test]
    fn waterfall_chart_label_skip_rides_every_visible_segment_series() {
        let mut spec = waterfall_test_spec();
        spec.label_skip = Some(vec![1]);

        let xml = build_chart_xml(&spec).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");
        let sers = ser_sections(&xml_str);

        // Labels ride the three visible series only; the transparent base has
        // no dLbls at all.
        assert!(!sers[0].contains("<c:dLbls>"));
        for ser in &sers[1..] {
            assert!(
                ser.contains("<c:dLbl><c:idx val=\"1\"/><c:delete val=\"1\"/></c:dLbl>"),
                "each visible segment series should skip index 1: {ser}"
            );
        }
    }

    #[test]
    fn waterfall_chart_y_format_and_tick_label_pos_flow_to_axes() {
        let mut spec = waterfall_test_spec();
        spec.y_number_format = Some("$#,##0".to_string());
        spec.tick_label_pos = Some("none".to_string());

        let xml = build_chart_xml(&spec).expect("Should build waterfall XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            value_axis_section(&xml_str)
                .contains("<c:numFmt formatCode=\"$#,##0\" sourceLinked=\"0\""),
            "waterfall value axis should carry the authored y-format: {xml_str}"
        );
        assert!(
            category_axis_section(&xml_str).contains("<c:tickLblPos val=\"none\"/>"),
            "waterfall category axis should honor tick-label-pos: {xml_str}"
        );
    }

    #[test]
    fn range_bar_chart_y_format_emits_value_axis_number_format() {
        let mut spec = range_bar_test_spec();
        spec.y_number_format = Some("0.0".to_string());

        let xml = build_chart_xml(&spec).expect("Should build range-bar XML");
        let xml_str = String::from_utf8(xml).expect("Should be valid UTF-8");

        assert!(
            value_axis_section(&xml_str)
                .contains("<c:numFmt formatCode=\"0.0\" sourceLinked=\"0\""),
            "range-bar value axis should carry the authored y-format: {xml_str}"
        );
    }

    /// `"center"` and `"inside-base"` have a meaning on bar charts
    /// only: line and pie charts still treat them as best-fit (no
    /// `c:dLblPos`), byte for byte as before.
    #[test]
    fn center_and_inside_base_keep_best_fit_on_line_and_pie_charts() {
        for chart_type in ["line", "pie"] {
            let with = |position: &str| {
                let spec = DslChartSpec {
                    chart_type: chart_type.to_string(),
                    label_position: Some(position.to_string()),
                    ..create_test_spec()
                };
                String::from_utf8(build_chart_xml(&spec).expect("chart should build"))
                    .expect("UTF-8")
            };
            let best_fit = with("best-fit");
            assert!(!best_fit.contains("<c:dLblPos"), "{chart_type}: {best_fit}");
            for position in ["center", "inside-base"] {
                assert_eq!(with(position), best_fit, "{chart_type} {position}");
            }
        }
    }

    /// Waterfall and range-bar charts take `y-min`, `y-max` and
    /// `y-interval` on their value axis, as bar and line charts do.
    #[test]
    fn waterfall_and_range_bar_axis_bounds_emit_explicit_scaling_and_major_unit() {
        for base in [waterfall_test_spec(), range_bar_test_spec()] {
            let spec = DslChartSpec {
                y_min: Some(80.0),
                y_max: Some(140.0),
                y_interval: Some(20.0),
                ..base
            };
            let xml = String::from_utf8(build_chart_xml(&spec).unwrap()).unwrap();
            let axis = value_axis_section(&xml);
            assert!(
                axis.contains(
                    r#"<c:scaling><c:orientation val="minMax"/><c:max val="140"/><c:min val="80"/></c:scaling>"#
                ),
                "{}: {axis}",
                spec.chart_type
            );
            assert!(axis.contains(r#"<c:majorUnit val="20"/>"#), "{axis}");
        }
        // Without them, the axis scales itself as before.
        let xml =
            String::from_utf8(build_chart_xml(&waterfall_test_spec()).unwrap()).unwrap();
        let axis = value_axis_section(&xml);
        assert!(!axis.contains("<c:min ") && !axis.contains("<c:majorUnit"), "{axis}");
    }

    /// A line series is coloured by its outline (`a:ln`), which is what
    /// `PowerPoint` draws the line with, and its markers take the colour.
    #[test]
    fn line_series_colors_are_line_outlines_and_markers() {
        let spec = DslChartSpec {
            chart_type: "line".to_string(),
            series: vec![
                DslChartSeries {
                    name: "House".to_string(),
                    values: vec![84.5, 85.0],
                    color: Some("2E7D32".to_string()),
                    colors: None,
                },
                DslChartSeries {
                    name: "Single".to_string(),
                    values: vec![86.0, 86.5],
                    color: None,
                    colors: None,
                },
            ],
            categories: vec!["Jan".to_string(), "Feb".to_string()],
            ..create_test_spec()
        };
        let xml = String::from_utf8(build_chart_xml(&spec).unwrap()).unwrap();
        let sers = ser_sections(&xml);
        assert!(
            sers[0].contains(
                r#"<c:spPr><a:ln w="28575"><a:solidFill><a:srgbClr val="2E7D32"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="auto"/><c:spPr><a:solidFill><a:srgbClr val="2E7D32"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="2E7D32"/></a:solidFill></a:ln></c:spPr></c:marker>"#
            ),
            "{}",
            sers[0]
        );
        // A series without a colour takes the next theme accent, also as
        // its line.
        assert!(
            sers[1].contains(
                r#"<c:spPr><a:ln w="28575"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln></c:spPr>"#
            ),
            "{}",
            sers[1]
        );
    }

    /// Waterfall and range-bar charts put their legend where `legend-pos`
    /// says, to the right by default.
    #[test]
    fn waterfall_and_range_bar_legend_position() {
        for base in [waterfall_test_spec(), range_bar_test_spec()] {
            let with = |position: Option<&str>| {
                let spec = DslChartSpec {
                    show_legend: true,
                    legend_position: position.map(str::to_string),
                    ..base.clone()
                };
                String::from_utf8(build_chart_xml(&spec).unwrap()).unwrap()
            };
            assert!(with(Some("b")).contains(r#"<c:legendPos val="b"/>"#));
            assert!(with(Some("top")).contains(r#"<c:legendPos val="t"/>"#));
            assert!(with(None).contains(r#"<c:legendPos val="r"/>"#));
            // The base series stays out of the legend.
            assert!(
                with(Some("b")).contains(
                    r#"<c:legendEntry><c:idx val="0"/><c:delete val="1"/></c:legendEntry>"#
                ),
                "{}",
                with(Some("b"))
            );
        }
    }

    /// The first series' point colours (a chart label's `pc`) colour a
    /// bar chart's bars, as they colour a pie's slices.
    #[test]
    fn bar_chart_point_colors_write_data_points() {
        let mut spec = create_test_spec();
        spec.series[0].colors =
            Some(vec![Some("2E7D32".to_string()), None, Some("accent3".to_string())]);
        let xml = String::from_utf8(build_chart_xml(&spec).unwrap()).unwrap();
        let sers = ser_sections(&xml);
        assert_eq!(sers[0].matches("<c:dPt>").count(), 2, "{}", sers[0]);
        assert!(
            sers[0].contains(
                r#"<c:dPt><c:idx val="0"/><c:invertIfNegative val="0"/><c:spPr><a:solidFill><a:srgbClr val="2E7D32"/></a:solidFill></c:spPr></c:dPt>"#
            ),
            "{}",
            sers[0]
        );
        assert!(
            sers[0].contains(
                r#"<c:dPt><c:idx val="2"/><c:invertIfNegative val="0"/><c:spPr><a:solidFill><a:schemeClr val="accent3"/>"#
            ),
            "{}",
            sers[0]
        );
        assert!(!sers[1].contains("<c:dPt>"), "{}", sers[1]);
    }
}
