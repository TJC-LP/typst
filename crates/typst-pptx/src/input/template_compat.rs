//! Compatibility layer for pptx-parser-core
//!
//! This module provides:
//! - Type conversions between `pptx_parser_core` types and model/exporter seams
//! - File-based parsing wrapper (`parse_template`)
//! - Utility functions for ZIP archive access

use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;

use crate::model::{
    Point as ModelPoint, Rect as ModelRect, Rgb as ModelRgb, Size as ModelSize,
};

/// Placeholder fill keys exactly as the Typst package exposes them.
pub use pptx_parser_core::output::placeholder_keys;
/// Re-export all pptx-parser-core types for convenience
pub use pptx_parser_core::{
    // Types
    ColorScheme,
    EMU_PER_POINT,
    FontScheme,
    FontSchemeRef,
    FooterTemplate,
    Frame,
    GradientColor,
    LineStroke,
    MasterShapeType,
    MasterTextStyles,
    ParsedBackground,
    ParsedLayout,
    ParsedMaster,
    ParsedMasterShape,
    ParsedPlaceholder,
    ParsedTemplate,
    ParsedTheme,
    PlaceholderColor,
    PlaceholderListStyle,
    PlaceholderParaStyle,
    PlaceholderRunStyle,
    Rgb,
    ShapeFill,
    TemplateMedia,
    // Functions
    dedupe_layout_names,
    emu_to_pt,
    find_layout_index_by_name,
    normalize_layout_name,
    parse_default_table_style_id,
    parse_template_from_bytes,
    parse_template_passthrough_from_bytes,
    resolve_rel_path,
};

// =============================================================================
// Type Conversions
// =============================================================================

/// Convert `pptx_parser_core::Frame` to `crate::model::Rect`.
#[must_use]
pub const fn frame_to_rect(f: &pptx_parser_core::Frame) -> ModelRect {
    ModelRect::from_origin_size(
        ModelPoint { x_pt: f.x_pt, y_pt: f.y_pt },
        ModelSize { w_pt: f.w_pt, h_pt: f.h_pt },
    )
}

/// Convert `pptx_parser_core::Rgb` to `crate::model::Rgb`.
#[must_use]
pub const fn rgb_to_model(c: &pptx_parser_core::Rgb) -> ModelRgb {
    ModelRgb { r: c.0, g: c.1, b: c.2 }
}

/// Convert `crate::model::Rect` to `pptx_parser_core::Frame`.
#[must_use]
pub const fn rect_to_parser(f: &ModelRect) -> pptx_parser_core::Frame {
    pptx_parser_core::Frame {
        x_pt: f.origin.x_pt,
        y_pt: f.origin.y_pt,
        w_pt: f.size.w_pt,
        h_pt: f.size.h_pt,
    }
}

/// Convert `crate::model::Rgb` to `pptx_parser_core::Rgb`.
#[must_use]
pub const fn model_rgb_to_parser(c: &ModelRgb) -> pptx_parser_core::Rgb {
    pptx_parser_core::Rgb(c.r, c.g, c.b)
}

// =============================================================================
// File-based Parsing
// =============================================================================

/// Parse a PPTX/POTX template from a file path.
///
/// This is a convenience wrapper around `parse_template_from_bytes` that
/// handles file I/O with anyhow error handling.
///
/// # Arguments
/// * `path` - Path to the .pptx or .potx file
///
/// # Errors
/// Returns an error if the file cannot be read or parsed.
pub fn parse_template(path: &Path) -> Result<ParsedTemplate> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read template: {}", path.display()))?;
    parse_template_from_bytes(&bytes)
        .map_err(|e| anyhow::anyhow!("Failed to parse template: {e}"))
}

// =============================================================================
// ZIP Archive Utilities
// =============================================================================

/// Read a file from a ZIP archive as a string.
///
/// This is a public helper for modules that need to read from PPTX archives
/// (which are ZIP files).
///
/// # Errors
/// Returns an error if the file is missing from the archive or cannot be read.
pub fn read_archive_file<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    path: &str,
) -> Result<String> {
    let mut file = archive
        .by_name(path)
        .with_context(|| format!("Missing file in archive: {path}"))?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    Ok(contents)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use super::*;

    #[test]
    fn test_frame_conversion() {
        let parser_frame =
            pptx_parser_core::Frame { x_pt: 10.0, y_pt: 20.0, w_pt: 100.0, h_pt: 50.0 };
        let rect = frame_to_rect(&parser_frame);
        assert_eq!(rect.origin.x_pt, 10.0);
        assert_eq!(rect.origin.y_pt, 20.0);
        assert_eq!(rect.size.w_pt, 100.0);
        assert_eq!(rect.size.h_pt, 50.0);
    }

    #[test]
    fn test_rgb_conversion() {
        let parser_rgb = pptx_parser_core::Rgb(255, 128, 64);
        let model_rgb = rgb_to_model(&parser_rgb);
        assert_eq!(model_rgb.r, 255);
        assert_eq!(model_rgb.g, 128);
        assert_eq!(model_rgb.b, 64);
    }
}
