//! Chart layout engine.
//!
//! This module implements `PowerPoint`'s chart layout algorithms:
//! - Axis scaling (auto-calculation of min, max, major/minor units)
//! - Bar positioning (gap width, overlap, clustering)
//! - Plot area sizing and positioning
//! - Legend and title layout

use crate::ast::{
    Axis, AxisCrosses, AxisPosition, BarChart, BarDirection, ChartKind, ChartSpace,
    Grouping, PlotArea,
};

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).expect("layout counts should fit in u32"))
}

/// Computed layout for rendering a chart.
#[derive(Debug, Clone, Default)]
pub struct ChartLayout {
    /// Total chart dimensions
    pub width: f64,
    /// Total chart height in chart units (points; see `LayoutOptions::height`).
    pub height: f64,

    /// Plot area bounds (where data is rendered)
    pub plot_area: Rect,

    /// Computed axis layouts
    pub axes: Vec<AxisLayout>,

    /// Legend layout (if present)
    pub legend: Option<Rect>,

    /// Title layout (if present)
    pub title: Option<Rect>,
}

/// Rectangle bounds.
///
/// All values are in chart coordinate units, the same unit as `LayoutOptions::width`
/// and `LayoutOptions::height` (points), with the origin at the chart's top-left
/// corner and `y` increasing downward.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    /// Left edge in chart units, measured from the chart's left edge.
    pub x: f64,
    /// Top edge in chart units, measured downward from the chart's top edge.
    pub y: f64,
    /// Width in chart units.
    pub width: f64,
    /// Height in chart units.
    pub height: f64,
}

impl Rect {
    /// Build a rectangle from its top-left corner and size.
    #[must_use]
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    /// Right edge (`x + width`).
    #[must_use]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    /// Bottom edge (`y + height`).
    #[must_use]
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

/// Computed axis layout with scaling information.
#[derive(Debug, Clone, Default)]
pub struct AxisLayout {
    /// Axis ID
    pub id: u32,

    /// Whether this is a category (horizontal) or value (vertical) axis
    pub is_category_axis: bool,

    /// Computed minimum value
    pub min: f64,

    /// Computed maximum value
    pub max: f64,

    /// Major unit (interval between major gridlines/ticks)
    pub major_unit: f64,

    /// Minor unit
    pub minor_unit: f64,

    /// Position of axis line (as value on crossing axis)
    pub cross_at: f64,

    /// Axis bounds in pixels
    pub bounds: Rect,

    /// Whether axis is reversed
    pub reversed: bool,

    /// Axis position (left, right, top, bottom)
    pub position: AxisPosition,
}

impl AxisLayout {
    /// Map a data value to a position within the axis bounds.
    /// For value axes, this maps to Y position (vertical).
    #[must_use]
    pub fn value_to_position(&self, value: f64) -> f64 {
        // Guard against invalid values (NaN, Infinity)
        if !value.is_finite() {
            return if self.is_category_axis {
                self.bounds.x + self.bounds.width / 2.0
            } else {
                self.bounds.y + self.bounds.height / 2.0
            };
        }

        let range = self.max - self.min;
        if range <= 0.0 || !range.is_finite() {
            return if self.is_category_axis {
                self.bounds.x + self.bounds.width / 2.0
            } else {
                self.bounds.y + self.bounds.height / 2.0
            };
        }

        let normalized = (value - self.min) / range;
        let normalized = if self.reversed { 1.0 - normalized } else { normalized };

        if self.is_category_axis {
            // For category axis, value is usually index
            self.bounds.x + normalized * self.bounds.width
        } else {
            // For value axis (vertical), y increases downward but values increase upward
            (1.0 - normalized).mul_add(self.bounds.height, self.bounds.y)
        }
    }

    /// Map a data value to an X position (for horizontal bar charts).
    /// Values increase left to right.
    #[must_use]
    pub fn value_to_horizontal_position(&self, value: f64, plot_area: &Rect) -> f64 {
        // Guard against invalid values
        if !value.is_finite() {
            return plot_area.x + plot_area.width / 2.0;
        }

        let range = self.max - self.min;
        if range <= 0.0 || !range.is_finite() {
            return plot_area.x + plot_area.width / 2.0;
        }

        let normalized = (value - self.min) / range;
        let normalized = if self.reversed { 1.0 - normalized } else { normalized };

        // Map to X position: values increase left to right
        plot_area.x + normalized * plot_area.width
    }

