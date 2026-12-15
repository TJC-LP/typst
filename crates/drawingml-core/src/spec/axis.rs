//! Axis types for `DrawingML` charts.
//!
//! `DrawingML` defines 4 axis types: Category, Value, Date, and Series.
//! Each has slightly different properties but shares core attributes.

use serde::{Deserialize, Serialize};

use super::{
    Extensions, SpecLayout, SpecNumFmt, SpecShapeProperties, SpecTextProperties,
    TickLblPos, TickMark,
};

/// Axis type discriminator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SpecAxis {
    /// Category axis (typically X-axis for bar/line charts)
    CatAx(SpecCatAx),
    /// Value axis (typically Y-axis for bar/line charts)
    ValAx(Box<SpecValAx>),
    /// Date axis (time-based category axis)
    DateAx(Box<SpecDateAx>),
    /// Series axis (for 3D charts)
    SerAx(SpecSerAx),
}

impl SpecAxis {
    /// Get the axis ID.
    #[must_use]
    pub fn ax_id(&self) -> u32 {
        match self {
            Self::CatAx(ax) => ax.ax_id,
            Self::ValAx(ax) => ax.ax_id,
            Self::DateAx(ax) => ax.ax_id,
            Self::SerAx(ax) => ax.ax_id,
        }
    }

    /// Get the crossing axis ID.
    #[must_use]
    pub fn cross_ax(&self) -> u32 {
        match self {
            Self::CatAx(ax) => ax.cross_ax,
            Self::ValAx(ax) => ax.cross_ax,
            Self::DateAx(ax) => ax.cross_ax,
            Self::SerAx(ax) => ax.cross_ax,
        }
    }
}

/// Category axis (catAx).
///
/// Used for non-numeric categories (text labels).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecCatAx {
    /// Unique axis ID
    pub ax_id: u32,

    /// Scaling properties
    pub scaling: SpecScaling,

    /// Whether to delete (hide) the axis
    pub delete: Option<bool>,

    /// Axis position
    pub ax_pos: AxisPos,

    /// Major gridlines
    pub major_gridlines: Option<SpecChartLines>,

    /// Minor gridlines
    pub minor_gridlines: Option<SpecChartLines>,

    /// Axis title (boxed to reduce stack usage)
    pub title: Option<Box<SpecTitle>>,

    /// Number format for labels
    pub num_fmt: Option<SpecNumFmt>,

    /// Major tick mark style
    pub major_tick_mark: Option<TickMark>,

    /// Minor tick mark style
    pub minor_tick_mark: Option<TickMark>,

    /// Tick label position
    pub tick_lbl_pos: Option<TickLblPos>,

    /// Shape properties for axis line
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties for labels (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,

    /// ID of crossing axis
    pub cross_ax: u32,

    /// Where this axis crosses the other axis
    pub crosses: Option<Crosses>,

    /// Specific value where axes cross
    pub crosses_at: Option<f64>,

    /// Auto-select categories
    pub auto: Option<bool>,

    /// Label alignment
    pub lbl_algn: Option<LblAlgn>,

    /// Label offset percentage
    pub lbl_offset: Option<u32>,

    /// Skip interval for labels
    pub tick_lbl_skip: Option<u32>,

    /// Skip interval for tick marks
    pub tick_mark_skip: Option<u32>,

    /// Disable multi-level labels
    pub no_multi_lvl_lbl: Option<bool>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Value axis (valAx).
///
/// Used for numeric values with scaling.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecValAx {
    /// Unique axis ID
    pub ax_id: u32,

    /// Scaling properties
    pub scaling: SpecScaling,

    /// Whether to delete (hide) the axis
    pub delete: Option<bool>,

    /// Axis position
    pub ax_pos: AxisPos,

    /// Major gridlines
    pub major_gridlines: Option<SpecChartLines>,

    /// Minor gridlines
    pub minor_gridlines: Option<SpecChartLines>,

    /// Axis title (boxed to reduce stack usage)
    pub title: Option<Box<SpecTitle>>,

    /// Number format for labels
    pub num_fmt: Option<SpecNumFmt>,

    /// Major tick mark style
    pub major_tick_mark: Option<TickMark>,

    /// Minor tick mark style
    pub minor_tick_mark: Option<TickMark>,

    /// Tick label position
    pub tick_lbl_pos: Option<TickLblPos>,

    /// Shape properties for axis line
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties for labels (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,

    /// ID of crossing axis
    pub cross_ax: u32,

    /// Where this axis crosses the other axis
    pub crosses: Option<Crosses>,

    /// Specific value where axes cross
    pub crosses_at: Option<f64>,

    /// Cross between categories or on categories
    pub cross_between: Option<CrossBetween>,

    /// Major unit (gridline interval)
    pub major_unit: Option<f64>,

    /// Minor unit
    pub minor_unit: Option<f64>,

    /// Display units (thousands, millions, etc.)
    pub disp_units: Option<SpecDispUnits>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Date axis (dateAx).
///
/// Time-based axis with date/time-aware scaling.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDateAx {
    /// Unique axis ID
    pub ax_id: u32,

    /// Scaling properties
    pub scaling: SpecScaling,

    /// Whether to delete (hide) the axis
    pub delete: Option<bool>,

    /// Axis position
    pub ax_pos: AxisPos,

    /// Major gridlines
    pub major_gridlines: Option<SpecChartLines>,

    /// Minor gridlines
    pub minor_gridlines: Option<SpecChartLines>,

    /// Axis title (boxed to reduce stack usage)
    pub title: Option<Box<SpecTitle>>,

    /// Number format for labels
    pub num_fmt: Option<SpecNumFmt>,

    /// Major tick mark style
    pub major_tick_mark: Option<TickMark>,

    /// Minor tick mark style
    pub minor_tick_mark: Option<TickMark>,

    /// Tick label position
    pub tick_lbl_pos: Option<TickLblPos>,

    /// Shape properties for axis line
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties for labels (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,

    /// ID of crossing axis
    pub cross_ax: u32,

    /// Where this axis crosses the other axis
    pub crosses: Option<Crosses>,

    /// Specific value where axes cross
    pub crosses_at: Option<f64>,

    /// Auto date detection
    pub auto: Option<bool>,

    /// Label offset percentage
    pub lbl_offset: Option<u32>,

    /// Base time unit
    pub base_time_unit: Option<TimeUnit>,

    /// Major time unit
    pub major_time_unit: Option<TimeUnit>,

    /// Major unit value
    pub major_unit: Option<f64>,

    /// Minor time unit
    pub minor_time_unit: Option<TimeUnit>,

    /// Minor unit value
    pub minor_unit: Option<f64>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Series axis (serAx).
///
/// Used for 3D charts (depth axis).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecSerAx {
    /// Unique axis ID
    pub ax_id: u32,

    /// Scaling properties
    pub scaling: SpecScaling,

    /// Whether to delete (hide) the axis
    pub delete: Option<bool>,

    /// Axis position
    pub ax_pos: AxisPos,

    /// Major gridlines
    pub major_gridlines: Option<SpecChartLines>,

    /// Minor gridlines
    pub minor_gridlines: Option<SpecChartLines>,

    /// Axis title (boxed to reduce stack usage)
    pub title: Option<Box<SpecTitle>>,

    /// Number format for labels
    pub num_fmt: Option<SpecNumFmt>,

    /// Major tick mark style
    pub major_tick_mark: Option<TickMark>,

    /// Minor tick mark style
    pub minor_tick_mark: Option<TickMark>,

    /// Tick label position
    pub tick_lbl_pos: Option<TickLblPos>,

    /// Shape properties for axis line
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties for labels (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,

    /// ID of crossing axis
    pub cross_ax: u32,

    /// Where this axis crosses the other axis
    pub crosses: Option<Crosses>,

    /// Specific value where axes cross
    pub crosses_at: Option<f64>,

    /// Skip interval for labels
    pub tick_lbl_skip: Option<u32>,

    /// Skip interval for tick marks
    pub tick_mark_skip: Option<u32>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Axis scaling properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecScaling {
    /// Log base for logarithmic scale
    pub log_base: Option<f64>,

    /// Axis orientation
    pub orientation: Option<Orientation>,

    /// Maximum value
    pub max: Option<f64>,

    /// Minimum value
    pub min: Option<f64>,
}

/// Axis orientation.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Orientation {
    /// Maximum to minimum (reversed)
    MaxMin,
    /// Minimum to maximum (normal)
    #[default]
    MinMax,
}

/// Axis position.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AxisPos {
    /// Bottom of chart
    #[default]
    B,
    /// Left of chart
    L,
    /// Right of chart
    R,
    /// Top of chart
    T,
}

/// Where axes cross.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Crosses {
    /// Cross at zero (or min if no zero)
    #[default]
    AutoZero,
    /// Cross at maximum
    Max,
    /// Cross at minimum
    Min,
}

/// Cross between categories mode.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum CrossBetween {
    /// Cross between categories (bars centered)
    #[default]
    Between,
    /// Cross on category (bars at tick marks)
    MidCat,
}

