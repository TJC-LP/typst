//! Slide-XML structural checks: spTree occlusion (check c: a
//! full-slide fill ordered after content, and a text shape overlapping a
//! table), same-color text-on-fill contrast (check d), and
//! duplicate shape text (check e). All of them walk the same parsed slide
//! documents, so they run in a single pass per slide.

use std::collections::BTreeMap;

use serde::Serialize;

use super::package::{DRAWINGML_NS, PRESENTATIONML_NS, PptxPackage, is_element};
use crate::core::config::EMU_PER_PT;
use crate::util::emu_from_pt;

/// Fraction of the slide area a filled shape must cover (after clipping to
/// the slide) to count as "near-full-slide" for the occlusion check. Shared
/// with the writer, which orders such a shape below the placeholders.
const OCCLUSION_COVERAGE_THRESHOLD: f64 = crate::model::PAGE_BACKGROUND_COVERAGE;

/// Smallest overlap, on each axis, for a text shape and a table to count as
/// overlapping in check (c). Shapes that touch, or overlap by at most this
/// much on either axis, are not reported.
const TEXT_OVER_TABLE_MIN_OVERLAP_PT: f64 = 0.5;

/// `a:graphicData/@uri` of a native `DrawingML` table (`a:tbl`).
const TABLE_GRAPHIC_DATA_URI: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/table";

/// A full turn, and its half and quarters, in the 60000ths of a degree
/// `a:xfrm/@rot` counts in.
const ROT_FULL_TURN: i64 = 21_600_000;
const ROT_HALF_TURN: i64 = 10_800_000;
const ROT_QUARTER_TURN: i64 = 5_400_000;
const ROT_THREE_QUARTER_TURN: i64 = 16_200_000;

/// Minimum normalized character length for the duplicate-shape-text check;
/// short labels (`"Q1"`, `"FY24"`) legitimately repeat across shapes.
const DUPLICATE_TEXT_MIN_CHARS: usize = 8;

/// Report section for the spTree occlusion check.
#[derive(Debug, Clone, Serialize)]
pub struct OcclusionSection {
    /// Slides inspected.
    pub slides_checked: usize,
    /// ERROR-class findings: full-slide fills ordered after content, and
    /// text shapes overlapping a table.
    pub errors: Vec<String>,
}

/// Report section for the same-color-text-on-fill contrast check.
#[derive(Debug, Clone, Serialize)]
pub struct ContrastSection {
    /// WARN-class findings: text runs whose color equals the enclosing fill.
    pub warnings: Vec<String>,
}

/// Report section for the duplicate-shape-text sanity check.
#[derive(Debug, Clone, Serialize)]
pub struct DuplicatesSection {
    /// WARN-class findings: identical text emitted by multiple shapes.
    pub warnings: Vec<String>,
}

/// Combined result of the single-pass slide checks.
#[derive(Debug, Clone)]
pub struct SlideChecks {
    /// Check (c).
    pub occlusion: OcclusionSection,
    /// Check (d).
    pub contrast: ContrastSection,
    /// Check (e).
    pub duplicates: DuplicatesSection,
}

/// Run occlusion, contrast, and duplicate checks over every slide part.
#[must_use]
pub fn check_slides(package: &PptxPackage) -> SlideChecks {
    let slide_size = package.slide_size_emu();
    let mut occlusion_errors: Vec<String> = Vec::new();
    let mut contrast_warnings: Vec<String> = Vec::new();
    let mut duplicate_warnings: Vec<String> = Vec::new();
    let slides = package.slide_parts();

    for slide in &slides {
        let Some(xml) = package.part_string(slide) else {
            continue;
        };
        let Ok(doc) = roxmltree::Document::parse(&xml) else {
            continue;
        };
        if let Some((cx, cy)) = slide_size {
            check_occlusion(slide, &doc, cx, cy, &mut occlusion_errors);
        }
        check_text_over_table(slide, &doc, &mut occlusion_errors);
        check_contrast(slide, &doc, &mut contrast_warnings);
        check_duplicates(slide, &doc, &mut duplicate_warnings);
    }

    SlideChecks {
        occlusion: OcclusionSection {
            slides_checked: slides.len(),
            errors: occlusion_errors,
        },
        contrast: ContrastSection { warnings: contrast_warnings },
        duplicates: DuplicatesSection { warnings: duplicate_warnings },
    }
}

