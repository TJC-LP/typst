//! # drawingml-charts
//!
//! A Rust library for parsing and rendering `DrawingML` charts with `PowerPoint`-exact fidelity.
//!
//! This crate provides:
//! - **AST types** matching the OOXML `DrawingML` chart specification
//! - **XML parser** for reading chart definitions from PPTX/XLSX files
//! - **Layout engine** implementing `PowerPoint`'s axis scaling and bar positioning algorithms
//! - **Renderers** for SVG, Typst, and other output formats
//!
//! ## Quick Start
//!
//! ```rust
//! use drawingml_charts::render::ChartRenderer;
//! use drawingml_charts::{RenderOptions, SvgRenderer, parse_chart_xml};
//!
//! # fn main() -> Result<(), String> {
//! // Chart XML as found in a PPTX `ppt/charts/chartN.xml` part.
//! let xml = br#"<?xml version="1.0"?>
//! <c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
//!               xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
//!   <c:chart><c:plotArea><c:barChart>
//!     <c:barDir val="col"/><c:grouping val="clustered"/>
//!     <c:ser><c:idx val="0"/><c:order val="0"/>
//!       <c:cat><c:strRef><c:strCache>
//!         <c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt>
//!       </c:strCache></c:strRef></c:cat>
//!       <c:val><c:numRef><c:numCache>
//!         <c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>25</c:v></c:pt>
//!       </c:numCache></c:numRef></c:val>
//!     </c:ser>
//!     <c:axId val="1"/><c:axId val="2"/>
//!   </c:barChart></c:plotArea></c:chart>
//! </c:chartSpace>"#;
//!
//! // Parse chart XML
//! let chart = parse_chart_xml(xml)?;
//!
//! // Render to SVG at 400 x 300 pt
//! let svg = SvgRenderer::new().render(&chart, &RenderOptions::with_size(400.0, 300.0))?;
//! assert!(svg.starts_with("<svg"));
//! # Ok(())
//! # }
//! ```
//!
//! ## Features
//!
//! - **Bar/Column charts**: Clustered, stacked, 100% stacked with gap width and overlap
//! - **Line charts**: With/without markers, smooth curves
//! - **Combo charts**: Bar + line with dual Y-axes
//! - **Pie/Doughnut charts**: With explosion and rotation
//! - **Axis formatting**: Auto-scale matching `PowerPoint`'s algorithm
//! - **Number formats**: Excel-style format codes (`"$"#,##0`, `0.0\x`)
//! - **Theme colors**: Scheme color resolution (accent1, dk1, etc.)
//!
//! ## Architecture
//!
//! This crate shares types with `pptx-parser-core` for consistency across the
//! `PowerPoint` crates. The `Rgb` type is re-exported from pptx-parser-core.
//!
//! ## Boundary with `drawingml-core`
//!
//! Two crates in this workspace parse and serialize the ECMA-376
//! chart subset, deliberately:
//!
//! - **`drawingml-charts` (this crate) owns authoring.** Its AST is a curated,
//!   renderer-friendly model: the chart DSL is lowered into it,
//!   [`serialize_chart_xml`] emits `ppt/charts/chartN.xml` for the charts it
//!   authored, the `layout` module reproduces `PowerPoint`'s axis auto-scaling
//!   and bar placement, and the `render` module (and the `plugin-charts` WASM
//!   plugin built on it) draw SVG and Typst previews.
//! - **`drawingml-core` owns import.** Its `Spec*` types mirror the schema
//!   element for element and carry unknown elements through as passthrough
//!   nodes, so a chart read from an existing `.pptx` round-trips without loss.
//!   The exact-chart passthrough path uses it; it does not draw.
//!
//! The two serializers answer different questions — "what XML expresses this
//! authored chart?" versus "what XML reproduces this imported chart?" — which
//! is why both exist. This crate does not depend on `drawingml-core`; the
//! exporter picks one payload type or the other per chart. Unifying them
//! behind a single AST is a post-1.0 item.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ast;
pub mod format;
pub mod layout;
pub mod parser;
pub mod render;
pub mod serializer;

// Re-export shared types from pptx-parser-core
pub use pptx_parser_core::{ColorScheme, Rgb};

// Re-export main types for convenience
pub use ast::{
    Axis, AxisPosition, BarChart, BarDirection, Chart, ChartKind, ChartSpace, DataLabels,
    Grouping, Legend, LineChart, PlotArea, Scaling, Series,
};
pub use parser::parse_chart_xml;
pub use render::{RenderOptions, SvgRenderer, TypstRenderer};
pub use serializer::serialize_chart_xml;

