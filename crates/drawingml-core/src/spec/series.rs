//! Series data types with formula preservation.
//!
//! This module captures chart series data including the critical formula
//! references that link to Excel data. The current parser discards these;
//! we preserve them for round-trip fidelity.

use serde::{Deserialize, Serialize};

use super::{
    Extensions, SpecLayout, SpecNumFmt, SpecShapeProperties, SpecTextProperties,
};

/// Data series in a chart.
///
/// Corresponds to `<c:ser>` element. Contains all series-level data
/// and formatting, including the data references with formula preservation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecSeries {
    /// Series index (determines color from theme)
    pub idx: u32,
    /// Display order
    pub order: u32,

    /// Series name/title
    pub tx: Option<SpecSeriesText>,

    /// Shape properties (fill, line, effects)
    pub sp_pr: Option<SpecShapeProperties>,

    /// Invert if negative (bar charts)
    pub invert_if_negative: Option<bool>,

    /// Picture options (for picture fill on bars)
    pub picture_options: Option<SpecPictureOptions>,

    /// Per-point formatting overrides
    pub d_pt: Vec<SpecDataPoint>,

    /// Data labels configuration
    pub d_lbls: Option<SpecDataLabels>,

    /// Trendlines
    pub trendline: Vec<SpecTrendline>,

    /// Error bars
    pub err_bars: Option<SpecErrorBars>,

    // === Data references (with formulas!) ===
    /// Category data (X values) - string or numeric
    pub cat: Option<SpecAxisDataSource>,
    /// Value data (Y values)
    pub val: Option<SpecNumDataSource>,
    /// X values (scatter/bubble charts)
    pub x_val: Option<SpecNumDataSource>,
    /// Y values (scatter/bubble charts)
    pub y_val: Option<SpecNumDataSource>,
    /// Bubble sizes
    pub bubble_size: Option<SpecNumDataSource>,

    // === Chart-type specific ===
    /// Marker settings (line/scatter)
    pub marker: Option<SpecMarker>,
    /// Smooth line (line charts)
    pub smooth: Option<bool>,
    /// Explosion percentage (pie charts)
    pub explosion: Option<u32>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Series text (name/title).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecSeriesText {
    /// `<c:strRef>` - Reference to cell
    StrRef(SpecStrRef),
    /// `<c:v>` - Literal string value
    V(String),
}

/// Axis data source (categories).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecAxisDataSource {
    /// `<c:strRef>` - String reference
    StrRef(SpecStrRef),
    /// `<c:numRef>` - Numeric reference
    NumRef(SpecNumRef),
    /// `<c:numLit>` - Numeric literal
    NumLit(SpecNumLit),
    /// `<c:strLit>` - String literal
    StrLit(SpecStrLit),
    /// `<c:multiLvlStrRef>` - Multi-level string reference
    MultiLvlStrRef(SpecMultiLvlStrRef),
}

/// Numeric data source (values).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecNumDataSource {
    /// `<c:numRef>` - Numeric reference with formula
    NumRef(SpecNumRef),
    /// `<c:numLit>` - Literal numeric values
    NumLit(SpecNumLit),
}

// === String reference (WITH FORMULA!) ===

/// String reference with formula.
///
/// This is the KEY type for round-trip fidelity. The formula
/// links to Excel data and MUST be preserved.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStrRef {
    /// `<c:f>` - Formula reference (e.g., "Sheet1!$A$1:$A$5")
    /// This was previously discarded!
    pub f: String,
    /// `<c:strCache>` - Cached string values
    pub str_cache: Option<SpecStrCache>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Cached string values.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStrCache {
    /// Number of points
    pub pt_count: Option<u32>,
    /// String points
    pub pt: Vec<SpecStrPoint>,
}

/// Single string point.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStrPoint {
    /// Point index
    pub idx: u32,
    /// String value (`<c:v>` content)
    pub v: String,
}

/// String literal (embedded, no formula).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStrLit {
    /// Number of points
    pub pt_count: Option<u32>,
    /// String points
    pub pt: Vec<SpecStrPoint>,
}

// === Numeric reference (WITH FORMULA!) ===

/// Numeric reference with formula.
///
/// Preserves the Excel formula reference for round-trip.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecNumRef {
    /// `<c:f>` - Formula reference (e.g., "Sheet1!$B$2:$B$5")
    pub f: String,
    /// `<c:numCache>` - Cached numeric values
    pub num_cache: Option<SpecNumCache>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Cached numeric values.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecNumCache {
    /// Number format code (e.g., "#,##0.00")
    pub format_code: Option<String>,
    /// Number of points
    pub pt_count: Option<u32>,
    /// Numeric points
    pub pt: Vec<SpecNumPoint>,
}

