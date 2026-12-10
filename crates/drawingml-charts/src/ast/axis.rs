//! Axis types

use super::{ShapeProperties, TextProperties};
use serde::{Deserialize, Serialize};

/// Axis definition.
/// Corresponds to various `<c:*Ax>` elements in OOXML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Axis {
    /// `c:catAx`: a category (text) axis.
    Category(CategoryAxis),
    /// `c:valAx`: a numeric value axis.
    Value(Box<ValueAxis>),
    /// `c:dateAx`: a date/time axis.
    Date(DateAxis),
    /// `c:serAx`: the depth (series) axis of a 3D chart.
    Series(SeriesAxis),
}

impl Axis {
    /// The axis ID (`c:axId`), whichever variant this is.
    #[must_use]
    pub fn id(&self) -> u32 {
        match self {
            Self::Category(axis) => axis.id,
            Self::Value(axis) => axis.id,
            Self::Date(axis) => axis.id,
            Self::Series(axis) => axis.id,
        }
    }

    /// The ID of the axis this one crosses (`c:crossAx`), whichever variant this is.
    #[must_use]
    pub fn cross_ax(&self) -> u32 {
        match self {
            Self::Category(axis) => axis.cross_ax,
            Self::Value(axis) => axis.cross_ax,
            Self::Date(axis) => axis.cross_ax,
            Self::Series(axis) => axis.cross_ax,
        }
    }
}

/// Category axis (X-axis for bar charts).
/// Corresponds to `<c:catAx>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategoryAxis {
    /// Unique axis ID
    pub id: u32,
    /// Axis title
    pub title: Option<String>,
    /// Axis title size in hundredths of a point (the title run's `sz`);
    /// `None` writes the 9pt default.
    pub title_font_size: Option<u32>,
    /// Scaling (orientation, log, etc.)
    pub scaling: Scaling,
    /// Whether to delete (hide) this axis
    pub delete: bool,
    /// Axis position
    pub position: AxisPosition,
    /// Number format
    pub number_format: Option<NumberFormat>,
    /// Major tick mark style
    pub major_tick_mark: TickMark,
    /// Minor tick mark style
    pub minor_tick_mark: TickMark,
    /// Tick label position
    pub tick_lbl_pos: TickLabelPosition,
    /// Shape properties for axis line
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties for labels
    pub text_properties: Option<TextProperties>,
    /// ID of crossing axis
    pub cross_ax: u32,
    /// Where this axis crosses the other
    pub crosses: AxisCrosses,
    /// Specific crossing value
    pub crosses_at: Option<f64>,
    /// Auto-select categories
    pub auto: bool,
    /// Label alignment
    pub lbl_algn: LabelAlignment,
    /// Label offset (percentage, 0-1000)
    pub lbl_offset: u16,
    /// Draw a tick label every n categories (`c:tickLblSkip`); `None` = automatic.
    pub tick_lbl_skip: Option<u32>,
    /// Draw a tick mark every n categories (`c:tickMarkSkip`); `None` = automatic.
    pub tick_mark_skip: Option<u32>,
    /// No multi-level labels
    pub no_multi_lvl_lbl: bool,
}

/// Value axis (Y-axis for bar charts).
/// Corresponds to `<c:valAx>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ValueAxis {
    /// Unique axis ID (`c:axId`), referenced by chart `axis_ids` and by `cross_ax`.
    pub id: u32,
    /// Axis title
    pub title: Option<String>,
    /// Axis title size in hundredths of a point (the title run's `sz`);
    /// `None` writes the 9pt default.
    pub title_font_size: Option<u32>,
    /// Scaling (`c:scaling`): orientation and explicit min/max.
    pub scaling: Scaling,
    /// `c:delete`: when `true` the axis is hidden and the layout engine skips it.
    pub delete: bool,
    /// Side of the plot area the axis is drawn on (`c:axPos`).
    pub position: AxisPosition,
    /// Whether to show major gridlines
    pub major_gridlines: bool,
    /// Tick label number format (`c:numFmt`); `None` omits the element.
    pub number_format: Option<NumberFormat>,
    /// Major tick mark style (`c:majorTickMark`).
    pub major_tick_mark: TickMark,
    /// Minor tick mark style (`c:minorTickMark`).
    pub minor_tick_mark: TickMark,
    /// Tick label position (`c:tickLblPos`).
    pub tick_lbl_pos: TickLabelPosition,
    /// Shape properties for the axis line (`c:spPr`).
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties for tick labels (`c:txPr`).
    pub text_properties: Option<TextProperties>,
    /// ID of the axis this one crosses (`c:crossAx`).
    pub cross_ax: u32,
    /// Where this axis crosses `cross_ax` (`c:crosses`).
    pub crosses: AxisCrosses,
    /// Explicit crossing value on `cross_ax` (`c:crossesAt`); `None` defers to `crosses`.
    pub crosses_at: Option<f64>,
    /// Where bars are placed relative to tick marks
    pub cross_between: CrossBetween,
    /// Major unit (interval between major gridlines)
    pub major_unit: Option<f64>,
    /// Minor unit
    pub minor_unit: Option<f64>,
    /// Display units (thousands, millions, etc.)
    pub display_units: Option<DisplayUnits>,
}

