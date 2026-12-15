//! Planner-input types that cross the boundary between the Typst frontend
//! and the planning/assembly stages.
//!
//! These types are the canonical contract for what the frontend hands to the
//! planner. They are serde-enabled so the stage fixture tests can
//! roundtrip them in JSON without pulling in Typst or PPTX code.

use serde::{Deserialize, Serialize};

use crate::model::styles::{EmbeddedMedia, ImageFit, PlaceholderContent};
use crate::model::validation::{
    push_finite, push_nonempty, push_nonzero, push_positive, validation_error,
};
use crate::model::{AssetHandle, Diagnostic, Rect, TemplateIdentity};

// ---------------------------------------------------------------------------
// Per-page directive bundle
// ---------------------------------------------------------------------------

/// Per-page directive bundle extracted from package directives.
///
/// The planner consumes `Vec<PageDirectives>` directly — one entry per slide
/// page. This is the model-owned successor to the root-crate type that was
/// previously defined in `page_directives.rs`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PageDirectives {
    /// 1-indexed page number this bundle applies to.
    pub page: usize,
    /// Executed template identity for this page when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_identity: Option<TemplateIdentity>,
    /// Explicit layout name (from `slide("Layout Name", ...)` directive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_name: Option<String>,
    /// Placeholder targets extracted from `slide(fills: (...))`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placeholder_targets: Vec<PlaceholderTarget>,
    /// Native DSL chart targets (bar-chart, line-chart, pie-chart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dsl_charts: Vec<DslChartTarget>,
    /// Exact OOXML chart targets (pptx-chart).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ooxml_charts: Vec<OoxmlChartTarget>,
    /// Exact embedded image targets (emf-image).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exact_images: Vec<ExactImageTarget>,
    /// Extracted direct textbox contracts (geometry + style pairs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct_textbox_frames: Vec<(DirectTextBoxFrameSpec, DirectTextBoxStyle)>,
    /// Extracted direct shape contracts (geometry + style pairs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct_shape_frames: Vec<(DirectShapeFrameSpec, DirectShapeStyle)>,
}

impl PageDirectives {
    /// Returns `true` if this page has any planning hints (layout, fills,
    /// charts, direct elements, etc.).
    #[must_use]
    pub const fn has_planning_hints(&self) -> bool {
        self.layout_name.is_some()
            || !self.placeholder_targets.is_empty()
            || !self.dsl_charts.is_empty()
            || !self.ooxml_charts.is_empty()
            || !self.exact_images.is_empty()
            || !self.direct_textbox_frames.is_empty()
            || !self.direct_shape_frames.is_empty()
    }

    /// Validate seam-level invariants for planner input.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        push_nonzero("planner-input", "page", self.page, &mut diagnostics);

        if let Some(template_identity) = &self.template_identity {
            template_identity.validate_with_path(
                "planner-input",
                "template_identity",
                &mut diagnostics,
            );
        }

        if let Some(layout_name) = &self.layout_name {
            push_nonempty("planner-input", "layout_name", layout_name, &mut diagnostics);
        }

        validate_placeholder_targets(&self.placeholder_targets, &mut diagnostics);
        validate_dsl_charts(&self.dsl_charts, &mut diagnostics);
        validate_ooxml_charts(&self.ooxml_charts, &mut diagnostics);
        validate_exact_images(&self.exact_images, &mut diagnostics);

        for (idx, (spec, style)) in self.direct_textbox_frames.iter().enumerate() {
            spec.validate_with_path(
                &format!("direct_textbox_frames[{idx}]"),
                &mut diagnostics,
            );
            style.validate_with_path(
                &format!("direct_textbox_frames[{idx}]"),
                &mut diagnostics,
            );
        }

        for (idx, (spec, style)) in self.direct_shape_frames.iter().enumerate() {
            spec.validate_with_path(
                &format!("direct_shape_frames[{idx}]"),
                &mut diagnostics,
            );
            style.validate_with_path(
                &format!("direct_shape_frames[{idx}]"),
                &mut diagnostics,
            );
        }

        diagnostics
    }
}

// ---------------------------------------------------------------------------
// Placeholder targets
// ---------------------------------------------------------------------------

