//! Data series types

use super::{DataLabels, ShapeProperties};
use crate::Color;
use serde::{Deserialize, Serialize};

/// A data series in a chart.
/// Corresponds to `<c:ser>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Series {
    /// Series index (for ordering)
    pub idx: u32,
    /// Series order (display order)
    pub order: u32,
    /// Series name/title
    pub tx: Option<SeriesText>,
    /// Shape properties (fill, line, effects)
    pub shape_properties: Option<ShapeProperties>,
    /// Marker settings (for line/scatter charts)
    pub marker: Option<Marker>,
    /// Data labels for this series
    pub data_labels: Option<DataLabels>,
    /// Category data (X values)
    pub cat: Option<AxisData>,
    /// Value data (Y values)
    pub val: Option<NumericData>,
    /// X values (for scatter/bubble)
    pub x_val: Option<NumericData>,
    /// Y values (for scatter/bubble)
    pub y_val: Option<NumericData>,
    /// Bubble sizes
    pub bubble_size: Option<NumericData>,
    /// Individual data point formatting
    pub data_points: Vec<DataPoint>,
    /// Trendlines
    pub trendlines: Vec<Trendline>,
    /// Error bars
    pub err_bars: Option<ErrorBars>,
    /// Invert if negative (bar/bubble charts only). Bar series always
    /// serialize this explicitly — `false` becomes `<c:invertIfNegative val="0"/>` —
    /// because `PowerPoint` treats a missing element as "invert".
    pub invert_if_negative: bool,
    /// Explosion percentage (for pie charts)
    pub explosion: Option<u16>,
    /// Smooth line (for line charts)
    pub smooth: Option<bool>,
}

/// Series name/title.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SeriesText {
    /// Literal string value
    Value(String),
    /// Reference to cell(s)
    Reference(StringReference),
}

/// Reference to string data in external source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StringReference {
    /// Formula reference (e.g., "Sheet1!$A$1")
    pub formula: String,
    /// Cached string values
    pub cache: StringCache,
}

/// Cached string values.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StringCache {
    /// Number of points
    pub pt_count: u32,
    /// String values indexed by position
    pub points: Vec<StringPoint>,
}

/// One cached string value (`c:pt`) in a string cache or literal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StringPoint {
    /// 0-based point index (`c:pt idx`).
    pub idx: u32,
    /// The string value (`c:v`).
    pub value: String,
}

/// Axis data (categories).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AxisData {
    /// String categories (external reference + inline cache)
    StringRef(StringReference),
    /// Numeric categories (e.g., years) (external reference + inline cache)
    NumRef(NumericReference),
    /// Multi-level categories
    MultiLvlStrRef(MultiLevelStringReference),
    /// Inline string literals (no external reference, self-contained)
    StringLit(StringLiteral),
}

/// Inline string literal data (no workbook reference).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StringLiteral {
    /// Number of points (`c:ptCount`).
    pub pt_count: u32,
    /// String values (`c:pt`) indexed by position.
    pub points: Vec<StringPoint>,
}

/// Reference to numeric data.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumericReference {
    /// Formula reference
    pub formula: String,
    /// Cached numeric values
    pub cache: NumericCache,
}

/// Cached numeric values.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumericCache {
    /// Number format code (Excel-style)
    pub format_code: Option<String>,
    /// Number of points
    pub pt_count: u32,
    /// Numeric values indexed by position
    pub points: Vec<NumericPoint>,
}

/// One cached numeric value (`c:pt`) in a numeric cache or literal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumericPoint {
    /// 0-based point index (`c:pt idx`).
    pub idx: u32,
    /// The numeric value (`c:v`).
    pub value: f64,
    /// Per-point format code override
    pub format_code: Option<String>,
}

/// Numeric data (values).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NumericData {
    /// Reference to external data
    Reference(NumericReference),
    /// Literal numeric values
    Literal(NumericLiteral),
}

/// Inline numeric literal data (`c:numLit`), with no workbook reference.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumericLiteral {
    /// Excel-style number format code (`c:formatCode`); `None` omits it.
    pub format_code: Option<String>,
    /// Number of points (`c:ptCount`).
    pub pt_count: u32,
    /// Numeric values (`c:pt`) indexed by position.
    pub points: Vec<NumericPoint>,
}