/// Single numeric point.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecNumPoint {
    /// Point index
    pub idx: u32,
    /// Numeric value as string (preserves precision)
    pub v: String,
    /// Per-point format code override
    pub format_code: Option<String>,
}

impl SpecNumPoint {
    /// Parse the value as f64.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        self.v.parse().ok()
    }
}

/// Numeric literal (embedded, no formula).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecNumLit {
    /// Number format code
    pub format_code: Option<String>,
    /// Number of points
    pub pt_count: Option<u32>,
    /// Numeric points
    pub pt: Vec<SpecNumPoint>,
}

/// Multi-level string reference (hierarchical categories).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecMultiLvlStrRef {
    /// Formula reference
    pub f: String,
    /// Multi-level cache
    pub multi_lvl_str_cache: Option<SpecMultiLvlStrCache>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Multi-level string cache.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecMultiLvlStrCache {
    /// Number of points
    pub pt_count: Option<u32>,
    /// Levels (each level is a string cache)
    pub lvl: Vec<SpecStrCache>,
}

// === Markers ===

/// Marker settings for line/scatter charts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecMarker {
    /// Marker symbol
    pub symbol: Option<MarkerStyle>,
    /// Marker size (2-72 points)
    pub size: Option<u8>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Marker symbol style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum MarkerStyle {
    /// `circle`: circle marker.
    Circle,
    /// `dash`: short horizontal dash.
    Dash,
    /// `diamond`: diamond marker.
    Diamond,
    /// `dot`: small filled dot.
    Dot,
    /// `none`: no marker drawn.
    #[default]
    None,
    /// `picture`: the marker is the picture fill given in `sp_pr`.
    Picture,
    /// `plus`: plus-sign marker.
    Plus,
    /// `square`: square marker.
    Square,
    /// `star`: star (asterisk) marker.
    Star,
    /// `triangle`: triangle marker.
    Triangle,
    /// `x`: X-shaped marker.
    X,
    /// `auto`: the application picks a symbol for each series.
    Auto,
}

// === Data labels ===

/// Data labels configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDataLabels {
    /// Per-point label overrides
    pub d_lbl: Vec<SpecDataLabel>,
    /// Delete default labels
    pub delete: Option<bool>,
    /// Number format
    pub num_fmt: Option<SpecNumFmt>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Label position
    pub d_lbl_pos: Option<DataLabelPos>,
    /// Show legend key
    pub show_legend_key: Option<bool>,
    /// Show value
    pub show_val: Option<bool>,
    /// Show category name
    pub show_cat_name: Option<bool>,
    /// Show series name
    pub show_ser_name: Option<bool>,
    /// Show percentage (pie/doughnut)
    pub show_percent: Option<bool>,
    /// Show bubble size
    pub show_bubble_size: Option<bool>,
    /// Separator between parts
    pub separator: Option<String>,
    /// Show leader lines
    pub show_leader_lines: Option<bool>,
    /// Leader line properties
    pub leader_lines: Option<SpecShapeProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Single data label override.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDataLabel {
    /// Point index
    pub idx: u32,
    /// Delete this label
    pub delete: Option<bool>,
    /// Layout override
    pub layout: Option<SpecLayout>,
    /// Custom text
    pub tx: Option<SpecDataLabelText>,
    /// Number format override
    pub num_fmt: Option<SpecNumFmt>,
    /// Shape properties override
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties override
    pub tx_pr: Option<SpecTextProperties>,
    /// Position override
    pub d_lbl_pos: Option<DataLabelPos>,
    /// `c:showLegendKey`: show the legend key beside this label; `None` inherits from `c:dLbls`.
    pub show_legend_key: Option<bool>,
    /// `c:showVal`: show the point's value; `None` inherits from `c:dLbls`.
    pub show_val: Option<bool>,
    /// `c:showCatName`: show the category name; `None` inherits from `c:dLbls`.
    pub show_cat_name: Option<bool>,
    /// `c:showSerName`: show the series name; `None` inherits from `c:dLbls`.
    pub show_ser_name: Option<bool>,
    /// `c:showPercent`: show the point's share of the series total (pie/doughnut); `None` inherits from `c:dLbls`.
    pub show_percent: Option<bool>,
    /// `c:showBubbleSize`: show the bubble-size value; `None` inherits from `c:dLbls`.
    pub show_bubble_size: Option<bool>,
    /// Separator override
    pub separator: Option<String>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Data label text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecDataLabelText {
    /// Reference to cell
    StrRef(SpecStrRef),
    /// Rich text
    Rich(Box<SpecTextProperties>),
}

/// Data label position.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DataLabelPos {
    /// Best fit (`PowerPoint` decides)
    BestFit,
    /// Bottom of data point
    B,
    /// Center of data point
    #[default]
    Ctr,
    /// Inside base (bar charts)
    InBase,
    /// Inside end (bar charts)
    InEnd,
    /// Left of data point
    L,
    /// Outside end (bar charts)
    OutEnd,
    /// Right of data point
    R,
    /// Top of data point
    T,
}

