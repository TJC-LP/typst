//! Core OOXML AST types.
//!
//! This module defines the fundamental types for representing OOXML elements:
//! - [`Element`] - An XML element with namespace, name, attributes, and content
//! - [`Attribute`] - An XML attribute with optional namespace prefix
//! - [`ElementContent`] - The content of an element (children, text, or empty)
//!
//! All coordinates in this layer are in EMU (English Metric Units).
//! Conversion from points happens during lowering from `DeckIR`.

/// EMU (English Metric Units) - the coordinate unit for OOXML.
/// 1 point = 12,700 EMU
pub type Emu = i64;

/// An XML element in the OOXML AST.
///
/// Elements can have a namespace prefix, attributes, and content (children or text).
///
/// # Example
/// ```ignore
/// let elem = Element::new(Some("a"), "p")
///     .with_child(Element::empty(Some("a"), "pPr"))
///     .with_child(Element::new(Some("a"), "r")
///         .with_child(Element::new(Some("a"), "t").with_text("Hello")));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Namespace prefix (e.g., "a", "p", "r"), or None for default namespace
    pub ns_prefix: Option<&'static str>,
    /// Local element name (e.g., "sp", "txBody", "p")
    pub name: &'static str,
    /// Element attributes
    pub attributes: Vec<Attribute>,
    /// Element content (children, text, or empty)
    pub content: ElementContent,
}

/// The content of an XML element.
#[derive(Debug, Clone, PartialEq)]
pub enum ElementContent {
    /// Child elements
    Children(Vec<Element>),
    /// Text content
    Text(String),
    /// Empty element (self-closing)
    Empty,
    /// Raw XML string (not escaped, used for passthrough content like footer placeholders)
    RawXml(String),
}

impl Default for ElementContent {
    fn default() -> Self {
        Self::Children(Vec::new())
    }
}

/// An XML attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Namespace prefix (usually None for local attributes, Some("r") for relationship refs)
    pub ns_prefix: Option<&'static str>,
    /// Attribute name
    pub name: &'static str,
    /// Attribute value
    pub value: String,
}

impl Element {
    /// Create a new element with the given namespace prefix and name.
    /// The element starts with empty children.
    #[must_use]
    pub const fn new(ns_prefix: Option<&'static str>, name: &'static str) -> Self {
        Self {
            ns_prefix,
            name,
            attributes: Vec::new(),
            content: ElementContent::Children(Vec::new()),
        }
    }

    /// Create an empty (self-closing) element.
    #[must_use]
    pub const fn empty(ns_prefix: Option<&'static str>, name: &'static str) -> Self {
        Self {
            ns_prefix,
            name,
            attributes: Vec::new(),
            content: ElementContent::Empty,
        }
    }

    /// Add an attribute without namespace prefix.
    #[must_use]
    pub fn with_attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attributes
            .push(Attribute { ns_prefix: None, name, value: value.into() });
        self
    }

    /// Add an attribute with namespace prefix (e.g., r:id, xml:space).
    #[must_use]
    pub fn with_ns_attr(
        mut self,
        ns_prefix: &'static str,
        name: &'static str,
        value: impl Into<String>,
    ) -> Self {
        self.attributes.push(Attribute {
            ns_prefix: Some(ns_prefix),
            name,
            value: value.into(),
        });
        self
    }

    /// Add a child element.
    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        match &mut self.content {
            ElementContent::Children(children) => children.push(child),
            _ => self.content = ElementContent::Children(vec![child]),
        }
        self
    }

    /// Set text content (replaces any existing content).
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.content = ElementContent::Text(text.into());
        self
    }

    /// Append raw XML content (not escaped - for passthrough content).
    ///
    /// If the element already has children, the raw XML is added as a special child marker.
    /// If the element is empty or has other content, it becomes children with the raw XML appended.
    #[must_use]
    pub fn with_raw_xml(mut self, xml: impl Into<String>) -> Self {
        match &mut self.content {
            ElementContent::Children(children) => {
                // Add a marker element that will be serialized as raw XML
                children.push(Self {
                    ns_prefix: None,
                    name: "__raw_xml__",
                    attributes: Vec::new(),
                    content: ElementContent::RawXml(xml.into()),
                });
            }
            _ => {
                self.content = ElementContent::Children(vec![Self {
                    ns_prefix: None,
                    name: "__raw_xml__",
                    attributes: Vec::new(),
                    content: ElementContent::RawXml(xml.into()),
                }]);
            }
        }
        self
    }

    /// Add a child element (mutating version).
    pub fn push_child(&mut self, child: Self) {
        match &mut self.content {
            ElementContent::Children(children) => children.push(child),
            _ => self.content = ElementContent::Children(vec![child]),
        }
    }

    /// Check if element has children.
    #[must_use]
    pub const fn has_children(&self) -> bool {
        matches!(&self.content, ElementContent::Children(c) if !c.is_empty())
    }

    /// Check if element is empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        matches!(&self.content, ElementContent::Empty)
    }

    /// Get the qualified tag name (prefix:name or just name).
    #[must_use]
    pub fn qualified_name(&self) -> String {
        self.ns_prefix.map_or_else(
            || self.name.to_string(),
            |prefix| format!("{prefix}:{}", self.name),
        )
    }
}

