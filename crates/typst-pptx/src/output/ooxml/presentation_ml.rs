//! `PresentationML` (p: namespace) element builders.
//!
//! This module provides builders for `PresentationML` elements used in PPTX files.
//! `PresentationML` handles slides, presentations, shapes, and placeholders.

use super::core::{Element, Emu};
use super::drawing_ml as a;
use super::namespaces::{
    prefix::{A, P},
    uri,
};

// =============================================================================
// Slide Structure
// =============================================================================

/// Create `p:sld` element (slide root) with standard namespaces.
#[must_use]
pub fn sld() -> Element {
    Element::new(Some(P), "sld")
        .with_ns_attr("xmlns", "a", uri::DRAWING_ML)
        .with_ns_attr("xmlns", "r", uri::RELATIONSHIPS)
        .with_ns_attr("xmlns", "p", uri::PRESENTATION_ML)
}

/// Create `p:cSld` element (common slide data).
#[must_use]
pub const fn c_sld() -> Element {
    Element::new(Some(P), "cSld")
}

/// Create `p:bg` element (background).
#[must_use]
pub const fn bg() -> Element {
    Element::new(Some(P), "bg")
}

/// Create `p:bgPr` element (background properties).
#[must_use]
pub const fn bg_pr() -> Element {
    Element::new(Some(P), "bgPr")
}

/// Create `p:spTree` element (shape tree).
#[must_use]
pub const fn sp_tree() -> Element {
    Element::new(Some(P), "spTree")
}

/// Create `p:clrMapOvr` element (color map override).
#[must_use]
pub fn clr_map_ovr() -> Element {
    Element::new(Some(P), "clrMapOvr")
        .with_child(Element::empty(Some("a"), "masterClrMapping"))
}

// =============================================================================
// Group Shape Properties (for spTree root)
// =============================================================================

/// Create `p:nvGrpSpPr` element (non-visual group shape properties).
#[must_use]
pub fn nv_grp_sp_pr() -> Element {
    Element::new(Some(P), "nvGrpSpPr")
        .with_child(
            Element::empty(Some(P), "cNvPr")
                .with_attr("id", "1")
                .with_attr("name", ""),
        )
        .with_child(Element::empty(Some(P), "cNvGrpSpPr"))
        .with_child(Element::empty(Some(P), "nvPr"))
}

/// Create `p:grpSpPr` element (group shape properties) with transform.
#[must_use]
pub fn grp_sp_pr(x: Emu, y: Emu, cx: Emu, cy: Emu) -> Element {
    Element::new(Some(P), "grpSpPr").with_child(
        Element::new(Some("a"), "xfrm")
            .with_child(a::off(x, y))
            .with_child(a::ext(cx, cy))
            .with_child(a::ch_off(x, y))
            .with_child(a::ch_ext(cx, cy)),
    )
}

// =============================================================================
// Shapes
// =============================================================================

/// Create `p:sp` element (shape).
#[must_use]
pub const fn sp() -> Element {
    Element::new(Some(P), "sp")
}

/// Create `p:nvSpPr` element (non-visual shape properties).
#[must_use]
pub fn nv_sp_pr(id: u32, name: &str) -> NvSpPrBuilder {
    NvSpPrBuilder::new(id, name)
}

/// Builder for `p:nvSpPr` element.
pub struct NvSpPrBuilder {
    id: u32,
    name: String,
    c_nv_pr_children: Vec<Element>,
    c_nv_sp_pr_children: Vec<Element>,
    nv_pr_children: Vec<Element>,
}

impl NvSpPrBuilder {
    fn new(id: u32, name: &str) -> Self {
        Self {
            id,
            name: name.to_string(),
            c_nv_pr_children: Vec::new(),
            c_nv_sp_pr_children: Vec::new(),
            nv_pr_children: Vec::new(),
        }
    }

