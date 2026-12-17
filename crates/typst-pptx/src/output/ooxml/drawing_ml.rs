//! `DrawingML` (a: namespace) element builders.
//!
//! This module provides builders for `DrawingML` elements used in PPTX files.
//! `DrawingML` handles text, shapes, colors, and other visual elements.
//!
//! # Naming Conventions
//!
//! - Functions are named after the OOXML element they create (e.g., `xfrm` for `<a:xfrm>`)
//! - Builders are used for elements with many optional attributes
//! - Simple elements use factory functions

use super::core::{Element, ElementContent, Emu};
use super::namespaces::prefix::{A, A16, AHYP};
use super::namespaces::uri;
use crate::model::{LineCap, LineDash};

// =============================================================================
// Transform and Geometry
// =============================================================================

/// Create `a:off` element (offset/position).
#[must_use]
pub fn off(x: Emu, y: Emu) -> Element {
    Element::empty(Some(A), "off")
        .with_attr("x", x.to_string())
        .with_attr("y", y.to_string())
}

/// Create `a:ext` element (extents/size).
#[must_use]
pub fn ext(cx: Emu, cy: Emu) -> Element {
    Element::empty(Some(A), "ext")
        .with_attr("cx", cx.to_string())
        .with_attr("cy", cy.to_string())
}

/// Create `a:chOff` element (child offset for groups).
#[must_use]
pub fn ch_off(x: Emu, y: Emu) -> Element {
    Element::empty(Some(A), "chOff")
        .with_attr("x", x.to_string())
        .with_attr("y", y.to_string())
}

/// Create `a:chExt` element (child extents for groups).
#[must_use]
pub fn ch_ext(cx: Emu, cy: Emu) -> Element {
    Element::empty(Some(A), "chExt")
        .with_attr("cx", cx.to_string())
        .with_attr("cy", cy.to_string())
}

/// Create `a:xfrm` element (transform with position and size).
#[must_use]
pub fn xfrm(x: Emu, y: Emu, cx: Emu, cy: Emu) -> Element {
    Element::new(Some(A), "xfrm")
        .with_child(off(x, y))
        .with_child(ext(cx, cy))
}

/// Create `a:xfrm` element turned `degrees` clockwise about its centre
/// (`@rot`, in 60000ths of a degree); 0 writes no turn.
#[must_use]
pub fn xfrm_rotated(x: Emu, y: Emu, cx: Emu, cy: Emu, degrees: f64) -> Element {
    let xfrm = xfrm(x, y, cx, cy);
    match rotation_angle(degrees) {
        0 => xfrm,
        rot => xfrm.with_attr("rot", rot.to_string()),
    }
}

/// A clockwise turn as `ST_Angle`: 60000ths of a degree, from 0 up to a
/// full turn.
#[allow(clippy::cast_possible_truncation)] // within a full turn
fn rotation_angle(degrees: f64) -> i64 {
    const TURN: i64 = 360 * 60_000;
    if !degrees.is_finite() {
        return 0;
    }
    ((degrees * 60_000.0).round() as i64).rem_euclid(TURN)
}

/// Create `a:prstGeom` element (preset geometry).
#[must_use]
pub fn prst_geom(preset: &str) -> Element {
    Element::new(Some(A), "prstGeom")
        .with_attr("prst", preset)
        .with_child(Element::empty(Some(A), "avLst"))
}

/// Create `a:prstGeom` element with adjustment value (for corner radius etc.).
///
/// The adjustment value controls shape properties like corner radius for `roundRect`.
/// For `roundRect`, `adj` is the percentage of the shorter dimension (0-50000).
#[must_use]
pub fn prst_geom_with_adj(preset: &str, adj: i64) -> Element {
    let gd = Element::empty(Some(A), "gd")
        .with_attr("name", "adj")
        .with_attr("fmla", format!("val {adj}"));
    let av_lst = Element::new(Some(A), "avLst").with_child(gd);
    Element::new(Some(A), "prstGeom")
        .with_attr("prst", preset)
        .with_child(av_lst)
}

// =============================================================================
// Colors and Fills
// =============================================================================

/// Create `a:srgbClr` element (RGB color).
#[must_use]
pub fn srgb_clr(r: u8, g: u8, b: u8) -> Element {
    let hex = format!("{r:02X}{g:02X}{b:02X}");
    Element::empty(Some(A), "srgbClr").with_attr("val", hex)
}

/// Create `a:schemeClr` element (scheme/theme color).
#[must_use]
pub fn scheme_clr(val: &str) -> Element {
    Element::empty(Some(A), "schemeClr").with_attr("val", val)
}

/// Create `a:solidFill` element with RGB color.
#[must_use]
pub fn solid_fill_rgb(r: u8, g: u8, b: u8) -> Element {
    Element::new(Some(A), "solidFill").with_child(srgb_clr(r, g, b))
}

/// Create `a:srgbClr` element (RGB color) that is `alpha` opaque, out of
/// 255 (`a:alpha`); `None` or 255 is opaque.
#[must_use]
pub fn srgb_clr_alpha(r: u8, g: u8, b: u8, alpha: Option<u8>) -> Element {
    match alpha.filter(|&a| a < 255) {
        Some(a) => srgb_clr(r, g, b).with_child(
            Element::empty(Some(A), "alpha").with_attr("val", alpha_percent(a)),
        ),
        None => srgb_clr(r, g, b),
    }
}

/// Create `a:solidFill` element with an RGB color `alpha` opaque, out of
/// 255; `None` or 255 is opaque.
#[must_use]
pub fn solid_fill_rgba(r: u8, g: u8, b: u8, alpha: Option<u8>) -> Element {
    Element::new(Some(A), "solidFill").with_child(srgb_clr_alpha(r, g, b, alpha))
}

/// An alpha out of 255 as `ST_PositiveFixedPercentage`: thousandths of a
/// percent, so 100000 is opaque.
fn alpha_percent(alpha: u8) -> String {
    ((u32::from(alpha) * 100_000 + 127) / 255).to_string()
}

/// Create `a:noFill` element.
#[must_use]
pub const fn no_fill() -> Element {
    Element::empty(Some(A), "noFill")
}

// =============================================================================
// Lines and Strokes
// =============================================================================

/// Create `a:ln` element (line/outline).
#[must_use]
pub fn ln(width_emu: Emu) -> Element {
    Element::new(Some(A), "ln").with_attr("w", width_emu.to_string())
}

