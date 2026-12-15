//! Chart and `PlotArea` types

use super::{Axis, DataLabels, Legend, Series, ShapeProperties, TextProperties};
use serde::{Deserialize, Serialize};

/// Root element for a `DrawingML` chart.
/// Corresponds to `<c:chartSpace>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChartSpace {
    /// The chart definition
    pub chart: Chart,
    /// Default text properties for the chart
    pub text_properties: Option<TextProperties>,
    /// Shape properties for the chart frame
    pub shape_properties: Option<ShapeProperties>,
    /// Reference to external data (Excel workbook)
    pub external_data: Option<ExternalData>,
    /// Whether to use date 1904 system (Mac Excel)
    pub date1904: bool,
    /// Language for the chart
    pub lang: Option<String>,
    /// `c:roundedCorners`: `None` omits the element (the application default,
    /// which `PowerPoint` reads as rounded), `Some(value)` writes it explicitly.
    pub rounded_corners: Option<bool>,
}

/// Main chart structure.
/// Corresponds to `<c:chart>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Chart {
    /// Chart title
    pub title: Option<ChartTitle>,
    /// Whether title was auto-deleted
    pub auto_title_deleted: bool,
    /// The plot area containing chart types and axes
    pub plot_area: PlotArea,
    /// Legend definition
    pub legend: Option<Legend>,
    /// 3D floor surface
    pub floor: Option<Surface>,
    /// 3D side wall surface
    pub side_wall: Option<Surface>,
    /// 3D back wall surface
    pub back_wall: Option<Surface>,
    /// Whether to plot visible cells only
    pub plot_vis_only: bool,
    /// How to display blanks (gap, zero, span)
    pub disp_blanks_as: DisplayBlanksAs,
    /// Show data labels over max
    pub show_dlbls_over_max: bool,
}

/// Chart title.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChartTitle {
    /// Title text (if not auto-generated)
    pub text: Option<String>,
    /// Layout for manual positioning
    pub layout: Option<Layout>,
    /// Whether title overlaps plot area
    pub overlay: bool,
    /// Shape properties
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties
    pub text_properties: Option<TextProperties>,
}

/// Plot area containing chart types and axes.
/// Corresponds to `<c:plotArea>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlotArea {
    /// Layout for manual positioning
    pub layout: Option<Layout>,
    /// Chart types in this plot area (can have multiple for combo charts)
    pub charts: Vec<ChartKind>,
    /// Axes (category, value, date, series)
    pub axes: Vec<Axis>,
    /// Shape properties for plot area background
    pub shape_properties: Option<ShapeProperties>,
}

/// Discriminated union of chart types.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChartKind {
    /// `c:barChart`: bar or column chart.
    Bar(BarChart),
    /// `c:lineChart`.
    Line(LineChart),
    /// `c:pieChart`.
    Pie(PieChart),
    /// `c:doughnutChart`.
    Doughnut(DoughnutChart),
    /// `c:areaChart`.
    Area(AreaChart),
    /// `c:scatterChart`: XY scatter chart.
    Scatter(ScatterChart),
    /// `c:bubbleChart`.
    Bubble(BubbleChart),
    /// `c:radarChart`.
    Radar(RadarChart),
    /// `c:stockChart`: high-low-close style financial chart.
    Stock(Box<StockChart>),
    /// `c:surfaceChart`: 3D surface chart.
    Surface(SurfaceChart),
}

/// Bar or column chart.
/// Corresponds to `<c:barChart>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BarChart {
    /// Direction: column (vertical) or bar (horizontal)
    pub direction: BarDirection,
    /// Grouping: clustered, stacked, percentStacked, standard
    pub grouping: Grouping,
    /// Whether colors vary by point
    pub vary_colors: bool,
    /// Data series
    pub series: Vec<Series>,
    /// Default data labels for all series
    pub data_labels: Option<DataLabels>,
    /// Gap width as percentage (0-500, default 150)
    pub gap_width: u16,
    /// Overlap as percentage (-100 to +100, default 0)
    pub overlap: i8,
    /// Axis IDs this chart uses (category, value)
    pub axis_ids: (u32, u32),
}