/// Theme colors for resolving scheme color references.
///
/// `PowerPoint` charts use scheme colors like "accent1", "dk1", "tx2" that
/// must be resolved against the document theme.
#[derive(Debug, Clone, Default)]
pub struct ThemeColors {
    /// Dark 1 (`a:dk1`); also answers `tx1`. `None` = slot unset, so `resolve` returns `None`.
    pub dk1: Option<Color>,
    /// Dark 2 (`a:dk2`); also answers `tx2`.
    pub dk2: Option<Color>,
    /// Light 1 (`a:lt1`); also answers `bg1`.
    pub lt1: Option<Color>,
    /// Light 2 (`a:lt2`); also answers `bg2`.
    pub lt2: Option<Color>,
    /// Accent 1 (`a:accent1`); default color of the first series.
    pub accent1: Option<Color>,
    /// Accent 2 (`a:accent2`); default color of the second series.
    pub accent2: Option<Color>,
    /// Accent 3 (`a:accent3`); default color of the third series.
    pub accent3: Option<Color>,
    /// Accent 4 (`a:accent4`); default color of the fourth series.
    pub accent4: Option<Color>,
    /// Accent 5 (`a:accent5`); default color of the fifth series.
    pub accent5: Option<Color>,
    /// Accent 6 (`a:accent6`); default color of the sixth series.
    pub accent6: Option<Color>,
    /// Hyperlink color (`a:hlink`).
    pub hlink: Option<Color>,
    /// Followed-hyperlink color (`a:folHlink`).
    pub fol_hlink: Option<Color>,
}

impl ThemeColors {
    /// Create theme colors with the standard Office theme's defaults.
    #[must_use]
    pub const fn office_default() -> Self {
        Self {
            dk1: Some(Color::rgb(0, 0, 0)),
            dk2: Some(Color::rgb(68, 84, 106)), // #44546A
            lt1: Some(Color::rgb(255, 255, 255)),
            lt2: Some(Color::rgb(231, 230, 230)), // #E7E6E6
            accent1: Some(Color::rgb(68, 114, 196)), // #4472C4
            accent2: Some(Color::rgb(237, 125, 49)),
            accent3: Some(Color::rgb(165, 165, 165)),
            accent4: Some(Color::rgb(255, 192, 0)),
            accent5: Some(Color::rgb(91, 155, 213)),
            accent6: Some(Color::rgb(112, 173, 71)),
            hlink: Some(Color::rgb(5, 99, 193)),
            fol_hlink: Some(Color::rgb(149, 79, 114)),
        }
    }

    /// Resolve a scheme color name to an RGB color.
    #[must_use]
    pub fn resolve(&self, scheme: &str) -> Option<Color> {
        match scheme {
            "dk1" | "tx1" => self.dk1,
            "dk2" | "tx2" => self.dk2,
            "lt1" | "bg1" => self.lt1,
            "lt2" | "bg2" => self.lt2,
            "accent1" => self.accent1,
            "accent2" => self.accent2,
            "accent3" => self.accent3,
            "accent4" => self.accent4,
            "accent5" => self.accent5,
            "accent6" => self.accent6,
            "hlink" => self.hlink,
            "folHlink" => self.fol_hlink,
            _ => None,
        }
    }
}

/// RGB color value.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize
)]
pub struct Color {
    /// Red channel, 0-255.
    pub r: u8,
    /// Green channel, 0-255.
    pub g: u8,
    /// Blue channel, 0-255.
    pub b: u8,
}