    /// Get tick positions for major gridlines.
    #[must_use]
    pub fn major_ticks(&self) -> Vec<f64> {
        let mut ticks = Vec::new();
        let mut value = (self.min / self.major_unit).ceil() * self.major_unit;
        let epsilon = self.major_unit.abs() * f64::EPSILON * 16.0;
        loop {
            if value > self.max + epsilon {
                break;
            }
            ticks.push(value);
            value += self.major_unit;
        }
        ticks
    }
}

/// Layout options.
#[derive(Debug, Clone)]
pub struct LayoutOptions {
    /// Total chart width in points
    pub width: f64,
    /// Total chart height in points
    pub height: f64,
    /// Padding around chart edge
    pub padding: f64,
    /// Space reserved for axis labels
    pub axis_label_space: f64,
    /// Space reserved for legend
    pub legend_space: f64,
    /// Space reserved for title
    pub title_space: f64,
    /// Space reserved for data labels (above bars for vertical, right of bars for horizontal)
    pub data_label_space: f64,
    /// Space reserved for axis titles
    pub axis_title_space: f64,
    /// Whether X-axis has a title
    pub has_x_axis_title: bool,
    /// Whether Y-axis has a title
    pub has_y_axis_title: bool,
    /// Whether this is a horizontal bar chart (affects label positioning)
    pub is_horizontal_bar: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            width: 400.0,
            height: 300.0,
            padding: 10.0,
            axis_label_space: 40.0,
            legend_space: 60.0,
            title_space: 30.0,
            data_label_space: 15.0,
            axis_title_space: 20.0,
            has_x_axis_title: false,
            has_y_axis_title: false,
            is_horizontal_bar: false,
        }
    }
}

/// Compute layout for a chart.
#[must_use]
pub fn compute_layout(chart: &ChartSpace, options: &LayoutOptions) -> ChartLayout {
    let mut layout = ChartLayout {
        width: options.width,
        height: options.height,
        ..Default::default()
    };

    // Check if there's a secondary (right-positioned) value axis
    let has_right_axis = chart.chart.plot_area.axes.iter().any(|ax| {
        matches!(ax, Axis::Value(val_ax) if val_ax.position == AxisPosition::Right && !val_ax.delete)
    });

    // Calculate plot area bounds
    let y_axis_title_space =
        if options.has_y_axis_title { options.axis_title_space } else { 0.0 };
    let x_axis_title_space =
        if options.has_x_axis_title { options.axis_title_space } else { 0.0 };

    // Check if this is a pie-only chart (no axes needed)
    let is_pie_chart = chart
        .chart
        .plot_area
        .charts
        .iter()
        .all(|c| matches!(c, ChartKind::Pie(_)));

    let left = if is_pie_chart {
        options.padding
    } else {
        options.padding + options.axis_label_space + y_axis_title_space
    };

    // For vertical bars, add data_label_space to top margin
    // For horizontal bars, add it to right margin instead
    let top_label_space = if options.is_horizontal_bar || is_pie_chart {
        0.0
    } else {
        options.data_label_space
    };

    let top = options.padding
        + if chart.chart.title.is_some() { options.title_space } else { 0.0 }
        + top_label_space;

    let needs_legend = options.legend_space > 0.0 && chart.chart.legend.is_some();

    // For horizontal bars, add data_label_space to right margin
    let right_label_space =
        if options.is_horizontal_bar { options.data_label_space } else { 0.0 };

    let right_margin = if needs_legend {
        options.legend_space + right_label_space
    } else if has_right_axis {
        options.axis_label_space + right_label_space
    } else {
        right_label_space
    };
    let right = options.width - options.padding - right_margin;
    let bottom = if is_pie_chart {
        options.height - options.padding
    } else {
        options.height - options.padding - options.axis_label_space - x_axis_title_space
    };

    layout.plot_area = Rect::new(left, top, right - left, bottom - top);

    // Layout title
    if chart.chart.title.is_some() {
        layout.title = Some(Rect::new(
            options.padding,
            options.padding,
            2.0_f64.mul_add(-options.padding, options.width),
            options.title_space - 5.0,
        ));
    }

    // Layout legend
    if needs_legend {
        layout.legend =
            Some(Rect::new(right + 5.0, top, options.legend_space - 10.0, bottom - top));
    }

    // Compute axis layouts (skip for pie charts which have no axes)
    if !is_pie_chart {
        layout.axes = compute_axis_layouts(&chart.chart.plot_area, &layout.plot_area);
    }

    layout
}