/// Bar direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarDirection {
    /// Vertical bars (columns)
    #[default]
    Column,
    /// Horizontal bars
    Bar,
}

/// Series grouping mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grouping {
    /// Bars side by side
    #[default]
    Clustered,
    /// Bars stacked on top of each other
    Stacked,
    /// Bars stacked to 100%
    PercentStacked,
    /// Standard (for line charts)
    Standard,
}

/// Line chart.
/// Corresponds to `<c:lineChart>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LineChart {
    /// Grouping: standard, stacked, percentStacked
    pub grouping: Grouping,
    /// Whether colors vary by point
    pub vary_colors: bool,
    /// Data series
    pub series: Vec<Series>,
    /// Default data labels
    pub data_labels: Option<DataLabels>,
    /// Whether to show markers
    pub marker: bool,
    /// Whether lines are smooth (Bezier curves)
    pub smooth: bool,
    /// Axis IDs
    pub axis_ids: (u32, u32),
}

/// Pie chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PieChart {
    /// Whether colors vary by point (usually true for pie)
    pub vary_colors: bool,
    /// Data series (usually just one for pie)
    pub series: Vec<Series>,
    /// Default data labels
    pub data_labels: Option<DataLabels>,
    /// First slice angle in degrees (0-360)
    pub first_slice_angle: u16,
}

/// Doughnut chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DoughnutChart {
    /// Whether colors vary by point (`c:varyColors`).
    pub vary_colors: bool,
    /// Data series (`c:ser`); each series is one ring.
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// Rotation of the first slice in degrees, 0-360 (`c:firstSliceAng`).
    pub first_slice_angle: u16,
    /// Hole size as percentage (10-90)
    pub hole_size: u8,
}

/// Area chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AreaChart {
    /// Grouping (`c:grouping`): standard, stacked or percent stacked; `Clustered` is written as `standard`.
    pub grouping: Grouping,
    /// Whether colors vary by point (`c:varyColors`).
    pub vary_colors: bool,
    /// Data series (`c:ser`).
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// IDs of the (category, value) axes this chart plots against (`c:axId` pair).
    pub axis_ids: (u32, u32),
}

/// Scatter (XY) chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScatterChart {
    /// Scatter style (lines, markers, or both)
    pub scatter_style: ScatterStyle,
    /// Whether colors vary by point (`c:varyColors`).
    pub vary_colors: bool,
    /// Data series (`c:ser`); each carries `x_val` and `y_val` rather than `cat`/`val`.
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// IDs of the (X value, Y value) axes this chart plots against (`c:axId` pair).
    pub axis_ids: (u32, u32),
}

/// Scatter chart style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScatterStyle {
    /// `lineMarker`: straight lines with markers.
    #[default]
    LineMarker,
    /// `line`: straight lines, no markers.
    Line,
    /// `marker`: markers only.
    Marker,
    /// `smooth`: smoothed lines, no markers.
    Smooth,
    /// `smoothMarker`: smoothed lines with markers.
    SmoothMarker,
}

/// Bubble chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BubbleChart {
    /// Whether colors vary by point (`c:varyColors`).
    pub vary_colors: bool,
    /// Data series (`c:ser`); each carries `x_val`, `y_val` and `bubble_size`.
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// Whether bubble size represents area or width
    pub size_represents: BubbleSizeRepresents,
    /// Bubble scale percentage
    pub bubble_scale: u16,
    /// Show negative bubbles
    pub show_neg_bubbles: bool,
    /// IDs of the (X value, Y value) axes this chart plots against (`c:axId` pair).
    pub axis_ids: (u32, u32),
}

/// How a bubble's size value maps to its drawn size (`c:sizeRepresents`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BubbleSizeRepresents {
    /// `area`: the value is proportional to the bubble's area.
    #[default]
    Area,
    /// `w`: the value is proportional to the bubble's width (diameter).
    Width,
}