// ── check (c): spTree occlusion ─────────────────────────────────────

/// A near-full-slide, opaquely filled, textless shape ordered *after* any
/// content in the spTree paints over that content (the blank-layout
/// class). Backgrounds are legitimate only *before* content.
#[allow(clippy::similar_names)] // cx/cy mirror the OOXML attribute names
fn check_occlusion(
    slide: &str,
    doc: &roxmltree::Document<'_>,
    slide_cx: i64,
    slide_cy: i64,
    errors: &mut Vec<String>,
) {
    let Some(sp_tree) = doc
        .descendants()
        .find(|node| is_element(node, PRESENTATIONML_NS, "spTree"))
    else {
        return;
    };
    #[allow(clippy::cast_precision_loss)] // EMU dims are far below 2^52
    let slide_area = (slide_cx as f64) * (slide_cy as f64);
    if slide_area <= 0.0 {
        return;
    }

    let mut first_content: Option<String> = None;
    for child in sp_tree.children().filter(roxmltree::Node::is_element) {
        if child.tag_name().namespace() != Some(PRESENTATIONML_NS) {
            continue;
        }
        let name = shape_name(&child).unwrap_or_else(|| "<unnamed>".to_string());
        match child.tag_name().name() {
            "sp" => {
                if !shape_text(&child).trim().is_empty() {
                    first_content.get_or_insert(name);
                    continue;
                }
                let Some(content_name) = first_content.as_deref() else {
                    continue; // Fills before any content are backgrounds.
                };
                if !has_opaque_solid_fill(&child) {
                    continue;
                }
                let Some(rect) = shape_xfrm_emu(&child) else {
                    continue;
                };
                let coverage = slide_coverage(rect, slide_cx, slide_cy);
                if coverage >= OCCLUSION_COVERAGE_THRESHOLD {
                    errors.push(format!(
                        "{slide}: filled shape \"{name}\" covers {:.0}% of the slide and is \
                         ordered after content (first content shape: \"{content_name}\") — \
                         it paints over that content",
                        coverage * 100.0
                    ));
                }
            }
            "pic" | "graphicFrame" | "grpSp" => {
                first_content.get_or_insert(name);
            }
            _ => {}
        }
    }
}

#[allow(clippy::similar_names)] // cx/cy mirror the OOXML attribute names
fn slide_coverage(rect: RectEmu, slide_cx: i64, slide_cy: i64) -> f64 {
    let left = rect.x.max(0);
    let top = rect.y.max(0);
    let right = rect.right().min(slide_cx);
    let bottom = rect.bottom().min(slide_cy);
    let clipped_w = (right - left).max(0);
    let clipped_h = (bottom - top).max(0);
    #[allow(clippy::cast_precision_loss)] // EMU dims are far below 2^52
    let ratio = ((clipped_w as f64) * (clipped_h as f64))
        / ((slide_cx as f64) * (slide_cy as f64));
    ratio
}

/// The shape's own `<a:xfrm>` under `<p:spPr>` as a rectangle in EMU.
fn shape_xfrm_emu(sp: &roxmltree::Node<'_, '_>) -> Option<RectEmu> {
    let sp_pr = sp
        .children()
        .find(|node| is_element(node, PRESENTATIONML_NS, "spPr"))?;
    let xfrm = sp_pr.children().find(|node| is_element(node, DRAWINGML_NS, "xfrm"))?;
    off_ext_emu(&xfrm)
}

/// The graphic frame's own `<p:xfrm>` as a rectangle in EMU. Graphic frames
/// carry their transform as a direct child in the `PresentationML`
/// namespace, not under `p:spPr` like shapes.
fn graphic_frame_xfrm_emu(frame: &roxmltree::Node<'_, '_>) -> Option<RectEmu> {
    let xfrm = frame
        .children()
        .find(|node| is_element(node, PRESENTATIONML_NS, "xfrm"))?;
    off_ext_emu(&xfrm)
}