    /// Add a click action (`a:hlinkClick`) to cNvPr: where clicking the
    /// shape goes.
    #[must_use]
    pub fn with_click(mut self, click: Element) -> Self {
        self.c_nv_pr_children.push(click);
        self
    }

    /// Add shape locks to cNvSpPr.
    #[must_use]
    pub fn with_sp_locks(mut self, no_grp: bool) -> Self {
        self.c_nv_sp_pr_children.push(a::sp_locks().no_grp(no_grp).build());
        self
    }

    /// Add placeholder reference to nvPr.
    /// Note: Title placeholders (type="title", "ctrTitle") do NOT get idx per OOXML spec.
    #[must_use]
    pub fn with_ph(mut self, ph_type: &str, idx: u32) -> Self {
        let is_title_type = ph_type == "title" || ph_type == "ctrTitle";
        let mut ph = Element::empty(Some(P), "ph").with_attr("type", ph_type);
        if !is_title_type {
            ph = ph.with_attr("idx", idx.to_string());
        }
        self.nv_pr_children.push(ph);
        self
    }

    /// Add placeholder reference with optional type attribute.
    ///
    /// When `ph_type` is None, emits `<p:ph idx="N"/>` with no type attribute.
    /// This is required for content/object placeholders that have idx but no type.
    #[must_use]
    pub fn with_ph_optional_type(mut self, ph_type: Option<&str>, idx: u32) -> Self {
        let mut ph = Element::empty(Some(P), "ph");

        // Only add type attribute if present
        if let Some(t) = ph_type {
            ph = ph.with_attr("type", t);
        }

        // Add idx for non-title placeholders
        let is_title = ph_type == Some("title") || ph_type == Some("ctrTitle");
        if !is_title {
            ph = ph.with_attr("idx", idx.to_string());
        }

        self.nv_pr_children.push(ph);
        self
    }

    /// Build the element.
    #[must_use]
    pub fn build(self) -> Element {
        // cNvPr
        let mut c_nv_pr = Element::empty(Some(P), "cNvPr")
            .with_attr("id", self.id.to_string())
            .with_attr("name", &self.name);
        for child in self.c_nv_pr_children {
            c_nv_pr = c_nv_pr.with_child(child);
        }

        // cNvSpPr with optional children
        let mut c_nv_sp_pr = Element::new(Some(P), "cNvSpPr");
        for child in self.c_nv_sp_pr_children {
            c_nv_sp_pr = c_nv_sp_pr.with_child(child);
        }

        // nvPr with optional children
        let mut nv_pr = Element::new(Some(P), "nvPr");
        for child in self.nv_pr_children {
            nv_pr = nv_pr.with_child(child);
        }

        Element::new(Some(P), "nvSpPr")
            .with_child(c_nv_pr)
            .with_child(c_nv_sp_pr)
            .with_child(nv_pr)
    }
}

/// Create `p:spPr` element (shape properties).
#[must_use]
pub const fn sp_pr() -> Element {
    Element::new(Some(P), "spPr")
}

/// Create `p:txBody` element (text body in shapes).
#[must_use]
pub const fn tx_body() -> Element {
    Element::new(Some(P), "txBody")
}

// =============================================================================
// Pictures
// =============================================================================

/// Create `p:pic` element (picture).
#[must_use]
pub const fn pic() -> Element {
    Element::new(Some(P), "pic")
}

/// Create `p:nvPicPr` element (non-visual picture properties).
#[must_use]
pub fn nv_pic_pr(id: u32, name: &str, descr: Option<&str>) -> Element {
    let mut c_nv_pr = Element::empty(Some(P), "cNvPr")
        .with_attr("id", id.to_string())
        .with_attr("name", name);
    if let Some(d) = descr {
        c_nv_pr = c_nv_pr.with_attr("descr", d);
    }

    Element::new(Some(P), "nvPicPr")
        .with_child(c_nv_pr)
        .with_child(Element::empty(Some(P), "cNvPicPr"))
        .with_child(Element::empty(Some(P), "nvPr"))
}

