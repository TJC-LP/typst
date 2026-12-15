//! ID management for PPTX generation.
//!
//! This module provides allocators for shape IDs and relationship IDs,
//! replacing the manual `&mut u32` threading pattern.
//!
//! # Shape IDs
//!
//! Each shape in PPTX requires a unique ID within its part. The [`ShapeIdAllocator`]
//! manages this automatically.
//!
//! # Relationship IDs
//!
//! Relationships (to images, hyperlinks, layouts, etc.) are identified by `rId{N}`.
//! The [`RelationshipManager`] tracks these and can generate the `.rels` XML.

use super::Element;
use super::namespaces::rel_type;

/// Allocates unique shape IDs within a document part.
///
/// Shape IDs must be unique within a slide/master/layout. The allocator
/// starts at 1 and increments for each allocation.
#[derive(Debug, Clone)]
pub struct ShapeIdAllocator {
    next_id: u32,
}

impl ShapeIdAllocator {
    /// Create a new allocator starting at 1.
    #[must_use]
    pub const fn new() -> Self {
        Self { next_id: 1 }
    }

    /// Create a new allocator starting at a specific ID.
    #[must_use]
    pub const fn starting_at(id: u32) -> Self {
        Self { next_id: id }
    }

    /// Allocate the next shape ID.
    pub const fn allocate(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Peek at the next ID without allocating.
    #[must_use]
    pub const fn peek(&self) -> u32 {
        self.next_id
    }

    /// Get the current counter value (next ID to be allocated).
    #[must_use]
    pub const fn current(&self) -> u32 {
        self.next_id
    }
}

impl Default for ShapeIdAllocator {
    fn default() -> Self {
        Self::new()
    }
}

/// Type of relationship in OOXML.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelType {
    SlideLayout,
    SlideMaster,
    Slide,
    Theme,
    Image,
    Hyperlink,
    PresProps,
    ViewProps,
    TableStyles,
    Chart,
    NotesSlide,
}

impl RelType {
    /// Get the full namespace URI for this relationship type.
    #[must_use]
    pub const fn uri(&self) -> &'static str {
        match self {
            Self::SlideLayout => rel_type::SLIDE_LAYOUT,
            Self::SlideMaster => rel_type::SLIDE_MASTER,
            Self::Slide => rel_type::SLIDE,
            Self::Theme => rel_type::THEME,
            Self::Image => rel_type::IMAGE,
            Self::Hyperlink => rel_type::HYPERLINK,
            Self::PresProps => rel_type::PRES_PROPS,
            Self::ViewProps => rel_type::VIEW_PROPS,
            Self::TableStyles => rel_type::TABLE_STYLES,
            Self::Chart => rel_type::CHART,
            Self::NotesSlide => rel_type::NOTES_SLIDE,
        }
    }
}

/// A relationship entry.
#[derive(Debug, Clone)]
pub struct RelationshipEntry {
    /// Relationship ID (e.g., "rId1")
    pub id: String,
    /// Relationship type
    pub rel_type: RelType,
    /// Target path or URL
    pub target: String,
    /// Whether the target is external (URL) or internal (path)
    pub external: bool,
}

/// Manages relationships for a document part.
///
/// Handles allocation of relationship IDs and tracks all relationships
/// for later serialization to a `.rels` file.
#[derive(Debug, Clone, Default)]
pub struct RelationshipManager {
    entries: Vec<RelationshipEntry>,
}

impl RelationshipManager {
    /// Create a new empty relationship manager.
    #[must_use]
    pub const fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// Add a relationship and return its ID string (e.g., "rId1").
    /// If an identical relationship already exists, returns the existing ID.
    ///
    /// # Arguments
    /// * `rel_type` - The type of relationship
    /// * `target` - The target path or URL
    /// * `external` - Whether the target is external (adds TargetMode="External")
    pub fn add(&mut self, rel_type: RelType, target: String, external: bool) -> String {
        // Check for existing duplicate
        for entry in &self.entries {
            if entry.rel_type == rel_type
                && entry.target == target
                && entry.external == external
            {
                return entry.id.clone();
            }
        }
        // Create new relationship
        let id = format!("rId{}", self.entries.len() + 1);
        self.entries.push(RelationshipEntry {
            id: id.clone(),
            rel_type,
            target,
            external,
        });
        id
    }

    /// Add a relationship starting from a specific ID number.
    /// Useful when some IDs are pre-allocated (e.g., rId1 for layout reference).
    pub fn add_with_id(
        &mut self,
        id_num: usize,
        rel_type: RelType,
        target: String,
        external: bool,
    ) {
        let id = format!("rId{id_num}");
        self.entries
            .push(RelationshipEntry { id, rel_type, target, external });
    }

    /// Get all relationship entries.
    #[must_use]
    pub fn entries(&self) -> &[RelationshipEntry] {
        &self.entries
    }

    /// Get the number of relationships.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    /// Check if there are no relationships.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Generate the relationships XML element.
    ///
    /// Returns a `<Relationships>` element suitable for a `.rels` file.
    #[must_use]
    pub fn to_rels_element(&self) -> Element {
        let mut relationships = Element::new(None, "Relationships").with_attr(
            "xmlns",
            "http://schemas.openxmlformats.org/package/2006/relationships",
        );

        for entry in &self.entries {
            let mut rel = Element::empty(None, "Relationship")
                .with_attr("Id", &entry.id)
                .with_attr("Type", entry.rel_type.uri())
                .with_attr("Target", &entry.target);

            if entry.external {
                rel = rel.with_attr("TargetMode", "External");
            }

            relationships.push_child(rel);
        }

        relationships
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::ooxml::serialize::serialize_fragment;

    #[test]
    fn test_shape_id_allocator() {
        let mut alloc = ShapeIdAllocator::new();
        assert_eq!(alloc.allocate(), 1);
        assert_eq!(alloc.allocate(), 2);
        assert_eq!(alloc.allocate(), 3);
        assert_eq!(alloc.peek(), 4);
    }

    #[test]
    fn test_shape_id_allocator_starting_at() {
        let mut alloc = ShapeIdAllocator::starting_at(10);
        assert_eq!(alloc.allocate(), 10);
        assert_eq!(alloc.allocate(), 11);
    }

    #[test]
    fn test_relationship_manager_add() {
        let mut rels = RelationshipManager::new();
        let id1 = rels.add(RelType::Image, "../media/image1.png".to_string(), false);
        let id2 = rels.add(RelType::Hyperlink, "https://example.com".to_string(), true);

        assert_eq!(id1, "rId1");
        assert_eq!(id2, "rId2");
        assert_eq!(rels.len(), 2);
    }

    #[test]
    fn test_relationship_manager_to_xml() {
        let mut rels = RelationshipManager::new();
        rels.add(RelType::Image, "../media/image1.png".to_string(), false);
        rels.add(RelType::Hyperlink, "https://example.com".to_string(), true);

        let elem = rels.to_rels_element();
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<Relationships"));
        assert!(xml.contains("rId1"));
        assert!(xml.contains("rId2"));
        assert!(xml.contains("image1.png"));
        assert!(xml.contains("https://example.com"));
        assert!(xml.contains("TargetMode=\"External\""));
    }

    #[test]
    fn test_rel_type_uri() {
        assert!(RelType::Image.uri().contains("image"));
        assert!(RelType::Hyperlink.uri().contains("hyperlink"));
        assert!(RelType::SlideLayout.uri().contains("slideLayout"));
    }
}