/// Create `a:ln` element with color.
#[must_use]
pub fn ln_with_fill(width_emu: Emu, r: u8, g: u8, b: u8) -> Element {
    ln(width_emu).with_child(solid_fill_rgb(r, g, b))
}

/// Create `a:ln` element with a color `alpha` opaque, out of 255; `None`
/// or 255 is opaque.
#[must_use]
pub fn ln_with_fill_alpha(
    width_emu: Emu,
    r: u8,
    g: u8,
    b: u8,
    alpha: Option<u8>,
) -> Element {
    ln(width_emu).with_child(solid_fill_rgba(r, g, b, alpha))
}

/// Give a line (`a:ln`, or a table cell's `a:lnL` etc., which already holds
/// its fill) a dash pattern and a cap. `CT_LineProperties` takes the dash
/// right after the fill, ahead of the join and the arrow ends, which these
/// lines don't have.
#[must_use]
pub fn with_dash(
    line: Element,
    dash: Option<&LineDash>,
    cap: Option<LineCap>,
) -> Element {
    let line = match cap {
        Some(cap) => line.with_attr("cap", cap.ooxml()),
        None => line,
    };
    match dash {
        None => line,
        Some(LineDash::Preset(preset)) => line.with_child(
            Element::empty(Some(A), "prstDash").with_attr("val", preset.ooxml()),
        ),
        Some(LineDash::Custom(stops)) => line.with_child(stops.iter().fold(
            Element::new(Some(A), "custDash"),
            |cust, stop| {
                cust.with_child(
                    Element::empty(Some(A), "ds")
                        .with_attr("d", line_width_percent(stop.dash))
                        .with_attr("sp", line_width_percent(stop.space)),
                )
            },
        )),
    }
}

/// A length in multiples of the line width as `ST_PositivePercentage`:
/// thousandths of a percent, so 100000 is one line width. The schema takes
/// no 0, so a dash of no length is the shortest it takes.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to u32's range
fn line_width_percent(widths: f64) -> String {
    let value = (widths * 100_000.0).round().clamp(1.0, f64::from(i32::MAX));
    (value as u32).to_string()
}

// =============================================================================
// Text Body and Properties
// =============================================================================

/// Create `a:bodyPr` element (text body properties).
#[must_use]
pub fn body_pr() -> BodyPrBuilder {
    BodyPrBuilder::new()
}

/// Create `a:bodyPr` element with anchor attribute (vertical alignment).
#[must_use]
pub fn body_pr_anchor(anchor: &str) -> Element {
    body_pr()
        .anchor(match anchor {
            "t" => "t",
            "b" => "b",
            _ => "ctr",
        })
        .build()
}

/// Builder for `a:bodyPr` element.
#[derive(Debug, Default)]
pub struct BodyPrBuilder {
    wrap: Option<&'static str>,
    anchor: Option<&'static str>,
    rtl_col: Option<bool>,
    l_ins: Option<Emu>,
    t_ins: Option<Emu>,
    r_ins: Option<Emu>,
    b_ins: Option<Emu>,
}

impl BodyPrBuilder {
    fn new() -> Self {
        Self::default()
    }

    /// Set text wrapping: "square" (default) or "none".
    #[must_use]
    pub const fn wrap(mut self, val: &'static str) -> Self {
        self.wrap = Some(val);
        self
    }

    /// Set vertical anchor: "t" (top), "ctr" (center), "b" (bottom).
    #[must_use]
    pub const fn anchor(mut self, val: &'static str) -> Self {
        self.anchor = Some(val);
        self
    }

    /// Set RTL column order.
    #[must_use]
    pub const fn rtl_col(mut self, val: bool) -> Self {
        self.rtl_col = Some(val);
        self
    }

    /// Set left inset in EMU.
    #[must_use]
    pub const fn l_ins(mut self, val: Emu) -> Self {
        self.l_ins = Some(val);
        self
    }

    /// Set top inset in EMU.
    #[must_use]
    pub const fn t_ins(mut self, val: Emu) -> Self {
        self.t_ins = Some(val);
        self
    }

    /// Set right inset in EMU.
    #[must_use]
    pub const fn r_ins(mut self, val: Emu) -> Self {
        self.r_ins = Some(val);
        self
    }

    /// Set bottom inset in EMU.
    #[must_use]
    pub const fn b_ins(mut self, val: Emu) -> Self {
        self.b_ins = Some(val);
        self
    }

    /// Build the element.
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::empty(Some(A), "bodyPr");
        if let Some(w) = self.wrap {
            elem = elem.with_attr("wrap", w);
        }
        if let Some(a) = self.anchor {
            elem = elem.with_attr("anchor", a);
        }
        if let Some(rtl) = self.rtl_col {
            elem = elem.with_attr("rtlCol", if rtl { "1" } else { "0" });
        }
        if let Some(l) = self.l_ins {
            elem = elem.with_attr("lIns", l.to_string());
        }
        if let Some(t) = self.t_ins {
            elem = elem.with_attr("tIns", t.to_string());
        }
        if let Some(r) = self.r_ins {
            elem = elem.with_attr("rIns", r.to_string());
        }
        if let Some(b) = self.b_ins {
            elem = elem.with_attr("bIns", b.to_string());
        }
        elem
    }
}

/// Create `a:lstStyle` element (list style - usually empty in shapes).
#[must_use]
pub const fn lst_style() -> Element {
    Element::empty(Some(A), "lstStyle")
}

/// Create a populated `a:lstStyle` from resolved body style levels.
///
/// Emits `<a:lvl1pPr>` through `<a:lvl9pPr>` with bullet, indent, spacing,
/// and `<a:defRPr>` from the template master. This allows non-placeholder
/// shapes (direct textboxes) to inherit template bullet formatting.
const BODY_LEVEL_NAMES: [&str; 9] = [
    "lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr",
    "lvl8pPr", "lvl9pPr",
];