fn hue_to_rgb_component(lower: f64, upper: f64, mut offset: f64) -> f64 {
    if offset < 0.0 {
        offset += 1.0;
    }
    if offset > 1.0 {
        offset -= 1.0;
    }
    if offset < 1.0 / 6.0 {
        return ((upper - lower) * 6.0).mul_add(offset, lower);
    }
    if offset < 0.5 {
        return upper;
    }
    if offset < 2.0 / 3.0 {
        return ((upper - lower) * (2.0 / 3.0 - offset)).mul_add(6.0, lower);
    }

    lower
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
const fn rounded_color_channel(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

impl Color {
    /// Create a color from RGB components.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parse a hex color string (e.g., "FF0000" or "#FF0000").
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        pptx_parser_core::parse_hex_color(hex).map(|rgb| Self {
            r: rgb.0,
            g: rgb.1,
            b: rgb.2,
        })
    }

    /// Convert to hex string (without # prefix).
    #[must_use]
    pub fn to_hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Convert to CSS hex string (with # prefix).
    #[must_use]
    pub fn to_css(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Convert to HSL (hue in degrees 0-360, saturation and lightness 0.0-1.0).
    #[must_use]
    pub fn to_hsl(&self) -> (f64, f64, f64) {
        let red = f64::from(self.r) / 255.0;
        let green = f64::from(self.g) / 255.0;
        let blue = f64::from(self.b) / 255.0;

        let max_channel = red.max(green).max(blue);
        let min_channel = red.min(green).min(blue);
        let lightness = f64::midpoint(max_channel, min_channel);

        if (max_channel - min_channel).abs() < f64::EPSILON {
            return (0.0, 0.0, lightness);
        }

        let chroma = max_channel - min_channel;
        let saturation = if lightness > 0.5 {
            chroma / (2.0 - max_channel - min_channel)
        } else {
            chroma / (max_channel + min_channel)
        };

        let hue_sector = if (max_channel - red).abs() < f64::EPSILON {
            (green - blue) / chroma + if green < blue { 6.0 } else { 0.0 }
        } else if (max_channel - green).abs() < f64::EPSILON {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };

        (hue_sector * 60.0, saturation, lightness)
    }

    /// Create from HSL (hue in degrees 0-360, saturation and lightness 0.0-1.0).
    #[must_use]
    pub fn from_hsl(hue_degrees: f64, saturation: f64, lightness: f64) -> Self {
        if saturation.abs() < f64::EPSILON {
            let channel = rounded_color_channel(lightness * 255.0);
            return Self { r: channel, g: channel, b: channel };
        }

        let hue = hue_degrees / 360.0;
        let upper = if lightness < 0.5 {
            lightness * (1.0 + saturation)
        } else {
            lightness.mul_add(-saturation, lightness + saturation)
        };
        let lower = 2.0_f64.mul_add(lightness, -upper);

        Self {
            r: rounded_color_channel(
                hue_to_rgb_component(lower, upper, hue + 1.0 / 3.0) * 255.0,
            ),
            g: rounded_color_channel(hue_to_rgb_component(lower, upper, hue) * 255.0),
            b: rounded_color_channel(
                hue_to_rgb_component(lower, upper, hue - 1.0 / 3.0) * 255.0,
            ),
        }
    }
}

// ============================================================================
// Conversions with pptx-parser-core types
// ============================================================================

/// Convert from pptx-parser-core's Rgb type.
impl From<Rgb> for Color {
    fn from(rgb: Rgb) -> Self {
        Self { r: rgb.0, g: rgb.1, b: rgb.2 }
    }
}

/// Convert to pptx-parser-core's Rgb type.
impl From<Color> for Rgb {
    fn from(color: Color) -> Self {
        Self(color.r, color.g, color.b)
    }
}

/// Convert from pptx-parser-core's `ColorScheme`.
///
/// This allows easy conversion when parsing PPTX templates:
/// ```ignore
/// let color_scheme: ColorScheme = parse_theme_xml(xml)?;
/// let theme_colors: ThemeColors = color_scheme.into();
/// ```
impl From<ColorScheme> for ThemeColors {
    fn from(scheme: ColorScheme) -> Self {
        Self {
            dk1: Some(scheme.dk1.into()),
            dk2: Some(scheme.dk2.into()),
            lt1: Some(scheme.lt1.into()),
            lt2: Some(scheme.lt2.into()),
            accent1: Some(scheme.accent1.into()),
            accent2: Some(scheme.accent2.into()),
            accent3: Some(scheme.accent3.into()),
            accent4: Some(scheme.accent4.into()),
            accent5: Some(scheme.accent5.into()),
            accent6: Some(scheme.accent6.into()),
            hlink: Some(scheme.hlink.into()),
            fol_hlink: Some(scheme.fol_hlink.into()),
        }
    }
}

// ============================================================================
// WASM-compatible API
// ============================================================================

/// Theme data for WASM serialization via CBOR.
///
/// This matches the format from pptx-parser-core for consistency.
/// Colors are hex strings (e.g., "#44546A").
#[cfg(feature = "wasm")]
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ThemeData {
    /// Dark 1 color as a hex string, e.g. `#000000`; `None` = absent from the theme.
    pub dk1: Option<String>,
    /// Dark 2 color as a hex string.
    pub dk2: Option<String>,
    /// Light 1 color as a hex string.
    pub lt1: Option<String>,
    /// Light 2 color as a hex string.
    pub lt2: Option<String>,
    /// Accent 1 color as a hex string; the Office default is used if absent or unparsable.
    pub accent1: Option<String>,
    /// Accent 2 color as a hex string; the Office default is used if absent or unparsable.
    pub accent2: Option<String>,
    /// Accent 3 color as a hex string; the Office default is used if absent or unparsable.
    pub accent3: Option<String>,
    /// Accent 4 color as a hex string; the Office default is used if absent or unparsable.
    pub accent4: Option<String>,
    /// Accent 5 color as a hex string; the Office default is used if absent or unparsable.
    pub accent5: Option<String>,
    /// Accent 6 color as a hex string; the Office default is used if absent or unparsable.
    pub accent6: Option<String>,
    /// Hyperlink color as a hex string.
    pub hlink: Option<String>,
    /// Followed-hyperlink color as a hex string (CBOR key `fol-hlink`).
    #[serde(rename = "fol-hlink")]
    pub fol_hlink: Option<String>,
    /// Theme major (heading) Latin font name (CBOR key `major-font`).
    #[serde(rename = "major-font")]
    pub major_font: Option<String>,
    /// Theme minor (body) Latin font name (CBOR key `minor-font`); preferred for chart text.
    #[serde(rename = "minor-font")]
    pub minor_font: Option<String>,
}

#[cfg(feature = "wasm")]
impl From<ThemeData> for ThemeColors {
    fn from(data: ThemeData) -> Self {
        // Default Office-like accent colors when none provided
        let default_accents = [
            Color::rgb(68, 114, 196),  // Blue (Office accent1)
            Color::rgb(237, 125, 49),  // Orange (Office accent2)
            Color::rgb(165, 165, 165), // Gray (Office accent3)
            Color::rgb(255, 192, 0),   // Gold (Office accent4)
            Color::rgb(91, 155, 213),  // Light Blue (Office accent5)
            Color::rgb(112, 173, 71),  // Green (Office accent6)
        ];

        Self {
            dk1: data.dk1.as_ref().and_then(|s| Color::from_hex(s)),
            dk2: data.dk2.as_ref().and_then(|s| Color::from_hex(s)),
            lt1: data.lt1.as_ref().and_then(|s| Color::from_hex(s)),
            lt2: data.lt2.as_ref().and_then(|s| Color::from_hex(s)),
            accent1: data
                .accent1
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[0])),
            accent2: data
                .accent2
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[1])),
            accent3: data
                .accent3
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[2])),
            accent4: data
                .accent4
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[3])),
            accent5: data
                .accent5
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[4])),
            accent6: data
                .accent6
                .as_ref()
                .and_then(|s| Color::from_hex(s))
                .or(Some(default_accents[5])),
            hlink: data.hlink.as_ref().and_then(|s| Color::from_hex(s)),
            fol_hlink: data.fol_hlink.as_ref().and_then(|s| Color::from_hex(s)),
        }
    }
}

