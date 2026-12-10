//! Options that control how a deck is written to a `.pptx` package.

/// Default pixel density (dots per inch) for rasterized output.
///
/// Used by [`ExportOptions::raster_dpi`] and by the vector-geometry raster
/// fallback (`input::position::PositionOptions`), so both agree unless a
/// caller overrides one of them.
pub const DEFAULT_RASTER_DPI: u32 = 192;

/// Writer-side options for PPTX export.
///
/// Build-side behaviour (template selection, body fill, DPI for image sizing)
/// lives in [`crate::DeckBuildOptions`]; these options only affect package
/// assembly.
#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Slide size override as `(width, height)` in points.
    ///
    /// `None` keeps the deck's own size: the template's `p:sldSz` when a
    /// template is loaded, otherwise the 960 × 540 pt (16:9) default.
    pub slide_size_pt: Option<(f64, f64)>,
    /// Default font family name.
    ///
    /// Not consulted by the current PPTX writer; retained so existing callers
    /// keep compiling.
    pub default_font: String,
    /// Pixel density for rasterized content. The `convert_typst_*` entry
    /// points forward this to the vector-geometry raster fallback:
    /// curve shapes `PowerPoint` has no preset for are rendered at
    /// `raster_dpi / 72` pixels per point.
    pub raster_dpi: u32,
    /// JPEG re-encoding quality (1–100).
    ///
    /// Not consulted by the current PPTX writer; retained so existing callers
    /// keep compiling.
    pub jpeg_quality: Option<u8>,
    /// RFC3339 timestamp used for core.xml created/modified fields.
    ///
    /// `None` uses the build clock: `SOURCE_DATE_EPOCH` when set (reproducible
    /// builds), otherwise the wall clock.
    pub core_timestamp_iso: Option<String>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            slide_size_pt: None,
            default_font: "Calibri".to_string(),
            raster_dpi: DEFAULT_RASTER_DPI,
            jpeg_quality: None,
            core_timestamp_iso: None,
        }
    }
}