#[must_use]
pub fn lst_style_from_body_levels(
    levels: &[crate::output::pptx::BodyLevelStyle],
    scale: f64,
) -> Element {
    let mut lst = Element::new(Some(A), "lstStyle");

    for (i, level) in levels.iter().enumerate().take(9) {
        let mut lvl_elem = Element::new(Some(A), BODY_LEVEL_NAMES[i]);
        lvl_elem = apply_body_level_indentation(lvl_elem, level, scale);
        lvl_elem = apply_body_level_alignment(lvl_elem, level);
        // CT_TextParagraphProperties child sequence: spacing (lnSpc, spcBef,
        // spcAft) precedes bullet properties, which precede defRPr.
        lvl_elem = apply_body_level_spacing(lvl_elem, level, scale);
        lvl_elem = apply_body_level_bullets(lvl_elem, level);
        lvl_elem = lvl_elem.with_child(body_level_def_rpr(level, scale));

        lst = lst.with_child(with_canonical_p_pr_child_order(lvl_elem));
    }

    lst
}

/// Rank of a `CT_TextParagraphProperties` child in the canonical schema
/// sequence (ECMA-376 §21.1.2.2.7): `lnSpc`, `spcBef`, `spcAft`, `buClr*`,
/// `buSz*`, `buFont*`, `bu(None|AutoNum|Char)`, `tabLst`, `defRPr`, `extLst`.
fn p_pr_child_rank(name: &str) -> u8 {
    match name {
        "lnSpc" => 0,
        "spcBef" => 1,
        "spcAft" => 2,
        "buClrTx" | "buClr" => 3,
        "buSzTx" | "buSzPct" | "buSzPts" => 4,
        "buFontTx" | "buFont" => 5,
        "buNone" | "buAutoNum" | "buChar" => 6,
        "tabLst" => 7,
        "defRPr" => 8,
        // extLst (and anything unrecognized) stays last.
        _ => 9,
    }
}

/// Stable-sort the children of a paragraph-properties element (`a:pPr`,
/// `a:lvlXpPr`, `a:defPPr`) into the canonical `CT_TextParagraphProperties`
/// sequence. Order only: attributes, values, and the relative order of
/// same-rank children are preserved. `PowerPoint` demands file repair when
/// e.g. `spcBef` is emitted after `buChar`.
fn with_canonical_p_pr_child_order(mut elem: Element) -> Element {
    if let ElementContent::Children(children) = &mut elem.content {
        children.sort_by_key(|child| p_pr_child_rank(child.name));
    }
    elem
}

fn apply_body_level_indentation(
    mut level_elem: Element,
    level: &crate::output::pptx::BodyLevelStyle,
    scale: f64,
) -> Element {
    if let Some(mar_l) = level.mar_l_emu {
        level_elem = level_elem.with_attr("marL", scaled_i64(mar_l, scale).to_string());
    }
    if let Some(indent) = level.indent_emu {
        level_elem =
            level_elem.with_attr("indent", scaled_i64(indent, scale).to_string());
    }
    level_elem
}

fn apply_body_level_alignment(
    mut level_elem: Element,
    level: &crate::output::pptx::BodyLevelStyle,
) -> Element {
    if let Some(alignment) = body_level_align_attr(level) {
        level_elem = level_elem.with_attr("algn", alignment);
    }
    level_elem
}

fn body_level_align_attr(
    level: &crate::output::pptx::BodyLevelStyle,
) -> Option<&'static str> {
    use crate::model::ParaAlign;

    match level.align.as_ref()? {
        ParaAlign::Left => Some("l"),
        ParaAlign::Center => Some("ctr"),
        ParaAlign::Right => Some("r"),
        ParaAlign::Justify => Some("just"),
    }
}

fn apply_body_level_bullets(
    mut level_elem: Element,
    level: &crate::output::pptx::BodyLevelStyle,
) -> Element {
    if level.bullet_none {
        return level_elem.with_child(Element::empty(Some(A), "buNone"));
    }
    if let Some(font) = &level.bullet_font {
        level_elem = level_elem.with_child(
            Element::empty(Some(A), "buFont").with_attr("typeface", font.as_str()),
        );
    }
    if let Some(character) = level.bullet_char {
        level_elem = level_elem.with_child(
            Element::empty(Some(A), "buChar").with_attr("char", character.to_string()),
        );
    }
    if let Some(number_type) = &level.bullet_auto_num {
        level_elem = level_elem.with_child(
            Element::empty(Some(A), "buAutoNum").with_attr("type", number_type.as_str()),
        );
    }
    level_elem
}

fn apply_body_level_spacing(
    mut level_elem: Element,
    level: &crate::output::pptx::BodyLevelStyle,
    scale: f64,
) -> Element {
    if let Some(space_before) = level.space_before_pt {
        level_elem = level_elem
            .with_child(spacing_element("spcBef", scaled_points(space_before, scale)));
    }
    if let Some(space_after) = level.space_after_pt {
        level_elem = level_elem
            .with_child(spacing_element("spcAft", scaled_points(space_after, scale)));
    }
    level_elem
}

fn spacing_element(name: &'static str, value: i64) -> Element {
    let spacing = Element::empty(Some(A), "spcPts").with_attr("val", value.to_string());
    Element::new(Some(A), name).with_child(spacing)
}

fn body_level_def_rpr(
    level: &crate::output::pptx::BodyLevelStyle,
    scale: f64,
) -> Element {
    let mut def_rpr = Element::new(Some(A), "defRPr");
    if let Some(size) = level.size_pt {
        def_rpr = def_rpr.with_attr("sz", scaled_points(size, scale).to_string());
    }
    if level.bold == Some(true) {
        def_rpr = def_rpr.with_attr("b", "1");
    }
    if level.italic == Some(true) {
        def_rpr = def_rpr.with_attr("i", "1");
    }
    if let Some(color) = level.color {
        let fill = Element::new(Some(A), "solidFill")
            .with_child(srgb_clr(color.r, color.g, color.b));
        def_rpr = def_rpr.with_child(fill);
    }
    if let Some(font) = &level.font {
        def_rpr = def_rpr
            .with_child(Element::empty(Some(A), "latin").with_attr("typeface", font));
    }
    def_rpr
}

fn scaled_i64(value: i64, scale: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    {
        (value as f64 * scale) as i64
    }
}

fn scaled_points(value: f64, scale: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    {
        (value * scale * 100.0) as i64
    }
}

// =============================================================================
// Paragraphs
// =============================================================================

/// Create `a:p` element (paragraph).
#[must_use]
pub const fn p() -> Element {
    Element::new(Some(A), "p")
}

/// Create `a:br` element (line break within a paragraph).
#[must_use]
pub const fn br() -> Element {
    Element::empty(Some(A), "br")
}

/// Create `a:pPr` element (paragraph properties).
#[must_use]
pub fn p_pr() -> PPrBuilder {
    PPrBuilder::new()
}

