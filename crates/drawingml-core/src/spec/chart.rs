//! Chart and plot area types.

use serde::{Deserialize, Serialize};

use super::{
    DispBlanksAs, Extensions, SpecAxis, SpecChartLines, SpecDataLabels, SpecLayout,
    SpecSeries, SpecShapeProperties, SpecTextProperties, SpecTitle,
};

/// Chart container.
///
/// Corresponds to `<c:chart>` element.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecChart {
    /// Chart title (boxed to reduce stack usage)
    pub title: Option<Box<SpecTitle>>,

    /// Auto title deleted
    pub auto_title_deleted: Option<bool>,

    /// Pivot formats
    pub pivot_fmts: Vec<SpecPivotFormat>,

    /// 3D view
    pub view_3d: Option<SpecView3D>,

    /// Floor (3D charts)
    pub floor: Option<SpecSurface>,

    /// Side wall (3D charts)
    pub side_wall: Option<SpecSurface>,

    /// Back wall (3D charts)
    pub back_wall: Option<SpecSurface>,

    /// Plot area (boxed to reduce stack usage)
    pub plot_area: Box<SpecPlotArea>,

    /// Legend
    pub legend: Option<SpecLegend>,

    /// Plot visible only
    pub plot_vis_only: Option<bool>,

    /// Display blanks as
    pub disp_blanks_as: Option<DispBlanksAs>,

    /// Show data labels over maximum
    pub show_d_lbls_over_max: Option<bool>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Plot area containing charts and axes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPlotArea {
    /// Layout
    pub layout: Option<SpecLayout>,

    /// Chart types (can have multiple for combo charts)
    pub charts: Vec<SpecChartType>,

    /// Axes
    pub axes: Vec<SpecAxis>,

    /// Data table
    pub d_table: Option<SpecDataTable>,

    /// Shape properties (plot area fill/border)
    pub sp_pr: Option<SpecShapeProperties>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Chart type discriminator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SpecChartType {
    /// Bar/column chart
    BarChart(SpecBarChart),
    /// Line chart
    LineChart(SpecLineChart),
    /// Pie chart
    PieChart(SpecPieChart),
    /// Doughnut chart
    DoughnutChart(SpecDoughnutChart),
    /// Area chart
    AreaChart(SpecAreaChart),
    /// Scatter chart
    ScatterChart(SpecScatterChart),
    /// Bubble chart
    BubbleChart(SpecBubbleChart),
    /// Radar chart
    RadarChart(SpecRadarChart),
    /// Stock chart
    StockChart(SpecStockChart),
    /// Surface chart
    SurfaceChart(SpecSurfaceChart),
    /// 3D bar chart
    Bar3DChart(SpecBar3DChart),
    /// 3D line chart
    Line3DChart(SpecLine3DChart),
    /// 3D pie chart
    Pie3DChart(SpecPie3DChart),
    /// 3D area chart
    Area3DChart(SpecArea3DChart),
    /// 3D surface chart
    Surface3DChart(SpecSurface3DChart),
    /// Of-pie chart
    OfPieChart(SpecOfPieChart),
}

/// Bar/column chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecBarChart {
    /// Bar direction
    pub bar_dir: BarDirection,
    /// Grouping
    pub grouping: Option<BarGrouping>,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Gap width percentage (0-500)
    pub gap_width: Option<u16>,
    /// Overlap percentage (-100 to 100)
    pub overlap: Option<i8>,
    /// Series lines
    pub ser_lines: Vec<SpecChartLines>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Bar direction.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BarDirection {
    /// Horizontal bars
    Bar,
    /// Vertical columns
    #[default]
    Col,
}

/// Bar grouping.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BarGrouping {
    /// `clustered`: bars for each category sit side by side (also the parser's fallback for unknown values).
    #[default]
    Clustered,
    /// `stacked`: bars for each category are stacked end to end.
    Stacked,
    /// `percentStacked`: stacked and scaled so every category totals 100%.
    PercentStacked,
    /// `standard`: series placed one behind another along the depth axis (3D charts).
    Standard,
}