/// Where a transform element puts its shape on the slide, as a rectangle
/// in EMU: its `a:off` and `a:ext`, or, when it carries a `rot`, the box
/// around that frame turned about its centre.
fn off_ext_emu(xfrm: &roxmltree::Node<'_, '_>) -> Option<RectEmu> {
    let off = xfrm.children().find(|node| is_element(node, DRAWINGML_NS, "off"))?;
    let ext = xfrm.children().find(|node| is_element(node, DRAWINGML_NS, "ext"))?;
    let rect = RectEmu {
        x: off.attribute("x")?.parse().ok()?,
        y: off.attribute("y")?.parse().ok()?,
        cx: ext.attribute("cx")?.parse().ok()?,
        cy: ext.attribute("cy")?.parse().ok()?,
    };
    let rot = xfrm.attribute("rot").and_then(|r| r.parse().ok()).unwrap_or(0);
    Some(rect.turned(rot))
}

/// Axis-aligned rectangle in EMU, named as `a:off`/`a:ext` spell it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RectEmu {
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
}

impl RectEmu {
    const fn right(self) -> i64 {
        self.x.saturating_add(self.cx)
    }

    const fn bottom(self) -> i64 {
        self.y.saturating_add(self.cy)
    }

    /// The box around this frame turned clockwise about its centre by
    /// `rot`, in 60000ths of a degree as `a:xfrm` spells it.
    fn turned(self, rot: i64) -> Self {
        let rot = rot.rem_euclid(ROT_FULL_TURN);
        let (cx, cy) = match rot {
            0 | ROT_HALF_TURN => return self,
            ROT_QUARTER_TURN | ROT_THREE_QUARTER_TURN => (self.cy, self.cx),
            _ => {
                #[allow(clippy::cast_precision_loss)] // far below 2^52
                let (w, h, rot) = (self.cx as f64, self.cy as f64, rot as f64);
                let angle = typst::layout::Angle::deg(rot / 60_000.0);
                let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
                #[allow(clippy::cast_possible_truncation)] // bounded by w + h
                let turned = (
                    (w * cos + h * sin).round() as i64,
                    (w * sin + h * cos).round() as i64,
                );
                turned
            }
        };
        Self {
            x: self.x + (self.cx - cx) / 2,
            y: self.y + (self.cy - cy) / 2,
            cx,
            cy,
        }
    }

    /// Width and height of the intersection with `other`. Zero or less on
    /// an axis means the rectangles do not overlap on that axis.
    fn overlap(self, other: Self) -> (i64, i64) {
        (
            self.right().min(other.right()) - self.x.max(other.x),
            self.bottom().min(other.bottom()) - self.y.max(other.y),
        )
    }
}

// ── check (c): text over a table ────────────────────────────────────

/// A shape name paired with its own geometry.
type NamedRect = (String, RectEmu);

/// A text shape whose rectangle overlaps a table's rectangle on the same
/// slide paints text over cells, or cells over text, whichever is later in
/// the spTree; both orders are reported. Only top-level `p:sp`
/// with non-empty text and their own `a:xfrm`, and top-level
/// `p:graphicFrame` holding an `a:tbl`, take part; a placeholder without
/// `a:xfrm` inherits its geometry from the layout and is skipped. Overlaps
/// of at most `TEXT_OVER_TABLE_MIN_OVERLAP_PT` on either axis are not
/// reported.
fn check_text_over_table(
    slide: &str,
    doc: &roxmltree::Document<'_>,
    errors: &mut Vec<String>,
) {
    let Some(sp_tree) = doc
        .descendants()
        .find(|node| is_element(node, PRESENTATIONML_NS, "spTree"))
    else {
        return;
    };
    let (text_shapes, tables) = text_shapes_and_tables(&sp_tree);
    let min_overlap = emu_from_pt(TEXT_OVER_TABLE_MIN_OVERLAP_PT);
    for (text_name, text) in &text_shapes {
        for (table_name, table) in &tables {
            let overlap = text.overlap(*table);
            if overlap.0 > min_overlap && overlap.1 > min_overlap {
                errors.push(format!(
                    "{slide}: {}",
                    text_over_table_message(
                        text_name, *text, table_name, *table, overlap
                    )
                ));
            }
        }
    }
}