/// Create `p:nvPicPr` element with optional placeholder type.
/// When `ph_type` is None, creates `<p:ph idx="N"/>` (content/object placeholder).
/// When `ph_type` is Some, creates `<p:ph type="..." idx="N"/>`.
#[must_use]
pub fn nv_pic_pr_with_ph_optional_type(
    id: u32,
    name: &str,
    ph_type: Option<&str>,
    idx: u32,
) -> Element {
    let c_nv_pr = Element::empty(Some(P), "cNvPr")
        .with_attr("id", id.to_string())
        .with_attr("name", name);

    let is_title_type = ph_type == Some("title") || ph_type == Some("ctrTitle");
    let mut ph = Element::empty(Some(P), "ph");
    if let Some(t) = ph_type {
        ph = ph.with_attr("type", t);
    }
    if !is_title_type {
        ph = ph.with_attr("idx", idx.to_string());
    }
    let nv_pr = Element::new(Some(P), "nvPr").with_child(ph);

    Element::new(Some(P), "nvPicPr")
        .with_child(c_nv_pr)
        .with_child(Element::empty(Some(P), "cNvPicPr"))
        .with_child(nv_pr)
}

/// Create `p:blipFill` element (blip fill for pictures).
#[must_use]
pub fn blip_fill(r_id: &str) -> Element {
    Element::new(Some(P), "blipFill")
        .with_child(a::blip(r_id))
        .with_child(a::stretch())
}

/// Create `p:blipFill` cropped by `a:srcRect` (thousandths of a percent of
/// the picture cut from each side).
#[must_use]
pub fn blip_fill_cropped(r_id: &str, l: i64, t: i64, r: i64, b: i64) -> Element {
    Element::new(Some(P), "blipFill")
        .with_child(a::blip(r_id))
        .with_child(a::src_rect(l, t, r, b))
        .with_child(a::stretch())
}

/// Create `p:blipFill` with contain-mode fillRect insets for letterboxing.
#[must_use]
pub fn blip_fill_contain(r_id: &str, l: i64, t: i64, r: i64, b: i64) -> Element {
    Element::new(Some(P), "blipFill")
        .with_child(a::blip(r_id))
        .with_child(a::stretch_with_insets(l, t, r, b))
}

// =============================================================================
// Graphic Frames (for tables)
// =============================================================================

/// Create `p:graphicFrame` element.
#[must_use]
pub const fn graphic_frame() -> Element {
    Element::new(Some(P), "graphicFrame")
}

/// Create `p:nvGraphicFramePr` element.
#[must_use]
pub fn nv_graphic_frame_pr(id: u32, name: &str) -> Element {
    Element::new(Some(P), "nvGraphicFramePr")
        .with_child(
            Element::empty(Some(P), "cNvPr")
                .with_attr("id", id.to_string())
                .with_attr("name", name),
        )
        .with_child(Element::new(Some(P), "cNvGraphicFramePr").with_child(
            Element::empty(Some(A), "graphicFrameLocks").with_attr("noGrp", "1"),
        ))
        .with_child(Element::empty(Some(P), "nvPr"))
}

/// Create `p:nvGraphicFramePr` element with optional placeholder type.
///
/// When `ph_type` is None, creates `<p:ph idx="N"/>` (content/object placeholder).
/// When `ph_type` is Some, creates `<p:ph type="..." idx="N"/>`.
#[must_use]
pub fn nv_graphic_frame_pr_with_ph_optional_type(
    id: u32,
    name: &str,
    ph_type: Option<&str>,
    idx: u32,
) -> Element {
    let is_title_type = ph_type == Some("title") || ph_type == Some("ctrTitle");
    let mut ph = Element::empty(Some(P), "ph");
    if let Some(t) = ph_type {
        ph = ph.with_attr("type", t);
    }
    if !is_title_type {
        ph = ph.with_attr("idx", idx.to_string());
    }
    let nv_pr = Element::new(Some(P), "nvPr").with_child(ph);

    Element::new(Some(P), "nvGraphicFramePr")
        .with_child(
            Element::empty(Some(P), "cNvPr")
                .with_attr("id", id.to_string())
                .with_attr("name", name),
        )
        .with_child(Element::new(Some(P), "cNvGraphicFramePr").with_child(
            Element::empty(Some(A), "graphicFrameLocks").with_attr("noGrp", "1"),
        ))
        .with_child(nv_pr)
}