/// A placeholder target associating a Y-position with a named placeholder.
///
/// Content appearing after this position should fill the specified placeholder.
// A placeholder-fill directive carries several independent on/off flags
// (fallback content, list-style inheritance, autofit, pagination); they are
// distinct concerns, not a state enum.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceholderTarget {
    /// The placeholder name to fill.
    pub name: String,
    /// Y-position of the metadata element (in points).
    pub y_pt: f64,
    /// Optional resolved content for direct placeholder fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<PlaceholderContent>,
    /// Whether `content` is fallback data that may be replaced by claimed frame content.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub content_is_fallback: bool,
    /// Inherit template body list style formatting when available.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub autostyle: bool,
    /// Enable `PowerPoint` auto-shrink-to-fit behavior for text placeholder content.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub autofit: bool,
    /// Distribute an overflowing placeholder table across slides;
    /// cleared by an authored `paginate: false`.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub paginate: bool,
    /// Authored `rows-per-slide` override for placeholder-table pagination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_per_slide: Option<usize>,
    /// Frame the compiled placeholder anchor laid its fill content out in.
    /// `slide()` places every fill as `place(dx, dy, box(width,
    /// height, ..))`, so this is the placeholder frame as authored — the
    /// only frame geometry an inline dictionary template has, since its
    /// layouts never exist in the synthesized smart-master
    /// `TemplateContext`. The planner claims the fill's own positioned
    /// table/picture fragment against it when no trustworthy template
    /// geometry is available. `None` for source-derived targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Rect>,
}

// ---------------------------------------------------------------------------
// DSL chart types
// ---------------------------------------------------------------------------

/// Specification for a native DSL chart (bar, line, pie).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DslChartSpec {
    /// Chart type: "bar", "line", "pie".
    pub chart_type: String,
    /// Bar direction: "column" (vertical) or "bar" (horizontal).
    #[serde(default)]
    pub direction: String,
    /// Grouping: "clustered", "stacked", "percentStacked".
    #[serde(default)]
    pub grouping: String,
    /// Data series.
    #[serde(default)]
    pub series: Vec<DslChartSeries>,
    /// Category labels for X-axis.
    #[serde(default)]
    pub categories: Vec<String>,
    /// Optional chart title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Chart width in points.
    pub width_pt: f64,
    /// Chart height in points.
    pub height_pt: f64,
    /// Optional X-axis title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_axis_title: Option<String>,
    /// Optional Y-axis title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_axis_title: Option<String>,
    /// Optional data label color (RGB hex without #). Only affects pie charts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_color: Option<String>,
    /// Optional label content format.
    ///
    /// Supported values:
    /// - `"value"`
    /// - `"category"`
    /// - `"percent"`
    /// - `"category-percent"`
    /// - `"none"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_format: Option<String>,
    /// Optional label font size in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_font_size_pt: Option<f64>,
    /// Optional label position hint.
    ///
    /// Supported values:
    /// - `"inside"`
    /// - `"outside"`
    /// - `"best-fit"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<String>,
    /// Optional data-label number format code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_number_format: Option<String>,
    /// Optional explicit value-axis minimum (`<c:min>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_min: Option<f64>,
    /// Optional explicit value-axis maximum (`<c:max>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_max: Option<f64>,
    /// Optional explicit value-axis major unit (`<c:majorUnit>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_interval: Option<f64>,
    /// Optional value-axis number format code (`<c:numFmt>`), e.g. `"$#,##0"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_number_format: Option<String>,
    /// Optional legend position: `"b"`, `"r"`, `"t"`, `"l"`, or `"tr"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend_position: Option<String>,
    /// Optional category-axis tick label position (`<c:tickLblPos>`):
    /// `"next-to"`, `"high"`, `"low"`, or `"none"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick_label_pos: Option<String>,
    /// Optional 0-based data-point indices whose data labels are deleted
    /// (`<c:dLbl>` idx + delete entries); applies to every series of the
    /// chart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_skip: Option<Vec<usize>>,
    /// Whether to show chart data labels.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_labels: bool,
    /// Whether to show the chart legend.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_legend: bool,
    /// Whether to show major gridlines on value axes for bar/line charts.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub show_gridlines: bool,
    /// Exact-layout options for bar-family charts: manual plot
    /// area, chart-wide text, axis and frame chrome, per-point fills and
    /// static labels. `None` when none is authored, which keeps every chart
    /// that does not use them byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<DslChartExtras>,
}

