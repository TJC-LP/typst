//! Core configuration and tuning knobs shared across layout/build steps.

// ═══════════════════════════════════════════════════════════════
// SLIDE DIMENSIONS
// ═══════════════════════════════════════════════════════════════

/// Standard 16:9 slide width in points (10 inches at 96 DPI → 960pt at 72 DPI)
pub const SLIDE_WIDTH_PT: f64 = 960.0;

/// Standard 16:9 slide height in points (5.625 inches at 96 DPI → 540pt at 72 DPI)
pub const SLIDE_HEIGHT_PT: f64 = 540.0;

// ═══════════════════════════════════════════════════════════════
// UNIT CONVERSION CONSTANTS
// ═══════════════════════════════════════════════════════════════

/// EMU (English Metric Units) per inch - OOXML standard
pub const EMU_PER_INCH: f64 = 914_400.0;

/// Points per inch (standard typographic unit)
pub const POINTS_PER_INCH: f64 = 72.0;

/// EMU per point (derived: 914400 / 72 = 12700)
pub const EMU_PER_PT: f64 = EMU_PER_INCH / POINTS_PER_INCH;

/// Standard screen DPI for pixel-to-point conversion
pub const DEFAULT_IMAGE_DPI: u32 = 96;

// ═══════════════════════════════════════════════════════════════
// TEXT LAYOUT CONSTANTS
// ═══════════════════════════════════════════════════════════════

/// Estimated character width as fraction of font size (for width calculations)
pub const CHAR_WIDTH_FACTOR: f64 = 0.5;

/// Line height multiplier (for estimating text box heights)
pub const LINE_HEIGHT_FACTOR: f64 = 1.2;

/// Default font for generated text
pub const DEFAULT_FONT: &str = "Calibri";

// ═══════════════════════════════════════════════════════════════
// SLIDE LAYOUT TUNING
// ═══════════════════════════════════════════════════════════════

/// Slide layout tuning constants (points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutTuning {
    pub header_to_body_buffer_pt: f64,
    pub paragraph_spacing_pt: f64,
    pub list_item_height_pt: f64,
    pub indent_per_level_pt: f64,
    pub min_title_height_pt: f64,
    pub side_margin_pt: f64,
    pub paragraph_merge_y_epsilon_pt: f64,
    pub paragraph_merge_x_epsilon_pt: f64,
}

impl LayoutTuning {
    /// Default tuning values tuned for 16:9 slides and 24pt body text.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            header_to_body_buffer_pt: 20.0,
            paragraph_spacing_pt: 12.0,
            list_item_height_pt: 28.0,
            indent_per_level_pt: 18.0,
            min_title_height_pt: 24.0,
            side_margin_pt: 72.0,
            paragraph_merge_y_epsilon_pt: 6.0,
            paragraph_merge_x_epsilon_pt: 18.0,
        }
    }
}

impl Default for LayoutTuning {
    fn default() -> Self {
        Self::new()
    }
}

/// Obtain the default layout tuning.
#[must_use]
pub fn default_layout_tuning() -> LayoutTuning {
    LayoutTuning::default()
}
