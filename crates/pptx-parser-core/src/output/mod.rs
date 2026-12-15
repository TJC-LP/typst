//! Output serialization for parsed PPTX templates
//!
//! This module provides serialization to CBOR (for WASM plugin) and Typst code (for CLI export).
//! Both use the same resolved template representation with pre-computed values:
//! - Scheme colors → RGB hex
//! - Font schemes → resolved font names
//! - Placeholder styles merged with master styles (per OOXML spec)

mod cbor;
mod types;
mod typst_code;

pub use cbor::to_cbor_bytes;
pub use types::*;
pub use typst_code::to_typst_data_code;