/// Top-level text-bearing shapes and table frames of an spTree, each with
/// its own geometry; elements without an explicit transform are left out.
fn text_shapes_and_tables(
    sp_tree: &roxmltree::Node<'_, '_>,
) -> (Vec<NamedRect>, Vec<NamedRect>) {
    let mut text_shapes = Vec::new();
    let mut tables = Vec::new();
    for child in sp_tree.children().filter(roxmltree::Node::is_element) {
        if child.tag_name().namespace() != Some(PRESENTATIONML_NS) {
            continue;
        }
        let name = shape_name(&child).unwrap_or_else(|| "<unnamed>".to_string());
        match child.tag_name().name() {
            "sp" if !shape_text(&child).trim().is_empty() => {
                if let Some(rect) = shape_xfrm_emu(&child) {
                    text_shapes.push((name, rect));
                }
            }
            "graphicFrame" if is_table_frame(&child) => {
                if let Some(rect) = graphic_frame_xfrm_emu(&child) {
                    tables.push((name, rect));
                }
            }
            _ => {}
        }
    }
    (text_shapes, tables)
}

/// Whether the graphic frame holds a native table: an `a:graphicData` with
/// the table URI and an `a:tbl` child. Charts and other graphic frames are
/// not tables.
fn is_table_frame(frame: &roxmltree::Node<'_, '_>) -> bool {
    frame
        .descendants()
        .filter(|node| is_element(node, DRAWINGML_NS, "graphicData"))
        .any(|data| {
            data.attribute("uri") == Some(TABLE_GRAPHIC_DATA_URI)
                && data.children().any(|child| is_element(&child, DRAWINGML_NS, "tbl"))
        })
}

/// Describes the overlap from the text shape's side: which table edge it
/// crosses and by how much, plus the overlap rectangle in pt.
fn text_over_table_message(
    text_name: &str,
    text: RectEmu,
    table_name: &str,
    table: RectEmu,
    (overlap_w, overlap_h): (i64, i64),
) -> String {
    let w_pt = emu_to_pt(overlap_w);
    let h_pt = emu_to_pt(overlap_h);
    let relation = match (text.y < table.y, text.bottom() > table.bottom()) {
        (true, false) => {
            format!("extends {h_pt:.1} pt below the top of table \"{table_name}\"")
        }
        (false, true) => {
            format!("extends {h_pt:.1} pt above the bottom of table \"{table_name}\"")
        }
        (false, false) => format!("lies within the height of table \"{table_name}\""),
        (true, true) => format!("spans the full height of table \"{table_name}\""),
    };
    format!("text box \"{text_name}\" {relation} (overlap {w_pt:.1} \u{d7} {h_pt:.1} pt)")
}

#[allow(clippy::cast_precision_loss)] // EMU dims are far below 2^52
fn emu_to_pt(emu: i64) -> f64 {
    emu as f64 / EMU_PER_PT
}

/// Whether the shape's `<p:spPr>` carries a fully opaque `<a:solidFill>`.
fn has_opaque_solid_fill(sp: &roxmltree::Node<'_, '_>) -> bool {
    let Some(sp_pr) =
        sp.children().find(|node| is_element(node, PRESENTATIONML_NS, "spPr"))
    else {
        return false;
    };
    let Some(solid_fill) = sp_pr
        .children()
        .find(|node| is_element(node, DRAWINGML_NS, "solidFill"))
    else {
        return false;
    };
    // Any <a:alpha val="..."/> below 100000 (100%) makes the fill see-through.
    let translucent = solid_fill
        .descendants()
        .filter(|node| is_element(node, DRAWINGML_NS, "alpha"))
        .any(|alpha| {
            alpha
                .attribute("val")
                .and_then(|val| val.parse::<i64>().ok())
                .is_some_and(|val| val < 100_000)
        });
    !translucent
}

// ── check (d): same-color text-on-fill contrast ─────────────────────