impl Default for DslChartSpec {
    /// Neutral spec matching the serde field defaults (`show_*` on, every
    /// option unauthored). Test/helper literals can layer authored fields on
    /// top via struct-update syntax; real construction sites stay exhaustive.
    fn default() -> Self {
        Self {
            chart_type: String::new(),
            direction: String::new(),
            grouping: String::new(),
            series: Vec::new(),
            categories: Vec::new(),
            title: None,
            width_pt: 0.0,
            height_pt: 0.0,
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
            tick_label_pos: None,
            label_skip: None,
            show_labels: true,
            show_legend: true,
            show_gridlines: true,
            extras: None,
        }
    }
}

/// Exact-layout options of a DSL chart, carried on the compiled
/// chart label as JSON (`ext=`).
///
/// Every field is optional and `None` means "as today": a chart that sets
/// none of them has no `extras` at all. Lengths are points; colours are
/// `RRGGBB` hex or a theme scheme name (`accent1`, `tx1`, ...). The chart
/// builder validates the values against the chart they ride on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct DslChartExtras {
    /// Manual inner plot area, in points within the chart's own frame
    /// (origin at its top left).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot_area: Option<DslPlotArea>,
    /// Chart-wide latin font family, written as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Chart-wide font size in points.
    #[serde(default, rename = "font-size", skip_serializing_if = "Option::is_none")]
    pub font_size_pt: Option<f64>,
    /// Chart-wide text colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// `Some(false)` writes `autoTitleDeleted val="1"`, so `PowerPoint` does
    /// not promote a one-series chart's series name to a title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_title: Option<bool>,
    /// `Some(false)` deletes the value axis (`c:delete val="1"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_value_axis: Option<bool>,
    /// `Some(true)` reverses the category axis (`maxMin`, value axis crossing
    /// at max): horizontal bars then read first category on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse_categories: Option<bool>,
    /// Gap between categories as a percentage of the bar width (0-500).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_width: Option<i64>,
    /// Overlap of the bars in a category as a percentage (-100 to 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<i64>,
    /// `Some(false)`: no fill and no line on the chart space and plot area,
    /// and square corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<bool>,
    /// Per-point fills, one entry per series (`None` = no overrides), each
    /// with one entry per point: `Auto` keeps the series fill, `Off` writes
    /// no fill, `Value` is a colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_colors: Option<Vec<Option<Vec<DslPointOverride>>>>,
    /// Per-point data labels, shaped like `point_colors`: `Auto` keeps the
    /// series' own label, `Off` deletes it, `Value` is static label text
    /// drawn exactly as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_labels: Option<Vec<Option<Vec<DslPointOverride>>>>,
    /// Data label colour per series (`None` keeps the chart's label colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_label_colors: Option<Vec<Option<String>>>,
}

/// A manual plot-area rectangle in points, relative to the chart's frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DslPlotArea {
    /// Left edge of the inner plot area.
    pub x: f64,
    /// Top edge of the inner plot area.
    pub y: f64,
    /// Width of the inner plot area.
    pub width: f64,
    /// Height of the inner plot area.
    pub height: f64,
}

/// One per-point override of a DSL chart option.
///
/// On the wire (the compiled label's JSON) `Auto` is `null`, `Off` is
/// `false` and `Value` is a string, mirroring Typst's `auto`, `none` and a
/// value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DslPointOverride {
    /// Keep the series' own setting.
    #[default]
    Auto,
    /// Switch it off for this point: no fill, or a deleted label.
    Off,
    /// An explicit value: a colour, or a label's static text.
    Value(String),
}

impl Serialize for DslPointOverride {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_none(),
            Self::Off => serializer.serialize_bool(false),
            Self::Value(value) => serializer.serialize_str(value),
        }
    }
}

impl<'de> Deserialize<'de> for DslPointOverride {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DslPointOverrideVisitor)
    }
}

struct DslPointOverrideVisitor;

impl serde::de::Visitor<'_> for DslPointOverrideVisitor {
    type Value = DslPointOverride;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("null (auto), false (none) or a string")
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(DslPointOverride::Auto)
    }

    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(DslPointOverride::Auto)
    }

    fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
        if value {
            Err(E::invalid_value(serde::de::Unexpected::Bool(true), &self))
        } else {
            Ok(DslPointOverride::Off)
        }
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(DslPointOverride::Value(value.to_string()))
    }
}

/// A data series in a DSL chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DslChartSeries {
    /// Series name.
    pub name: String,
    /// Series values.
    pub values: Vec<f64>,
    /// Optional custom color for the whole series (RGB hex without #).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Optional per-point colors for pie charts (RGB hex without #), each
    /// at its point's index; `null` leaves a point the chart's own colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<Option<String>>>,
}