/// Builder for `a:pPr` element.
#[derive(Debug, Default)]
pub struct PPrBuilder {
    algn: Option<&'static str>,
    rtl: Option<bool>,
    mar_l: Option<Emu>,
    indent: Option<Emu>,
    lvl: Option<u32>,
    children: Vec<Element>,
}

impl PPrBuilder {
    fn new() -> Self {
        Self::default()
    }

    /// Set alignment: "l" (left), "ctr" (center), "r" (right), "just" (justify).
    #[must_use]
    pub const fn algn(mut self, val: &'static str) -> Self {
        self.algn = Some(val);
        self
    }

    /// Set right-to-left text direction.
    #[must_use]
    pub const fn rtl(mut self, val: bool) -> Self {
        self.rtl = Some(val);
        self
    }

    /// Set left margin in EMU.
    #[must_use]
    pub const fn mar_l(mut self, val: Emu) -> Self {
        self.mar_l = Some(val);
        self
    }

    /// Set first-line indent in EMU.
    #[must_use]
    pub const fn indent(mut self, val: Emu) -> Self {
        self.indent = Some(val);
        self
    }

    /// Set list level (0-4) for inheriting from master body style.
    #[must_use]
    pub const fn lvl(mut self, val: u32) -> Self {
        self.lvl = Some(val);
        self
    }

    /// Add bullet character.
    #[must_use]
    pub fn bu_char(mut self, ch: char) -> Self {
        self.children
            .push(Element::empty(Some(A), "buChar").with_attr("char", ch.to_string()));
        self
    }

    /// Add bullet font.
    #[must_use]
    pub fn bu_font(mut self, typeface: &str) -> Self {
        self.children
            .push(Element::empty(Some(A), "buFont").with_attr("typeface", typeface));
        self
    }

    /// Set line spacing as a percentage of single spacing, in thousandths
    /// of a percent (100 000 is single).
    #[must_use]
    pub fn ln_spc_pct(mut self, thousandths: i64) -> Self {
        self.children.push(Element::new(Some(A), "lnSpc").with_child(
            Element::empty(Some(A), "spcPct").with_attr("val", thousandths.to_string()),
        ));
        self
    }

    /// Add space before the paragraph, in hundredths of a point.
    #[must_use]
    pub fn spc_bef(mut self, hundredths: i64) -> Self {
        self.children.push(spacing_element("spcBef", hundredths));
        self
    }

    /// Add no-bullet marker.
    #[must_use]
    pub fn bu_none(mut self) -> Self {
        self.children.push(Element::empty(Some(A), "buNone"));
        self
    }

    /// Add auto-numbered bullet.
    #[must_use]
    pub fn bu_auto_num(self, num_type: &str) -> Self {
        self.bu_auto_num_at(num_type, None)
    }

    /// Add auto-numbered bullet starting at `start_at` (1 when `None`).
    #[must_use]
    pub fn bu_auto_num_at(mut self, num_type: &str, start_at: Option<u32>) -> Self {
        let mut elem = Element::empty(Some(A), "buAutoNum").with_attr("type", num_type);
        if let Some(start) = start_at.filter(|&n| n != 1) {
            elem = elem.with_attr("startAt", start.to_string());
        }
        self.children.push(elem);
        self
    }

    /// Build the element.
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::new(Some(A), "pPr");

        if let Some(a) = self.algn {
            elem = elem.with_attr("algn", a);
        }
        if let Some(rtl) = self.rtl {
            elem = elem.with_attr("rtl", if rtl { "1" } else { "0" });
        }
        if let Some(m) = self.mar_l {
            elem = elem.with_attr("marL", m.to_string());
        }
        if let Some(i) = self.indent {
            elem = elem.with_attr("indent", i.to_string());
        }
        if let Some(l) = self.lvl {
            elem = elem.with_attr("lvl", l.to_string());
        }

        for child in self.children {
            elem = elem.with_child(child);
        }

        with_canonical_p_pr_child_order(elem)
    }
}

/// Create `a:endParaRPr` element (end paragraph run properties).
#[must_use]
pub fn end_para_r_pr(lang: &str) -> Element {
    Element::empty(Some(A), "endParaRPr")
        .with_attr("lang", lang)
        .with_attr("dirty", "0")
}

/// Create `a:endParaRPr` with an explicit font size in hundredths of a
/// point.
///
/// An empty paragraph's line box takes the paragraph mark's size; an unsized
/// mark falls back to the presentation default (typically 18pt), which is
/// how a content-less table cell ballooned its whole row.
#[must_use]
pub fn end_para_r_pr_sized(lang: &str, sz_hundredths: i32) -> Element {
    Element::empty(Some(A), "endParaRPr")
        .with_attr("lang", lang)
        .with_attr("sz", font_size(sz_hundredths).to_string())
        .with_attr("dirty", "0")
}

// =============================================================================
// Text Runs
// =============================================================================

/// The largest font size and character spacing `DrawingML` allows, in
/// hundredths of a point (`ST_TextFontSize`, `ST_TextPoint`): 4000 pt.
pub const MAX_TEXT_POINT: i32 = 400_000;
/// The smallest font size `DrawingML` allows, in hundredths of a point: 1 pt.
pub const MIN_FONT_SIZE: i32 = 100;

/// A font size in hundredths of a point, within the range `DrawingML`
/// allows (1 to 4000 pt): `PowerPoint` repairs a file with another size.
#[must_use]
pub const fn font_size(hundredths: i32) -> i32 {
    clamp(hundredths, MIN_FONT_SIZE, MAX_TEXT_POINT)
}