/// Radar chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RadarChart {
    /// Radar style (`c:radarStyle`).
    pub radar_style: RadarStyle,
    /// Whether colors vary by point (`c:varyColors`).
    pub vary_colors: bool,
    /// Data series (`c:ser`).
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// IDs of the (category, value) axes this chart plots against (`c:axId` pair).
    pub axis_ids: (u32, u32),
}

/// Radar chart style (`c:radarStyle`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RadarStyle {
    /// `standard`: lines only.
    #[default]
    Standard,
    /// `marker`: lines with a marker at each point.
    Marker,
    /// `filled`: the area enclosed by each series line is filled.
    Filled,
}

/// Stock chart (for financial data).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StockChart {
    /// Data series (`c:ser`), e.g. high, low and close.
    pub series: Vec<Series>,
    /// Default data labels for all series (`c:dLbls`).
    pub data_labels: Option<DataLabels>,
    /// High-low lines
    pub hi_low_lines: Option<ShapeProperties>,
    /// Up-down bars
    pub up_down_bars: Option<UpDownBars>,
    /// IDs of the (category or date, value) axes this chart plots against (`c:axId` pair).
    pub axis_ids: (u32, u32),
}

/// The `c:upDownBars` element: bars spanning open and close values on a stock chart.
///
/// Carried in the AST only; not read or written by this crate's parser or serializer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpDownBars {
    /// Gap between bars as a percentage of bar width, 0-500 (`c:gapWidth`).
    pub gap_width: u16,
    /// Formatting of bars where close is above open (`c:upBars`); `None` = application default.
    pub up_bars: Option<ShapeProperties>,
    /// Formatting of bars where close is below open (`c:downBars`); `None` = application default.
    pub down_bars: Option<ShapeProperties>,
}

/// Surface chart (3D).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SurfaceChart {
    /// `c:wireframe`: draw the surface as a wire mesh with no fill.
    pub wireframe: bool,
    /// Data series (`c:ser`), one per row of the surface grid.
    pub series: Vec<Series>,
    /// IDs of the (category, value, series) axes this chart plots against (`c:axId` triple).
    pub axis_ids: (u32, u32, u32),
}

/// How to display blank cells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayBlanksAs {
    /// Leave a gap
    #[default]
    Gap,
    /// Treat as zero
    Zero,
    /// Span across (connect with line)
    Span,
}

/// Manual layout positioning.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Layout {
    /// Layout mode
    pub mode: LayoutMode,
    /// X position (0.0 to 1.0 as fraction of chart)
    pub x: Option<f64>,
    /// Y position
    pub y: Option<f64>,
    /// Width
    pub w: Option<f64>,
    /// Height
    pub h: Option<f64>,
}

/// How `Layout` coordinates are interpreted (OOXML `ST_LayoutMode`).
///
/// The serializer emits this as `c:layoutTarget` (`Factor` as `inner`, `Edge` as
/// `outer`) and always writes `c:xMode`/`c:yMode` as `edge`. Despite the
/// variant names, a serialized `Factor` layout is therefore an inner plot
/// rectangle whose `x`/`y` are its top-left corner and `w`/`h` its size, all
/// as fractions of the chart frame (the form `PowerPoint` writes for a
/// manually sized plot area).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    /// `factor`: coordinates are fractions relative to the element's default position and size.
    #[default]
    Factor,
    /// `edge`: coordinates are fractions of the chart measured from its top-left edge.
    Edge,
}

/// Surface for 3D charts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Surface {
    /// Wall or floor thickness as a percentage (`c:thickness`); `None` omits it.
    pub thickness: Option<u32>,
    /// Fill and outline of the surface (`c:spPr`).
    pub shape_properties: Option<ShapeProperties>,
}

/// External data reference (embedded Excel workbook).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalData {
    /// Relationship ID to the embedded data
    pub id: String,
    /// Whether to auto-update
    pub auto_update: bool,
}
