//! `PowerPoint` (PPTX) output generation

pub(crate) mod export_context;
pub(crate) mod export_package;
pub(crate) mod master_layout_writer;
mod notes;
pub(crate) mod payload_types;
pub(crate) mod slide_writer;
pub(crate) mod template_types;
#[doc(hidden)]
pub mod templates;
#[doc(hidden)]
pub mod validate;
#[doc(hidden)]
pub mod writer;

pub use export_package::{PreparedPptxExport, PreparedTemplateArtifacts};
pub use payload_types::Media;
pub use template_types::{
    Background, BodyLevelStyle, ColorSchemeSpec, LayoutSpec, MasterSpec,
    PlaceholderDefaultStyle, PlaceholderKind, PlaceholderSpec, TemplatePassthrough,
    TemplateSource, ThemeSpec,
};
pub use writer::{export_deck_model, export_prepared_deck_model};

// Exporter-local IR geometry, reachable for integration tests that construct
// `PreparedPptxExport` with template artifacts. Not part of the documented API;
// it disappears when the exporter lowers `DeckModel` directly.
#[doc(hidden)]
pub use super::ir::Frame;