/// Line chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecLineChart {
    /// Grouping
    pub grouping: Option<Grouping>,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Drop lines
    pub drop_lines: Option<SpecChartLines>,
    /// Hi-low lines
    pub hi_low_lines: Option<SpecChartLines>,
    /// Up-down bars
    pub up_down_bars: Option<SpecUpDownBars>,
    /// Show markers
    pub marker: Option<bool>,
    /// Smooth lines
    pub smooth: Option<bool>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Standard grouping.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Grouping {
    /// `standard`: each series is plotted independently (also the parser's fallback for unknown values).
    #[default]
    Standard,
    /// `stacked`: series values accumulate on top of one another.
    Stacked,
    /// `percentStacked`: accumulated and scaled so every category totals 100%.
    PercentStacked,
}

/// Pie chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPieChart {
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// First slice angle (0-360)
    pub first_slice_ang: Option<u16>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Doughnut chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDoughnutChart {
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// First slice angle (0-360)
    pub first_slice_ang: Option<u16>,
    /// Hole size percentage (10-90)
    pub hole_size: Option<u8>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Area chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecAreaChart {
    /// Grouping
    pub grouping: Option<Grouping>,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Drop lines
    pub drop_lines: Option<SpecChartLines>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Scatter chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecScatterChart {
    /// Scatter style
    pub scatter_style: Option<ScatterStyle>,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Scatter style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ScatterStyle {
    /// `line`: points joined by straight lines, no markers.
    Line,
    /// `lineMarker`: straight lines with a marker at each point.
    LineMarker,
    /// `marker`: markers only, no connecting lines.
    Marker,
    /// `none`: neither lines nor markers (also the parser's fallback for unknown values).
    #[default]
    None,
    /// `smooth`: points joined by smoothed curves, no markers.
    Smooth,
    /// `smoothMarker`: smoothed curves with a marker at each point.
    SmoothMarker,
}

/// Bubble chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecBubbleChart {
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Bubble 3D
    pub bubble_3d: Option<bool>,
    /// Bubble scale percentage
    pub bubble_scale: Option<u32>,
    /// Show negative bubbles
    pub show_neg_bubbles: Option<bool>,
    /// Size represents
    pub size_represents: Option<SizeRepresents>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Size represents mode.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SizeRepresents {
    /// `area`: the bubble-size value is proportional to the bubble's area.
    #[default]
    Area,
    /// `w`: the bubble-size value is proportional to the bubble's width (diameter).
    W,
}

/// Radar chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecRadarChart {
    /// Radar style
    pub radar_style: Option<RadarStyle>,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Radar style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum RadarStyle {
    /// `filled`: the area enclosed by each series is filled.
    Filled,
    /// `marker`: lines with a marker at each data point.
    Marker,
    /// `standard`: lines only.
    #[default]
    Standard,
}

/// Stock chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecStockChart {
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Drop lines
    pub drop_lines: Option<SpecChartLines>,
    /// Hi-low lines
    pub hi_low_lines: Option<SpecChartLines>,
    /// Up-down bars
    pub up_down_bars: Option<SpecUpDownBars>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Surface chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecSurfaceChart {
    /// Wireframe mode
    pub wireframe: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Band formats
    pub band_fmts: Vec<SpecBandFormat>,
    /// Axis IDs
    pub ax_id: Vec<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

// 3D chart variants (simplified - mostly same as 2D)
/// The `c:bar3DChart` element, modelled with `SpecBarChart`'s fields.
///
/// The 3D-only children `c:gapDepth` and `c:shape` are not modelled.
pub type SpecBar3DChart = SpecBarChart;
/// The `c:line3DChart` element, modelled with `SpecLineChart`'s fields.
///
/// The 3D-only child `c:gapDepth` is not modelled.
pub type SpecLine3DChart = SpecLineChart;
/// The `c:pie3DChart` element, modelled with `SpecPieChart`'s fields.
///
/// `c:pie3DChart` has no `c:firstSliceAng` child, so `first_slice_ang` is unused for it.
pub type SpecPie3DChart = SpecPieChart;
/// The `c:area3DChart` element, modelled with `SpecAreaChart`'s fields.
///
/// The 3D-only child `c:gapDepth` is not modelled.
pub type SpecArea3DChart = SpecAreaChart;
/// The `c:surface3DChart` element, modelled with `SpecSurfaceChart`'s fields.
///
/// The two elements share the same children in the schema.
pub type SpecSurface3DChart = SpecSurfaceChart;

/// Of-pie chart (pie-of-pie, bar-of-pie).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecOfPieChart {
    /// Of-pie type
    pub of_pie_type: OfPieType,
    /// Vary colors by point
    pub vary_colors: Option<bool>,
    /// Series
    pub ser: Vec<SpecSeries>,
    /// Data labels
    pub d_lbls: Option<SpecDataLabels>,
    /// Gap width
    pub gap_width: Option<u16>,
    /// Split type
    pub split_type: Option<SplitType>,
    /// Split position
    pub split_pos: Option<f64>,
    /// Custom split
    pub cust_split: Vec<u32>,
    /// Second pie size
    pub second_pie_size: Option<u16>,
    /// Series lines
    pub ser_lines: Vec<SpecChartLines>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Of-pie type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum OfPieType {
    /// `pie`: pie-of-pie; the secondary chart is a pie.
    #[default]
    Pie,
    /// `bar`: bar-of-pie; the secondary chart is a stacked bar.
    Bar,
}

/// Split type for of-pie.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SplitType {
    /// `auto`: the application chooses which points move to the secondary chart.
    Auto,
    /// `cust`: the points listed in `c:custSplit` (`cust_split`) move to the secondary chart.
    Cust,
    /// `percent`: points whose value is below `c:splitPos` percent of the total move.
    Percent,
    /// `pos`: the last `c:splitPos` points move.
    Pos,
    /// `val`: points whose value is below `c:splitPos` move.
    #[default]
    Val,
}

/// Legend.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecLegend {
    /// Legend position
    pub legend_pos: Option<LegendPos>,
    /// Legend entries
    pub legend_entry: Vec<SpecLegendEntry>,
    /// Layout
    pub layout: Option<SpecLayout>,
    /// Overlay on chart
    pub overlay: Option<bool>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Legend position.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LegendPos {
    /// `b`: below the plot area.
    B,
    /// `l`: left of the plot area.
    L,
    /// `r`: right of the plot area.
    #[default]
    R,
    /// `t`: above the plot area.
    T,
    /// `tr`: in the top-right corner of the chart.
    Tr,
}

/// Legend entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecLegendEntry {
    /// Index
    pub idx: u32,
    /// Delete entry
    pub delete: Option<bool>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

// Note: SpecChartLines is defined in axis.rs to avoid duplication

/// Up-down bars.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecUpDownBars {
    /// Gap width
    pub gap_width: Option<u16>,
    /// Up bars
    pub up_bars: Option<SpecUpDownBar>,
    /// Down bars
    pub down_bars: Option<SpecUpDownBar>,
}

/// Up or down bar.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecUpDownBar {
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
}

/// Data table.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecDataTable {
    /// Show horizontal border
    pub show_horz_border: Option<bool>,
    /// Show vertical border
    pub show_vert_border: Option<bool>,
    /// Show outline
    pub show_outline: Option<bool>,
    /// Show keys
    pub show_keys: Option<bool>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Pivot format.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPivotFormat {
    /// Index
    pub idx: u32,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Text properties
    pub tx_pr: Option<SpecTextProperties>,
    /// Marker
    pub marker: Option<super::SpecMarker>,
    /// Data label
    pub d_lbl: Option<super::SpecDataLabel>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// 3D view.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecView3D {
    /// Rotation X
    pub rot_x: Option<i8>,
    /// Height percent
    pub h_percent: Option<u16>,
    /// Rotation Y
    pub rot_y: Option<u16>,
    /// Depth percent
    pub depth_percent: Option<u16>,
    /// Right angle axes
    pub r_ang_ax: Option<bool>,
    /// Perspective
    pub perspective: Option<u8>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Surface (floor, walls).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecSurface {
    /// Thickness
    pub thickness: Option<u32>,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
    /// Picture options
    pub picture_options: Option<super::SpecPictureOptions>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Band format.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBandFormat {
    /// Index
    pub idx: u32,
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
}
