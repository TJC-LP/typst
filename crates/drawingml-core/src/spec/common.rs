//! Common types shared across `DrawingML` elements.

use serde::{Deserialize, Serialize};

/// Manual layout specification for chart elements.
///
/// Corresponds to `<c:layout>` which can specify position and size
/// either as percentages of the chart area or as edge offsets.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecLayout {
    /// Layout mode: Factor (percentage) or Edge (absolute offset)
    pub layout_target: Option<LayoutTarget>,
    /// Manual layout specification
    pub manual_layout: Option<SpecManualLayout>,
}

/// Layout target mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LayoutTarget {
    /// Layout relative to inner plot area
    Inner,
    /// Layout relative to outer chart area
    Outer,
}

/// Manual positioning specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecManualLayout {
    /// X position mode
    pub x_mode: Option<LayoutMode>,
    /// Y position mode
    pub y_mode: Option<LayoutMode>,
    /// Width mode
    pub w_mode: Option<LayoutMode>,
    /// Height mode
    pub h_mode: Option<LayoutMode>,
    /// X position (as fraction 0-1)
    pub x: Option<f64>,
    /// Y position (as fraction 0-1)
    pub y: Option<f64>,
    /// Width (as fraction 0-1)
    pub w: Option<f64>,
    /// Height (as fraction 0-1)
    pub h: Option<f64>,
}

/// Layout mode for positioning.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LayoutMode {
    /// Position/size as fraction of chart area
    Factor,
    /// Position as edge offset
    Edge,
}

/// Number format specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecNumFmt {
    /// Excel-style format code (e.g., "#,##0.00", "0%")
    pub format_code: String,
    /// Whether to use source formatting from linked data
    pub source_linked: bool,
}

/// Boolean value element.
///
/// Many `DrawingML` elements are `<c:foo val="1"/>` for true, `val="0"` for false.
/// This type preserves the original string representation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBoolVal {
    /// Raw attribute value ("0", "1", "true", "false")
    pub val: String,
}

impl SpecBoolVal {
    /// Build from a `bool`, storing `"1"` for true and `"0"` for false.
    #[must_use]
    pub fn new(val: bool) -> Self {
        Self { val: if val { "1" } else { "0" }.to_string() }
    }

    /// Interpret the raw value: `"1"` or `"true"` is true; anything else is false.
    #[must_use]
    pub fn as_bool(&self) -> bool {
        matches!(self.val.as_str(), "1" | "true")
    }
}

impl From<bool> for SpecBoolVal {
    fn from(val: bool) -> Self {
        Self::new(val)
    }
}

/// Unsigned integer value element.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecUIntVal {
    /// The `val` attribute as an unsigned integer.
    pub val: u32,
}

impl SpecUIntVal {
    /// Wrap a `u32` as a `val` attribute.
    #[must_use]
    pub const fn new(val: u32) -> Self {
        Self { val }
    }
}

impl From<u32> for SpecUIntVal {
    fn from(val: u32) -> Self {
        Self::new(val)
    }
}

/// Signed integer value element.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecIntVal {
    /// The `val` attribute as a signed integer.
    pub val: i32,
}

/// Double/float value element.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpecDoubleVal {
    /// The `val` attribute as a double.
    pub val: f64,
}

impl SpecDoubleVal {
    /// Wrap an `f64` as a `val` attribute.
    #[must_use]
    pub const fn new(val: f64) -> Self {
        Self { val }
    }
}

/// String value element.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStrVal {
    /// The `val` attribute, carried verbatim.
    pub val: String,
}

impl SpecStrVal {
    /// Wrap a string as a `val` attribute.
    pub fn new(val: impl Into<String>) -> Self {
        Self { val: val.into() }
    }
}

/// Relationship ID reference (r:id attribute).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecRelId {
    /// The r:id value (e.g., "rId1")
    pub r_id: String,
}

impl SpecRelId {
    /// Wrap a relationship ID (e.g. `rId1`) as an `r:id` attribute.
    pub fn new(r_id: impl Into<String>) -> Self {
        Self { r_id: r_id.into() }
    }
}

/// Display blanks as setting.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DispBlanksAs {
    /// Leave gaps in the chart
    #[default]
    Gap,
    /// Treat blank as zero
    Zero,
    /// Span/interpolate across blanks
    Span,
}

/// Tick mark style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TickMark {
    /// Cross the axis line
    Cross,
    /// Inside the plot area
    In,
    /// No tick marks
    #[default]
    None,
    /// Outside the plot area
    Out,
}

/// Tick label position.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TickLblPos {
    /// Labels at high end of axis
    High,
    /// Labels at low end of axis
    Low,
    /// Labels next to axis (default)
    #[default]
    NextTo,
    /// No labels
    None,
}