/// Date axis.
/// Corresponds to `<c:dateAx>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DateAxis {
    /// Unique axis ID (`c:axId`), referenced by chart `axis_ids` and by `cross_ax`.
    pub id: u32,
    /// Scaling (`c:scaling`): orientation and explicit min/max.
    pub scaling: Scaling,
    /// `c:delete`: when `true` the axis is hidden and the layout engine skips it.
    pub delete: bool,
    /// Side of the plot area the axis is drawn on (`c:axPos`).
    pub position: AxisPosition,
    /// Tick label number format (`c:numFmt`); `None` omits the element.
    pub number_format: Option<NumberFormat>,
    /// Major tick mark style (`c:majorTickMark`).
    pub major_tick_mark: TickMark,
    /// Minor tick mark style (`c:minorTickMark`).
    pub minor_tick_mark: TickMark,
    /// Tick label position (`c:tickLblPos`).
    pub tick_lbl_pos: TickLabelPosition,
    /// Shape properties for the axis line (`c:spPr`).
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties for tick labels (`c:txPr`).
    pub text_properties: Option<TextProperties>,
    /// ID of the axis this one crosses (`c:crossAx`).
    pub cross_ax: u32,
    /// Where this axis crosses `cross_ax` (`c:crosses`).
    pub crosses: AxisCrosses,
    /// Explicit crossing value on `cross_ax` (`c:crossesAt`); `None` defers to `crosses`.
    pub crosses_at: Option<f64>,
    /// `c:auto`: let the application choose between a date and a text axis from the data.
    pub auto: bool,
    /// Label distance from the axis as a percentage of the default, 0-1000 (`c:lblOffset`).
    pub lbl_offset: u16,
    /// Base time unit
    pub base_time_unit: TimeUnit,
    /// Major time unit
    pub major_time_unit: TimeUnit,
    /// Major unit value
    pub major_unit: Option<f64>,
    /// Minor time unit
    pub minor_time_unit: TimeUnit,
    /// Minor unit value
    pub minor_unit: Option<f64>,
}

/// Series axis (for 3D charts).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeriesAxis {
    /// Unique axis ID (`c:axId`), referenced by chart `axis_ids` and by `cross_ax`.
    pub id: u32,
    /// Scaling (`c:scaling`): orientation and explicit min/max.
    pub scaling: Scaling,
    /// `c:delete`: when `true` the axis is hidden and the layout engine skips it.
    pub delete: bool,
    /// Side of the plot area the axis is drawn on (`c:axPos`).
    pub position: AxisPosition,
    /// Tick label number format (`c:numFmt`); `None` omits the element.
    pub number_format: Option<NumberFormat>,
    /// Major tick mark style (`c:majorTickMark`).
    pub major_tick_mark: TickMark,
    /// Minor tick mark style (`c:minorTickMark`).
    pub minor_tick_mark: TickMark,
    /// Tick label position (`c:tickLblPos`).
    pub tick_lbl_pos: TickLabelPosition,
    /// Shape properties for the axis line (`c:spPr`).
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties for tick labels (`c:txPr`).
    pub text_properties: Option<TextProperties>,
    /// ID of the axis this one crosses (`c:crossAx`).
    pub cross_ax: u32,
    /// Where this axis crosses `cross_ax` (`c:crosses`).
    pub crosses: AxisCrosses,
    /// Draw a tick label every n categories (`c:tickLblSkip`); `None` = automatic.
    pub tick_lbl_skip: Option<u32>,
    /// Draw a tick mark every n categories (`c:tickMarkSkip`); `None` = automatic.
    pub tick_mark_skip: Option<u32>,
}