/// Multi-level string reference (for hierarchical categories).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MultiLevelStringReference {
    /// Formula reference to the source cells (`c:f`), e.g. `Sheet1!$A$2:$B$5`.
    pub formula: String,
    /// Cached values (`c:multiLvlStrCache`).
    pub cache: MultiLevelStringCache,
}

/// Cached multi-level category strings (`c:multiLvlStrCache`).
///
/// The serializer writes only `c:ptCount`; `levels` is not emitted.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MultiLevelStringCache {
    /// Number of points per level (`c:ptCount`).
    pub pt_count: u32,
    /// One `StringCache` per `c:lvl` hierarchy level.
    pub levels: Vec<StringCache>,
}

/// Marker settings for line/scatter charts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Marker {
    /// Marker symbol
    pub symbol: MarkerSymbol,
    /// Marker size in points (2-72)
    pub size: Option<u8>,
    /// Shape properties for marker
    pub shape_properties: Option<ShapeProperties>,
}

/// Marker symbol shape (`c:symbol`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkerSymbol {
    /// `none`: no marker is drawn.
    #[default]
    None,
    /// `circle`: a circular marker.
    Circle,
    /// `dash`: a short horizontal dash.
    Dash,
    /// `diamond`: a diamond marker.
    Diamond,
    /// `dot`: a small filled dot.
    Dot,
    /// `picture`: an image supplied through the marker's fill.
    Picture,
    /// `plus`: a plus sign.
    Plus,
    /// `square`: a square marker.
    Square,
    /// `star`: a star marker.
    Star,
    /// `triangle`: a triangular marker.
    Triangle,
    /// `x`: a diagonal cross.
    X,
    /// `auto`: the application picks a symbol per series.
    Auto,
}

/// Individual data point formatting.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataPoint {
    /// Point index
    pub idx: u32,
    /// Whether to invert if negative
    pub invert_if_negative: Option<bool>,
    /// Marker override
    pub marker: Option<Marker>,
    /// Bubble 3D effect
    pub bubble_3d: Option<bool>,
    /// Explosion (pie chart)
    pub explosion: Option<u16>,
    /// Shape properties override
    pub shape_properties: Option<ShapeProperties>,
}

/// Trendline for a series.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Trendline {
    /// Trendline name
    pub name: Option<String>,
    /// Trendline type
    pub trendline_type: TrendlineType,
    /// Polynomial order (2-6, for polynomial type)
    pub order: Option<u8>,
    /// Moving average period (for movingAvg type)
    pub period: Option<u8>,
    /// Forward projection
    pub forward: Option<f64>,
    /// Backward projection
    pub backward: Option<f64>,
    /// Y-intercept
    pub intercept: Option<f64>,
    /// Display equation on chart
    pub disp_eq: bool,
    /// Display R-squared value
    pub disp_rsqr: bool,
    /// Shape properties
    pub shape_properties: Option<ShapeProperties>,
}

/// Regression type of a trendline (`c:trendlineType`).
///
/// Carried in the AST only: this crate's parser and serializer do not read or
/// write trendlines; the tokens below are the OOXML `ST_TrendlineType` values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrendlineType {
    /// `linear`: least-squares straight line.
    #[default]
    Linear,
    /// `exp`: exponential curve.
    Exponential,
    /// `log`: logarithmic curve.
    Logarithmic,
    /// `movingAvg`: moving average over `Trendline::period` points.
    MovingAverage,
    /// `poly`: polynomial of degree `Trendline::order`.
    Polynomial,
    /// `power`: power-law curve.
    Power,
}

/// Error bars for a series.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ErrorBars {
    /// Direction
    pub direction: ErrorBarDirection,
    /// Type
    pub err_bar_type: ErrorBarType,
    /// Value type
    pub err_val_type: ErrorValueType,
    /// No end cap
    pub no_end_cap: bool,
    /// Plus values
    pub plus: Option<NumericData>,
    /// Minus values
    pub minus: Option<NumericData>,
    /// Fixed value
    pub val: Option<f64>,
    /// Shape properties
    pub shape_properties: Option<ShapeProperties>,
}

