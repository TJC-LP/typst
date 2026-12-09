//! `DrawingML` chart serializer.
//!
//! Serializes spec-faithful AST back to `DrawingML` XML.
//! Supports round-trip fidelity with near byte-level preservation.

mod chart;

pub use chart::serialize_chart_xml;
