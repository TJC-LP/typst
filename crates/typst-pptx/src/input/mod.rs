//! Input processing: Typst AST extraction, position mapping, and deck building

mod build_options;
pub(crate) mod builders;
#[doc(hidden)]
pub mod chart_builder;
#[doc(hidden)]
pub mod position;
#[doc(hidden)]
pub mod template_compat;

// Re-export commonly used types
pub use build_options::{DeckBuildOptions, LayoutSelector, TemplateConfig};