/// Parse chart XML bytes (WASM-compatible version).
///
/// Returns `Result<ChartSpace, String>` for WASM compatibility
/// (`anyhow::Error` doesn't work in WASM).
///
/// # Errors
/// Returns an error if the XML cannot be parsed into a supported chart AST.
#[cfg(feature = "wasm")]
pub fn parse_chart_xml_wasm(xml_bytes: &[u8]) -> Result<ChartSpace, String> {
    parser::parse_chart_xml(xml_bytes)
}

/// Normalize font name case for Typst compatibility.
/// Typst is case-sensitive for font names (e.g., "Arial" not "arial").
#[cfg(feature = "wasm")]
fn normalize_font_name(name: &str) -> String {
    // Common font names with their proper capitalization
    match name.to_lowercase().as_str() {
        "arial" => "Arial".to_string(),
        "georgia" => "Georgia".to_string(),
        "helvetica" => "Helvetica".to_string(),
        "times new roman" => "Times New Roman".to_string(),
        "calibri" => "Calibri".to_string(),
        "calibri light" => "Calibri Light".to_string(),
        "verdana" => "Verdana".to_string(),
        "tahoma" => "Tahoma".to_string(),
        "trebuchet ms" => "Trebuchet MS".to_string(),
        "segoe ui" => "Segoe UI".to_string(),
        _ => name.to_string(), // Keep original if not recognized
    }
}

