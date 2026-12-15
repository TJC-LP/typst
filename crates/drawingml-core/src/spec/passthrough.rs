//! Extension element passthrough for round-trip fidelity.
//!
//! Unknown or future XML elements are captured as raw XML strings
//! so they can be re-emitted during serialization.

use serde::{Deserialize, Serialize};

/// Preserves unknown elements for round-trip fidelity.
///
/// When the parser encounters an element it doesn't recognize,
/// it stores the entire subtree as an `ExtensionElement`. During
/// serialization, the raw XML is emitted verbatim.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtensionElement {
    /// Qualified element name including namespace prefix (e.g., "c14:pivotOptions")
    pub name: String,

    /// All attributes as key-value pairs, preserving order
    pub attributes: Vec<(String, String)>,

    /// Raw XML content of child elements (serialized)
    pub inner_xml: String,
}

impl ExtensionElement {
    /// Create a new extension element.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attributes: Vec::new(),
            inner_xml: String::new(),
        }
    }

    /// Add an attribute.
    #[must_use]
    pub fn with_attr(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.push((key.into(), value.into()));
        self
    }

    /// Set the inner XML content.
    #[must_use]
    pub fn with_inner_xml(mut self, xml: impl Into<String>) -> Self {
        self.inner_xml = xml.into();
        self
    }
}

/// Container for extension elements at various points in the AST.
///
/// Many `DrawingML` elements can contain `<c:extLst>` (extension list)
/// children. This type collects those for round-trip preservation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Extensions {
    /// Extension elements in document order
    pub elements: Vec<ExtensionElement>,
}

impl Extensions {
    /// Create an empty extensions container.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Check if there are any extensions.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    /// Add an extension element.
    pub fn push(&mut self, ext: ExtensionElement) {
        self.elements.push(ext);
    }
}