/// Compute axis layouts from plot area definition.
#[allow(clippy::too_many_lines)]
fn compute_axis_layouts(plot_area: &PlotArea, bounds: &Rect) -> Vec<AxisLayout> {
    let mut layouts = Vec::new();

    // Find data ranges for each value axis by looking at which charts use which axes
    let axis_data_ranges = find_axis_data_ranges(plot_area);

    // If no axes are defined, create default category and value axes
    if plot_area.axes.is_empty() {
        let (data_min, data_max) = find_data_range(&plot_area.charts);
        // Create default value axis (vertical)
        let (nice_min, nice_max, major_unit) =
            compute_nice_bounds(data_min, data_max, None);
        layouts.push(AxisLayout {
            id: 1,
            is_category_axis: false,
            min: nice_min,
            max: nice_max,
            major_unit,
            minor_unit: major_unit / 5.0,
            cross_at: 0.0_f64.max(nice_min).min(nice_max),
            bounds: Rect::new(bounds.x, bounds.y, 0.0, bounds.height),
            reversed: false,
            position: AxisPosition::Left,
        });

        // Create default category axis (horizontal)
        layouts.push(AxisLayout {
            id: 2,
            is_category_axis: true,
            min: 0.0,
            max: 1.0,
            major_unit: 1.0,
            minor_unit: 1.0,
            cross_at: 0.0,
            bounds: Rect::new(bounds.x, bounds.bottom(), bounds.width, 0.0),
            reversed: false,
            position: AxisPosition::Bottom,
        });

        return layouts;
    }

    for axis in &plot_area.axes {
        let layout = match axis {
            Axis::Category(cat_ax) => {
                // Skip deleted axes
                if cat_ax.delete {
                    continue;
                }
                // Category axis spans the width
                AxisLayout {
                    id: cat_ax.id,
                    is_category_axis: true,
                    min: 0.0,
                    max: 1.0, // Will be set based on category count
                    major_unit: 1.0,
                    minor_unit: 1.0,
                    cross_at: 0.0,
                    bounds: Rect::new(bounds.x, bounds.bottom(), bounds.width, 0.0),
                    reversed: matches!(
                        cat_ax.scaling.orientation,
                        crate::ast::Orientation::MaxMin
                    ),
                    position: cat_ax.position,
                }
            }
            Axis::Value(val_ax) => {
                // Skip deleted axes
                if val_ax.delete {
                    continue;
                }

                // Get data range for this specific axis
                let (data_min, data_max) = axis_data_ranges
                    .get(&val_ax.id)
                    .copied()
                    .unwrap_or_else(|| find_data_range(&plot_area.charts));

                // Compute nice axis bounds, using explicit min/max from XML if provided
                let (nice_min, nice_max, major_unit) = compute_nice_bounds_with_explicit(
                    data_min,
                    data_max,
                    val_ax.scaling.min,
                    val_ax.scaling.max,
                    val_ax.major_unit,
                );

                // Set bounds based on axis position (left vs right)
                let axis_bounds = match val_ax.position {
                    AxisPosition::Right => {
                        Rect::new(bounds.right(), bounds.y, 0.0, bounds.height)
                    }
                    _ => Rect::new(bounds.x, bounds.y, 0.0, bounds.height),
                };

                AxisLayout {
                    id: val_ax.id,
                    is_category_axis: false,
                    min: nice_min,
                    max: nice_max,
                    major_unit,
                    minor_unit: major_unit / 5.0,
                    cross_at: match val_ax.crosses {
                        AxisCrosses::AutoZero => 0.0_f64.max(nice_min).min(nice_max),
                        AxisCrosses::Min => nice_min,
                        AxisCrosses::Max => nice_max,
                    },
                    bounds: axis_bounds,
                    reversed: matches!(
                        val_ax.scaling.orientation,
                        crate::ast::Orientation::MaxMin
                    ),
                    position: val_ax.position,
                }
            }
            Axis::Date(date_ax) => {
                if date_ax.delete {
                    continue;
                }
                AxisLayout {
                    id: date_ax.id,
                    is_category_axis: true,
                    min: 0.0,
                    max: 1.0,
                    major_unit: 1.0,
                    minor_unit: 1.0,
                    cross_at: 0.0,
                    bounds: Rect::new(bounds.x, bounds.bottom(), bounds.width, 0.0),
                    reversed: matches!(
                        date_ax.scaling.orientation,
                        crate::ast::Orientation::MaxMin
                    ),
                    position: date_ax.position,
                }
            }
            Axis::Series(ser_ax) => {
                if ser_ax.delete {
                    continue;
                }
                AxisLayout {
                    id: ser_ax.id,
                    is_category_axis: false,
                    min: 0.0,
                    max: 1.0,
                    major_unit: 1.0,
                    minor_unit: 1.0,
                    cross_at: 0.0,
                    bounds: *bounds,
                    reversed: matches!(
                        ser_ax.scaling.orientation,
                        crate::ast::Orientation::MaxMin
                    ),
                    position: ser_ax.position,
                }
            }
        };
        layouts.push(layout);
    }

    layouts
}

/// Find data ranges for each value axis by looking at which charts use which axes.
/// For stacked charts, computes the stacked totals per category.
struct AxisRangeInput<'a> {
    value_axis_id: u32,
    series: &'a [crate::ast::Series],
    grouping: Grouping,
}

fn axis_range_input(chart: &ChartKind) -> Option<AxisRangeInput<'_>> {
    match chart {
        ChartKind::Bar(bar) => Some(AxisRangeInput {
            value_axis_id: bar.axis_ids.1,
            series: &bar.series,
            grouping: bar.grouping,
        }),
        ChartKind::Line(line) => Some(AxisRangeInput {
            value_axis_id: line.axis_ids.1,
            series: &line.series,
            grouping: line.grouping,
        }),
        ChartKind::Area(area) => Some(AxisRangeInput {
            value_axis_id: area.axis_ids.1,
            series: &area.series,
            grouping: area.grouping,
        }),
        _ => None,
    }
}