/// Axis scaling properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scaling {
    /// Axis direction
    pub orientation: Orientation,
    /// Logarithmic base (if log scale)
    pub log_base: Option<f64>,
    /// Maximum value (explicit)
    pub max: Option<f64>,
    /// Minimum value (explicit)
    pub min: Option<f64>,
}

impl Scaling {
    /// Check if axis uses explicit bounds.
    #[must_use]
    pub const fn has_explicit_bounds(&self) -> bool {
        self.min.is_some() || self.max.is_some()
    }
}

/// Axis orientation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    /// Normal direction (min to max)
    #[default]
    MinMax,
    /// Reversed direction (max to min)
    MaxMin,
}

/// Axis position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisPosition {
    /// Bottom of plot area
    #[default]
    Bottom,
    /// Left of plot area
    Left,
    /// Right of plot area
    Right,
    /// Top of plot area
    Top,
}

/// Number format for axis labels.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NumberFormat {
    /// Excel-style format code
    pub format_code: String,
    /// Whether format is linked to source
    pub source_linked: bool,
}

/// Tick mark style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TickLabelPosition {
    /// High end of axis
    High,
    /// Low end of axis
    Low,
    /// Next to axis
    #[default]
    NextTo,
    /// No labels
    None,
}

/// Where axis crosses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisCrosses {
    /// Cross at zero
    #[default]
    AutoZero,
    /// Cross at maximum
    Max,
    /// Cross at minimum
    Min,
}

/// Where bars are placed relative to tick marks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossBetween {
    /// Bars between tick marks
    #[default]
    Between,
    /// Bars centered on tick marks
    MidCat,
}

/// Label alignment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LabelAlignment {
    /// `ctr`: labels centered on the tick mark.
    #[default]
    Center,
    /// `l`: labels left-aligned to the tick mark.
    Left,
    /// `r`: labels right-aligned to the tick mark.
    Right,
}

/// Time unit for date axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeUnit {
    /// OOXML `days`.
    #[default]
    Days,
    /// OOXML `months`.
    Months,
    /// OOXML `years`.
    Years,
}

/// Display units for large values.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DisplayUnits {
    /// Built-in unit
    pub built_in_unit: Option<BuiltInUnit>,
    /// Custom unit value
    pub cust_unit: Option<f64>,
    /// Display unit label
    pub disp_units_lbl: Option<DisplayUnitsLabel>,
}

/// Built-in divisor for value axis labels (`c:builtInUnit`).
///
/// Carried in the AST only: this crate's parser and serializer do not read or
/// write `c:dispUnits`; the tokens below are the OOXML `ST_BuiltInUnit` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuiltInUnit {
    /// `hundreds`: labels show the value divided by 10^2.
    Hundreds,
    /// `thousands`: labels show the value divided by 10^3.
    Thousands,
    /// `tenThousands`: labels show the value divided by 10^4.
    TenThousands,
    /// `hundredThousands`: labels show the value divided by 10^5.
    HundredThousands,
    /// `millions`: labels show the value divided by 10^6.
    Millions,
    /// `tenMillions`: labels show the value divided by 10^7.
    TenMillions,
    /// `hundredMillions`: labels show the value divided by 10^8.
    HundredMillions,
    /// `billions`: labels show the value divided by 10^9.
    Billions,
    /// `trillions`: labels show the value divided by 10^12.
    Trillions,
}

/// The `c:dispUnitsLbl` element: the caption beside a value axis naming its display unit.
///
/// Carried in the AST only; not read or written by this crate's parser or serializer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DisplayUnitsLabel {
    /// Caption text (`c:tx`); `None` lets the application generate it from the unit.
    pub text: Option<String>,
    /// Fill and outline of the caption box (`c:spPr`).
    pub shape_properties: Option<ShapeProperties>,
    /// Font and paragraph formatting of the caption (`c:txPr`).
    pub text_properties: Option<TextProperties>,
}
