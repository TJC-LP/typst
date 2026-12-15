//! Root chart space element.

use serde::{Deserialize, Serialize};

use super::{Extensions, SpecChart, SpecRelId, SpecShapeProperties, SpecTextProperties};

/// Root chart element.
///
/// Corresponds to `<c:chartSpace>` which is the root element of chart.xml files.
/// This is the main entry point for parsing and serializing charts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecChartSpace {
    // === Required elements ===
    /// The chart definition (boxed to reduce stack usage)
    pub chart: Box<SpecChart>,

    // === Optional elements in document order ===
    /// Use 1904 date system
    pub date1904: Option<bool>,

    /// Language
    pub lang: Option<String>,

    /// Rounded corners on chart frame
    pub rounded_corners: Option<bool>,

    /// Chart style index
    pub style: Option<u32>,

    /// Color map override
    pub clr_map_ovr: Option<SpecColorMapOverride>,

    /// Pivot source
    pub pivot_source: Option<SpecPivotSource>,

    /// Protection settings
    pub protection: Option<SpecProtection>,

    /// External data reference
    pub external_data: Option<SpecExternalData>,

    /// Print settings
    pub print_settings: Option<SpecPrintSettings>,

    /// User shapes reference
    pub user_shapes: Option<SpecRelId>,

    // === Shape and text properties ===
    /// Shape properties for chart frame
    pub sp_pr: Option<SpecShapeProperties>,

    /// Text properties (default text style)
    pub tx_pr: Option<SpecTextProperties>,

    // === Extension elements ===
    /// Extension list for unknown/future elements
    pub ext_lst: Extensions,

    // === XML metadata for round-trip ===
    /// All xmlns declarations (prefix, URI pairs)
    pub namespaces: Vec<(String, String)>,
}

impl SpecChartSpace {
    /// Create a new empty chart space.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the chart.
    #[must_use]
    pub fn with_chart(mut self, chart: SpecChart) -> Self {
        self.chart = Box::new(chart);
        self
    }

    /// Add a namespace declaration.
    #[must_use]
    pub fn with_namespace(
        mut self,
        prefix: impl Into<String>,
        uri: impl Into<String>,
    ) -> Self {
        self.namespaces.push((prefix.into(), uri.into()));
        self
    }
}

/// Color map override.
///
/// Allows overriding the theme's color mapping for this chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecColorMapOverride {
    /// Background 1 color mapping
    pub bg1: Option<String>,
    /// Text 1 color mapping
    pub tx1: Option<String>,
    /// Background 2 color mapping
    pub bg2: Option<String>,
    /// Text 2 color mapping
    pub tx2: Option<String>,
    /// `accent1` attribute: theme scheme color (e.g. `accent1`, `dk2`) the `accent1` slot maps to.
    pub accent1: Option<String>,
    /// `accent2` attribute: theme scheme color (e.g. `accent2`, `dk2`) the `accent2` slot maps to.
    pub accent2: Option<String>,
    /// `accent3` attribute: theme scheme color (e.g. `accent3`, `dk2`) the `accent3` slot maps to.
    pub accent3: Option<String>,
    /// `accent4` attribute: theme scheme color (e.g. `accent4`, `dk2`) the `accent4` slot maps to.
    pub accent4: Option<String>,
    /// `accent5` attribute: theme scheme color (e.g. `accent5`, `dk2`) the `accent5` slot maps to.
    pub accent5: Option<String>,
    /// `accent6` attribute: theme scheme color (e.g. `accent6`, `dk2`) the `accent6` slot maps to.
    pub accent6: Option<String>,
    /// Hyperlink color mapping
    pub hlink: Option<String>,
    /// Followed hyperlink color mapping
    pub fol_hlink: Option<String>,
}

/// Pivot table source.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPivotSource {
    /// Pivot table name
    pub name: String,
    /// Format ID
    pub fmt_id: Option<u32>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Chart protection settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecProtection {
    /// Chart is locked
    pub chart_object: Option<bool>,
    /// Data is locked
    pub data: Option<bool>,
    /// Formatting is locked
    pub formatting: Option<bool>,
    /// Selection is locked
    pub selection: Option<bool>,
    /// User interface is locked
    pub user_interface: Option<bool>,
}

/// External data reference.
///
/// Links to an embedded Excel workbook for chart data.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecExternalData {
    /// Relationship ID (r:id) - preserved exactly
    pub r_id: String,
    /// Auto-update on open
    pub auto_update: Option<bool>,
}

/// Print settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPrintSettings {
    /// Header/footer
    pub header_footer: Option<SpecHeaderFooter>,
    /// Page margins
    pub page_margins: Option<SpecPageMargins>,
    /// Page setup
    pub page_setup: Option<SpecPageSetup>,
}

/// Header/footer for printing.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecHeaderFooter {
    /// Odd header
    pub odd_header: Option<String>,
    /// Odd footer
    pub odd_footer: Option<String>,
    /// Even header
    pub even_header: Option<String>,
    /// Even footer
    pub even_footer: Option<String>,
    /// First header
    pub first_header: Option<String>,
    /// First footer
    pub first_footer: Option<String>,
    /// Align with margins
    pub align_with_margins: Option<bool>,
    /// Different odd/even
    pub different_odd_even: Option<bool>,
    /// Different first
    pub different_first: Option<bool>,
}

/// Page margins for printing.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SpecPageMargins {
    /// Left margin
    pub l: f64,
    /// Right margin
    pub r: f64,
    /// Top margin
    pub t: f64,
    /// Bottom margin
    pub b: f64,
    /// Header margin
    pub header: f64,
    /// Footer margin
    pub footer: f64,
}

/// Page setup for printing.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPageSetup {
    /// Paper size
    pub paper_size: Option<u32>,
    /// Paper height
    pub paper_height: Option<String>,
    /// Paper width
    pub paper_width: Option<String>,
    /// First page number
    pub first_page_number: Option<u32>,
    /// Orientation
    pub orientation: Option<PageOrientation>,
    /// Black and white
    pub black_and_white: Option<bool>,
    /// Draft mode
    pub draft: Option<bool>,
    /// Use first page number
    pub use_first_page_number: Option<bool>,
    /// Horizontal DPI
    pub horizontal_dpi: Option<u32>,
    /// Vertical DPI
    pub vertical_dpi: Option<u32>,
    /// Copies
    pub copies: Option<u32>,
}

/// Page orientation.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PageOrientation {
    /// `default`: leave orientation to the printer's default.
    #[default]
    Default,
    /// `landscape`: landscape.
    Landscape,
    /// `portrait`: portrait.
    Portrait,
}