/// A text run whose explicit solid color equals its enclosing shape or table
/// cell fill renders invisible. Only exact
/// `<a:srgbClr>` equality is flagged — theme-relative colors would need
/// resolution and are out of scope for a WARN heuristic.
fn check_contrast(
    slide: &str,
    doc: &roxmltree::Document<'_>,
    warnings: &mut Vec<String>,
) {
    // Shapes: <p:sp><p:spPr><a:solidFill> vs run colors inside its txBody.
    for sp in doc
        .descendants()
        .filter(|node| is_element(node, PRESENTATIONML_NS, "sp"))
    {
        let fill = sp
            .children()
            .find(|node| is_element(node, PRESENTATIONML_NS, "spPr"))
            .and_then(|sp_pr| direct_solid_fill_srgb(&sp_pr));
        let Some(fill) = fill else { continue };
        let name = shape_name(&sp).unwrap_or_else(|| "<unnamed>".to_string());
        report_same_color_runs(slide, &sp, &fill, &format!("shape \"{name}\""), warnings);
    }

    // Table cells: <a:tc><a:tcPr><a:solidFill> vs run colors in the cell.
    for tc in doc.descendants().filter(|node| is_element(node, DRAWINGML_NS, "tc")) {
        let fill = tc
            .children()
            .find(|node| is_element(node, DRAWINGML_NS, "tcPr"))
            .and_then(|tc_pr| direct_solid_fill_srgb(&tc_pr));
        let Some(fill) = fill else { continue };
        report_same_color_runs(slide, &tc, &fill, "table cell", warnings);
    }
}

fn report_same_color_runs(
    slide: &str,
    scope: &roxmltree::Node<'_, '_>,
    fill: &str,
    scope_label: &str,
    warnings: &mut Vec<String>,
) {
    for run in scope.descendants().filter(|node| is_element(node, DRAWINGML_NS, "r")) {
        let run_color = run
            .children()
            .find(|node| is_element(node, DRAWINGML_NS, "rPr"))
            .and_then(|r_pr| direct_solid_fill_srgb(&r_pr));
        if run_color
            .as_deref()
            .is_some_and(|color| color.eq_ignore_ascii_case(fill))
        {
            let text: String = run
                .children()
                .filter(|node| is_element(node, DRAWINGML_NS, "t"))
                .filter_map(|node| node.text())
                .collect();
            let snippet: String = text.chars().take(40).collect();
            warnings.push(format!(
                "{slide}: run \"{snippet}\" in {scope_label} uses color #{fill} equal to its \
                 enclosing fill — the text is invisible"
            ));
        }
    }
}

/// `<a:srgbClr val>` of a direct `<a:solidFill>` child of `node`, if any.
fn direct_solid_fill_srgb(node: &roxmltree::Node<'_, '_>) -> Option<String> {
    let solid_fill = node
        .children()
        .find(|child| is_element(child, DRAWINGML_NS, "solidFill"))?;
    solid_fill
        .children()
        .find(|child| is_element(child, DRAWINGML_NS, "srgbClr"))
        .and_then(|clr| clr.attribute("val"))
        .map(str::to_ascii_uppercase)
}

// ── check (e): duplicate shape text ─────────────────────────────────

/// Two shapes on the same slide carrying identical (non-trivial) text is the
/// phantom-duplicate class: a matcher artifact emitted the same content
/// twice at different positions.
fn check_duplicates(
    slide: &str,
    doc: &roxmltree::Document<'_>,
    warnings: &mut Vec<String>,
) {
    let mut by_text: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sp in doc
        .descendants()
        .filter(|node| is_element(node, PRESENTATIONML_NS, "sp"))
    {
        let text = normalize_whitespace(&shape_text(&sp));
        if text.chars().count() < DUPLICATE_TEXT_MIN_CHARS {
            continue;
        }
        let name = shape_name(&sp).unwrap_or_else(|| "<unnamed>".to_string());
        by_text.entry(text).or_default().push(name);
    }
    for (text, shapes) in by_text {
        if shapes.len() > 1 {
            let snippet: String = text.chars().take(40).collect();
            warnings.push(format!(
                "{slide}: {} shapes ({}) carry identical text \"{snippet}\" — possible \
                 phantom duplicate",
                shapes.len(),
                shapes.join(", ")
            ));
        }
    }
}

// ── shared helpers ───────────────────────────────────────────────────

