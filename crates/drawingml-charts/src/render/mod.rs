//! Chart renderers for various output formats.
//!
//! This module provides renderers that convert a parsed `ChartSpace` AST
//! into visual output formats like SVG or Typst markup.

mod svg;
mod typst;

pub use self::svg::SvgRenderer;
pub use self::typst::TypstRenderer;

use crate::ast::ChartSpace;
use crate::layout::LayoutOptions;
use crate::{Color, ThemeColors};

/// Common rendering options.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct RenderOptions {
    /// Chart width in points
    pub width: f64,
    /// Chart height in points
    pub height: f64,
    /// Theme colors for resolving scheme references
    pub theme_colors: ThemeColors,
    /// Background color (None for transparent)
    pub background: Option<Color>,
    /// Default font family
    pub font_family: String,
    /// Default font size in points
    pub font_size: f64,
    /// Whether to render gridlines
    pub show_gridlines: bool,
    /// Whether to render axis lines
    pub show_axes: bool,
    /// Whether to render data labels
    pub show_data_labels: bool,
    /// Whether to render legend
    pub show_legend: bool,
    /// X-axis (category axis) title
    pub x_axis_title: Option<String>,
    /// Y-axis (value axis) title
    pub y_axis_title: Option<String>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: 400.0,
            height: 300.0,
            theme_colors: ThemeColors::office_default(),
            background: None,
            font_family: "Arial".to_string(),
            font_size: 10.0,
            show_gridlines: true,
            show_axes: true,
            show_data_labels: true,
            show_legend: true,
            x_axis_title: None,
            y_axis_title: None,
        }
    }
}

impl RenderOptions {
    /// Create options with specified dimensions.
    #[must_use]
    pub fn with_size(width: f64, height: f64) -> Self {
        Self { width, height, ..Default::default() }
    }

    /// Set theme colors.
    #[must_use]
    pub const fn with_theme(mut self, theme: ThemeColors) -> Self {
        self.theme_colors = theme;
        self
    }

    /// Convert to layout options.
    #[must_use]
    pub fn to_layout_options(&self) -> LayoutOptions {
        LayoutOptions {
            width: self.width,
            height: self.height,
            has_x_axis_title: self.x_axis_title.is_some(),
            has_y_axis_title: self.y_axis_title.is_some(),
            ..Default::default()
        }
    }

    /// Convert to layout options, detecting horizontal bar charts.
    #[must_use]
    pub fn to_layout_options_for_chart(&self, chart: &ChartSpace) -> LayoutOptions {
        use crate::ast::{BarDirection, ChartKind};

        let is_horizontal_bar = chart.chart.plot_area.charts.iter().any(
            |c| matches!(c, ChartKind::Bar(bar) if bar.direction == BarDirection::Bar),
        );

        // Pie chart legends show category names which tend to be longer
        let is_pie = chart
            .chart
            .plot_area
            .charts
            .iter()
            .any(|c| matches!(c, ChartKind::Pie(_)));
        let legend_space = if self.show_legend && chart.chart.legend.is_some() {
            if is_pie { 120.0 } else { 60.0 }
        } else {
            0.0
        };

        LayoutOptions {
            width: self.width,
            height: self.height,
            has_x_axis_title: self.x_axis_title.is_some(),
            has_y_axis_title: self.y_axis_title.is_some(),
            is_horizontal_bar,
            legend_space,
            ..Default::default()
        }
    }
}

/// Trait for chart renderers.
pub trait ChartRenderer {
    /// The output type produced by this renderer.
    type Output;

    /// Render a chart to the output format.
    ///
    /// # Errors
    ///
    /// Returns an error if the renderer cannot produce its target output.
    fn render(
        &self,
        chart: &ChartSpace,
        options: &RenderOptions,
    ) -> Result<Self::Output, String>;
}