/// Render a chart to SVG (WASM-compatible version).
///
/// # Arguments
/// * `chart` - Parsed chart space
/// * `theme` - Theme data with color scheme
/// * `width` - Chart width in points
/// * `height` - Chart height in points
/// * `x_axis_title` - Optional X-axis title
/// * `y_axis_title` - Optional Y-axis title
///
/// # Returns
/// SVG string on success, error message on failure.
///
/// # Errors
/// Returns an error if the chart cannot be rendered to SVG.
#[cfg(feature = "wasm")]
pub fn render_to_svg_wasm(
    chart: &ChartSpace,
    theme: &ThemeData,
    width: f64,
    height: f64,
    x_axis_title: Option<String>,
    y_axis_title: Option<String>,
    show_gridlines: bool,
) -> Result<String, String> {
    use render::{ChartRenderer, RenderOptions};

    let theme_colors: ThemeColors = theme.clone().into();
    // Use theme's minor font for chart text, falling back to Arial
    // Normalize font name case for Typst compatibility
    let font_family = theme
        .minor_font
        .clone()
        .or_else(|| theme.major_font.clone())
        .map_or_else(|| "Arial".to_string(), |f| normalize_font_name(&f));
    let options = RenderOptions {
        width,
        height,
        theme_colors,
        font_family,
        show_gridlines,
        x_axis_title,
        y_axis_title,
        ..Default::default()
    };

    SvgRenderer::new().render(chart, &options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_from_hex() {
        assert_eq!(Color::from_hex("FF0000"), Some(Color::rgb(255, 0, 0)));
        assert_eq!(Color::from_hex("#00FF00"), Some(Color::rgb(0, 255, 0)));
        assert_eq!(Color::from_hex("44546A"), Some(Color::rgb(68, 84, 106)));
    }

    #[test]
    fn test_color_to_hex() {
        assert_eq!(Color::rgb(255, 0, 0).to_hex(), "FF0000");
        assert_eq!(Color::rgb(68, 84, 106).to_css(), "#44546A");
    }

    #[test]
    fn test_theme_resolve() {
        let theme = ThemeColors::office_default();
        assert_eq!(theme.resolve("dk2"), Some(Color::rgb(68, 84, 106)));
        assert_eq!(theme.resolve("tx2"), Some(Color::rgb(68, 84, 106))); // tx2 = dk2
    }

    #[test]
    fn test_color_to_hsl() {
        // Pure red
        let (h, s, l) = Color::rgb(255, 0, 0).to_hsl();
        assert!((h - 0.0).abs() < 1.0);
        assert!((s - 1.0).abs() < 0.01);
        assert!((l - 0.5).abs() < 0.01);

        // Pure green
        let (h, s, l) = Color::rgb(0, 255, 0).to_hsl();
        assert!((h - 120.0).abs() < 1.0);
        assert!((s - 1.0).abs() < 0.01);
        assert!((l - 0.5).abs() < 0.01);

        // Pure blue
        let (h, s, l) = Color::rgb(0, 0, 255).to_hsl();
        assert!((h - 240.0).abs() < 1.0);
        assert!((s - 1.0).abs() < 0.01);
        assert!((l - 0.5).abs() < 0.01);

        // Gray (achromatic)
        let (h, s, l) = Color::rgb(128, 128, 128).to_hsl();
        assert!(h.abs() < f64::EPSILON); // undefined, defaults to 0
        assert!(s.abs() < f64::EPSILON);
        assert!((l - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_color_from_hsl() {
        // Round-trip red
        let red = Color::rgb(255, 0, 0);
        let (h, s, l) = red.to_hsl();
        let back = Color::from_hsl(h, s, l);
        assert_eq!(back.r, 255);
        assert_eq!(back.g, 0);
        assert_eq!(back.b, 0);

        // Round-trip a dark blue
        let dark_blue = Color::rgb(31, 56, 100);
        let (h, s, l) = dark_blue.to_hsl();
        let back = Color::from_hsl(h, s, l);
        assert_eq!(back.r, dark_blue.r);
        assert_eq!(back.g, dark_blue.g);
        assert_eq!(back.b, dark_blue.b);
    }
}