fn axis_range_entry(
    ranges: &mut std::collections::HashMap<u32, (f64, f64)>,
    value_axis_id: u32,
) -> &mut (f64, f64) {
    ranges
        .entry(value_axis_id)
        .or_insert((f64::INFINITY, f64::NEG_INFINITY))
}

fn widen_axis_range(entry: &mut (f64, f64), min: f64, max: f64) {
    if min < entry.0 {
        entry.0 = min;
    }
    if max > entry.1 {
        entry.1 = max;
    }
}

fn has_negative_series_values(series: &[crate::ast::Series]) -> bool {
    series.iter().any(|ser| {
        ser.values()
            .is_some_and(|values| values.pts.iter().any(|pt| pt.v < 0.0))
    })
}

fn stacked_category_sums(series: &[crate::ast::Series], cat_idx: usize) -> (f64, f64) {
    let mut positive_sum = 0.0;
    let mut negative_sum = 0.0;

    for ser in series {
        if let Some(values) = ser.values()
            && let Some(pt) = values.pts.get(cat_idx)
        {
            if pt.v >= 0.0 {
                positive_sum += pt.v;
            } else {
                negative_sum += pt.v;
            }
        }
    }

    (negative_sum, positive_sum)
}

fn update_percent_stacked_axis_range(
    ranges: &mut std::collections::HashMap<u32, (f64, f64)>,
    value_axis_id: u32,
    series: &[crate::ast::Series],
) {
    let min = if has_negative_series_values(series) { -100.0 } else { 0.0 };
    widen_axis_range(axis_range_entry(ranges, value_axis_id), min, 100.0);
}

fn update_stacked_axis_range(
    ranges: &mut std::collections::HashMap<u32, (f64, f64)>,
    value_axis_id: u32,
    series: &[crate::ast::Series],
) {
    let cat_count = series
        .iter()
        .filter_map(crate::Series::values)
        .map(|values| values.pts.len())
        .max()
        .unwrap_or(0);

    for cat_idx in 0..cat_count {
        let (negative_sum, positive_sum) = stacked_category_sums(series, cat_idx);
        widen_axis_range(
            axis_range_entry(ranges, value_axis_id),
            negative_sum,
            positive_sum,
        );
    }
}

fn update_unstacked_axis_range(
    ranges: &mut std::collections::HashMap<u32, (f64, f64)>,
    value_axis_id: u32,
    series: &[crate::ast::Series],
) {
    for ser in series {
        if let Some(values) = ser.values() {
            for pt in &values.pts {
                widen_axis_range(axis_range_entry(ranges, value_axis_id), pt.v, pt.v);
            }
        }
    }
}

fn sanitize_axis_ranges(ranges: &mut std::collections::HashMap<u32, (f64, f64)>) {
    #[expect(clippy::iter_over_hash_type, reason = "order does not matter")]
    for range in ranges.values_mut() {
        if range.0 == f64::INFINITY || range.1 == f64::NEG_INFINITY || range.0 >= range.1
        {
            *range = (0.0, 100.0);
        }
    }
}

fn find_axis_data_ranges(
    plot_area: &PlotArea,
) -> std::collections::HashMap<u32, (f64, f64)> {
    use std::collections::HashMap;
    let mut ranges: HashMap<u32, (f64, f64)> = HashMap::new();

    for chart in &plot_area.charts {
        let Some(input) = axis_range_input(chart) else {
            continue;
        };

        match input.grouping {
            Grouping::PercentStacked => {
                update_percent_stacked_axis_range(
                    &mut ranges,
                    input.value_axis_id,
                    input.series,
                );
            }
            Grouping::Stacked => {
                update_stacked_axis_range(&mut ranges, input.value_axis_id, input.series);
            }
            _ => update_unstacked_axis_range(
                &mut ranges,
                input.value_axis_id,
                input.series,
            ),
        }
    }

    sanitize_axis_ranges(&mut ranges);

    ranges
}

/// Find the data range across all chart series.
fn find_data_range(charts: &[ChartKind]) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;

    for chart in charts {
        let series = match chart {
            ChartKind::Bar(bar) => &bar.series,
            ChartKind::Line(line) => &line.series,
            ChartKind::Area(area) => &area.series,
            _ => continue,
        };

        for ser in series {
            if let Some(values) = ser.values() {
                for pt in &values.pts {
                    if pt.v < min {
                        min = pt.v;
                    }
                    if pt.v > max {
                        max = pt.v;
                    }
                }
            }
        }
    }

    if min == f64::INFINITY { (0.0, 100.0) } else { (min, max) }
}