/// Get a series color, resolving scheme colors against the theme.
#[must_use]
pub fn resolve_series_color(
    series_index: usize,
    explicit_fill: Option<&crate::ast::SolidFillDef>,
    theme: &ThemeColors,
) -> Color {
    // Try explicit color first
    if let Some(fill) = explicit_fill {
        return resolve_color_spec(&fill.color, theme);
    }

    // Default series colors (cycle through accents)
    let accent_colors = [
        theme.accent1,
        theme.accent2,
        theme.accent3,
        theme.accent4,
        theme.accent5,
        theme.accent6,
    ];

    accent_colors[series_index % accent_colors.len()].unwrap_or(Color::rgb(128, 128, 128))
}

/// Resolve a color specification to an RGB color.
#[must_use]
pub fn resolve_color_spec(spec: &crate::ast::ColorSpec, theme: &ThemeColors) -> Color {
    let base = match spec {
        crate::ast::ColorSpec::Scheme { val, .. } => {
            theme.resolve(val).unwrap_or(Color::rgb(128, 128, 128))
        }
        crate::ast::ColorSpec::Srgb { val, .. } => {
            Color::from_hex(val).unwrap_or(Color::rgb(128, 128, 128))
        }
        crate::ast::ColorSpec::System { val, last_color } => {
            // Use last_color if available, otherwise try to resolve system color
            last_color
                .as_ref()
                .and_then(|c| Color::from_hex(c))
                .or_else(|| preset_color(val))
                .unwrap_or(Color::rgb(128, 128, 128))
        }
        crate::ast::ColorSpec::Preset { val } => {
            preset_color(val).unwrap_or(Color::rgb(128, 128, 128))
        }
    };

    // Apply color modifiers
    apply_color_modifiers(base, spec.modifiers())
}

/// Apply color modifiers to a base color.
///
/// Modifiers are applied in order. OOXML modifier values are in 1/1000ths of a percent
/// (i.e., `100_000` = 100%, `50_000` = 50%).
fn apply_color_modifiers(color: Color, modifiers: &[crate::ast::ColorModifier]) -> Color {
    use crate::ast::ColorModifier;
    const PERCENT_SCALE: f64 = 100_000.0;
    const HUE_SCALE: f64 = 60_000.0;

    if modifiers.is_empty() {
        return color;
    }

    let (mut h, mut s, mut l) = color.to_hsl();

    for modifier in modifiers {
        match modifier {
            ColorModifier::Tint(val) => {
                // Tint: lighten toward white. `val` is the retained fraction
                // of the base color: val=100_000 means no change, val=0 means
                // white. Checked against LibreOffice's rendering.
                let amount = f64::from(*val) / PERCENT_SCALE;
                l = (1.0 - l).mul_add(-amount, 1.0);
            }
            ColorModifier::Shade(val) => {
                // Shade: darken toward black. `val` is the retained fraction
                // of the base color: val=100_000 means no change, val=0 means
                // black (same retained-fraction reading as tint above, and as
                // pptx-parser-core's shade).
                let amount = f64::from(*val) / PERCENT_SCALE;
                l *= amount;
            }
            ColorModifier::LumMod(val) => {
                // Luminance modulation: multiply luminance
                l = l * f64::from(*val) / PERCENT_SCALE;
            }
            ColorModifier::LumOff(val) => {
                // Luminance offset: add to luminance
                l += f64::from(*val) / PERCENT_SCALE;
            }
            ColorModifier::SatMod(val) => {
                // Saturation modulation: multiply saturation
                s = s * f64::from(*val) / PERCENT_SCALE;
            }
            ColorModifier::SatOff(val) => {
                // Saturation offset: add to saturation
                s += f64::from(*val) / PERCENT_SCALE;
            }
            ColorModifier::HueMod(val) => {
                // Hue modulation: multiply hue
                h = h * f64::from(*val) / PERCENT_SCALE;
            }
            ColorModifier::HueOff(val) => {
                // Hue offset: add to hue (in 1/60_000ths of a degree)
                h += f64::from(*val) / HUE_SCALE;
            }
            ColorModifier::Alpha(_) => {
                // Alpha doesn't affect RGB output (SVG handles this separately)
            }
        }
    }

    // Clamp values to valid ranges
    h = h.rem_euclid(360.0);
    s = s.clamp(0.0, 1.0);
    l = l.clamp(0.0, 1.0);

    Color::from_hsl(h, s, l)
}

