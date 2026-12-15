//! Full-fidelity `DrawingML` chart parser.
//!
//! Parses `DrawingML` chart XML to spec-faithful AST types.
//! Unlike rendering-focused parsers, this preserves ALL attributes
//! including formula references and color modifiers.

mod chart;

pub use chart::parse_chart_xml;
