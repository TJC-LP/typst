//! Exporter-local IR types (points). Convert to EMU in writer.
//!
//! These types are transitional scaffolding slated for removal.
//! They exist to decouple the PPTX writer from `DeckModel` during
//! the migration — new code should target model types directly.

mod items;
mod text;

pub use items::*;
pub use text::*;

use serde::Deserialize;

pub type Pt = f64;

/// Axis-aligned rectangle on the slide, in points from the top-left corner.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct Frame {
    /// Left edge in points.
    pub x_pt: Pt,
    /// Top edge in points.
    pub y_pt: Pt,
    /// Width in points.
    pub w_pt: Pt,
    /// Height in points.
    pub h_pt: Pt,
}

pub type MediaId = usize;
pub type ChartId = usize;