/// Create `p:xfrm` element for graphic frames.
#[must_use]
pub fn xfrm(x: Emu, y: Emu, cx: Emu, cy: Emu) -> Element {
    Element::new(Some(P), "xfrm")
        .with_child(a::off(x, y))
        .with_child(a::ext(cx, cy))
}

/// Create `a:graphicData` element for charts.
///
/// Contains a `c:chart` element referencing the chart relationship.
#[must_use]
pub fn graphic_data_chart(r_id: &str) -> Element {
    Element::new(Some("a"), "graphicData")
        .with_attr("uri", uri::CHART_GRAPHIC_DATA)
        .with_child(
            Element::empty(Some("c"), "chart")
                .with_ns_attr("xmlns", "c", uri::CHART_GRAPHIC_DATA)
                .with_ns_attr("r", "id", r_id),
        )
}

// =============================================================================
// Master and Layout
// =============================================================================

/// Create `p:bg` element with solid fill color.
#[must_use]
pub fn bg_solid(r: u8, g: u8, b: u8) -> Element {
    Element::new(Some(P), "bg")
        .with_child(Element::new(Some(P), "bgPr").with_child(a::solid_fill_rgb(r, g, b)))
}

/// Create `p:sldMaster` element with standard namespaces.
#[must_use]
pub fn sld_master() -> Element {
    Element::new(Some(P), "sldMaster")
        .with_ns_attr("xmlns", "a", uri::DRAWING_ML)
        .with_ns_attr("xmlns", "r", uri::RELATIONSHIPS)
        .with_ns_attr("xmlns", "p", uri::PRESENTATION_ML)
}

/// Create `p:sldLayout` element with standard namespaces.
#[must_use]
pub fn sld_layout(layout_type: &str) -> Element {
    Element::new(Some(P), "sldLayout")
        .with_attr("type", layout_type)
        .with_attr("preserve", "1")
        .with_ns_attr("xmlns", "a", uri::DRAWING_ML)
        .with_ns_attr("xmlns", "r", uri::RELATIONSHIPS)
        .with_ns_attr("xmlns", "p", uri::PRESENTATION_ML)
}

/// Create `p:clrMap` element (color mapping).
#[must_use]
pub fn clr_map() -> Element {
    Element::empty(Some(P), "clrMap")
        .with_attr("bg1", "lt1")
        .with_attr("tx1", "dk1")
        .with_attr("bg2", "lt2")
        .with_attr("tx2", "dk2")
        .with_attr("accent1", "accent1")
        .with_attr("accent2", "accent2")
        .with_attr("accent3", "accent3")
        .with_attr("accent4", "accent4")
        .with_attr("accent5", "accent5")
        .with_attr("accent6", "accent6")
        .with_attr("hlink", "hlink")
        .with_attr("folHlink", "folHlink")
}

/// Create `p:sldLayoutIdLst` element.
#[must_use]
pub const fn sld_layout_id_lst() -> Element {
    Element::new(Some(P), "sldLayoutIdLst")
}

/// Create `p:hf` element (header/footer visibility).
#[must_use]
pub fn hf(dt: bool, ftr: bool, sld_num: bool) -> Element {
    Element::empty(Some(P), "hf")
        .with_attr("dt", if dt { "1" } else { "0" })
        .with_attr("ftr", if ftr { "1" } else { "0" })
        .with_attr("sldNum", if sld_num { "1" } else { "0" })
}

