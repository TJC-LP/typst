//! SVG renderer for `DrawingML` charts.

use super::{ChartRenderer, RenderOptions, get_max_category_count, resolve_series_color};
use crate::ast::{
    Axis, BarDirection, ChartKind, ChartSpace, ColorSpec, DataLabels, TickLabelPosition,
};
use crate::layout::{ChartLayout, bar, compute_layout};

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).expect("render indices should fit in u32"))
}

fn usize_to_u32(value: usize) -> u32 {
    u32::try_from(value).expect("render indices should fit in u32")
}

/// Extract label color from `DataLabels` text properties, falling back to `#000000`.
fn extract_label_color(data_labels: Option<&DataLabels>) -> String {
    data_labels
        .and_then(|dl| dl.text_properties.as_ref())
        .and_then(|tp| tp.paragraphs.first())
        .and_then(|p| p.properties.as_ref())
        .and_then(|pp| pp.def_rpr.as_ref())
        .and_then(|rpr| rpr.solid_fill.as_ref())
        .map_or_else(
            || "#000000".to_string(),
            |sf| match &sf.color {
                ColorSpec::Srgb { val, .. } => format!("#{val}"),
                _ => "#000000".to_string(),
            },
        )
}

fn extract_label_font_size(data_labels: Option<&DataLabels>, default_size: f64) -> f64 {
    data_labels
        .and_then(|dl| dl.text_properties.as_ref())
        .and_then(|tp| tp.paragraphs.first())
        .and_then(|p| p.properties.as_ref())
        .and_then(|pp| pp.def_rpr.as_ref())
        .and_then(|rpr| rpr.sz)
        .map_or(default_size, |size| f64::from(size) / 100.0)
}

/// Data labels carrying a per-point `<c:dLbl>` delete override are hidden
/// (chart-level `label-skip`) — the data-label twin of
/// `deleted_legend_entries`.
fn is_data_label_deleted(data_labels: &DataLabels, point_index: usize) -> bool {
    let idx = usize_to_u32(point_index);
    data_labels
        .data_label
        .iter()
        .any(|label| label.idx == idx && label.delete == Some(true))
}

/// Compose the label text for one data point from the effective `DataLabels`
/// (series-level when present, else chart-level). Returns `None` when the
/// point has nothing to show — including points whose label is deleted.
fn label_text_for_point(
    data_labels: &DataLabels,
    series: &crate::ast::Series,
    point_index: usize,
    value: f64,
    total: Option<f64>,
) -> Option<String> {
    if is_data_label_deleted(data_labels, point_index) {
        return None;
    }

    let mut parts = Vec::new();
    let separator = data_labels.separator.as_deref().unwrap_or(" ");

    if data_labels.show_cat_name {
        let category = series
            .categories()
            .and_then(|cat| cat.pts.get(point_index).map(|point| point.v.clone()))
            .filter(|text| !text.trim().is_empty());
        if let Some(category) = category {
            parts.push(category);
        }
    }

    if data_labels.show_val {
        parts.push(format_number_label(value, data_labels.number_format.as_ref()));
    }

    if data_labels.show_percent
        && let Some(total) = total
        && total > 0.0
    {
        parts.push(format_percent_label(
            value / total * 100.0,
            data_labels.number_format.as_ref(),
        ));
    }

    (!parts.is_empty()).then(|| parts.join(separator))
}

/// Renders charts to SVG format.
#[derive(Debug, Clone, Default)]
pub struct SvgRenderer;

impl SvgRenderer {
    /// Create a new SVG renderer.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ChartRenderer for SvgRenderer {
    type Output = String;

    fn render(
        &self,
        chart: &ChartSpace,
        options: &RenderOptions,
    ) -> Result<Self::Output, String> {
        let layout = compute_layout(chart, &options.to_layout_options_for_chart(chart));
        let mut svg = SvgBuilder::new(options.width, options.height);

        // Extract category labels from first series that has them
        let category_labels: Vec<String> = chart
            .chart
            .plot_area
            .charts
            .iter()
            .find_map(|chart_kind| {
                let series = match chart_kind {
                    ChartKind::Bar(bar) => bar.series.first(),
                    ChartKind::Line(line) => line.series.first(),
                    ChartKind::Area(area) => area.series.first(),
                    ChartKind::Pie(pie) => pie.series.first(),
                    _ => None,
                };
                series
                    .and_then(crate::Series::categories)
                    .map(|cat| cat.pts.iter().map(|p| p.v.clone()).collect::<Vec<_>>())
            })
            .unwrap_or_default();

        // `tick-label-pos: "none"` hides the category tick labels. The other
        // positions all draw at the plot-area edge (see `category_tick_labels_visible`).
        let show_category_labels = category_tick_labels_visible(chart);

        // Check if any chart is a horizontal bar chart
        let is_horizontal_bar = chart.chart.plot_area.charts.iter().any(
            |c| matches!(c, ChartKind::Bar(bar) if bar.direction == BarDirection::Bar),
        );

        // Check if any chart uses percentStacked grouping (for axis label formatting)
        let is_percent_stacked = chart.chart.plot_area.charts.iter().any(|c| {
            matches!(
                c,
                ChartKind::Bar(bar)
                    if bar.grouping == crate::ast::Grouping::PercentStacked
            ) || matches!(
                c,
                ChartKind::Line(line)
                    if line.grouping == crate::ast::Grouping::PercentStacked
            ) || matches!(
                c,
                ChartKind::Area(area)
                    if area.grouping == crate::ast::Grouping::PercentStacked
            )
        });

        // Background
        if let Some(bg) = options.background {
            svg.rect(0.0, 0.0, options.width, options.height, &bg.to_css(), None);
        }

        // Render gridlines
        if options.show_gridlines {
            render_gridlines(&mut svg, &layout, is_horizontal_bar);
        }

        // Render chart content
        for chart_kind in &chart.chart.plot_area.charts {
            render_chart_kind(&mut svg, chart_kind, &layout, options);
        }

        // Render axes
        if options.show_axes {
            render_axes(
                &mut svg,
                &layout,
                options,
                &category_labels,
                show_category_labels,
                is_horizontal_bar,
                is_percent_stacked,
            );
        }

        // Render title
        if let Some(ref title) = chart.chart.title
            && let Some(ref text) = title.text
            && let Some(ref title_rect) = layout.title
        {
            svg.text(
                title_rect.x + title_rect.width / 2.0,
                title_rect.y + title_rect.height / 2.0,
                text,
                &options.font_family,
                options.font_size * 1.2,
                "#000000",
                "middle",
            );
        }

        // Render legend
        if options.show_legend
            && let Some(ref legend_rect) = layout.legend
        {
            render_legend(&mut svg, chart, legend_rect, options);
        }

        Ok(svg.finish())
    }
}