/// Axis along which error bars extend (`c:errDir`).
///
/// Carried in the AST only: this crate's parser and serializer do not read or
/// write error bars; the tokens are the OOXML `ST_ErrDir` values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorBarDirection {
    /// `x`: horizontal error bars (scatter and bubble charts only).
    X,
    /// `y`: vertical error bars.
    #[default]
    Y,
}

/// Which side(s) of a point an error bar covers (`c:errBarType`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorBarType {
    /// `both`: plus and minus directions.
    #[default]
    Both,
    /// `plus`: positive direction only.
    Plus,
    /// `minus`: negative direction only.
    Minus,
}

/// How the error amount is determined (`c:errValType`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorValueType {
    /// `fixedVal`: a constant amount taken from `ErrorBars::val`.
    #[default]
    FixedVal,
    /// `percentage`: a percentage of each value, taken from `ErrorBars::val`.
    Percentage,
    /// `stdDev`: a multiple of the standard deviation, taken from `ErrorBars::val`.
    StdDev,
    /// `stdErr`: the standard error of the series.
    StdErr,
    /// `cust`: per-point amounts from `ErrorBars::plus` and `ErrorBars::minus`.
    Custom,
}

/// Resolved color for a series.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SeriesColor {
    /// Resolved RGB color
    Rgb(Color),
    /// Scheme color reference (resolved at render time)
    Scheme(String),
}

/// Simplified category data for rendering.
#[derive(Debug, Clone, Default)]
pub struct CategoryData {
    /// Category labels in point order, as produced by `Series::categories`.
    pub pts: Vec<CategoryPoint>,
}

/// One category label produced by `Series::categories`.
#[derive(Debug, Clone, Default)]
pub struct CategoryPoint {
    /// 0-based point index (`c:pt idx`).
    pub idx: u32,
    /// Label text; numeric categories are formatted with `to_string`.
    pub v: String,
}

/// Simplified numeric data for rendering.
#[derive(Debug, Clone, Default)]
pub struct ValueData {
    /// Values in point order, as produced by `Series::values`.
    pub pts: Vec<ValuePoint>,
}

/// One numeric value produced by `Series::values`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ValuePoint {
    /// 0-based point index (`c:pt idx`).
    pub idx: u32,
    /// The numeric value.
    pub v: f64,
}

impl Series {
    /// Get category data as a simplified format for rendering.
    #[must_use]
    pub fn categories(&self) -> Option<CategoryData> {
        match &self.cat {
            Some(AxisData::StringRef(str_ref)) => {
                let pts = str_ref
                    .cache
                    .points
                    .iter()
                    .map(|p| CategoryPoint { idx: p.idx, v: p.value.clone() })
                    .collect();
                Some(CategoryData { pts })
            }
            Some(AxisData::StringLit(lit)) => {
                let pts = lit
                    .points
                    .iter()
                    .map(|p| CategoryPoint { idx: p.idx, v: p.value.clone() })
                    .collect();
                Some(CategoryData { pts })
            }
            Some(AxisData::NumRef(num_ref)) => {
                let pts = num_ref
                    .cache
                    .points
                    .iter()
                    .map(|p| CategoryPoint { idx: p.idx, v: p.value.to_string() })
                    .collect();
                Some(CategoryData { pts })
            }
            _ => None,
        }
    }

    /// Get value data as a simplified format for rendering.
    #[must_use]
    pub fn values(&self) -> Option<ValueData> {
        match &self.val {
            Some(NumericData::Reference(num_ref)) => {
                let pts = num_ref
                    .cache
                    .points
                    .iter()
                    .map(|p| ValuePoint { idx: p.idx, v: p.value })
                    .collect();
                Some(ValueData { pts })
            }
            Some(NumericData::Literal(lit)) => {
                let pts = lit
                    .points
                    .iter()
                    .map(|p| ValuePoint { idx: p.idx, v: p.value })
                    .collect();
                Some(ValueData { pts })
            }
            None => None,
        }
    }
}