/// Create `p:txStyles` element (text styles for master).
#[must_use]
pub const fn tx_styles() -> Element {
    Element::new(Some(P), "txStyles")
}

/// Create `p:titleStyle` element.
#[must_use]
pub const fn title_style() -> Element {
    Element::new(Some(P), "titleStyle")
}

/// Create `p:bodyStyle` element.
#[must_use]
pub const fn body_style() -> Element {
    Element::new(Some(P), "bodyStyle")
}

/// Create `p:otherStyle` element.
#[must_use]
pub const fn other_style() -> Element {
    Element::new(Some(P), "otherStyle")
}

// =============================================================================
// Placeholder Helper
// =============================================================================

/// Convert placeholder kind string to OOXML type attribute.
///
/// Common types: "title", "body", "subTitle", "pic", "tbl", "ftr", "dt", "sldNum".
/// Returns None for Content placeholders (which have no type attribute in OOXML).
#[must_use]
pub const fn ph_type_attr(
    kind: &crate::output::pptx::PlaceholderKind,
) -> Option<&'static str> {
    use crate::output::pptx::PlaceholderKind;
    match kind {
        PlaceholderKind::Title => Some("title"),
        PlaceholderKind::Body => Some("body"),
        PlaceholderKind::Subtitle => Some("subTitle"),
        PlaceholderKind::Picture => Some("pic"),
        PlaceholderKind::Table => Some("tbl"),
        PlaceholderKind::Ftr => Some("ftr"),
        PlaceholderKind::Dt => Some("dt"),
        PlaceholderKind::SldNum => Some("sldNum"),
        PlaceholderKind::Content => None, // No type attribute for content/object placeholders
        PlaceholderKind::Custom(_) => Some("obj"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::ooxml::serialize::serialize_fragment;

    #[test]
    fn test_slide_structure() {
        let elem = sld().with_child(c_sld().with_child(sp_tree()));
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:sld"));
        assert!(xml.contains("xmlns:a="));
        assert!(xml.contains("xmlns:p="));
        assert!(xml.contains("<p:cSld>"));
        assert!(xml.contains("<p:spTree"));
    }

    #[test]
    fn test_nv_sp_pr_builder() {
        let elem = nv_sp_pr(2, "TextBox 1")
            .with_sp_locks(true)
            .with_ph("body", 1)
            .build();
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:nvSpPr>"));
        assert!(xml.contains("id=\"2\""));
        assert!(xml.contains("name=\"TextBox 1\""));
        assert!(xml.contains("<a:spLocks noGrp=\"1\""));
        assert!(xml.contains("<p:ph type=\"body\" idx=\"1\""));
    }

    #[test]
    fn test_picture_structure() {
        let elem = pic()
            .with_child(nv_pic_pr(3, "Picture 1", Some("Alt text")))
            .with_child(blip_fill("rId2"))
            .with_child(sp_pr().with_child(a::xfrm(0, 0, 914_400, 914_400)));
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:pic>"));
        assert!(xml.contains("descr=\"Alt text\""));
        assert!(xml.contains("<p:blipFill>"));
        assert!(xml.contains("r:embed=\"rId2\""));
    }

    #[test]
    fn test_graphic_frame() {
        let elem = graphic_frame()
            .with_child(nv_graphic_frame_pr(4, "Table 1"))
            .with_child(xfrm(0, 0, 5_000_000, 2_000_000));
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:graphicFrame>"));
        assert!(xml.contains("<p:nvGraphicFramePr>"));
        assert!(xml.contains("<p:xfrm>"));
    }

    #[test]
    fn test_grp_sp_pr() {
        let elem = grp_sp_pr(0, 0, 12_192_000, 6_858_000);
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:grpSpPr>"));
        assert!(xml.contains("<a:xfrm>"));
        assert!(xml.contains("<a:chOff"));
        assert!(xml.contains("<a:chExt"));
    }
}