/// Render gridlines.
fn render_gridlines(svg: &mut SvgBuilder, layout: &ChartLayout, is_horizontal_bar: bool) {
    let plot = &layout.plot_area;

    // Find value axis for gridlines
    for axis in &layout.axes {
        if !axis.is_category_axis && axis.major_unit > 0.0 {
            for tick in axis.major_ticks() {
                if is_horizontal_bar {
                    let x = axis.value_to_horizontal_position(tick, plot);
                    svg.line(x, plot.y, x, plot.bottom(), "#E0E0E0", 1.0);
                } else {
                    let y = axis.value_to_position(tick);
                    svg.line(plot.x, y, plot.right(), y, "#E0E0E0", 1.0);
                }
            }
        }
    }
}

fn bar_value_axis(
    layout: &ChartLayout,
    bar_chart: &crate::ast::BarChart,
) -> crate::layout::AxisLayout {
    layout
        .axes
        .iter()
        .find(|a| a.id == bar_chart.axis_ids.1 && !a.is_category_axis)
        .or_else(|| layout.axes.iter().find(|a| !a.is_category_axis))
        .cloned()
        .unwrap_or_default()
}

fn line_value_axis(
    layout: &ChartLayout,
    line_chart: &crate::ast::LineChart,
) -> crate::layout::AxisLayout {
    use crate::ast::AxisPosition;

    layout
        .axes
        .iter()
        .find(|a| a.id == line_chart.axis_ids.1 && !a.is_category_axis)
        .or_else(|| {
            layout
                .axes
                .iter()
                .find(|a| !a.is_category_axis && a.position == AxisPosition::Right)
        })
        .or_else(|| layout.axes.iter().find(|a| !a.is_category_axis))
        .cloned()
        .unwrap_or_default()
}

fn render_bar_chart(
    svg: &mut SvgBuilder,
    bar_chart: &crate::ast::BarChart,
    layout: &ChartLayout,
    options: &RenderOptions,
) {
    let value_axis = bar_value_axis(layout, bar_chart);
    let cat_count = get_max_category_count(&bar_chart.series);
    if cat_count == 0 {
        return;
    }

    let geometry =
        bar::compute_bars(bar_chart, &layout.plot_area, &value_axis, cat_count);
    for cat_bars in &geometry.bars {
        for bar_rect in cat_bars {
            render_bar_rect(svg, bar_chart, bar_rect, options);
        }
    }
}

fn render_bar_rect(
    svg: &mut SvgBuilder,
    bar_chart: &crate::ast::BarChart,
    bar_rect: &bar::BarRect,
    options: &RenderOptions,
) {
    let series_fill = bar_chart
        .series
        .get(bar_rect.series_index)
        .and_then(|s| s.shape_properties.as_ref())
        .and_then(|sp| sp.fill.as_ref());

    // Invisible spacer series (waterfall/range-bar floating bases) draw nothing.
    if matches!(series_fill, Some(crate::ast::Fill::NoFill)) {
        return;
    }

    let color = resolve_series_color(
        bar_rect.series_index,
        series_fill.and_then(|f| match f {
            crate::ast::Fill::Solid(solid) => Some(solid),
            _ => None,
        }),
        &options.theme_colors,
    );

    svg.rect(
        bar_rect.x,
        bar_rect.y,
        bar_rect.width,
        bar_rect.height,
        &color.to_css(),
        None,
    );

    if options.show_data_labels {
        render_bar_data_label(svg, bar_chart, bar_rect, options);
    }
}

fn render_bar_data_label(
    svg: &mut SvgBuilder,
    bar_chart: &crate::ast::BarChart,
    bar_rect: &bar::BarRect,
    options: &RenderOptions,
) {
    // Per-series data labels override chart-level defaults (waterfall/range-bar
    // label only their visible series).
    let series = &bar_chart.series[bar_rect.series_index];
    let Some(data_labels) =
        series.data_labels.as_ref().or(bar_chart.data_labels.as_ref())
    else {
        return;
    };
    let Some(text) = label_text_for_point(
        data_labels,
        series,
        bar_rect.category_index,
        bar_rect.value,
        None,
    ) else {
        return;
    };
    let label_color = extract_label_color(Some(data_labels));
    let label_size = extract_label_font_size(Some(data_labels), options.font_size * 0.9);
    let Some((label_x, label_y, anchor)) =
        bar_label_position(bar_chart, bar_rect, options)
    else {
        return;
    };

    svg.text(
        label_x,
        label_y,
        &text,
        &options.font_family,
        label_size,
        &label_color,
        anchor,
    );
}