/// Label alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LblAlgn {
    /// Center aligned
    #[default]
    Ctr,
    /// Left aligned
    L,
    /// Right aligned
    R,
}

/// Time unit for date axis.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TimeUnit {
    /// Days
    #[default]
    Days,
    /// Months
    Months,
    /// Years
    Years,
}

/// Display units for value axis.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDispUnits {
    /// Built-in unit
    pub built_in_unit: Option<BuiltInUnit>,

    /// Custom unit value
    pub cust_unit: Option<f64>,

    /// Display units label
    pub disp_units_lbl: Option<SpecDispUnitsLbl>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Built-in display unit.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BuiltInUnit {
    /// `hundreds`: axis values are shown divided by 100.
    Hundreds,
    /// `thousands`: axis values are shown divided by 1,000.
    Thousands,
    /// `tenThousands`: axis values are shown divided by 10,000.
    TenThousands,
    /// `hundredThousands`: axis values are shown divided by 100,000.
    HundredThousands,
    /// `millions`: axis values are shown divided by 1,000,000.
    Millions,
    /// `tenMillions`: axis values are shown divided by 10,000,000.
    TenMillions,
    /// `hundredMillions`: axis values are shown divided by 100,000,000.
    HundredMillions,
    /// `billions`: axis values are shown divided by 1,000,000,000.
    Billions,
    /// `trillions`: axis values are shown divided by 1,000,000,000,000.
    Trillions,
}

/// Display units label.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecDispUnitsLbl {
    /// Layout
    pub layout: Option<SpecLayout>,

    /// Text
    pub tx: Option<SpecTx>,

    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,
}

/// Chart title.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecTitle {
    /// Title text
    pub tx: Option<SpecTx>,

    /// Layout
    pub layout: Option<SpecLayout>,

    /// Overlay on plot area
    pub overlay: Option<bool>,

    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties (boxed to reduce stack usage)
    pub tx_pr: Option<Box<SpecTextProperties>>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Title text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecTx {
    /// Rich text (boxed to reduce stack usage)
    Rich(Box<SpecTextProperties>),

    /// String reference
    StrRef(super::SpecStrRef),
}

/// Chart lines (gridlines, drop lines, etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecChartLines {
    /// Shape properties
    pub sp_pr: Option<SpecShapeProperties>,
}