impl Attribute {
    /// Create a new attribute without namespace prefix.
    #[must_use]
    pub fn new(name: &'static str, value: impl Into<String>) -> Self {
        Self { ns_prefix: None, name, value: value.into() }
    }

    /// Create a new attribute with namespace prefix.
    #[must_use]
    pub fn with_ns(
        ns_prefix: &'static str,
        name: &'static str,
        value: impl Into<String>,
    ) -> Self {
        Self {
            ns_prefix: Some(ns_prefix),
            name,
            value: value.into(),
        }
    }

    /// Get the qualified attribute name (prefix:name or just name).
    #[must_use]
    pub fn qualified_name(&self) -> String {
        self.ns_prefix.map_or_else(
            || self.name.to_string(),
            |prefix| format!("{prefix}:{}", self.name),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_element_creation() {
        let elem = Element::new(Some("a"), "p");
        assert_eq!(elem.ns_prefix, Some("a"));
        assert_eq!(elem.name, "p");
        assert!(elem.attributes.is_empty());
        assert!(!elem.has_children());
    }

    #[test]
    fn test_empty_element() {
        let elem = Element::empty(Some("a"), "pPr");
        assert!(elem.is_empty());
        assert!(!elem.has_children());
    }

    #[test]
    fn test_element_with_attr() {
        let elem = Element::empty(Some("a"), "ext")
            .with_attr("cx", "100")
            .with_attr("cy", "200");
        assert_eq!(elem.attributes.len(), 2);
        assert_eq!(elem.attributes[0].name, "cx");
        assert_eq!(elem.attributes[0].value, "100");
    }

    #[test]
    fn test_element_with_ns_attr() {
        let elem = Element::empty(Some("a"), "blip").with_ns_attr("r", "embed", "rId1");
        assert_eq!(elem.attributes.len(), 1);
        assert_eq!(elem.attributes[0].ns_prefix, Some("r"));
        assert_eq!(elem.attributes[0].name, "embed");
        assert_eq!(elem.attributes[0].value, "rId1");
    }

    #[test]
    fn test_element_with_children() {
        let elem = Element::new(Some("a"), "p")
            .with_child(Element::empty(Some("a"), "pPr"))
            .with_child(Element::new(Some("a"), "r"));
        assert!(elem.has_children());
        if let ElementContent::Children(children) = &elem.content {
            assert_eq!(children.len(), 2);
        } else {
            panic!("Expected children");
        }
    }

    #[test]
    fn test_element_with_text() {
        let elem = Element::new(Some("a"), "t").with_text("Hello World");
        assert!(matches!(&elem.content, ElementContent::Text(t) if t == "Hello World"));
    }

    #[test]
    fn test_qualified_name() {
        let elem = Element::new(Some("a"), "p");
        assert_eq!(elem.qualified_name(), "a:p");

        let elem_no_ns = Element::new(None, "root");
        assert_eq!(elem_no_ns.qualified_name(), "root");
    }

    #[test]
    fn test_attribute_qualified_name() {
        let attr = Attribute::new("cx", "100");
        assert_eq!(attr.qualified_name(), "cx");

        let attr_ns = Attribute::with_ns("r", "id", "rId1");
        assert_eq!(attr_ns.qualified_name(), "r:id");
    }
}
