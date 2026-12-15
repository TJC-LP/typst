//! Typst renderer for `DrawingML` charts.

use super::{ChartRenderer, RenderOptions, get_max_category_count, resolve_series_color};
use crate::ast::{ChartKind, ChartSpace};
use crate::layout::{bar, compute_layout};
use std::fmt::Write as _;

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).expect("render indices should fit in u32"))
}

/// Renders charts to Typst markup.
#[derive(Debug, Clone, Default)]
pub struct TypstRenderer;

impl TypstRenderer {
    /// Create a new Typst renderer.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ChartRenderer for TypstRenderer {
    type Output = String;

    fn render(
        &self,
        chart: &ChartSpace,
        options: &RenderOptions,
    ) -> Result<Self::Output, String> {
        let layout = compute_layout(chart, &options.to_layout_options_for_chart(chart));
        let mut typst = String::new();

        // Start a box with the chart dimensions
        writeln!(
            &mut typst,
            "#box(width: {}pt, height: {}pt, {{",
            options.width, options.height
        )
        .expect("writing to a String should succeed");

        // Render chart content
        for chart_kind in &chart.chart.plot_area.charts {
            render_chart_kind(&mut typst, chart_kind, &layout, options);
        }

        typst.push_str("})\n");

        Ok(typst)
    }
}

/// Render a chart type to Typst markup.
#[allow(clippy::too_many_lines)]
fn render_chart_kind(
    typst: &mut String,
    chart: &ChartKind,
    layout: &crate::layout::ChartLayout,
    options: &RenderOptions,
) {
    match chart {
        ChartKind::Bar(bar_chart) => {
            // Find the value axis
            let value_axis = layout
                .axes
                .iter()
                .find(|a| !a.is_category_axis)
                .cloned()
                .unwrap_or_default();

            // Get category count (use max across all series to handle empty first series)
            let cat_count = get_max_category_count(&bar_chart.series);

            if cat_count == 0 {
                return;
            }

            let geometry =
                bar::compute_bars(bar_chart, &layout.plot_area, &value_axis, cat_count);

            // Render bars
            for cat_bars in &geometry.bars {
                for bar_rect in cat_bars {
                    let color = resolve_series_color(
                        bar_rect.series_index,
                        bar_chart
                            .series
                            .get(bar_rect.series_index)
                            .and_then(|s| s.shape_properties.as_ref())
                            .and_then(|sp| sp.fill.as_ref())
                            .and_then(|f| match f {
                                crate::ast::Fill::Solid(solid) => Some(solid),
                                _ => None,
                            }),
                        &options.theme_colors,
                    );

                    // Place a rect at the bar position
                    writeln!(
                        typst,
                        "  place(dx: {}pt, dy: {}pt, rect(width: {}pt, height: {}pt, fill: rgb(\"{}\")))",
                        bar_rect.x, bar_rect.y, bar_rect.width, bar_rect.height, color.to_css()
                    )
                    .expect("writing to a String should succeed");

                    // Data label
                    if options.show_data_labels && bar_rect.height > 0.0 {
                        let label_x = bar_rect.x + bar_rect.width / 2.0;
                        let label_y = bar_rect.y - 12.0;
                        writeln!(
                            typst,
                            "  place(dx: {}pt, dy: {}pt, text(size: 8pt)[{:.0}])",
                            label_x, label_y, bar_rect.value
                        )
                        .expect("writing to a String should succeed");
                    }
                }
            }

            // Render category labels
            if let Some(first_series) = bar_chart.series.first()
                && let Some(categories) = first_series.categories()
            {
                let cat_width = layout.plot_area.width / usize_to_f64(cat_count);
                for (i, pt) in categories.pts.iter().enumerate() {
                    let x =
                        (usize_to_f64(i) + 0.5).mul_add(cat_width, layout.plot_area.x);
                    let y = layout.plot_area.bottom() + 15.0;
                    writeln!(
                        typst,
                        "  place(dx: {}pt, dy: {}pt, text(size: 8pt)[{}])",
                        x, y, pt.v
                    )
                    .expect("writing to a String should succeed");
                }
            }
        }
        ChartKind::Line(line_chart) => {
            use crate::ast::AxisPosition;

            // Find the value axis by ID (second ID in axis_ids tuple)
            // For combo charts, line often uses the secondary (right) axis
            let value_axis = layout
                .axes
                .iter()
                .find(|a| a.id == line_chart.axis_ids.1 && !a.is_category_axis)
                .or_else(|| {
                    // Combo charts: line often uses secondary (right) axis
                    layout.axes.iter().find(|a| {
                        !a.is_category_axis && a.position == AxisPosition::Right
                    })
                })
                .or_else(|| layout.axes.iter().find(|a| !a.is_category_axis))
                .cloned()
                .unwrap_or_default();

            // Get category count (use max across all series to handle empty first series)
            let cat_count = get_max_category_count(&line_chart.series);

            if cat_count == 0 {
                return;
            }

            let cat_width = layout.plot_area.width / usize_to_f64(cat_count);

            for (ser_idx, series) in line_chart.series.iter().enumerate() {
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
                    &options.theme_colors,
                );

                // Collect points
                let points: Vec<(f64, f64)> = series
                    .values()
                    .map(|vals| {
                        vals.pts
                            .iter()
                            .enumerate()
                            .map(|(i, pt)| {
                                let x = (usize_to_f64(i) + 0.5)
                                    .mul_add(cat_width, layout.plot_area.x);
                                let y = value_axis.value_to_position(pt.v);
                                (x, y)
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                // Draw line segments
                for window in points.windows(2) {
                    let (x1, y1) = window[0];
                    let (x2, y2) = window[1];
                    writeln!(
                        typst,
                        "  place(line(start: ({}pt, {}pt), end: ({}pt, {}pt), stroke: rgb(\"{}\")))",
                        x1, y1, x2, y2, color.to_css()
                    )
                    .expect("writing to a String should succeed");
                }

                // Draw markers
                if line_chart.marker {
                    for (x, y) in &points {
                        writeln!(
                            typst,
                            "  place(dx: {}pt, dy: {}pt, circle(radius: 3pt, fill: rgb(\"{}\")))",
                            x - 3.0,
                            y - 3.0,
                            color.to_css()
                        )
                        .expect("writing to a String should succeed");
                    }
                }
            }
        }
        _ => {
            // Placeholder for unsupported chart types
            writeln!(
                typst,
                "  place(dx: {}pt, dy: {}pt, rect(width: {}pt, height: {}pt, fill: gray, stroke: black))",
                layout.plot_area.x, layout.plot_area.y, layout.plot_area.width, layout.plot_area.height
            )
            .expect("writing to a String should succeed");
            writeln!(
                typst,
                "  place(dx: {}pt, dy: {}pt, text[Unsupported chart type])",
                layout.plot_area.x + 10.0,
                layout.plot_area.y + 20.0
            )
            .expect("writing to a String should succeed");
        }
    }
}
