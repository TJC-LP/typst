//! OOXML AST layer for typed XML generation.
//!
//! This module provides a typed representation of OOXML elements that can be
//! composed and serialized to XML. It replaces direct `quick_xml` Writer calls
//! with a structured AST approach.
//!
//! # Architecture
//!
//! ```text
//! DeckIR (points)
//!     │
//!     ▼  lower::*
//! OOXML AST (EMU)
//!     │
//!     ▼  serialize()
//! XML String
//! ```
//!
//! # Modules
//!
//! - `core` - Core types: Element, Attribute, `ElementContent`
//! - `namespaces` - XML namespace constants
//! - `ids` - Shape ID and relationship management
//! - `drawing_ml` - `DrawingML` (a:) element builders
//! - `presentation_ml` - `PresentationML` (p:) element builders
//! - `serialize` - XML serialization

pub mod core;
pub mod drawing_ml;
pub mod ids;
pub mod lower;
pub mod namespaces;
pub mod presentation_ml;
pub mod serialize;

pub use core::{Attribute, Element, ElementContent, Emu};
pub use ids::{RelationshipManager, ShapeIdAllocator};
pub use serialize::{serialize, serialize_fragment};

/// Convert points to EMU (English Metric Units).
/// 1 point = 12,700 EMU
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation)] // EMU values fit in i64
pub fn pt_to_emu(pt: f64) -> Emu {
    (pt * 12700.0).round() as Emu
}

/// Convert hundredths of a point (used for font sizes in OOXML).
/// Font sizes in OOXML are specified in hundredths of a point.
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation)] // font sizes fit in i32
pub fn pt_to_hundredths(pt: f64) -> i32 {
    (pt * 100.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pt_to_emu() {
        assert_eq!(pt_to_emu(1.0), 12700);
        assert_eq!(pt_to_emu(72.0), 914_400); // 1 inch = 72pt = 914400 EMU
        assert_eq!(pt_to_emu(0.0), 0);
    }

    #[test]
    fn test_pt_to_hundredths() {
        assert_eq!(pt_to_hundredths(12.0), 1200);
        assert_eq!(pt_to_hundredths(10.5), 1050);
    }
}