/// A DSL chart target with position metadata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DslChartTarget {
    /// The chart specification.
    pub spec: DslChartSpec,
    /// X-position of the chart (in points).
    #[serde(default)]
    pub x_pt: f64,
    /// Y-position of the chart (in points).
    #[serde(default)]
    pub y_pt: f64,
    /// Whether the chart's position is authored — via an explicit
    /// `#place(...)` wrapper, direct `x:`/`y:` args, or a compiled frame
    /// anchor — rather than the packing fallback.
    #[serde(default)]
    pub has_explicit_position: bool,
}

// ---------------------------------------------------------------------------
// OOXML chart targets
// ---------------------------------------------------------------------------

/// An exact OOXML chart target for passthrough.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OoxmlChartTarget {
    /// The exact chart XML bytes to preserve through export.
    pub chart_xml: Vec<u8>,
    /// Optional source chart path from roundtrip import codegen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_path: Option<String>,
    /// X-position of the chart (in points).
    #[serde(default)]
    pub x_pt: f64,
    /// Y-position of the chart (in points).
    #[serde(default)]
    pub y_pt: f64,
    /// Width of the chart (in points).
    pub width_pt: f64,
    /// Height of the chart (in points).
    pub height_pt: f64,
    /// Whether this chart was authored inside an explicit `#place(...)` call.
    #[serde(default)]
    pub has_explicit_position: bool,
}

// ---------------------------------------------------------------------------
// Exact image targets
// ---------------------------------------------------------------------------

/// An exact embedded image target (EMF/WMF passthrough).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExactImageTarget {
    /// Asset name for this image.
    pub asset: AssetHandle,
    /// Embedded media data (extension + bytes).
    pub embedded: EmbeddedMedia,
    /// X-position (in points).
    #[serde(default)]
    pub x_pt: f64,
    /// Y-position (in points).
    #[serde(default)]
    pub y_pt: f64,
    /// Width (in points).
    pub width_pt: f64,
    /// Height (in points).
    pub height_pt: f64,
    /// Image fit mode.
    #[serde(default)]
    pub fit: ImageFit,
    /// Whether this image was authored inside an explicit `#place(...)` call.
    #[serde(default)]
    pub has_explicit_position: bool,
}

// ---------------------------------------------------------------------------
// Direct element frame specs
// ---------------------------------------------------------------------------

/// Geometry-only specification for a directly positioned textbox.
///
/// Contains only position, dimensions, and authoring order. Rendering
/// attributes live in the companion [`DirectTextBoxStyle`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DirectTextBoxFrameSpec {
    /// X position in points (from left edge of slide).
    pub x_pt: f64,
    /// Y position in points (from top edge of slide).
    pub y_pt: f64,
    /// Width in points.
    pub width_pt: f64,
    /// Height in points.
    pub height_pt: f64,
    /// Authoring order for z-index preservation (lower draws first).
    #[serde(default)]
    pub order: usize,
}

/// Rendering style for a directly positioned textbox.
///
/// Companion to [`DirectTextBoxFrameSpec`]; carries all visual / text
/// properties that the planner and writer need for materialization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct DirectTextBoxStyle {
    /// Font size in points.
    #[serde(default = "default_font_size")]
    pub font_size_pt: f64,
    /// Whether text is bold.
    #[serde(default)]
    pub bold: bool,
    /// Whether text is italic.
    #[serde(default)]
    pub italic: bool,
    /// Text color as hex string (e.g., "#000000").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Horizontal alignment: "left", "center", "right".
    #[serde(default = "default_align")]
    pub align: String,
    /// Vertical alignment: "top", "middle", "bottom".
    #[serde(default = "default_valign")]
    pub valign: String,
    /// Optional font family override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Inherit template body lstStyle for bullet formatting.
    #[serde(default)]
    pub autostyle: bool,
    /// Enable `PowerPoint` auto-shrink text to fit.
    #[serde(default)]
    pub autofit: bool,
    /// Package-authored content for this textbox when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<PlaceholderContent>,
}

