use crate::core::config::default_layout_tuning;

/// Configuration options for deck building and export orchestration.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // Config flags are naturally boolean
pub struct DeckBuildOptions {
    /// Enable body placeholder fill on Title+Body slides
    pub fill_body_placeholder: bool,

    /// Include bulleted lists in body placeholder (requires `fill_body_placeholder`)
    pub include_lists_in_body: bool,

    /// Typst fidelity mode: preserve exact Typst positions, sizes, and alignment.
    /// When enabled, titles render as absolute textboxes (not placeholder fills).
    /// Default: true (enabled for non-templated conversions)
    pub typst_fidelity_mode: bool,

    /// Default font size in points for text without explicit sizing.
    /// Used when AST elements don't have explicit size (e.g., inheriting from #set text(size: ...)).
    /// Default: 12.0 (template mode, where the master slide provides sizing).
    /// Non-template fallbacks in builder modules use 24.0 for presentation-sized text.
    pub default_font_size_pt: f64,

    /// Maximum Y-axis distance (pt) to merge runs into same paragraph
    pub paragraph_merge_y_epsilon_pt: f64,

    /// Maximum X-axis distance (pt) to merge runs into same paragraph
    pub paragraph_merge_x_epsilon_pt: f64,

    /// Base directory for resolving relative image paths (file's parent directory)
    pub media_base_dir: Option<std::path::PathBuf>,

    /// Project root for resolving Typst `/`-prefixed paths (from --root flag)
    /// When set, paths like `/examples/foo.png` resolve relative to this directory.
    pub project_root: Option<std::path::PathBuf>,

    /// Default DPI for converting image pixel dimensions to points
    pub default_image_dpi: u32,

    /// Preserve image aspect ratio when sizing
    pub preserve_image_aspect: bool,

    /// Horizontal position bias for generated text boxes (points).
    /// Positive values move text boxes to the right.
    /// Useful for calibrating Typst introspection text-origin differences vs `PowerPoint` rendering.
    pub text_x_bias_pt: f64,

    /// Vertical position bias for generated text boxes (points).
    /// Positive values move text boxes down.
    /// Useful for calibrating Typst introspection text-origin differences vs `PowerPoint` rendering.
    pub text_y_bias_pt: f64,

    /// Template configuration for using PPTX/POTX templates
    pub template: Option<TemplateConfig>,

    /// Use template table styles instead of hardcoded styling.
    /// When true, header rows won't get hardcoded gray fill - they inherit from tableStyleId.
    /// Default: false (backward compatible - uses hardcoded styling)
    pub use_template_table_styles: bool,
}

/// Template configuration for deck building
#[derive(Clone, Debug)]
pub struct TemplateConfig {
    /// Path to the PPTX or POTX template file
    pub path: std::path::PathBuf,
    /// Default layout to use for slides without explicit layout
    pub default_layout: Option<LayoutSelector>,
}

/// Select a layout by name or index
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutSelector {
    /// Select layout by name (e.g., "Title and Content")
    ByName(String),
    /// Select layout by index (0-based)
    ByIndex(usize),
}

impl Default for DeckBuildOptions {
    fn default() -> Self {
        let tuning = default_layout_tuning();
        Self {
            fill_body_placeholder: false, // Safe default: preserve existing behavior
            include_lists_in_body: false, // Keep lists as separate textboxes by default
            typst_fidelity_mode: true,    // Preserve Typst styling by default
            default_font_size_pt: 12.0, // Template-mode default; non-template fallbacks use 24.0
            paragraph_merge_y_epsilon_pt: tuning.paragraph_merge_y_epsilon_pt,
            paragraph_merge_x_epsilon_pt: tuning.paragraph_merge_x_epsilon_pt,
            media_base_dir: None, // Will be set to input file's directory by CLI
            project_root: None,   // Will be set to --root by CLI (for /path resolution)
            default_image_dpi: 96, // Standard screen DPI
            preserve_image_aspect: true, // Maintain original aspect ratios
            text_x_bias_pt: 0.0,
            text_y_bias_pt: 0.0,
            template: None,                   // No template by default
            use_template_table_styles: false, // Backward compatible: use hardcoded styling
        }
    }
}