/// Compute "nice" axis bounds and major unit.
///
/// This implements `PowerPoint`'s algorithm for choosing round numbers
/// that make the axis easy to read.
///
/// When `explicit_min` or `explicit_max` are Some, those values are used directly.
/// When None, nice bounds are computed from data range.
#[must_use]
pub fn compute_nice_bounds_with_explicit(
    data_min: f64,
    data_max: f64,
    explicit_min: Option<f64>,
    explicit_max: Option<f64>,
    explicit_major_unit: Option<f64>,
) -> (f64, f64, f64) {
    // Defensive input hygiene: a non-finite bound or a non-positive/non-finite
    // major unit would make every tick loop downstream non-terminating
    // (`AxisLayout::major_ticks` and the SVG axis-label loops never advance
    // past `max`). Authored DSL values are rejected with a clean message
    // before reaching layout; values parsed from imported chart XML are not,
    // so degrade to auto bounds/ticks here instead of hanging.
    let explicit_min = explicit_min.filter(|value| value.is_finite());
    let explicit_max = explicit_max.filter(|value| value.is_finite());
    let explicit_major_unit =
        explicit_major_unit.filter(|unit| unit.is_finite() && *unit > 0.0);

    // Use explicit bounds if provided, otherwise use data bounds
    let use_min = explicit_min.unwrap_or(data_min);
    let use_max = explicit_max.unwrap_or(data_max);

    if !use_min.is_finite() || !use_max.is_finite() || use_min >= use_max {
        return (0.0, 100.0, 20.0);
    }

    let range = use_max - use_min;

    // Find the order of magnitude
    let raw_step = range / 5.0; // Aim for ~5 major divisions
    let magnitude = libm::pow(10.0, libm::log10(raw_step).floor());

    // Choose a nice step from 1, 2, 5, 10 multiples
    let normalized = raw_step / magnitude;
    let nice_step = if normalized <= 1.5 {
        magnitude
    } else if normalized <= 3.0 {
        2.0 * magnitude
    } else if normalized <= 7.0 {
        5.0 * magnitude
    } else {
        10.0 * magnitude
    };

    let major_unit = explicit_major_unit.unwrap_or(nice_step);

    // If explicit bounds provided, use them directly
    // Otherwise, round to nice values and optionally include 0
    let nice_min = if explicit_min.is_some() {
        use_min
    } else {
        let rounded = (use_min / major_unit).floor() * major_unit;
        // Include 0 if data is positive and close to 0
        if use_min >= 0.0 && rounded > 0.0 { 0.0 } else { rounded }
    };

    let nice_max = if explicit_max.is_some() {
        use_max
    } else {
        let rounded = (use_max / major_unit).ceil() * major_unit;
        // Include 0 if data is negative and close to 0
        if use_max <= 0.0 && rounded < 0.0 { 0.0 } else { rounded }
    };

    (nice_min, nice_max, major_unit)
}

/// Compute "nice" axis bounds and major unit (simple version for auto bounds).
#[must_use]
pub fn compute_nice_bounds(
    data_min: f64,
    data_max: f64,
    explicit_major_unit: Option<f64>,
) -> (f64, f64, f64) {
    compute_nice_bounds_with_explicit(data_min, data_max, None, None, explicit_major_unit)
}

/// Bar chart geometry calculations.
pub mod bar {
    use super::{AxisLayout, BarChart, BarDirection, Grouping, Rect};

    #[derive(Default)]
    struct StackedBases {
        positive: f64,
        negative: f64,
    }