// === Data point formatting ===

/// Per-point formatting override.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDataPoint {
    /// Point index
    pub idx: u32,
    /// Invert if negative
    pub invert_if_negative: Option<bool>,
    /// Marker override
    pub marker: Option<SpecMarker>,
    /// Bubble 3D
    pub bubble_3d: Option<bool>,
    /// Explosion (pie charts)
    pub explosion: Option<u32>,
    /// Shape properties override
    pub sp_pr: Option<SpecShapeProperties>,
    /// Picture options
    pub picture_options: Option<SpecPictureOptions>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Picture options for picture fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPictureOptions {
    /// Apply to front
    pub apply_to_front: Option<bool>,
    /// Apply to sides
    pub apply_to_sides: Option<bool>,
    /// Apply to end
    pub apply_to_end: Option<bool>,
    /// Picture format
    pub picture_format: Option<PictureFormat>,
    /// Picture stack unit
    pub picture_stack_unit: Option<f64>,
}

/// Picture format for picture fill.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PictureFormat {
    /// Stretch picture to fill
    #[default]
    Stretch,
    /// Stack pictures
    Stack,
    /// Stack and scale pictures
    StackScale,
}

// === Trendlines ===

/// Trendline definition.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecTrendline {
    /// Trendline name
    pub name: Option<String>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Trendline type
    pub trendline_type: TrendlineType,
    /// Polynomial order (2-6)
    pub order: Option<u8>,
    /// Moving average period (2+)
    pub period: Option<u32>,
    /// Forward projection
    pub forward: Option<f64>,
    /// Backward projection
    pub backward: Option<f64>,
    /// Intercept
    pub intercept: Option<f64>,
    /// Display equation on chart
    pub disp_eq: Option<bool>,
    /// Display R-squared on chart
    pub disp_r_sqr: Option<bool>,
    /// Trendline label
    pub trendline_lbl: Option<SpecTrendlineLabel>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Trendline type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TrendlineType {
    /// Exponential trendline
    Exp,
    /// Linear trendline
    #[default]
    Linear,
    /// Logarithmic trendline
    Log,
    /// Moving average
    MovingAvg,
    /// Polynomial trendline
    Poly,
    /// Power trendline
    Power,
}

/// Trendline label.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecTrendlineLabel {
    /// Layout
    pub layout: Option<SpecLayout>,
    /// Text
    pub tx: Option<SpecDataLabelText>,
    /// Number format
    pub num_fmt: Option<SpecNumFmt>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

// === Error bars ===

/// Error bars definition.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecErrorBars {
    /// Error bar direction
    pub err_dir: Option<ErrorBarDir>,
    /// Error bar type
    pub err_bar_type: Option<ErrorBarType>,
    /// Error value type
    pub err_val_type: ErrorValType,
    /// No end cap
    pub no_end_cap: Option<bool>,
    /// Plus values
    pub plus: Option<SpecNumDataSource>,
    /// Minus values
    pub minus: Option<SpecNumDataSource>,
    /// Fixed value
    pub val: Option<f64>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Error bar direction.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ErrorBarDir {
    /// X direction
    X,
    /// Y direction
    #[default]
    Y,
}

/// Error bar type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ErrorBarType {
    /// Both directions
    #[default]
    Both,
    /// Minus only
    Minus,
    /// Plus only
    Plus,
}

/// Error value type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ErrorValType {
    /// Custom values
    Cust,
    /// Fixed value
    #[default]
    FixedVal,
    /// Percentage
    Percentage,
    /// Standard deviation
    StdDev,
    /// Standard error
    StdErr,
}
