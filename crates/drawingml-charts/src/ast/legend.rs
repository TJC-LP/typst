//! Legend and data label types

use super::{Layout, ShapeProperties, TextProperties};
use serde::{Deserialize, Serialize};

/// Chart legend.
/// Corresponds to `<c:legend>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Legend {
    /// Legend position
    pub position: LegendPosition,
    /// Manual layout
    pub layout: Option<Layout>,
    /// Whether legend overlaps plot area
    pub overlay: bool,
    /// Shape properties
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties
    pub text_properties: Option<TextProperties>,
    /// Individual legend entries
    pub legend_entries: Vec<LegendEntry>,
}

/// Legend position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LegendPosition {
    /// Bottom of chart
    #[default]
    Bottom,
    /// Left of chart
    Left,
    /// Right of chart
    Right,
    /// Top of chart
    Top,
    /// Top-right corner
    TopRight,
}

/// Individual legend entry customization.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LegendEntry {
    /// Index of series this entry represents
    pub idx: u32,
    /// Whether to delete (hide) this entry
    pub delete: bool,
    /// Text properties override
    pub text_properties: Option<TextProperties>,
}

/// Data labels configuration.
/// Corresponds to `<c:dLbls>` in OOXML.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataLabels {
    /// Number format
    pub number_format: Option<DataLabelNumberFormat>,
    /// Shape properties for label background
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties
    pub text_properties: Option<TextProperties>,
    /// Label position
    pub position: DataLabelPosition,
    /// Show legend key (color swatch)
    pub show_legend_key: bool,
    /// Show value
    pub show_val: bool,
    /// Show category name
    pub show_cat_name: bool,
    /// Show series name
    pub show_ser_name: bool,
    /// Show percentage (pie/doughnut)
    pub show_percent: bool,
    /// Show bubble size
    pub show_bubble_size: bool,
    /// Separator between label parts
    pub separator: Option<String>,
    /// Show leader lines (pie charts)
    pub show_leader_lines: bool,
    /// Leader line properties
    pub leader_lines: Option<ShapeProperties>,
    /// Individual data label overrides
    pub data_label: Vec<DataLabel>,
}

/// Number format for data labels.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataLabelNumberFormat {
    /// Format code
    pub format_code: String,
    /// Whether linked to source
    pub source_linked: bool,
}

/// Data label position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataLabelPosition {
    /// Best fit (auto)
    #[default]
    BestFit,
    /// Below data point
    Bottom,
    /// Center of data point
    Center,
    /// Inside base of bar
    InsideBase,
    /// Inside end of bar
    InsideEnd,
    /// Left of data point
    Left,
    /// Outside end of bar
    OutsideEnd,
    /// Right of data point
    Right,
    /// Above data point
    Top,
}

/// Individual data label override.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataLabel {
    /// Data point index
    pub idx: u32,
    /// Delete (hide) this label
    pub delete: Option<bool>,
    /// Layout override
    pub layout: Option<Layout>,
    /// Custom label text
    pub tx: Option<DataLabelText>,
    /// Number format override
    pub number_format: Option<DataLabelNumberFormat>,
    /// Shape properties override
    pub shape_properties: Option<ShapeProperties>,
    /// Text properties override
    pub text_properties: Option<TextProperties>,
    /// Position override
    pub position: Option<DataLabelPosition>,
    /// Show legend key
    pub show_legend_key: Option<bool>,
    /// Show value
    pub show_val: Option<bool>,
    /// Show category name
    pub show_cat_name: Option<bool>,
    /// Show series name
    pub show_ser_name: Option<bool>,
    /// Show percentage
    pub show_percent: Option<bool>,
    /// Show bubble size
    pub show_bubble_size: Option<bool>,
    /// Separator
    pub separator: Option<String>,
}

/// Custom text for a data label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataLabelText {
    /// Rich text (inline definition)
    Rich(TextProperties),
    /// String reference (from external data)
    StrRef(super::StringReference),
}