fn bar_label_position(
    bar_chart: &crate::ast::BarChart,
    bar_rect: &bar::BarRect,
    options: &RenderOptions,
) -> Option<(f64, f64, &'static str)> {
    let is_stacked = matches!(
        bar_chart.grouping,
        crate::ast::Grouping::Stacked | crate::ast::Grouping::PercentStacked
    );
    let is_horizontal = bar_chart.direction == crate::ast::BarDirection::Bar;

    if is_stacked {
        let min_dim_for_label = options.font_size * 1.2;
        let has_space = if is_horizontal {
            bar_rect.width >= min_dim_for_label * 2.0
        } else {
            bar_rect.height >= min_dim_for_label
        };
        return has_space.then_some((
            bar_rect.x + bar_rect.width / 2.0,
            bar_rect.y + bar_rect.height / 2.0 + options.font_size / 3.0,
            "middle",
        ));
    }

    if is_horizontal {
        Some((
            bar_rect.x + bar_rect.width + 5.0,
            bar_rect.y + bar_rect.height / 2.0 + options.font_size / 3.0,
            "start",
        ))
    } else {
        Some((bar_rect.x + bar_rect.width / 2.0, bar_rect.y - 5.0, "middle"))
    }
}

fn render_line_chart(
    svg: &mut SvgBuilder,
    line_chart: &crate::ast::LineChart,
    layout: &ChartLayout,
    options: &RenderOptions,
) {
    let value_axis = line_value_axis(layout, line_chart);
    let cat_count = get_max_category_count(&line_chart.series);
    if cat_count == 0 {
        return;
    }

    let cat_width = layout.plot_area.width / usize_to_f64(cat_count);
    let context = LineRenderContext {
        layout,
        value_axis: &value_axis,
        cat_width,
        options,
    };
    for (ser_idx, series) in line_chart.series.iter().enumerate() {
        render_line_series(svg, line_chart, series, ser_idx, &context);
    }
}

struct LineRenderContext<'a> {
    layout: &'a ChartLayout,
    value_axis: &'a crate::layout::AxisLayout,
    cat_width: f64,
    options: &'a RenderOptions,
}

fn render_line_series(
    svg: &mut SvgBuilder,
    line_chart: &crate::ast::LineChart,
    series: &crate::ast::Series,
    ser_idx: usize,
    context: &LineRenderContext<'_>,
) {
    let color = resolve_series_color(
        ser_idx,
        series
            .shape_properties
            .as_ref()
            .and_then(|sp| sp.line.as_ref())
            .and_then(|l| l.fill.as_ref())
            .and_then(|f| match f {
                crate::ast::Fill::Solid(solid) => Some(solid),
                _ => None,
            }),
        &context.options.theme_colors,
    );
    let points =
        line_series_points(series, context.layout, context.value_axis, context.cat_width);

    if points.len() >= 2 {
        svg.polyline(&points, &color.to_css(), 2.0);
    }
    if line_chart.marker {
        for (x, y) in &points {
            svg.circle(*x, *y, 4.0, &color.to_css());
        }
    }
    if context.options.show_data_labels {
        render_line_data_labels(svg, line_chart, series, &points, context.options);
    }
}