fn shape_name(node: &roxmltree::Node<'_, '_>) -> Option<String> {
    node.descendants()
        .find(|child| is_element(child, PRESENTATIONML_NS, "cNvPr"))
        .and_then(|c_nv_pr| c_nv_pr.attribute("name"))
        .map(ToOwned::to_owned)
}

fn shape_text(node: &roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|child| is_element(child, DRAWINGML_NS, "t"))
        .filter_map(|child| child.text())
        .collect()
}

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDE_HEAD: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>",
        "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
        "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
        "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">",
        "<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/>",
        "</p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/>",
        "<a:ext cx=\"12192000\" cy=\"6858000\"/></a:xfrm></p:grpSpPr>"
    );
    const SLIDE_TAIL: &str = "</p:spTree></p:cSld></p:sld>";
    const CHART_GRAPHIC_DATA_URI: &str =
        "http://schemas.openxmlformats.org/drawingml/2006/chart";

    fn off_ext(x: f64, y: f64, w: f64, h: f64) -> String {
        format!(
            "<a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>",
            emu_from_pt(x),
            emu_from_pt(y),
            emu_from_pt(w),
            emu_from_pt(h)
        )
    }

    /// A top-level `p:sp` at (x, y, w, h) pt carrying `text` in one run; an
    /// empty `text` gives a textless paragraph.
    fn shape(name: &str, x: f64, y: f64, w: f64, h: f64, text: &str) -> String {
        let paragraph = if text.is_empty() {
            "<a:p/>".to_string()
        } else {
            format!("<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{text}</a:t></a:r></a:p>")
        };
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
             <p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
             <p:txBody><a:bodyPr/>{paragraph}</p:txBody></p:sp>",
            off_ext(x, y, w, h)
        )
    }

    /// A top-level `p:graphicFrame` at (x, y, w, h) pt whose graphicData
    /// carries `uri` and `payload`.
    fn graphic_frame(
        name: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        uri: &str,
        payload: &str,
    ) -> String {
        format!(
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"3\" name=\"{name}\"/>\
             <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr>\
             <p:nvPr/></p:nvGraphicFramePr><p:xfrm>{}</p:xfrm><a:graphic>\
             <a:graphicData uri=\"{uri}\">{payload}</a:graphicData></a:graphic></p:graphicFrame>",
            off_ext(x, y, w, h)
        )
    }

    /// The native table every test uses: 36 pt from the left, top edge at
    /// 182.4 pt, 852 pt wide, 60.8 pt tall (bottom edge at 243.2 pt).
    fn probe_table() -> String {
        graphic_frame(
            "Table 4",
            36.0,
            182.4,
            852.0,
            60.8,
            TABLE_GRAPHIC_DATA_URI,
            "<a:tbl><a:tblPr/><a:tblGrid><a:gridCol w=\"5410200\"/></a:tblGrid>\
             <a:tr h=\"386080\"><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>Metric</a:t></a:r></a:p>\
             </a:txBody></a:tc></a:tr></a:tbl>",
        )
    }

    fn text_over_table_errors(shapes: &[String]) -> Vec<String> {
        let xml = format!("{SLIDE_HEAD}{}{SLIDE_TAIL}", shapes.concat());
        let doc = roxmltree::Document::parse(&xml).expect("well-formed slide XML");
        let mut errors = Vec::new();
        check_text_over_table("ppt/slides/slide1.xml", &doc, &mut errors);
        errors
    }

    #[test]
    fn text_box_reaching_into_the_table_top_is_an_error() {
        let errors = text_over_table_errors(&[
            shape("TextBox 2", 36.0, 100.0, 400.0, 120.0, "Echoline caption"),
            probe_table(),
        ]);
        assert_eq!(
            errors,
            [
                "ppt/slides/slide1.xml: text box \"TextBox 2\" extends 37.6 pt below the top of \
              table \"Table 4\" (overlap 400.0 \u{d7} 37.6 pt)"
            ]
        );
    }

    #[test]
    fn either_sptree_order_is_reported() {
        let errors = text_over_table_errors(&[
            probe_table(),
            shape("TextBox 2", 36.0, 100.0, 400.0, 120.0, "Echoline caption"),
        ]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("extends 37.6 pt below the top of table \"Table 4\""),
            "{errors:?}"
        );
    }

    #[test]
    fn touching_or_sub_tolerance_overlaps_are_not_reported() {
        // Bottom edge on the table top, then 0.4 pt and 0.5 pt into it.
        for height in [82.4, 82.8, 82.9] {
            let errors = text_over_table_errors(&[
                shape("TextBox 2", 36.0, 100.0, 400.0, height, "Echoline caption"),
                probe_table(),
            ]);
            assert!(errors.is_empty(), "height {height}: {errors:?}");
        }
        // 0.6 pt into the table is past the 0.5 pt floor.
        let errors = text_over_table_errors(&[
            shape("TextBox 2", 36.0, 100.0, 400.0, 83.0, "Echoline caption"),
            probe_table(),
        ]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("extends 0.6 pt below the top of table"),
            "{errors:?}"
        );
    }

    #[test]
    fn text_box_above_or_beside_the_table_is_not_reported() {
        let above = text_over_table_errors(&[
            shape("TextBox 2", 36.0, 100.0, 400.0, 60.0, "Echoline caption"),
            probe_table(),
        ]);
        assert!(above.is_empty(), "{above:?}");

        // Vertical overlap, but 0.2 pt short of the table's right edge.
        let beside = text_over_table_errors(&[
            shape("TextBox 2", 887.8, 190.0, 50.0, 20.0, "Echoline caption"),
            probe_table(),
        ]);
        assert!(beside.is_empty(), "{beside:?}");
    }

    /// `shape`, turned clockwise by `rot` (60000ths of a degree).
    fn turned_shape(
        name: &str,
        (x, y, w, h): (f64, f64, f64, f64),
        rot: i64,
        text: &str,
    ) -> String {
        shape(name, x, y, w, h, text)
            .replace("<a:xfrm>", &format!("<a:xfrm rot=\"{rot}\">"))
    }

    #[test]
    fn text_box_turned_beside_the_table_is_not_reported() {
        // Upright, the label's frame (40..240 pt across, 182.4..212.4 pt
        // down) reaches 40 pt into the table; turned a quarter back about
        // its centre it stands 125..155 pt across, left of the table.
        let table = graphic_frame(
            "Table 3",
            200.0,
            120.0,
            240.0,
            150.0,
            TABLE_GRAPHIC_DATA_URI,
            "<a:tbl><a:tblPr/></a:tbl>",
        );
        let frame = (40.0, 182.4, 200.0, 30.0);
        let upright = text_over_table_errors(&[
            turned_shape("TextBox 2", frame, 0, "Region totals"),
            table.clone(),
        ]);
        assert_eq!(upright.len(), 1, "{upright:?}");
        for rot in [16_200_000, 5_400_000, -5_400_000] {
            let errors = text_over_table_errors(&[
                turned_shape("TextBox 2", frame, rot, "Region totals"),
                table.clone(),
            ]);
            assert!(errors.is_empty(), "rot {rot}: {errors:?}");
        }
    }

    #[test]
    fn text_box_turned_into_the_table_is_an_error() {
        // Upright, 300..500 pt across and 100..130 pt down, above the
        // table; turned a quarter it stands 15..215 pt down, 32.6 pt past
        // the table's top.
        let frame = (300.0, 100.0, 200.0, 30.0);
        let upright = text_over_table_errors(&[
            turned_shape("TextBox 2", frame, 0, "Echoline caption"),
            probe_table(),
        ]);
        assert!(upright.is_empty(), "{upright:?}");
        let turned = text_over_table_errors(&[
            turned_shape("TextBox 2", frame, 16_200_000, "Echoline caption"),
            probe_table(),
        ]);
        assert_eq!(turned.len(), 1, "{turned:?}");
        assert!(
            turned[0].contains("extends 32.6 pt below the top of table \"Table 4\""),
            "{turned:?}"
        );
        // Turned 30°, its box is 188.2 pt wide and 126.0 pt tall about the
        // same centre: 52 pt down to 178 pt, short of the table.
        let slight = text_over_table_errors(&[
            turned_shape("TextBox 2", frame, 1_800_000, "Echoline caption"),
            probe_table(),
        ]);
        assert!(slight.is_empty(), "{slight:?}");
    }

    #[test]
    fn turned_frames_are_bounded_about_their_centre() {
        let rect = RectEmu { x: 1000, y: 2000, cx: 400, cy: 100 };
        assert_eq!(rect.turned(0), rect);
        assert_eq!(rect.turned(10_800_000), rect);
        let quarter = RectEmu { x: 1150, y: 1850, cx: 100, cy: 400 };
        assert_eq!(rect.turned(5_400_000), quarter);
        assert_eq!(rect.turned(-5_400_000), quarter);
        assert_eq!(rect.turned(16_200_000), quarter);
        // 45°: (400 + 100) / √2 = 353.6 either way.
        let eighth = rect.turned(2_700_000);
        assert_eq!((eighth.cx, eighth.cy), (354, 354));
        assert_eq!((eighth.x, eighth.y), (1023, 1873));
    }

    #[test]
    fn turned_filled_shape_is_measured_turned_for_occlusion() {
        // A filled band 540 pt wide and 960 pt tall, turned a quarter,
        // covers the whole 960 × 540 pt slide after content.
        let band = shape("Band", 210.0, -210.0, 540.0, 960.0, "").replace(
            "</a:prstGeom>",
            "</a:prstGeom><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill>",
        );
        let turned = band.replace("<a:xfrm>", "<a:xfrm rot=\"5400000\">");
        let check = |band: &str| {
            let xml = format!(
                "{SLIDE_HEAD}{}{band}{SLIDE_TAIL}",
                shape("Title", 36.0, 36.0, 400.0, 40.0, "Echoline caption")
            );
            let doc = roxmltree::Document::parse(&xml).expect("well-formed slide XML");
            let mut errors = Vec::new();
            check_occlusion(
                "ppt/slides/slide1.xml",
                &doc,
                12_192_000,
                6_858_000,
                &mut errors,
            );
            errors
        };
        assert!(check(&band).is_empty(), "{:?}", check(&band));
        assert_eq!(check(&turned).len(), 1, "{:?}", check(&turned));
    }

    #[test]
    fn textless_shape_over_the_table_is_not_this_check() {
        let errors = text_over_table_errors(&[
            shape("Band", 36.0, 170.0, 400.0, 40.0, ""),
            probe_table(),
        ]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn chart_frames_and_shapes_without_geometry_are_skipped() {
        let chart = graphic_frame(
            "Chart 5",
            36.0,
            182.4,
            852.0,
            60.8,
            CHART_GRAPHIC_DATA_URI,
            "<c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
             r:id=\"rId2\"/>",
        );
        let errors = text_over_table_errors(&[
            shape("TextBox 2", 36.0, 100.0, 400.0, 120.0, "Echoline caption"),
            chart,
        ]);
        assert!(errors.is_empty(), "{errors:?}");

        // A placeholder without its own a:xfrm inherits the layout geometry.
        let placeholder = "<p:sp><p:nvSpPr><p:cNvPr id=\"6\" name=\"Title 1\"/><p:cNvSpPr/>\
                           <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody>\
                           <a:bodyPr/><a:p><a:r><a:t>Inherited geometry</a:t></a:r></a:p></p:txBody>\
                           </p:sp>"
            .to_string();
        let errors = text_over_table_errors(&[placeholder, probe_table()]);
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn message_names_the_crossed_table_edge() {
        let cases = [
            (
                190.0,
                20.0,
                "lies within the height of table \"Table 4\" (overlap 400.0 \u{d7} 20.0 pt)",
            ),
            (
                200.0,
                100.0,
                "extends 43.2 pt above the bottom of table \"Table 4\" (overlap 400.0 \u{d7} 43.2 pt)",
            ),
            (
                100.0,
                300.0,
                "spans the full height of table \"Table 4\" (overlap 400.0 \u{d7} 60.8 pt)",
            ),
        ];
        for (y, h, expected) in cases {
            let errors = text_over_table_errors(&[
                shape("TextBox 2", 36.0, y, 400.0, h, "Echoline caption"),
                probe_table(),
            ]);
            assert_eq!(
                errors,
                [format!("ppt/slides/slide1.xml: text box \"TextBox 2\" {expected}")],
                "y {y} h {h}"
            );
        }
    }
}