/// Geometry-only specification for a directly positioned shape.
///
/// Contains only position, dimensions, shape kind, corner radius, and
/// authoring order. Rendering attributes live in the companion
/// [`DirectShapeStyle`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DirectShapeFrameSpec {
    /// Shape kind: "rect", "roundRect", "ellipse", "line".
    #[serde(default = "default_shape_kind")]
    pub kind: String,
    /// X position in points (from left edge of slide).
    pub x_pt: f64,
    /// Y position in points (from top edge of slide).
    pub y_pt: f64,
    /// Width in points.
    pub width_pt: f64,
    /// Height in points.
    pub height_pt: f64,
    /// Corner radius for roundRect (in points).
    #[serde(default)]
    pub radius_pt: f64,
    /// Authoring order for z-index preservation (lower draws first).
    #[serde(default)]
    pub order: usize,
}

/// Rendering style for a directly positioned shape.
///
/// Companion to [`DirectShapeFrameSpec`]; carries fill, stroke, text
/// styling and other visual properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DirectShapeStyle {
    /// Fill color as hex string (e.g., "#4472C4").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Stroke color as hex string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<String>,
    /// Stroke width in points.
    #[serde(default)]
    pub stroke_width_pt: f64,
    /// Font size for content text (in points).
    #[serde(default = "default_font_size")]
    pub font_size_pt: f64,
    /// Whether content text is bold.
    #[serde(default)]
    pub bold: bool,
    /// Content text color as hex string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    /// Horizontal text alignment: "left", "center", "right".
    #[serde(default = "default_shape_align")]
    pub align: String,
    /// Vertical text alignment: "top", "middle", "bottom".
    #[serde(default = "default_shape_valign")]
    pub valign: String,
    /// Optional font family override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Package-authored content for this shape when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<PlaceholderContent>,
}

// ---------------------------------------------------------------------------
// Serde defaults
// ---------------------------------------------------------------------------

const fn default_font_size() -> f64 {
    12.0
}

const fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

fn default_align() -> String {
    "left".to_string()
}

fn default_valign() -> String {
    "top".to_string()
}

fn default_shape_kind() -> String {
    "rect".to_string()
}

fn default_shape_align() -> String {
    "center".to_string()
}

fn default_shape_valign() -> String {
    "middle".to_string()
}

fn validate_placeholder_targets(
    targets: &[PlaceholderTarget],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (idx, target) in targets.iter().enumerate() {
        push_nonempty(
            "planner-input",
            &format!("placeholder_targets[{idx}].name"),
            &target.name,
            diagnostics,
        );
        push_finite(
            "planner-input",
            &format!("placeholder_targets[{idx}].y_pt"),
            target.y_pt,
            diagnostics,
        );
        if let Some(frame) = &target.frame {
            for (field, value) in [
                ("origin.x_pt", frame.origin.x_pt),
                ("origin.y_pt", frame.origin.y_pt),
                ("size.w_pt", frame.size.w_pt),
                ("size.h_pt", frame.size.h_pt),
            ] {
                push_finite(
                    "planner-input",
                    &format!("placeholder_targets[{idx}].frame.{field}"),
                    value,
                    diagnostics,
                );
            }
        }
    }
}

fn validate_dsl_charts(charts: &[DslChartTarget], diagnostics: &mut Vec<Diagnostic>) {
    for (idx, chart) in charts.iter().enumerate() {
        push_nonempty(
            "planner-input",
            &format!("dsl_charts[{idx}].spec.chart_type"),
            &chart.spec.chart_type,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("dsl_charts[{idx}].spec.width_pt"),
            chart.spec.width_pt,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("dsl_charts[{idx}].spec.height_pt"),
            chart.spec.height_pt,
            diagnostics,
        );
        for (series_idx, series) in chart.spec.series.iter().enumerate() {
            push_nonempty(
                "planner-input",
                &format!("dsl_charts[{idx}].spec.series[{series_idx}].name"),
                &series.name,
                diagnostics,
            );
            for (value_idx, value) in series.values.iter().enumerate() {
                push_finite(
                    "planner-input",
                    &format!(
                        "dsl_charts[{idx}].spec.series[{series_idx}].values[{value_idx}]"
                    ),
                    *value,
                    diagnostics,
                );
            }
        }
    }
}

fn validate_ooxml_charts(charts: &[OoxmlChartTarget], diagnostics: &mut Vec<Diagnostic>) {
    for (idx, chart) in charts.iter().enumerate() {
        if chart.chart_xml.is_empty() {
            diagnostics.push(validation_error(
                "planner-input",
                format!("ooxml_charts[{idx}].chart_xml must not be empty"),
            ));
        }
        push_positive(
            "planner-input",
            &format!("ooxml_charts[{idx}].width_pt"),
            chart.width_pt,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("ooxml_charts[{idx}].height_pt"),
            chart.height_pt,
            diagnostics,
        );
    }
}