fn line_series_points(
    series: &crate::ast::Series,
    layout: &ChartLayout,
    value_axis: &crate::layout::AxisLayout,
    cat_width: f64,
) -> Vec<(f64, f64)> {
    series
        .values()
        .map(|vals| {
            vals.pts
                .iter()
                .enumerate()
                .map(|(i, pt)| {
                    let x =
                        (usize_to_f64(i) + 0.5).mul_add(cat_width, layout.plot_area.x);
                    let y = value_axis.value_to_position(pt.v);
                    (x, y)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn render_line_data_labels(
    svg: &mut SvgBuilder,
    line_chart: &crate::ast::LineChart,
    series: &crate::ast::Series,
    points: &[(f64, f64)],
    options: &RenderOptions,
) {
    let Some(data_labels) = line_chart.data_labels.as_ref() else {
        return;
    };
    let label_color = extract_label_color(Some(data_labels));
    let label_size = extract_label_font_size(Some(data_labels), options.font_size * 0.9);
    if let Some(vals) = series.values() {
        for (idx, ((x, y), pt)) in points.iter().zip(vals.pts.iter()).enumerate() {
            let Some(text) = label_text_for_point(data_labels, series, idx, pt.v, None)
            else {
                continue;
            };
            svg.text(
                *x,
                *y - 8.0,
                &text,
                &options.font_family,
                label_size,
                &label_color,
                "middle",
            );
        }
    }
}

/// Render a chart type.
fn render_chart_kind(
    svg: &mut SvgBuilder,
    chart: &ChartKind,
    layout: &ChartLayout,
    options: &RenderOptions,
) {
    match chart {
        ChartKind::Bar(bar_chart) => render_bar_chart(svg, bar_chart, layout, options),
        ChartKind::Line(line_chart) => {
            render_line_chart(svg, line_chart, layout, options);
        }
        ChartKind::Pie(pie_chart) => render_pie_chart(svg, pie_chart, layout, options),
        _ => {
            // TODO: Implement other chart types
        }
    }
}

/// Render a pie chart as SVG slices.
fn render_pie_chart(
    svg: &mut SvgBuilder,
    pie: &crate::ast::PieChart,
    layout: &ChartLayout,
    options: &RenderOptions,
) {
    let plot = &layout.plot_area;
    let cx = plot.x + plot.width / 2.0;
    let cy = plot.y + plot.height / 2.0;
    let radius = plot.width.min(plot.height) / 2.0 * 0.80;

    let Some(series) = pie.series.first() else {
        return;
    };

    let values: Vec<f64> = series
        .values()
        .map(|v| v.pts.iter().map(|p| p.v).collect())
        .unwrap_or_default();

    let total: f64 = values.iter().sum();
    if total <= 0.0 {
        return;
    }

    let start_offset = f64::from(pie.first_slice_angle);
    let mut current_angle = start_offset;

    for (i, &value) in values.iter().enumerate() {
        let sweep = value / total * 360.0;

        // Resolve color: check DataPoint fill, then fall back to accent cycling
        let color = {
            let dp_fill = series
                .data_points
                .iter()
                .find(|d| d.idx == usize_to_u32(i))
                .and_then(|d| d.shape_properties.as_ref())
                .and_then(|sp| sp.fill.as_ref())
                .and_then(|f| match f {
                    crate::ast::Fill::Solid(solid) => Some(solid),
                    _ => None,
                });
            resolve_series_color(i, dp_fill, &options.theme_colors)
        };

        svg.pie_slice(cx, cy, radius, current_angle, sweep, &color.to_css());

        if options.show_data_labels {
            render_pie_data_label(
                svg,
                pie.data_labels.as_ref(),
                series,
                i,
                value,
                total,
                cx,
                cy,
                radius,
                current_angle,
                sweep,
                options,
            );
        }

        current_angle += sweep;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pie_data_label(
    svg: &mut SvgBuilder,
    data_labels: Option<&DataLabels>,
    series: &crate::ast::Series,
    point_index: usize,
    value: f64,
    total: f64,
    cx: f64,
    cy: f64,
    radius: f64,
    start_angle: f64,
    sweep: f64,
    options: &RenderOptions,
) {
    let Some(data_labels) = data_labels else {
        return;
    };
    if sweep < 12.0 {
        return;
    }

    let Some(text) =
        label_text_for_point(data_labels, series, point_index, value, Some(total))
    else {
        return;
    };

    let mid_angle = start_angle + sweep / 2.0;
    let mid_radians = (mid_angle - 90.0).to_radians();
    let label_radius = match data_labels.position {
        crate::ast::DataLabelPosition::OutsideEnd => radius * 1.08,
        crate::ast::DataLabelPosition::Center => radius * 0.54,
        crate::ast::DataLabelPosition::BestFit
        | crate::ast::DataLabelPosition::InsideEnd => radius * 0.64,
        _ => radius * 0.64,
    };
    let label_x = label_radius.mul_add(libm::cos(mid_radians), cx);
    let label_size = extract_label_font_size(Some(data_labels), options.font_size * 0.82);
    let label_y = options
        .font_size
        .mul_add(0.35, label_radius.mul_add(libm::sin(mid_radians), cy));
    let label_color = extract_label_color(Some(data_labels));
    let anchor =
        if matches!(data_labels.position, crate::ast::DataLabelPosition::OutsideEnd) {
            if label_x >= cx { "start" } else { "end" }
        } else {
            "middle"
        };

    svg.text(
        label_x,
        label_y,
        &text,
        &options.font_family,
        label_size,
        &label_color,
        anchor,
    );
}

/// Split a leading quoted literal off a number-format section, e.g.
/// `"-"#,##0.##` → (`-`, `#,##0.##`). Waterfall delta labels use this to
/// carry an explicit sign prefix.
fn split_leading_quoted_literal(code: &str) -> (&str, &str) {
    if let Some(rest) = code.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        return (&rest[..end], &rest[end + 1..]);
    }
    ("", code)
}

fn format_number_label(
    value: f64,
    number_format: Option<&crate::ast::DataLabelNumberFormat>,
) -> String {
    let (prefix, section) = number_format.map_or(("", ""), |number_format| {
        // Only the positive section matters for preview labels; waterfall
        // series values are magnitudes and never hit the other sections.
        let section = number_format.format_code.split(';').next().unwrap_or("");
        split_leading_quoted_literal(section)
    });

    if section.contains('%') {
        let decimals = section
            .split_once('.')
            .and_then(|(_, rest)| rest.split_once('%').map(|(digits, _)| digits.len()))
            .unwrap_or(0);
        let scaled = value * 100.0;
        return format!("{prefix}{scaled:.decimals$}%");
    }

    let digits = if (value.fract()).abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    format!("{prefix}{digits}")
}

fn format_percent_label(
    value: f64,
    number_format: Option<&crate::ast::DataLabelNumberFormat>,
) -> String {
    if let Some(number_format) = number_format {
        let decimals = number_format
            .format_code
            .split_once('.')
            .and_then(|(_, rest)| rest.split_once('%').map(|(digits, _)| digits.len()))
            .unwrap_or_else(|| usize::from(number_format.format_code.contains('.')));
        return format!("{value:.decimals$}%");
    }

    if (value.fract()).abs() < 0.05 {
        format!("{value:.0}%")
    } else {
        format!("{value:.1}%")
    }
}

/// Format a tick value for display.
/// For percentStacked charts, formats as percentage (e.g., "20%").
fn format_tick_value(tick: f64, is_percent_stacked: bool) -> String {
    if is_percent_stacked {
        // Values are already 0-100 for percentStacked, just append %
        format!("{tick:.0}%")
    } else {
        format!("{tick:.0}")
    }
}

/// Check if category labels would overlap when rendered horizontally.
/// Returns true if labels should be rotated to prevent overlap.
fn labels_would_overlap(labels: &[String], plot_width: f64, font_size: f64) -> bool {
    if labels.is_empty() {
        return false;
    }
    let cat_width = plot_width / usize_to_f64(labels.len());
    // Approximate character width as 60% of font size (typical for proportional fonts)
    let max_label_width = labels
        .iter()
        .map(|label| usize_to_f64(label.len()) * font_size * 0.6)
        .fold(0.0_f64, f64::max);
    // Labels overlap if the widest label exceeds 90% of available space
    max_label_width > cat_width * 0.9
}

/// Whether the category-axis tick labels are drawn at all.
///
/// `<c:tickLblPos val="none"/>` hides them. The renderer always places the
/// category labels at the plot-area edge — the bottom for vertical charts, the
/// left for horizontal bars — which is exactly the `low` placement and matches
/// `nextTo` whenever the value axis crosses at that edge (all-positive data).
/// `high` (labels at the opposite edge) is approximated by the same placement:
/// the layout reserves label space only at the low edge, so moving the labels
/// would collide with the title and data-label bands.
fn category_tick_labels_visible(chart: &ChartSpace) -> bool {
    chart
        .chart
        .plot_area
        .axes
        .iter()
        .find_map(|axis| match axis {
            Axis::Category(cat_ax) if !cat_ax.delete => Some(cat_ax.tick_lbl_pos),
            _ => None,
        })
        .is_none_or(|pos| pos != TickLabelPosition::None)
}

/// Render axes.
#[allow(clippy::too_many_lines)]
fn render_axes(
    svg: &mut SvgBuilder,
    layout: &ChartLayout,
    options: &RenderOptions,
    category_labels: &[String],
    show_category_labels: bool,
    is_horizontal_bar: bool,
    is_percent_stacked: bool,
) {
    use crate::ast::AxisPosition;
    let plot = &layout.plot_area;

    // For horizontal bar charts, swap axis positions:
    // - Category axis on left (vertical)
    // - Value axis at bottom (horizontal)
    if is_horizontal_bar {
        render_horizontal_bar_axes(
            svg,
            layout,
            options,
            category_labels,
            show_category_labels,
            is_percent_stacked,
        );
        return;
    }

    for axis in &layout.axes {
        if axis.is_category_axis {
            // Draw horizontal axis line at bottom
            svg.line(plot.x, plot.bottom(), plot.right(), plot.bottom(), "#000000", 1.0);

            // Draw category labels
            if show_category_labels && !category_labels.is_empty() {
                let cat_count = category_labels.len();
                let cat_width = plot.width / usize_to_f64(cat_count);
                let should_rotate =
                    labels_would_overlap(category_labels, plot.width, options.font_size);

                for (i, label) in category_labels.iter().enumerate() {
                    let x = (usize_to_f64(i) + 0.5).mul_add(cat_width, plot.x);

                    if should_rotate {
                        // Rotate labels 45 degrees for better fit
                        let y = options.font_size.mul_add(0.7, plot.bottom());
                        svg.rotated_text(
                            x,
                            y,
                            label,
                            &options.font_family,
                            options.font_size,
                            "#000000",
                            "end",
                            -45.0,
                        );
                    } else {
                        let y = plot.bottom() + options.font_size + 5.0;
                        svg.text(
                            x,
                            y,
                            label,
                            &options.font_family,
                            options.font_size,
                            "#000000",
                            "middle",
                        );
                    }
                }
            }
        } else {
            // Check axis position to determine where to draw
            if axis.position == AxisPosition::Right {
                // Draw vertical axis line at right
                svg.line(
                    plot.right(),
                    plot.y,
                    plot.right(),
                    plot.bottom(),
                    "#000000",
                    1.0,
                );

                // Draw tick labels on right side
                for tick in axis.major_ticks() {
                    let y = axis.value_to_position(tick);
                    svg.text(
                        plot.right() + 5.0,
                        y + options.font_size / 3.0,
                        &format_tick_value(tick, is_percent_stacked),
                        &options.font_family,
                        options.font_size,
                        "#000000",
                        "start",
                    );
                }
            } else {
                // Draw vertical axis line at left (default)
                svg.line(plot.x, plot.y, plot.x, plot.bottom(), "#000000", 1.0);

                // Draw tick labels on left side
                for tick in axis.major_ticks() {
                    let y = axis.value_to_position(tick);
                    svg.text(
                        plot.x - 5.0,
                        y + options.font_size / 3.0,
                        &format_tick_value(tick, is_percent_stacked),
                        &options.font_family,
                        options.font_size,
                        "#000000",
                        "end",
                    );
                }
            }
        }
    }

    // Render X-axis title (below category labels)
    if let Some(ref title) = options.x_axis_title {
        let x = plot.x + plot.width / 2.0;
        let y = options.font_size.mul_add(2.5, plot.bottom()) + 10.0;
        svg.text(
            x,
            y,
            title,
            &options.font_family,
            options.font_size,
            "#000000",
            "middle",
        );
    }

    // Render Y-axis title (rotated, to the left of tick labels)
    if let Some(ref title) = options.y_axis_title {
        let x = options.font_size.mul_add(-3.5, plot.x);
        let y = plot.y + plot.height / 2.0;
        svg.rotated_text(
            x,
            y,
            title,
            &options.font_family,
            options.font_size,
            "#000000",
            "middle",
            -90.0,
        );
    }
}

/// Render axes for horizontal bar charts.
/// Category axis is on the left (vertical), value axis is at bottom (horizontal).
fn render_horizontal_bar_axes(
    svg: &mut SvgBuilder,
    layout: &ChartLayout,
    options: &RenderOptions,
    category_labels: &[String],
    show_category_labels: bool,
    is_percent_stacked: bool,
) {
    let plot = &layout.plot_area;

    // Find value axis for tick calculation
    let value_axis = layout.axes.iter().find(|a| !a.is_category_axis);

    // Draw vertical category axis line on the left
    svg.line(plot.x, plot.y, plot.x, plot.bottom(), "#000000", 1.0);

    // Draw category labels on the left (vertical axis)
    if show_category_labels && !category_labels.is_empty() {
        let cat_count = category_labels.len();
        let cat_height = plot.height / usize_to_f64(cat_count);
        for (i, label) in category_labels.iter().enumerate() {
            let x = plot.x - 5.0;
            let y = (usize_to_f64(i) + 0.5).mul_add(cat_height, plot.y)
                + options.font_size / 3.0;
            svg.text(
                x,
                y,
                label,
                &options.font_family,
                options.font_size,
                "#000000",
                "end",
            );
        }
    }

    // Draw horizontal value axis line at the bottom
    svg.line(plot.x, plot.bottom(), plot.right(), plot.bottom(), "#000000", 1.0);

    // Draw value tick labels at bottom (horizontal axis)
    if let Some(axis) = value_axis {
        for tick in axis.major_ticks() {
            // Map tick value to X position
            let range = axis.max - axis.min;
            let normalized = if range > 0.0 { (tick - axis.min) / range } else { 0.5 };
            let x = plot.x + normalized * plot.width;
            let y = plot.bottom() + options.font_size + 5.0;
            svg.text(
                x,
                y,
                &format_tick_value(tick, is_percent_stacked),
                &options.font_family,
                options.font_size,
                "#000000",
                "middle",
            );
        }
    }

    // For horizontal bars, X-axis title goes below value axis (bottom)
    // and Y-axis title goes to the left of category labels (needs more space)
    if let Some(ref title) = options.x_axis_title {
        let x = plot.x + plot.width / 2.0;
        let y = options.font_size.mul_add(2.5, plot.bottom()) + 10.0;
        svg.text(
            x,
            y,
            title,
            &options.font_family,
            options.font_size,
            "#000000",
            "middle",
        );
    }

    if let Some(ref title) = options.y_axis_title {
        // For horizontal bars, position Y-axis title at the left edge of the chart
        // This places it in the margin before the category labels
        let x = options.font_size;
        let y = plot.y + plot.height / 2.0;
        svg.rotated_text(
            x,
            y,
            title,
            &options.font_family,
            options.font_size,
            "#000000",
            "middle",
            -90.0,
        );
    }
}

/// Legend entries flagged delete are hidden (e.g. the invisible base series
/// of waterfall/range-bar charts).
fn deleted_legend_entries(chart: &ChartSpace) -> std::collections::HashSet<u32> {
    chart
        .chart
        .legend
        .as_ref()
        .map(|legend| {
            legend
                .legend_entries
                .iter()
                .filter(|entry| entry.delete)
                .map(|entry| entry.idx)
                .collect()
        })
        .unwrap_or_default()
}

/// Render the legend.
fn render_legend(
    svg: &mut SvgBuilder,
    chart: &ChartSpace,
    legend_rect: &crate::layout::Rect,
    options: &RenderOptions,
) {
    use crate::ast::SeriesText;

    let deleted_entries = deleted_legend_entries(chart);

    // Collect series info (name, color) from all charts
    let mut legend_items: Vec<(String, crate::Color)> = Vec::new();

    for chart_kind in &chart.chart.plot_area.charts {
        // Pie charts: one legend entry per category (data point), not per series
        if let ChartKind::Pie(pie) = chart_kind {
            if let Some(series) = pie.series.first() {
                let categories = series.categories().map_or_else(Vec::new, |cat| {
                    cat.pts.iter().map(|p| p.v.clone()).collect()
                });
                let values = series.values().map_or(0, |v| v.pts.len());
                let count = categories.len().max(values);
                for i in 0..count {
                    let name = categories
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| format!("Slice {}", i + 1));
                    let dp_fill = series
                        .data_points
                        .iter()
                        .find(|d| d.idx == usize_to_u32(i))
                        .and_then(|d| d.shape_properties.as_ref())
                        .and_then(|sp| sp.fill.as_ref())
                        .and_then(|f| match f {
                            crate::ast::Fill::Solid(solid) => Some(solid),
                            _ => None,
                        });
                    let color = resolve_series_color(i, dp_fill, &options.theme_colors);
                    legend_items.push((name, color));
                }
            }
            continue;
        }

        let series = match chart_kind {
            ChartKind::Bar(bar) => &bar.series,
            ChartKind::Line(line) => &line.series,
            ChartKind::Area(area) => &area.series,
            _ => continue,
        };

        for (idx, ser) in series.iter().enumerate() {
            if deleted_entries.contains(&usize_to_u32(idx)) {
                continue;
            }

            // Get series name
            let name = match &ser.tx {
                Some(SeriesText::Value(s)) => s.clone(),
                Some(SeriesText::Reference(r)) => r
                    .cache
                    .points
                    .first()
                    .map_or_else(|| format!("Series {}", idx + 1), |p| p.value.clone()),
                None => format!("Series {}", idx + 1),
            };

            // Get series color
            let color = resolve_series_color(
                idx,
                ser.shape_properties
                    .as_ref()
                    .and_then(|sp| sp.fill.as_ref())
                    .and_then(|f| match f {
                        crate::ast::Fill::Solid(solid) => Some(solid),
                        _ => None,
                    }),
                &options.theme_colors,
            );

            legend_items.push((name, color));
        }
    }

    if legend_items.is_empty() {
        return;
    }

    // Render legend items
    let item_height = options.font_size * 1.5;
    let marker_size = options.font_size * 0.8;
    let marker_text_gap = 5.0;

    for (i, (name, color)) in legend_items.iter().enumerate() {
        let y = (usize_to_f64(i) + 0.5).mul_add(item_height, legend_rect.y);

        // Draw color marker (small rectangle)
        svg.rect(
            legend_rect.x,
            y - marker_size / 2.0,
            marker_size,
            marker_size,
            &color.to_css(),
            None,
        );

        // Draw series name
        svg.text(
            legend_rect.x + marker_size + marker_text_gap,
            y + options.font_size / 3.0,
            name,
            &options.font_family,
            options.font_size * 0.9,
            "#000000",
            "start",
        );
    }
}

/// Simple SVG builder.
struct SvgBuilder {
    width: f64,
    height: f64,
    elements: Vec<String>,
}

impl SvgBuilder {
    const fn new(width: f64, height: f64) -> Self {
        Self { width, height, elements: Vec::new() }
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str, stroke: Option<&str>) {
        let stroke_attr = stroke
            .map(|s| format!(r#" stroke="{s}" stroke-width="1""#))
            .unwrap_or_default();
        self.elements.push(format!(
            r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="{fill}"{stroke_attr}/>"#
        ));
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, stroke: &str, width: f64) {
        self.elements.push(format!(
            r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="{stroke}" stroke-width="{width:.1}"/>"#
        ));
    }

    fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: &str) {
        self.elements.push(format!(
            r#"<circle cx="{cx:.2}" cy="{cy:.2}" r="{r:.1}" fill="{fill}"/>"#
        ));
    }

    /// Draw a pie slice as an SVG path arc.
    fn pie_slice(
        &mut self,
        cx: f64,
        cy: f64,
        r: f64,
        start_deg: f64,
        sweep_deg: f64,
        fill: &str,
    ) {
        if sweep_deg >= 359.99 {
            // Full circle — use a circle element instead of a degenerate arc
            self.circle(cx, cy, r, fill);
            return;
        }

        // Convert degrees to radians, offset -90 so 0° starts at top
        let start_rad = (start_deg - 90.0).to_radians();
        let end_rad = ((start_deg + sweep_deg) - 90.0).to_radians();

        let x1 = r.mul_add(libm::cos(start_rad), cx);
        let y1 = r.mul_add(libm::sin(start_rad), cy);
        let x2 = r.mul_add(libm::cos(end_rad), cx);
        let y2 = r.mul_add(libm::sin(end_rad), cy);

        let large_arc = i32::from(sweep_deg > 180.0);

        self.elements.push(format!(
            r#"<path d="M {cx:.2} {cy:.2} L {x1:.2} {y1:.2} A {r:.2} {r:.2} 0 {large_arc} 1 {x2:.2} {y2:.2} Z" fill="{fill}" stroke="white" stroke-width="1"/>"#
        ));
    }

    fn polyline(&mut self, points: &[(f64, f64)], stroke: &str, width: f64) {
        let points_str: String = points
            .iter()
            .map(|(x, y)| format!("{x:.2},{y:.2}"))
            .collect::<Vec<_>>()
            .join(" ");
        self.elements.push(format!(
            r#"<polyline points="{points_str}" fill="none" stroke="{stroke}" stroke-width="{width:.1}"/>"#
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        x: f64,
        y: f64,
        text: &str,
        font: &str,
        size: f64,
        fill: &str,
        anchor: &str,
    ) {
        self.elements.push(format!(
            r#"<text x="{:.2}" y="{:.2}" font-family="{}" font-size="{:.1}" fill="{}" text-anchor="{}">{}</text>"#,
            x, y, font, size, fill, anchor, escape_xml(text)
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn rotated_text(
        &mut self,
        x: f64,
        y: f64,
        text: &str,
        font: &str,
        size: f64,
        fill: &str,
        anchor: &str,
        angle: f64,
    ) {
        self.elements.push(format!(
            r#"<text x="{:.2}" y="{:.2}" font-family="{}" font-size="{:.1}" fill="{}" text-anchor="{}" transform="rotate({:.0} {:.2} {:.2})">{}</text>"#,
            x, y, font, size, fill, anchor, angle, x, y, escape_xml(text)
        ));
    }

    fn finish(self) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}" overflow="visible">
{}
</svg>"#,
            self.width,
            self.height,
            self.width,
            self.height,
            self.elements.join("\n")
        )
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{
        Chart, ChartKind, ChartSpace, ColorSpec, DataLabels, Fill, NumericData,
        NumericLiteral, NumericPoint, ParagraphProperties, PieChart, PlotArea,
        RunProperties, Series, SolidFillDef, StringLiteral, StringPoint, TextParagraph,
        TextProperties,
    };
    use crate::render::{ChartRenderer, RenderOptions};

    fn sample_pie_categories() -> crate::ast::AxisData {
        crate::ast::AxisData::StringLit(StringLiteral {
            pt_count: 3,
            points: vec![
                StringPoint { idx: 0, value: "Alpha".to_string() },
                StringPoint { idx: 1, value: "Beta".to_string() },
                StringPoint { idx: 2, value: "Gamma".to_string() },
            ],
        })
    }

    fn sample_pie_values() -> NumericData {
        NumericData::Literal(NumericLiteral {
            format_code: Some("General".to_string()),
            pt_count: 3,
            points: vec![
                NumericPoint { idx: 0, value: 60.0, format_code: None },
                NumericPoint { idx: 1, value: 25.0, format_code: None },
                NumericPoint { idx: 2, value: 15.0, format_code: None },
            ],
        })
    }

    fn sample_pie_label_text_properties() -> TextProperties {
        TextProperties {
            paragraphs: vec![TextParagraph {
                properties: Some(ParagraphProperties {
                    def_rpr: Some(RunProperties {
                        solid_fill: Some(SolidFillDef {
                            color: ColorSpec::Srgb {
                                val: "112233".to_string(),
                                modifiers: vec![],
                            },
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn sample_pie_data_points() -> Vec<crate::ast::DataPoint> {
        [(0_u32, "3366CC"), (1_u32, "DC3912"), (2_u32, "FF9900")]
            .into_iter()
            .map(|(idx, color)| crate::ast::DataPoint {
                idx,
                shape_properties: Some(crate::ast::ShapeProperties {
                    fill: Some(Fill::Solid(SolidFillDef {
                        color: ColorSpec::Srgb {
                            val: color.to_string(),
                            modifiers: vec![],
                        },
                    })),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect()
    }

    fn sample_pie_chart_space() -> ChartSpace {
        ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Pie(PieChart {
                        vary_colors: true,
                        series: vec![Series {
                            cat: Some(sample_pie_categories()),
                            val: Some(sample_pie_values()),
                            data_points: sample_pie_data_points(),
                            ..Default::default()
                        }],
                        data_labels: Some(DataLabels {
                            show_cat_name: true,
                            show_percent: true,
                            text_properties: Some(sample_pie_label_text_properties()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn pie_chart_svg_renders_category_and_percent_labels() {
        let chart = sample_pie_chart_space();
        let svg = SvgRenderer::new()
            .render(&chart, &RenderOptions::with_size(320.0, 220.0))
            .expect("pie chart should render to SVG");

        assert!(svg.contains("Alpha 60%"), "expected Alpha label in SVG: {svg}");
        assert!(svg.contains("Beta 25%"), "expected Beta label in SVG: {svg}");
        assert!(svg.contains("Gamma 15%"), "expected Gamma label in SVG: {svg}");
    }

    #[test]
    fn pie_chart_svg_uses_data_label_text_color() {
        let chart = sample_pie_chart_space();
        let svg = SvgRenderer::new()
            .render(&chart, &RenderOptions::with_size(320.0, 220.0))
            .expect("pie chart should render to SVG");

        assert!(
            svg.contains("fill=\"#112233\""),
            "expected pie data label color in SVG: {svg}"
        );
    }

    // =========================================================================
    // Deleted data labels + category tick label position
    // =========================================================================

    fn sample_bar_categories() -> crate::ast::AxisData {
        crate::ast::AxisData::StringLit(StringLiteral {
            pt_count: 3,
            points: ["CatOne", "CatTwo", "CatThree"]
                .into_iter()
                .enumerate()
                .map(|(idx, value)| StringPoint {
                    idx: usize_to_u32(idx),
                    value: value.to_string(),
                })
                .collect(),
        })
    }

    fn sample_bar_values(values: [f64; 3]) -> NumericData {
        NumericData::Literal(NumericLiteral {
            format_code: Some("General".to_string()),
            pt_count: 3,
            points: values
                .into_iter()
                .enumerate()
                .map(|(idx, value)| NumericPoint {
                    idx: usize_to_u32(idx),
                    value,
                    format_code: None,
                })
                .collect(),
        })
    }

    fn deleted_label(idx: u32) -> crate::ast::DataLabel {
        crate::ast::DataLabel { idx, delete: Some(true), ..Default::default() }
    }

    /// A clustered column chart with chart-level value labels and one
    /// category axis; `data_label` overrides and `tick_lbl_pos` are injected
    /// by the tests.
    fn sample_bar_chart_space(
        deleted: Vec<crate::ast::DataLabel>,
        tick_lbl_pos: TickLabelPosition,
    ) -> ChartSpace {
        use crate::ast::{BarChart, CategoryAxis, ValueAxis};

        ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        series: vec![Series {
                            cat: Some(sample_bar_categories()),
                            val: Some(sample_bar_values([1111.0, 2222.0, 3333.0])),
                            ..Default::default()
                        }],
                        data_labels: Some(DataLabels {
                            show_val: true,
                            data_label: deleted,
                            ..Default::default()
                        }),
                        axis_ids: (1, 2),
                        ..Default::default()
                    })],
                    axes: vec![
                        crate::ast::Axis::Category(CategoryAxis {
                            id: 1,
                            cross_ax: 2,
                            tick_lbl_pos,
                            ..Default::default()
                        }),
                        crate::ast::Axis::Value(Box::new(ValueAxis {
                            id: 2,
                            cross_ax: 1,
                            ..Default::default()
                        })),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn render_sample_bar(chart: &ChartSpace) -> String {
        SvgRenderer::new()
            .render(chart, &RenderOptions::with_size(320.0, 220.0))
            .expect("bar chart should render to SVG")
    }

    #[test]
    fn bar_chart_svg_hides_deleted_data_labels() {
        let chart =
            sample_bar_chart_space(vec![deleted_label(1)], TickLabelPosition::NextTo);
        let svg = render_sample_bar(&chart);

        assert!(
            svg.contains(">1111<") && svg.contains(">3333<"),
            "labels for the remaining points should render: {svg}"
        );
        assert!(
            !svg.contains(">2222<"),
            "the deleted point's label should be absent from the preview: {svg}"
        );
    }

    #[test]
    fn bar_chart_svg_keeps_all_labels_without_delete_overrides() {
        let chart = sample_bar_chart_space(Vec::new(), TickLabelPosition::NextTo);
        let svg = render_sample_bar(&chart);

        for label in [">1111<", ">2222<", ">3333<"] {
            assert!(svg.contains(label), "expected {label} in SVG: {svg}");
        }
    }

    #[test]
    fn line_chart_svg_hides_deleted_data_labels() {
        use crate::ast::LineChart;

        let mut chart = sample_bar_chart_space(Vec::new(), TickLabelPosition::NextTo);
        chart.chart.plot_area.charts = vec![ChartKind::Line(LineChart {
            series: vec![Series {
                cat: Some(sample_bar_categories()),
                val: Some(sample_bar_values([1111.0, 2222.0, 3333.0])),
                ..Default::default()
            }],
            data_labels: Some(DataLabels {
                show_val: true,
                data_label: vec![deleted_label(0), deleted_label(2)],
                ..Default::default()
            }),
            axis_ids: (1, 2),
            ..Default::default()
        })];
        let svg = render_sample_bar(&chart);

        assert!(svg.contains(">2222<"), "the surviving line label should render: {svg}");
        assert!(
            !svg.contains(">1111<") && !svg.contains(">3333<"),
            "deleted line labels should be absent from the preview: {svg}"
        );
    }

    #[test]
    fn category_tick_label_pos_none_hides_category_labels() {
        let chart = sample_bar_chart_space(Vec::new(), TickLabelPosition::None);
        let svg = render_sample_bar(&chart);

        for label in ["CatOne", "CatTwo", "CatThree"] {
            assert!(
                !svg.contains(label),
                "tick-label-pos none should hide category label {label}: {svg}"
            );
        }
        assert!(
            svg.contains(">2222<"),
            "hiding category labels must not touch data labels: {svg}"
        );
    }

    #[test]
    fn category_tick_label_pos_low_and_high_keep_category_labels() {
        for pos in
            [TickLabelPosition::NextTo, TickLabelPosition::Low, TickLabelPosition::High]
        {
            let chart = sample_bar_chart_space(Vec::new(), pos);
            let svg = render_sample_bar(&chart);
            for label in ["CatOne", "CatTwo", "CatThree"] {
                assert!(
                    svg.contains(label),
                    "tick-label-pos {pos:?} should keep category label {label}: {svg}"
                );
            }
        }
    }
}