/// Look up a preset color by name.
fn preset_color(name: &str) -> Option<Color> {
    // Common preset colors from OOXML
    match name {
        "black" => Some(Color::rgb(0, 0, 0)),
        "white" => Some(Color::rgb(255, 255, 255)),
        "red" => Some(Color::rgb(255, 0, 0)),
        "green" => Some(Color::rgb(0, 128, 0)),
        "blue" => Some(Color::rgb(0, 0, 255)),
        "yellow" => Some(Color::rgb(255, 255, 0)),
        "cyan" => Some(Color::rgb(0, 255, 255)),
        "magenta" => Some(Color::rgb(255, 0, 255)),
        "gray" | "grey" => Some(Color::rgb(128, 128, 128)),
        "ltGray" | "ltGrey" => Some(Color::rgb(192, 192, 192)),
        "dkGray" | "dkGrey" => Some(Color::rgb(64, 64, 64)),
        _ => None,
    }
}

/// Get the maximum category count across all series.
///
/// This fixes an issue where using only the first series for category count
/// causes charts to not render when the first series has empty categories.
#[must_use]
pub fn get_max_category_count(series: &[crate::ast::Series]) -> usize {
    series
        .iter()
        .filter_map(crate::Series::categories)
        .map(|c| c.pts.len())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{
        AxisData, NumericCache, NumericData, NumericPoint, NumericReference, Series,
        StringCache, StringPoint, StringReference,
    };

    fn usize_to_u32(value: usize) -> u32 {
        u32::try_from(value).expect("test indices should fit in u32")
    }

    fn usize_to_f64(value: usize) -> f64 {
        f64::from(usize_to_u32(value))
    }

    fn make_series_with_categories(cat_count: usize) -> Series {
        Series {
            cat: Some(AxisData::StringRef(StringReference {
                formula: String::new(),
                cache: StringCache {
                    pt_count: usize_to_u32(cat_count),
                    points: (0..cat_count)
                        .map(|i| StringPoint {
                            idx: usize_to_u32(i),
                            value: format!("Cat{i}"),
                        })
                        .collect(),
                },
            })),
            val: Some(NumericData::Reference(NumericReference {
                formula: String::new(),
                cache: NumericCache {
                    format_code: None,
                    pt_count: usize_to_u32(cat_count),
                    points: (0..cat_count)
                        .map(|i| NumericPoint {
                            idx: usize_to_u32(i),
                            value: usize_to_f64(i) * 10.0,
                            format_code: None,
                        })
                        .collect(),
                },
            })),
            ..Default::default()
        }
    }

    fn make_series_no_categories() -> Series {
        Series {
            // Only values, no categories.
            val: Some(NumericData::Reference(NumericReference {
                formula: String::new(),
                cache: NumericCache {
                    format_code: None,
                    pt_count: 3,
                    points: vec![
                        NumericPoint { idx: 0, value: 10.0, format_code: None },
                        NumericPoint { idx: 1, value: 20.0, format_code: None },
                        NumericPoint { idx: 2, value: 30.0, format_code: None },
                    ],
                },
            })),
            ..Default::default()
        }
    }

    #[test]
    fn test_category_count_first_series_empty() {
        // First series has no categories, second series has 5 categories
        let series = vec![make_series_no_categories(), make_series_with_categories(5)];

        let count = get_max_category_count(&series);
        assert_eq!(count, 5, "Should use max from all series, not just first");
    }

    #[test]
    fn test_category_count_varying_series() {
        // Series with different category counts
        let series = vec![
            make_series_with_categories(3),
            make_series_with_categories(7),
            make_series_with_categories(5),
        ];

        let count = get_max_category_count(&series);
        assert_eq!(count, 7, "Should return maximum category count");
    }

    #[test]
    fn test_category_count_all_empty() {
        let series = vec![make_series_no_categories(), make_series_no_categories()];

        let count = get_max_category_count(&series);
        assert_eq!(count, 0, "Should return 0 when no series have categories");
    }

    #[test]
    fn test_category_count_empty_series_vec() {
        let series: Vec<Series> = vec![];
        let count = get_max_category_count(&series);
        assert_eq!(count, 0, "Should return 0 for empty series vec");
    }
}