fn validate_exact_images(images: &[ExactImageTarget], diagnostics: &mut Vec<Diagnostic>) {
    for (idx, image) in images.iter().enumerate() {
        push_nonempty(
            "planner-input",
            &format!("exact_images[{idx}].asset"),
            image.asset.as_str(),
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("exact_images[{idx}].width_pt"),
            image.width_pt,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("exact_images[{idx}].height_pt"),
            image.height_pt,
            diagnostics,
        );
    }
}

impl DirectTextBoxFrameSpec {
    fn validate_with_path(&self, path: &str, diagnostics: &mut Vec<Diagnostic>) {
        push_positive(
            "planner-input",
            &format!("{path}.width_pt"),
            self.width_pt,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("{path}.height_pt"),
            self.height_pt,
            diagnostics,
        );
    }
}

impl DirectTextBoxStyle {
    fn validate_with_path(&self, path: &str, diagnostics: &mut Vec<Diagnostic>) {
        push_positive(
            "planner-input",
            &format!("{path}.font_size_pt"),
            self.font_size_pt,
            diagnostics,
        );
        push_nonempty(
            "planner-input",
            &format!("{path}.align"),
            &self.align,
            diagnostics,
        );
        push_nonempty(
            "planner-input",
            &format!("{path}.valign"),
            &self.valign,
            diagnostics,
        );
    }
}

impl DirectShapeFrameSpec {
    fn validate_with_path(&self, path: &str, diagnostics: &mut Vec<Diagnostic>) {
        push_nonempty("planner-input", &format!("{path}.kind"), &self.kind, diagnostics);
        push_positive(
            "planner-input",
            &format!("{path}.width_pt"),
            self.width_pt,
            diagnostics,
        );
        push_positive(
            "planner-input",
            &format!("{path}.height_pt"),
            self.height_pt,
            diagnostics,
        );
    }
}

impl DirectShapeStyle {
    fn validate_with_path(&self, path: &str, diagnostics: &mut Vec<Diagnostic>) {
        push_positive(
            "planner-input",
            &format!("{path}.font_size_pt"),
            self.font_size_pt,
            diagnostics,
        );
        push_nonempty(
            "planner-input",
            &format!("{path}.align"),
            &self.align,
            diagnostics,
        );
        push_nonempty(
            "planner-input",
            &format!("{path}.valign"),
            &self.valign,
            diagnostics,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{DslChartExtras, DslChartSpec, DslPlotArea, DslPointOverride};

    /// Point overrides use Typst's `auto`/`none`/value as JSON
    /// `null`/`false`/string, and `true` is not a valid entry.
    #[test]
    fn point_overrides_use_null_false_and_strings_on_the_wire() {
        let json = r#"{"point-labels":[[null,false,"$1.8–2.0M"],null],"frame":false,
            "plot-area":{"x":60,"y":0.5,"width":280.25,"height":160},"font-size":12}"#;
        let extras: DslChartExtras =
            serde_json::from_str(json).expect("extras should parse");
        assert_eq!(
            extras.point_labels,
            Some(vec![
                Some(vec![
                    DslPointOverride::Auto,
                    DslPointOverride::Off,
                    DslPointOverride::Value("$1.8–2.0M".to_string()),
                ]),
                None,
            ])
        );
        assert_eq!(extras.frame, Some(false));
        assert_eq!(extras.font_size_pt, Some(12.0));
        assert_eq!(
            extras.plot_area,
            Some(DslPlotArea { x: 60.0, y: 0.5, width: 280.25, height: 160.0 })
        );
        let back = serde_json::to_string(&extras).expect("serialize");
        assert_eq!(
            serde_json::from_str::<DslChartExtras>(&back).expect("reparse"),
            extras
        );

        assert!(
            serde_json::from_str::<DslChartExtras>(r#"{"point-labels":[[true]]}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<DslChartExtras>(r#"{"fonts":"Arial"}"#).is_err());
    }

    /// A spec without extras serializes without the field.
    #[test]
    fn spec_without_extras_omits_the_field() {
        let json = serde_json::to_string(&DslChartSpec::default()).expect("serialize");
        assert!(!json.contains("extras"), "{json}");
    }
}