const fn clamp(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Create `a:r` element (text run).
#[must_use]
pub const fn r() -> Element {
    Element::new(Some(A), "r")
}

/// Create `a:rPr` element (run properties).
#[must_use]
pub fn r_pr() -> RPrBuilder {
    RPrBuilder::new()
}

/// Builder for `a:rPr` element.
#[derive(Debug, Default)]
pub struct RPrBuilder {
    sz: Option<i32>,
    b: Option<bool>,
    i: Option<bool>,
    u: Option<&'static str>,
    strike: Option<&'static str>,
    spc: Option<i32>,
    baseline: Option<i32>,
    lang: Option<String>,
    dirty: bool,
    children: Vec<Element>,
}

impl RPrBuilder {
    fn new() -> Self {
        Self {
            dirty: false, // default to not dirty
            ..Self::default()
        }
    }

    /// Set font size in hundredths of a point (e.g., 1200 = 12pt).
    #[must_use]
    pub const fn sz(mut self, val: i32) -> Self {
        self.sz = Some(font_size(val));
        self
    }

    /// Set bold.
    #[must_use]
    pub const fn b(mut self, val: bool) -> Self {
        self.b = Some(val);
        self
    }

    /// Set italic.
    #[must_use]
    pub const fn i(mut self, val: bool) -> Self {
        self.i = Some(val);
        self
    }

    /// Set underline: "sng" (single), "dbl" (double), "none".
    #[must_use]
    pub const fn u(mut self, val: &'static str) -> Self {
        self.u = Some(val);
        self
    }

    /// Set strikethrough: "sngStrike" (single), "dblStrike" (double), "noStrike".
    #[must_use]
    pub const fn strike(mut self, val: &'static str) -> Self {
        self.strike = Some(val);
        self
    }

    /// Set letter spacing in hundredths of a point.
    #[must_use]
    pub const fn spc(mut self, val: i32) -> Self {
        self.spc = Some(clamp(val, -MAX_TEXT_POINT, MAX_TEXT_POINT));
        self
    }

    /// Set baseline shift as an OOXML percentage value.
    #[must_use]
    pub const fn baseline(mut self, val: i32) -> Self {
        self.baseline = Some(val);
        self
    }

    /// Set language.
    #[must_use]
    pub fn lang(mut self, val: &str) -> Self {
        self.lang = Some(val.to_string());
        self
    }

    /// Set dirty flag.
    #[must_use]
    pub const fn dirty(mut self, val: bool) -> Self {
        self.dirty = val;
        self
    }

    /// Add solid fill color.
    #[must_use]
    pub fn solid_fill(mut self, r: u8, g: u8, b: u8) -> Self {
        self.children.push(solid_fill_rgb(r, g, b));
        self
    }

    /// Add solid fill color `alpha` opaque, out of 255; `None` or 255 is
    /// opaque.
    #[must_use]
    pub fn solid_fill_alpha(mut self, r: u8, g: u8, b: u8, alpha: Option<u8>) -> Self {
        self.children.push(solid_fill_rgba(r, g, b, alpha));
        self
    }

    /// Add hyperlink click action. The link keeps the run's own colour
    /// (`ahyp:hlinkClr val="tx"`, written as `PowerPoint` writes it);
    /// without it, `PowerPoint` draws linked text in the theme's hyperlink
    /// colour.
    #[must_use]
    pub fn hlink_click(self, r_id: &str) -> Self {
        self.click(r_id, None)
    }

    /// Add a click action that jumps to the slide the relationship `r_id`
    /// targets (`ppaction://hlinksldjump`), in the run's own colour as
    /// [`Self::hlink_click`].
    #[must_use]
    pub fn slide_jump_click(self, r_id: &str) -> Self {
        self.click(r_id, Some("ppaction://hlinksldjump"))
    }

    fn click(mut self, r_id: &str, action: Option<&str>) -> Self {
        let colour = Element::empty(Some(AHYP), "hlinkClr")
            .with_ns_attr("xmlns", "ahyp", uri::HYPERLINK_COLOR_2018)
            .with_attr("val", "tx");
        let ext = Element::new(Some(A), "ext")
            .with_attr("uri", "{A12FA001-AC4F-418D-AE19-62706E023703}")
            .with_child(colour);
        let mut click = Element::new(Some(A), "hlinkClick").with_ns_attr("r", "id", r_id);
        if let Some(action) = action {
            click = click.with_attr("action", action);
        }
        self.children
            .push(click.with_child(Element::new(Some(A), "extLst").with_child(ext)));
        self
    }

    /// Add latin font.
    #[must_use]
    pub fn latin(mut self, typeface: &str) -> Self {
        self.children
            .push(Element::empty(Some(A), "latin").with_attr("typeface", typeface));
        self
    }

    /// Build the element.
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::new(Some(A), "rPr");

        // Emit lang first to match PowerPoint's expected attribute order
        if let Some(lang) = &self.lang {
            elem = elem.with_attr("lang", lang);
        }
        if let Some(sz) = self.sz {
            elem = elem.with_attr("sz", sz.to_string());
        }
        if let Some(b) = self.b {
            elem = elem.with_attr("b", if b { "1" } else { "0" });
        }
        if let Some(i) = self.i {
            elem = elem.with_attr("i", if i { "1" } else { "0" });
        }
        if let Some(u) = self.u {
            elem = elem.with_attr("u", u);
        }
        if let Some(strike) = self.strike {
            elem = elem.with_attr("strike", strike);
        }
        if let Some(spc) = self.spc {
            elem = elem.with_attr("spc", spc.to_string());
        }
        if let Some(baseline) = self.baseline {
            elem = elem.with_attr("baseline", baseline.to_string());
        }
        elem = elem.with_attr("dirty", if self.dirty { "1" } else { "0" });

        for child in self.children {
            elem = elem.with_child(child);
        }

        elem
    }
}

/// Create `a:t` element (text content).
#[must_use]
pub fn t(content: &str) -> Element {
    Element::new(Some(A), "t").with_text(content)
}

// =============================================================================
// Tables
// =============================================================================

/// Create `a:tbl` element (table).
#[must_use]
pub const fn tbl() -> Element {
    Element::new(Some(A), "tbl")
}

/// Create `a:tblPr` element (table properties) - empty version for backwards compatibility.
#[must_use]
pub const fn tbl_pr() -> Element {
    Element::empty(Some(A), "tblPr")
}

/// Create `a:tblPr` builder for table properties with style support.
#[must_use]
pub fn tbl_pr_builder() -> TblPrBuilder {
    TblPrBuilder::new()
}

/// Builder for `a:tblPr` element (table properties).
///
/// Supports:
/// - `tableStyleId` - GUID referencing a style in tableStyles.xml
/// - `firstRow`, `lastRow`, `firstCol`, `lastCol` - special formatting flags
/// - `bandRow`, `bandCol` - banded row/column formatting
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // mirrors OOXML boolean attributes
pub struct TblPrBuilder {
    table_style_id: Option<String>,
    first_row: bool,
    last_row: bool,
    first_col: bool,
    last_col: bool,
    band_row: bool,
    band_col: bool,
}

impl TblPrBuilder {
    fn new() -> Self {
        Self::default()
    }

