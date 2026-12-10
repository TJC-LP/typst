//! Spec-Faithful `DrawingML` Types
//!
//! These types mirror the ECMA-376 `DrawingML` chart schema exactly.
//! Every element and attribute is represented for round-trip fidelity.

mod axis;
mod chart;
mod chart_space;
mod color;
mod common;
mod passthrough;
mod series;
mod shape_props;
mod text;

pub use axis::*;
pub use chart::*;
pub use chart_space::*;
pub use color::*;
pub use common::*;
pub use passthrough::*;
pub use series::*;
pub use shape_props::*;
pub use text::*;
