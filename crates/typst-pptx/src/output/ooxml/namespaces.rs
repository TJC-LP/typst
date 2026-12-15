//! XML namespace definitions for OOXML.
//!
//! OOXML uses multiple XML namespaces for different element types:
//! - `a:` - `DrawingML` (shapes, text, colors)
//! - `p:` - `PresentationML` (slides, presentations)
//! - `r:` - Relationships
//! - `p14:` - `PresentationML` 2010 extensions

/// Namespace prefixes used in PPTX files
pub mod prefix {
    /// `DrawingML` namespace prefix
    pub const A: &str = "a";
    /// `PresentationML` namespace prefix
    pub const P: &str = "p";
    /// Relationships namespace prefix
    pub const R: &str = "r";
    /// `PresentationML` 2010 extensions prefix
    pub const P14: &str = "p14";
    /// Chart namespace prefix
    pub const C: &str = "c";
    /// `DrawingML` 2014 extensions prefix
    pub const A16: &str = "a16";
    /// `DrawingML` 2018 hyperlink colour extension prefix
    pub const AHYP: &str = "ahyp";
}

/// Full namespace URIs
pub mod uri {
    /// `DrawingML` main namespace
    pub const DRAWING_ML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    /// `PresentationML` main namespace
    pub const PRESENTATION_ML: &str =
        "http://schemas.openxmlformats.org/presentationml/2006/main";
    /// Office document relationships namespace
    pub const RELATIONSHIPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    /// Package relationships namespace
    pub const PACKAGE_RELATIONSHIPS: &str =
        "http://schemas.openxmlformats.org/package/2006/relationships";
    /// Content types namespace
    pub const CONTENT_TYPES: &str =
        "http://schemas.openxmlformats.org/package/2006/content-types";
    /// Table graphic data URI
    pub const TABLE_GRAPHIC_DATA: &str =
        "http://schemas.openxmlformats.org/drawingml/2006/table";
    /// Chart graphic data URI
    pub const CHART_GRAPHIC_DATA: &str =
        "http://schemas.openxmlformats.org/drawingml/2006/chart";
    /// `DrawingML` 2010 extensions URI (`a14`: a paragraph's equations)
    pub const DRAWING_ML_2010: &str =
        "http://schemas.microsoft.com/office/drawing/2010/main";
    /// Office Math URI (`m`)
    pub const MATH: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
    /// Markup compatibility URI (`mc`)
    pub const MARKUP_COMPATIBILITY: &str =
        "http://schemas.openxmlformats.org/markup-compatibility/2006";
    /// `DrawingML` 2014 extensions URI
    pub const DRAWING_ML_2014: &str =
        "http://schemas.microsoft.com/office/drawing/2014/main";
    /// `DrawingML` 2018 hyperlink colour extension URI
    pub const HYPERLINK_COLOR_2018: &str =
        "http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor";
}

/// Relationship type URIs
pub mod rel_type {
    /// Slide layout relationship
    pub const SLIDE_LAYOUT: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    /// Slide master relationship
    pub const SLIDE_MASTER: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
    /// Slide relationship
    pub const SLIDE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    /// Theme relationship
    pub const THEME: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
    /// Image relationship
    pub const IMAGE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
    /// Hyperlink relationship
    pub const HYPERLINK: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
    /// Presentation properties relationship
    pub const PRES_PROPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps";
    /// View properties relationship
    pub const VIEW_PROPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps";
    /// Table styles relationship
    pub const TABLE_STYLES: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles";
    /// Notes slide relationship
    pub const NOTES_SLIDE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
    /// Chart relationship
    pub const CHART: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
}