    /// Set the table style ID (GUID from tableStyles.xml).
    #[must_use]
    pub fn table_style_id(mut self, guid: &str) -> Self {
        self.table_style_id = Some(guid.to_string());
        self
    }

    /// Enable first row special formatting (header row).
    #[must_use]
    pub const fn first_row(mut self, val: bool) -> Self {
        self.first_row = val;
        self
    }

    /// Enable last row special formatting.
    #[must_use]
    pub const fn last_row(mut self, val: bool) -> Self {
        self.last_row = val;
        self
    }

    /// Enable first column special formatting.
    #[must_use]
    pub const fn first_col(mut self, val: bool) -> Self {
        self.first_col = val;
        self
    }

    /// Enable last column special formatting.
    #[must_use]
    pub const fn last_col(mut self, val: bool) -> Self {
        self.last_col = val;
        self
    }

    /// Enable banded row formatting (alternating row colors).
    #[must_use]
    pub const fn band_row(mut self, val: bool) -> Self {
        self.band_row = val;
        self
    }

    /// Enable banded column formatting (alternating column colors).
    #[must_use]
    pub const fn band_col(mut self, val: bool) -> Self {
        self.band_col = val;
        self
    }

    /// Build the `a:tblPr` element.
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::new(Some(A), "tblPr");

        // Add boolean attributes (only when true)
        if self.first_row {
            elem = elem.with_attr("firstRow", "1");
        }
        if self.last_row {
            elem = elem.with_attr("lastRow", "1");
        }
        if self.first_col {
            elem = elem.with_attr("firstCol", "1");
        }
        if self.last_col {
            elem = elem.with_attr("lastCol", "1");
        }
        if self.band_row {
            elem = elem.with_attr("bandRow", "1");
        }
        if self.band_col {
            elem = elem.with_attr("bandCol", "1");
        }

        // Add tableStyleId as child element if present
        if let Some(guid) = self.table_style_id {
            elem =
                elem.with_child(Element::new(Some(A), "tableStyleId").with_text(&guid));
        }

        elem
    }
}

/// Create `a:tblGrid` element (table grid).
#[must_use]
pub const fn tbl_grid() -> Element {
    Element::new(Some(A), "tblGrid")
}

/// Create `a:gridCol` element (grid column) with `a16:colId` extension.
///
/// `PowerPoint` requires each grid column to have a unique `a16:colId` identifier
/// from the Office 2014 Drawing extensions namespace.
#[must_use]
pub fn grid_col(width_emu: Emu, col_id: u32) -> Element {
    let col_id_elem = Element::empty(Some(A16), "colId")
        .with_ns_attr("xmlns", "a16", uri::DRAWING_ML_2014)
        .with_attr("val", col_id.to_string());
    let ext = Element::new(Some(A), "ext")
        .with_attr("uri", "{9D8B030D-6E8A-4147-A177-3AD203B41FA5}")
        .with_child(col_id_elem);
    let ext_lst = Element::new(Some(A), "extLst").with_child(ext);

    Element::new(Some(A), "gridCol")
        .with_attr("w", width_emu.to_string())
        .with_child(ext_lst)
}

/// Create `a:tr` element (table row).
///
/// After appending all `<a:tc>` cells, the caller should also append
/// `tr_row_id_ext(row_id)` as the last child.
#[must_use]
pub fn tr(height_emu: Emu) -> Element {
    Element::new(Some(A), "tr").with_attr("h", height_emu.to_string())
}

/// Create the `a:extLst` for a table row's `a16:rowId`.
#[must_use]
pub fn tr_row_id_ext(row_id: u32) -> Element {
    let row_id_elem = Element::empty(Some(A16), "rowId")
        .with_ns_attr("xmlns", "a16", uri::DRAWING_ML_2014)
        .with_attr("val", row_id.to_string());
    let ext = Element::new(Some(A), "ext")
        .with_attr("uri", "{0D108BD9-81ED-4DB2-BD59-A6C34878D82A}")
        .with_child(row_id_elem);
    Element::new(Some(A), "extLst").with_child(ext)
}

/// Create `a:tc` element (table cell).
#[must_use]
pub const fn tc() -> Element {
    Element::new(Some(A), "tc")
}

/// Create `a:txBody` element (text body, used in table cells).
#[must_use]
pub const fn tx_body() -> Element {
    Element::new(Some(A), "txBody")
}

/// Create `a:tcPr` element (table cell properties).
#[must_use]
pub fn tc_pr() -> TcPrBuilder {
    TcPrBuilder::new()
}

/// Builder for `a:tcPr` element.
#[derive(Debug, Default)]
pub struct TcPrBuilder {
    margins_emu: Option<(Emu, Emu, Emu, Emu)>,
    anchor: Option<&'static str>,
    ln_l: Option<Element>,
    ln_r: Option<Element>,
    ln_t: Option<Element>,
    ln_b: Option<Element>,
    fill: Option<Element>,
}

impl TcPrBuilder {
    fn new() -> Self {
        Self::default()
    }

    /// Set the cell text insets `marL`/`marT`/`marR`/`marB` (EMU). Omitting
    /// them lets `PowerPoint` fall back to its 0.1in L/R, 0.05in T/B defaults.
    #[must_use]
    pub const fn margins(mut self, left: Emu, top: Emu, right: Emu, bottom: Emu) -> Self {
        self.margins_emu = Some((left, top, right, bottom));
        self
    }

    /// Set vertical anchor: "t" (top), "ctr" (center), "b" (bottom).
    #[must_use]
    pub const fn anchor(mut self, val: &'static str) -> Self {
        self.anchor = Some(val);
        self
    }

    /// Add solid fill.
    #[must_use]
    pub fn solid_fill(mut self, r: u8, g: u8, b: u8) -> Self {
        self.fill = Some(solid_fill_rgb(r, g, b));
        self
    }

    /// Add solid fill `alpha` opaque, out of 255; `None` or 255 is opaque.
    #[must_use]
    pub fn solid_fill_alpha(mut self, r: u8, g: u8, b: u8, alpha: Option<u8>) -> Self {
        self.fill = Some(solid_fill_rgba(r, g, b, alpha));
        self
    }

    /// Add left border.
    #[must_use]
    pub fn ln_l(mut self, border: Element) -> Self {
        self.ln_l = Some(side_line("lnL", border));
        self
    }

    /// Add right border.
    #[must_use]
    pub fn ln_r(mut self, border: Element) -> Self {
        self.ln_r = Some(side_line("lnR", border));
        self
    }