    struct BarLayoutContext<'a> {
        plot_area: &'a Rect,
        value_axis: &'a AxisLayout,
        is_horizontal: bool,
        category_size: f64,
        bar_thickness: f64,
        overlap: f64,
        series_count: usize,
    }

    struct CategoryBarContext {
        cat_idx: usize,
        cat_center: f64,
        category_total: f64,
    }

    /// Computed bar positions for a bar chart.
    #[derive(Debug, Clone)]
    pub struct BarGeometry {
        /// Width of each bar
        pub bar_width: f64,
        /// Bars grouped by category, then by series
        pub bars: Vec<Vec<BarRect>>,
    }

    /// Position and size of a single bar.
    #[derive(Debug, Clone, Copy)]
    pub struct BarRect {
        /// Left edge in chart units, clamped to the plot area.
        pub x: f64,
        /// Top edge in chart units, clamped to the plot area.
        pub y: f64,
        /// Width in chart units; never negative, clipped at the plot area's right edge.
        pub width: f64,
        /// Height in chart units; never negative, clipped at the plot area's bottom edge.
        pub height: f64,
        /// The raw series value the bar represents; 0.0 for a missing point, never the percent-stacked share.
        pub value: f64,
        /// 0-based index into `BarChart::series`.
        pub series_index: usize,
        /// 0-based category index.
        pub category_index: usize,
    }

    /// Compute bar positions for a bar chart.
    #[must_use]
    pub fn compute_bars(
        bar_chart: &BarChart,
        plot_area: &Rect,
        value_axis: &AxisLayout,
        category_count: usize,
    ) -> BarGeometry {
        let series_count = bar_chart.series.len();
        if series_count == 0 || category_count == 0 {
            return BarGeometry { bar_width: 0.0, bars: vec![] };
        }

        // Check if this is a horizontal bar chart
        let is_horizontal = bar_chart.direction == BarDirection::Bar;

        let gap_width = f64::from(bar_chart.gap_width) / 100.0;
        let overlap = f64::from(bar_chart.overlap) / 100.0;
        let category_span =
            if is_horizontal { plot_area.height } else { plot_area.width };
        let category_size = category_span / super::usize_to_f64(category_count);
        let usable_size = category_size / (1.0 + gap_width);
        let bar_thickness = bar_thickness(bar_chart, usable_size, series_count, overlap);
        let context = BarLayoutContext {
            plot_area,
            value_axis,
            is_horizontal,
            category_size,
            bar_thickness,
            overlap,
            series_count,
        };
        let bars = (0..category_count)
            .map(|cat_idx| compute_category_bars(bar_chart, &context, cat_idx))
            .collect();

        BarGeometry { bar_width: bar_thickness, bars }
    }

    fn bar_thickness(
        bar_chart: &BarChart,
        usable_size: f64,
        series_count: usize,
        overlap: f64,
    ) -> f64 {
        match bar_chart.grouping {
            Grouping::Clustered => {
                let series_count = super::usize_to_f64(series_count);
                let effective_series =
                    (series_count - 1.0).mul_add(-overlap, series_count);
                usable_size / effective_series
            }
            Grouping::Stacked | Grouping::PercentStacked | Grouping::Standard => {
                usable_size
            }
        }
    }

    fn compute_category_bars(
        bar_chart: &BarChart,
        context: &BarLayoutContext<'_>,
        cat_idx: usize,
    ) -> Vec<BarRect> {
        let category = CategoryBarContext {
            cat_idx,
            cat_center: category_center(context, cat_idx),
            category_total: percent_category_total(bar_chart, cat_idx),
        };
        let mut bases = StackedBases::default();

        bar_chart
            .series
            .iter()
            .enumerate()
            .map(|(ser_idx, series)| {
                let value = series
                    .values()
                    .and_then(|values| values.pts.get(category.cat_idx).copied())
                    .map_or(0.0, |point| point.v);
                compute_bar_rect(
                    bar_chart, context, &mut bases, &category, ser_idx, value,
                )
            })
            .collect()
    }

    fn category_center(context: &BarLayoutContext<'_>, cat_idx: usize) -> f64 {
        let cat_idx = super::usize_to_f64(cat_idx);
        if context.is_horizontal {
            (cat_idx + 0.5).mul_add(context.category_size, context.plot_area.y)
        } else {
            (cat_idx + 0.5).mul_add(context.category_size, context.plot_area.x)
        }
    }

    fn percent_category_total(bar_chart: &BarChart, cat_idx: usize) -> f64 {
        if bar_chart.grouping == Grouping::PercentStacked {
            bar_chart
                .series
                .iter()
                .filter_map(crate::Series::values)
                .filter_map(|values| values.pts.get(cat_idx).copied())
                .map(|point| point.v.abs())
                .sum()
        } else {
            1.0
        }
    }

    fn compute_bar_rect(
        bar_chart: &BarChart,
        context: &BarLayoutContext<'_>,
        bases: &mut StackedBases,
        category: &CategoryBarContext,
        ser_idx: usize,
        value: f64,
    ) -> BarRect {
        let (bar_cat_pos, bar_val_start, bar_val_size) = compute_bar_geometry(
            bar_chart,
            context,
            bases,
            ser_idx,
            value,
            category.cat_center,
            category.category_total,
        );

        finalize_bar_rect(
            context,
            bar_cat_pos,
            bar_val_start,
            bar_val_size,
            value,
            ser_idx,
            category.cat_idx,
        )
    }

    fn compute_bar_geometry(
        bar_chart: &BarChart,
        context: &BarLayoutContext<'_>,
        bases: &mut StackedBases,
        ser_idx: usize,
        value: f64,
        cat_center: f64,
        category_total: f64,
    ) -> (f64, f64, f64) {
        match bar_chart.grouping {
            Grouping::Clustered => {
                clustered_bar_geometry(context, ser_idx, value, cat_center)
            }
            Grouping::Stacked => stacked_bar_geometry(context, bases, value, cat_center),
            Grouping::PercentStacked => {
                let percent = if category_total > 0.0 {
                    value / category_total * 100.0
                } else {
                    0.0
                };
                stacked_bar_geometry(context, bases, percent, cat_center)
            }
            Grouping::Standard => (
                cat_center - context.bar_thickness / 2.0,
                context.value_axis.value_to_position(value),
                0.0,
            ),
        }
    }

    fn clustered_bar_geometry(
        context: &BarLayoutContext<'_>,
        ser_idx: usize,
        value: f64,
        cat_center: f64,
    ) -> (f64, f64, f64) {
        let offset = (super::usize_to_f64(ser_idx)
            - (super::usize_to_f64(context.series_count) - 1.0) / 2.0)
            * context.bar_thickness
            * (1.0 - context.overlap);
        let cat_pos = cat_center - context.bar_thickness / 2.0 + offset;

        if context.is_horizontal {
            let (start, size) =
                horizontal_value_span(context.value_axis, context.plot_area, value);
            (cat_pos, start, size)
        } else {
            let (start, size) = vertical_value_span(context.value_axis, value);
            (cat_pos, start, size)
        }
    }

    fn stacked_bar_geometry(
        context: &BarLayoutContext<'_>,
        bases: &mut StackedBases,
        value: f64,
        cat_center: f64,
    ) -> (f64, f64, f64) {
        let cat_pos = cat_center - context.bar_thickness / 2.0;

        if context.is_horizontal {
            let (start, size) = stacked_horizontal_span(
                context.value_axis,
                context.plot_area,
                bases,
                value,
            );
            (cat_pos, start, size)
        } else {
            let (start, size) = stacked_vertical_span(context.value_axis, bases, value);
            (cat_pos, start, size)
        }
    }

    fn horizontal_value_span(
        value_axis: &AxisLayout,
        plot_area: &Rect,
        value: f64,
    ) -> (f64, f64) {
        let val_pos = value_axis.value_to_horizontal_position(value, plot_area);
        let val_zero = value_axis.value_to_horizontal_position(0.0, plot_area);
        if value >= 0.0 {
            (val_zero, val_pos - val_zero)
        } else {
            (val_pos, val_zero - val_pos)
        }
    }

    fn vertical_value_span(value_axis: &AxisLayout, value: f64) -> (f64, f64) {
        let val_pos = value_axis.value_to_position(value);
        let val_zero = value_axis.value_to_position(0.0);
        if value >= 0.0 {
            (val_pos, val_zero - val_pos)
        } else {
            (val_zero, val_pos - val_zero)
        }
    }

    fn stacked_horizontal_span(
        value_axis: &AxisLayout,
        plot_area: &Rect,
        bases: &mut StackedBases,
        value: f64,
    ) -> (f64, f64) {
        if value >= 0.0 {
            let x_base =
                value_axis.value_to_horizontal_position(bases.positive, plot_area);
            let x_top = value_axis
                .value_to_horizontal_position(bases.positive + value, plot_area);
            bases.positive += value;
            (x_base, x_top - x_base)
        } else {
            let x_base =
                value_axis.value_to_horizontal_position(bases.negative, plot_area);
            let x_bottom = value_axis
                .value_to_horizontal_position(bases.negative + value, plot_area);
            bases.negative += value;
            (x_bottom, x_base - x_bottom)
        }
    }

    fn stacked_vertical_span(
        value_axis: &AxisLayout,
        bases: &mut StackedBases,
        value: f64,
    ) -> (f64, f64) {
        if value >= 0.0 {
            let y_base = value_axis.value_to_position(bases.positive);
            let y_top = value_axis.value_to_position(bases.positive + value);
            bases.positive += value;
            (y_top, y_base - y_top)
        } else {
            let y_base = value_axis.value_to_position(bases.negative);
            let y_bottom = value_axis.value_to_position(bases.negative + value);
            bases.negative += value;
            (y_base, y_bottom - y_base)
        }
    }

    fn finalize_bar_rect(
        context: &BarLayoutContext<'_>,
        bar_cat_pos: f64,
        bar_val_start: f64,
        bar_val_size: f64,
        value: f64,
        ser_idx: usize,
        cat_idx: usize,
    ) -> BarRect {
        let (bar_x, bar_y, bar_w, bar_h) = if context.is_horizontal {
            (bar_val_start, bar_cat_pos, bar_val_size, context.bar_thickness)
        } else {
            (bar_cat_pos, bar_val_start, context.bar_thickness, bar_val_size)
        };

        let clamped_x = bar_x.max(context.plot_area.x);
        let clamped_y = bar_y.max(context.plot_area.y);
        let clamped_width =
            bar_w.abs().min(context.plot_area.right() - clamped_x).max(0.0);
        let clamped_height =
            bar_h.abs().min(context.plot_area.bottom() - clamped_y).max(0.0);

        BarRect {
            x: clamped_x,
            y: clamped_y,
            width: clamped_width,
            height: clamped_height,
            value,
            series_index: ser_idx,
            category_index: cat_idx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nice_bounds() {
        // Test typical data ranges
        let (min, max, unit) = compute_nice_bounds(0.0, 97.0, None);
        assert!(min.abs() < f64::EPSILON);
        assert!(max >= 97.0);
        assert!(unit > 0.0);

        // Test with negative values
        let (min, max, _unit) = compute_nice_bounds(-50.0, 150.0, None);
        assert!(min <= -50.0);
        assert!(max >= 150.0);
    }

    /// Degenerate explicit values (zero/negative/non-finite major unit,
    /// non-finite bounds) must degrade to finite auto bounds with a positive
    /// unit — the tick loops downstream never terminate otherwise.
    #[test]
    fn test_nice_bounds_sanitizes_degenerate_explicit_values() {
        for bad_unit in [0.0, -10.0, f64::NAN, f64::INFINITY] {
            let (min, max, unit) = compute_nice_bounds_with_explicit(
                450.0,
                512.0,
                None,
                None,
                Some(bad_unit),
            );
            assert!(
                unit.is_finite() && unit > 0.0,
                "major unit {bad_unit} should degrade to a positive auto unit, got {unit}"
            );
            assert!(min.is_finite() && max.is_finite() && min < max);
        }

        for bad_bound in [f64::NAN, f64::NEG_INFINITY] {
            let (min, max, unit) = compute_nice_bounds_with_explicit(
                450.0,
                512.0,
                Some(bad_bound),
                Some(520.0),
                Some(10.0),
            );
            assert!(
                min.is_finite() && max.is_finite() && min < max && unit > 0.0,
                "bound {bad_bound} should degrade to finite auto bounds, got ({min}, {max}, {unit})"
            );
        }

        // Non-finite data with no explicit bounds falls back gracefully too.
        let (min, max, unit) =
            compute_nice_bounds_with_explicit(f64::NAN, f64::NAN, None, None, None);
        assert!(min.is_finite() && max.is_finite() && min < max && unit > 0.0);
    }

    #[test]
    fn test_axis_value_to_position() {
        let axis = AxisLayout {
            min: 0.0,
            max: 100.0,
            bounds: Rect::new(0.0, 0.0, 100.0, 200.0),
            is_category_axis: false,
            ..Default::default()
        };

        // Value 0 should be at bottom (y = 200)
        assert!((axis.value_to_position(0.0) - 200.0).abs() < 0.01);
        // Value 100 should be at top (y = 0)
        assert!((axis.value_to_position(100.0) - 0.0).abs() < 0.01);
        // Value 50 should be in middle (y = 100)
        assert!((axis.value_to_position(50.0) - 100.0).abs() < 0.01);
    }

    #[test]
    fn test_value_to_position_defensive_nan_infinity() {
        let axis = AxisLayout {
            min: 0.0,
            max: 100.0,
            bounds: Rect::new(10.0, 20.0, 100.0, 200.0),
            is_category_axis: false,
            ..Default::default()
        };

        // NaN should return center position
        let nan_pos = axis.value_to_position(f64::NAN);
        assert!(nan_pos.is_finite());
        assert!((nan_pos - 120.0).abs() < 0.01); // y center = 20 + 200/2

        // Infinity should return center position
        let inf_pos = axis.value_to_position(f64::INFINITY);
        assert!(inf_pos.is_finite());
        assert!((inf_pos - 120.0).abs() < 0.01);

        // Negative infinity should return center position
        let neg_inf_pos = axis.value_to_position(f64::NEG_INFINITY);
        assert!(neg_inf_pos.is_finite());
        assert!((neg_inf_pos - 120.0).abs() < 0.01);
    }

    #[test]
    fn test_value_to_position_defensive_invalid_range() {
        // Test with invalid axis range (min >= max)
        let axis = AxisLayout {
            min: 100.0,
            max: 100.0, // Same as min - zero range
            bounds: Rect::new(10.0, 20.0, 100.0, 200.0),
            is_category_axis: false,
            ..Default::default()
        };

        let pos = axis.value_to_position(50.0);
        assert!(pos.is_finite());
        // Should return center position
        assert!((pos - 120.0).abs() < 0.01);
    }

    #[test]
    fn test_data_range_both_infinity() {
        use std::collections::HashMap;

        // Simulate the fix: both min and max as infinity should result in defaults
        let mut ranges: HashMap<u32, (f64, f64)> = HashMap::new();
        ranges.insert(1, (f64::INFINITY, f64::NEG_INFINITY)); // No data points

        // Apply the fix logic
        #[expect(clippy::iter_over_hash_type, reason = "order does not matter")]
        for range in ranges.values_mut() {
            if range.0 == f64::INFINITY
                || range.1 == f64::NEG_INFINITY
                || range.0 >= range.1
            {
                *range = (0.0, 100.0);
            }
        }

        let range = ranges.get(&1).expect("range should be present");
        assert!(range.0.abs() < f64::EPSILON);
        assert!((range.1 - 100.0).abs() < f64::EPSILON);
    }
}
