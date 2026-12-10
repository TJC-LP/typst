//! `DrawingML` Core - Spec-Faithful Types for ECMA-376 Compliance
//!
//! This crate provides lossless parsing and serialization of `DrawingML` chart XML
//! (ECMA-376 Part 1, Section 21.2). It is designed for round-trip fidelity:
//! the AST mirrors the XML structure exactly, preserving all attributes and
//! supporting unknown elements via passthrough.
//!
//! # Architecture
//!
//! ```text
//! XML bytes → parse_chart_xml() → SpecChartSpace → serialize_chart_xml() → XML bytes
//! ```
//!
//! The `spec` module contains types that mirror the ECMA-376 schema exactly.
//! The `parser` module converts XML to these types with full fidelity.
//! The `serialize` module emits valid `DrawingML` XML from the AST.
//!
//! # Usage
//!
//! ```
//! use drawingml_core::{parse_chart_xml, serialize_chart_xml};
//!
//! # fn main() -> Result<(), String> {
//! // `chart.xml` contents (a PPTX `ppt/charts/chartN.xml` part).
//! let xml = r#"<?xml version="1.0"?>
//! <c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
//!   <c:date1904 val="0"/>
//!   <c:chart><c:plotArea><c:barChart>
//!     <c:barDir val="col"/><c:axId val="123"/>
//!   </c:barChart></c:plotArea></c:chart>
//! </c:chartSpace>"#;
//!
//! let mut chart = parse_chart_xml(xml)?;
//! assert_eq!(chart.date1904, Some(false));
//!
//! // Modify chart...
//! chart.date1904 = Some(true);
//!
//! let xml_output = serialize_chart_xml(&chart)?;
//! assert!(xml_output.contains("c:barDir"));
//! assert!(xml_output.contains(r#"<c:date1904 val="1"/>"#));
//! # Ok(())
//! # }
//! ```
//!
//! # Boundary with `drawingml-charts`
//!
//! Two crates in this workspace parse and serialize the ECMA-376
//! chart subset, deliberately:
//!
//! - **`drawingml-core` (this crate) owns import.** Its `Spec*` types mirror
//!   the schema element for element, keep every attribute, and carry elements
//!   they do not model through as opaque passthrough nodes, so a chart read
//!   from an existing `.pptx` can be written back without loss. Nothing here
//!   knows how to draw a chart. typst-pptx uses it to pass exact chart XML
//!   through to the output package.
//! - **`drawingml-charts` owns authoring.** Its curated AST is what the chart
//!   DSL is lowered into; it resolves theme colours, computes
//!   `PowerPoint`-compatible axis scales and bar geometry, renders SVG and Typst
//!   previews, and serializes the charts it authored.
//!
//! The two serializers answer different questions — "what XML reproduces this
//! imported chart?" versus "what XML expresses this authored chart?" — which is
//! why both exist. `drawingml-charts` does not depend on this crate; the
//! exporter chooses one payload type or the other per chart. Unifying them
//! behind a single AST is a post-1.0 item.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod parser;
pub mod serialize;
pub mod spec;

// Re-export main types and functions
pub use parser::parse_chart_xml;
pub use serialize::serialize_chart_xml;
pub use spec::SpecChartSpace;