    /// Add top border.
    #[must_use]
    pub fn ln_t(mut self, border: Element) -> Self {
        self.ln_t = Some(side_line("lnT", border));
        self
    }

    /// Add bottom border.
    #[must_use]
    pub fn ln_b(mut self, border: Element) -> Self {
        self.ln_b = Some(side_line("lnB", border));
        self
    }

    /// Build the element.
    ///
    /// Children are emitted in the `CT_TableCellProperties` schema sequence
    /// — `lnL`, `lnR`, `lnT`, `lnB`, then the fill — regardless of the order
    /// the builder methods were called in. Emitting the fill ahead of the
    /// border sides is schema-invalid ("unexpected child element lnL",
    /// caught by the OOXML validator).
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::new(Some(A), "tcPr");

        // CT_TableCellProperties orders its inset attributes marL, marR, marT,
        // marB ahead of `anchor`.
        if let Some((left, top, right, bottom)) = self.margins_emu {
            elem = elem
                .with_attr("marL", left.to_string())
                .with_attr("marR", right.to_string())
                .with_attr("marT", top.to_string())
                .with_attr("marB", bottom.to_string());
        }

        if let Some(a) = self.anchor {
            elem = elem.with_attr("anchor", a);
        }

        for child in [self.ln_l, self.ln_r, self.ln_t, self.ln_b, self.fill]
            .into_iter()
            .flatten()
        {
            elem = elem.with_child(child);
        }

        elem
    }
}

/// Create a line-properties element for cell borders. The `TcPrBuilder`
/// `ln_l`/`ln_r`/`ln_t`/`ln_b` methods re-tag it as the side element
/// (`<a:lnL w="...">` etc.).
#[must_use]
pub fn border_line(width_emu: Emu, r: u8, g: u8, b: u8) -> Element {
    border_line_alpha(width_emu, r, g, b, None)
}

/// A table border line whose colour is `alpha` opaque, out of 255; `None`
/// or 255 is opaque.
#[must_use]
pub fn border_line_alpha(
    width_emu: Emu,
    r: u8,
    g: u8,
    b: u8,
    alpha: Option<u8>,
) -> Element {
    Element::new(Some(A), "ln")
        .with_attr("w", width_emu.to_string())
        .with_child(solid_fill_rgba(r, g, b, alpha))
}

/// A border side with no line (`a:noFill`), so neither a table style nor an
/// application's default draws one.
#[must_use]
pub fn no_border_line() -> Element {
    Element::new(Some(A), "ln")
        .with_attr("w", "0")
        .with_child(Element::empty(Some(A), "noFill"))
}

/// Re-tag a line-properties element as a `<a:lnL/lnR/lnT/lnB>` side
/// element. Per ECMA-376, `CT_TableCellProperties`' border sides ARE
/// `CT_LineProperties` — the width and fill live directly on the side
/// element. The previous nested `<a:lnL><a:ln w="..">...</a:ln></a:lnL>`
/// form was schema-invalid and `PowerPoint` ignored it, so authored table
/// borders never actually rendered.
const fn side_line(tag: &'static str, mut line: Element) -> Element {
    line.ns_prefix = Some(A);
    line.name = tag;
    line
}

// =============================================================================
// Graphics
// =============================================================================

/// Create `a:graphic` element.
#[must_use]
pub const fn graphic() -> Element {
    Element::new(Some(A), "graphic")
}

/// Create `a:graphicData` element for tables.
#[must_use]
pub fn graphic_data_table() -> Element {
    Element::new(Some(A), "graphicData")
        .with_attr("uri", super::namespaces::uri::TABLE_GRAPHIC_DATA)
}

/// Create `a:blip` element (for images).
#[must_use]
pub fn blip(r_id: &str) -> Element {
    Element::empty(Some(A), "blip").with_ns_attr("r", "embed", r_id)
}

/// Create `a:stretch` element with `fillRect` (for images).
#[must_use]
pub fn stretch() -> Element {
    Element::new(Some(A), "stretch").with_child(Element::empty(Some(A), "fillRect"))
}

/// Create `a:srcRect`: how much of the picture is cut from each side, in
/// 1/1000th of a percent (e.g., 12500 = 12.5%). A zero side is left out.
#[must_use]
pub fn src_rect(l: i64, t: i64, r: i64, b: i64) -> Element {
    let mut src_rect = Element::empty(Some(A), "srcRect");
    for (name, v) in [("l", l), ("t", t), ("r", r), ("b", b)] {
        if v != 0 {
            src_rect = src_rect.with_attr(name, v.to_string());
        }
    }
    src_rect
}

/// Create `a:stretch` element with `fillRect` insets for contain-mode letterboxing.
/// Inset values are in 1/1000th of a percent (e.g., 12500 = 12.5%).
#[must_use]
pub fn stretch_with_insets(l: i64, t: i64, r: i64, b: i64) -> Element {
    let mut fill_rect = Element::empty(Some(A), "fillRect");
    if l != 0 {
        fill_rect = fill_rect.with_attr("l", l.to_string());
    }
    if t != 0 {
        fill_rect = fill_rect.with_attr("t", t.to_string());
    }
    if r != 0 {
        fill_rect = fill_rect.with_attr("r", r.to_string());
    }
    if b != 0 {
        fill_rect = fill_rect.with_attr("b", b.to_string());
    }
    Element::new(Some(A), "stretch").with_child(fill_rect)
}

/// Create `a:spLocks` element (shape locks).
#[must_use]
pub fn sp_locks() -> SpLocksBuilder {
    SpLocksBuilder::new()
}

/// Builder for `a:spLocks` element.
#[derive(Debug, Default)]
pub struct SpLocksBuilder {
    no_grp: bool,
}

impl SpLocksBuilder {
    fn new() -> Self {
        Self::default()
    }

    /// Set noGrp attribute.
    #[must_use]
    pub const fn no_grp(mut self, val: bool) -> Self {
        self.no_grp = val;
        self
    }

    /// Build the element.
    #[must_use]
    pub fn build(self) -> Element {
        let mut elem = Element::empty(Some(A), "spLocks");
        if self.no_grp {
            elem = elem.with_attr("noGrp", "1");
        }
        elem
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::ooxml::serialize::serialize_fragment;

    #[test]
    fn test_xfrm() {
        let elem = xfrm(0, 0, 914_400, 914_400);
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:xfrm>"));
        assert!(xml.contains("<a:off x=\"0\" y=\"0\""));
        assert!(xml.contains("<a:ext cx=\"914400\" cy=\"914400\""));
    }

    #[test]
    fn test_solid_fill_rgb() {
        let elem = solid_fill_rgb(255, 0, 0);
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:solidFill>"));
        assert!(xml.contains("<a:srgbClr val=\"FF0000\""));
    }

    #[test]
    fn test_paragraph_props() {
        let elem = p_pr().algn("ctr").rtl(false).bu_char('•').build();
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("algn=\"ctr\""));
        assert!(xml.contains("rtl=\"0\""));
        assert!(xml.contains("<a:buChar char=\"•\""));
    }

    /// Position of `needle` in `haystack`; panics with the XML on a miss.
    fn xml_pos(haystack: &str, needle: &str) -> usize {
        haystack
            .find(needle)
            .unwrap_or_else(|| panic!("`{needle}` missing from:\n{haystack}"))
    }

    /// `CT_TextParagraphProperties` children must serialize in the
    /// canonical schema sequence (lnSpc, spcBef, spcAft, bu*, defRPr) no
    /// matter what order a writer assembled them in. `PowerPoint` demands
    /// file repair when e.g. `spcBef` follows `buChar`.
    #[test]
    fn test_p_pr_children_canonical_order() {
        // Deliberately scrambled worst-case assembly order:
        // buFont, buChar, spcBef, defRPr, lnSpc.
        let scrambled = Element::new(Some(A), "pPr")
            .with_child(Element::empty(Some(A), "buFont").with_attr("typeface", "Arial"))
            .with_child(Element::empty(Some(A), "buChar").with_attr("char", "•"))
            .with_child(spacing_element("spcBef", 600))
            .with_child(Element::new(Some(A), "defRPr").with_attr("sz", "1100"))
            .with_child(
                Element::new(Some(A), "lnSpc").with_child(
                    Element::empty(Some(A), "spcPct").with_attr("val", "90000"),
                ),
            );

        let xml = serialize_fragment(&with_canonical_p_pr_child_order(scrambled));

        let ln_spc = xml_pos(&xml, "<a:lnSpc>");
        let spc_bef = xml_pos(&xml, "<a:spcBef>");
        let bu_font = xml_pos(&xml, "<a:buFont");
        let bu_char = xml_pos(&xml, "<a:buChar");
        let def_rpr = xml_pos(&xml, "<a:defRPr");
        assert!(ln_spc < spc_bef, "lnSpc must precede spcBef:\n{xml}");
        assert!(spc_bef < bu_font, "spcBef must precede buFont:\n{xml}");
        assert!(bu_font < bu_char, "buFont must precede buChar:\n{xml}");
        assert!(bu_char < def_rpr, "buChar must precede defRPr:\n{xml}");
    }

    /// Regression: the direct-textbox `lstStyle` writer used to emit
    /// `buFont, buChar, spcBef, defRPr` inside `a:lvl1pPr` — a schema
    /// violation that made `PowerPoint` demand file repair.
    #[test]
    fn test_lst_style_body_level_canonical_order() {
        let level = crate::output::pptx::BodyLevelStyle {
            size_pt: Some(11.0),
            bullet_char: Some('•'),
            bullet_font: Some("Arial".to_string()),
            space_before_pt: Some(6.0),
            space_after_pt: Some(4.0),
            ..Default::default()
        };

        let xml = serialize_fragment(&lst_style_from_body_levels(&[level], 1.0));

        let spc_bef = xml_pos(&xml, "<a:spcBef>");
        let spc_aft = xml_pos(&xml, "<a:spcAft>");
        let bu_font = xml_pos(&xml, "<a:buFont");
        let bu_char = xml_pos(&xml, "<a:buChar");
        let def_rpr = xml_pos(&xml, "<a:defRPr");
        assert!(spc_bef < spc_aft, "spcBef must precede spcAft:\n{xml}");
        assert!(spc_aft < bu_font, "spcAft must precede buFont:\n{xml}");
        assert!(bu_font < bu_char, "buFont must precede buChar:\n{xml}");
        assert!(bu_char < def_rpr, "buChar must precede defRPr:\n{xml}");
    }

    #[test]
    fn test_run_props() {
        let elem = r_pr()
            .sz(1200)
            .b(true)
            .i(false)
            .lang("en-US")
            .solid_fill(255, 0, 0)
            .build();
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("sz=\"1200\""));
        assert!(xml.contains("b=\"1\""));
        assert!(xml.contains("i=\"0\""));
        assert!(xml.contains("lang=\"en-US\""));
        assert!(xml.contains("<a:solidFill>"));
    }

    #[test]
    fn test_text_element() {
        let elem = t("Hello World");
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:t>Hello World</a:t>"));
    }

    #[test]
    fn test_table_structure() {
        let elem = tbl().with_child(tbl_pr()).with_child(
            tbl_grid()
                .with_child(grid_col(914_400, 20_000))
                .with_child(grid_col(914_400, 20_001)),
        );
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:tbl>"));
        assert!(xml.contains("<a:tblPr"));
        assert!(xml.contains("<a:tblGrid>"));
        assert!(xml.contains("<a:gridCol w=\"914400\""));
        assert!(xml.contains("a16:colId"));
        assert!(xml.contains("val=\"20000\""));
        assert!(xml.contains("val=\"20001\""));
    }

    #[test]
    fn test_cell_props_with_border() {
        let elem = tc_pr()
            .anchor("ctr")
            .solid_fill(220, 220, 220)
            .ln_l(border_line(12700, 0, 0, 0))
            .build();
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("anchor=\"ctr\""));
        assert!(xml.contains("<a:solidFill>"));
        // Width lives directly on the side element (CT_LineProperties) —
        // a nested <a:ln> wrapper would be schema-invalid.
        assert!(xml.contains("<a:lnL w=\"12700\">"));
        assert!(!xml.contains("<a:ln "));
        // CT_TableCellProperties sequences border sides ahead of the fill,
        // regardless of builder call order — fill-first is schema-invalid
        // ("unexpected child element lnL").
        let ln_pos = xml.find("<a:lnL").expect("lnL present");
        let fill_pos = xml.find("<a:solidFill>").expect("fill present");
        assert!(ln_pos < fill_pos, "border sides must precede the cell fill: {xml}");
    }
}
