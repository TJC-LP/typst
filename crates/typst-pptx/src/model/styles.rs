//! Rendering style types for the model layer.
//!
//! These types mirror `ir.rs` styling contracts but are serde-friendly and
//! designed for the redesign stage pipeline. All fields that may not be known
//! at model time are `Option`.

use serde::{Deserialize, Serialize};

use crate::model::geometry::Pt;
use crate::model::{AssetHandle, Rect};

// ---------------------------------------------------------------------------
// Color
// ---------------------------------------------------------------------------

/// RGB color with named fields (serde-friendly alternative to tuple struct).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb {
    /// Red channel, 0–255.
    pub r: u8,
    /// Green channel, 0–255.
    pub g: u8,
    /// Blue channel, 0–255.
    pub b: u8,
}

// ---------------------------------------------------------------------------
// Text styling
// ---------------------------------------------------------------------------

/// Run-level baseline shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BaselineShift {
    /// Superscript: written as `a:rPr/@baseline="30000"` (+30%).
    #[serde(rename = "superscript")]
    Superscript,
    /// Subscript: written as `a:rPr/@baseline="-25000"` (−25%).
    #[serde(rename = "subscript")]
    Subscript,
    /// Raw OOXML baseline percentage value, e.g. `30000` for common superscript.
    Percent(i32),
}

impl BaselineShift {
    /// Convert to the OOXML `a:rPr/@baseline` value.
    #[must_use]
    pub const fn to_ooxml(self) -> i32 {
        match self {
            Self::Superscript => 30_000,
            Self::Subscript => -25_000,
            Self::Percent(value) => value,
        }
    }
}

/// Inline text formatting applied to a single run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    /// Font family for `a:latin/@typeface`; `None` inherits from the template (free text boxes fall back to `Calibri`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Font size in points, written to `a:rPr/@sz` in hundredths of a point; `None` inherits (24 pt fallback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_pt: Option<f64>,
    /// Bold (`a:rPr/@b`); `None` when the source sets no weight, which inherits from the template (free text boxes fall back to regular).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    /// Italic (`a:rPr/@i`); `None` when the source sets no style, which inherits from the template (free text boxes fall back to upright).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    /// Single underline: `a:rPr/@u="sng"` when set, `"none"` otherwise.
    #[serde(default)]
    pub underline: bool,
    /// Single strikethrough: `a:rPr/@strike="sngStrike"` when set, `"noStrike"` otherwise.
    #[serde(default)]
    pub strikethrough: bool,
    /// Text color, written as `a:rPr/a:solidFill/a:srgbClr` (hex `RRGGBB`); `None` inherits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// How opaque the text color is, from 0 (not at all) to 255
    /// (`a:srgbClr/a:alpha`); `None` is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
    /// Superscript/subscript shift (`a:rPr/@baseline`); `None` = normal baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineShift>,
    /// Letter spacing added after each character, in points (`a:rPr/@spc`,
    /// in hundredths of a point); `None` keeps the font's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing_pt: Option<f64>,
}

/// A contiguous run of text sharing the same style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    /// Run text (`a:t`); ignored when `is_line_break` is set.
    pub text: String,
    /// Inline formatting of the run.
    #[serde(default)]
    pub style: TextStyle,
    /// Where clicking the run goes; lowered to `a:hlinkClick`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<Hyperlink>,
    /// `true` marks a soft line break, lowered as `a:br` instead of `a:r`.
    #[serde(default)]
    pub is_line_break: bool,
    /// An equation as `PowerPoint` math, lowered as `a14:m` instead of
    /// `a:r`; `text` is its linear form, for readers without math.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub math: Option<MathZone>,
}

/// An equation as Office Math: the `m:oMath` element (its `m:` prefix
/// undeclared), its runs' `a:rPr` left empty for the writer to fill with
/// the run's own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathZone {
    /// The `m:oMath` element.
    pub omml: String,
    /// A display equation: a math paragraph (`m:oMathPara`), centred.
    #[serde(default)]
    pub display: bool,
    /// The equation as text, for readers without Office Math: its linear
    /// form, in pieces raised or lowered where typst sets scripts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plain: Vec<MathText>,
}

/// A piece of an equation's linear form (see [`MathZone::plain`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathText {
    /// The text.
    pub text: String,
    /// Raised or lowered, as a script; `None` on the baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineShift>,
}

/// Where a run's link goes.
///
/// Serialized as a URL string, or as `{"slide": n}` for a slide of the deck.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Hyperlink {
    /// An external URL, over a hyperlink relationship with
    /// `TargetMode="External"`.
    Url(String),
    /// Another slide of the deck, by its number from 1, over a slide
    /// relationship with `action="ppaction://hlinksldjump"`. A number past
    /// the deck's last slide is left off.
    Slide {
        /// The slide's number, from 1.
        slide: usize,
    },
}

/// A paragraph: runs of text sharing alignment, indentation, and bullet style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    /// Paragraph properties (`a:pPr`): alignment, indents, bullet, and list level.
    #[serde(default)]
    pub props: ParaProps,
    /// Runs in reading order; adjacent runs with identical style and link are merged when lowered.
    #[serde(default)]
    pub runs: Vec<TextRun>,
}

// ---------------------------------------------------------------------------
// Paragraph properties
// ---------------------------------------------------------------------------

/// Horizontal paragraph alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParaAlign {
    /// `l`: left-aligned (`a:pPr/@algn`).
    #[default]
    Left,
    /// `ctr`: centered.
    Center,
    /// `r`: right-aligned.
    Right,
    /// `just`: justified.
    Justify,
}

/// Bullet or numbering specification for a paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bullet {
    /// Character bullet (`a:buChar`) or auto-numbering (`a:buAutoNum`).
    pub kind: BulletKind,
    /// Custom character override (e.g., '\u{2013}' for en-dash bullets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_override: Option<char>,
    /// Font for the bullet glyph (e.g., "Wingdings").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Auto-numbering type from template (e.g., "arabicPeriod").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_num: Option<String>,
    /// The number auto-numbering starts at (`a:buAutoNum/@startAt`);
    /// `None` starts at 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at: Option<u32>,
}

impl Bullet {
    /// Character bullet using `char` as the glyph, with no bullet font or numbering scheme.
    #[must_use]
    pub const fn unordered(char: char) -> Self {
        Self {
            kind: BulletKind::Unordered,
            char_override: Some(char),
            font: None,
            auto_num: None,
            start_at: None,
        }
    }

    /// Auto-numbered bullet; lowers to `a:buAutoNum type="arabicPeriod"` unless `auto_num` is set.
    #[must_use]
    pub const fn decimal() -> Self {
        Self {
            kind: BulletKind::Decimal,
            char_override: None,
            font: None,
            auto_num: None,
            start_at: None,
        }
    }
}

/// Whether a list is bulleted or numbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BulletKind {
    /// Character bullet (`a:buChar`); the glyph is `char_override`, defaulting to `•`.
    #[default]
    Unordered,
    /// Auto-numbered (`a:buAutoNum`); the scheme is `auto_num`, defaulting to `arabicPeriod`.
    Decimal,
}

/// Paragraph-level formatting properties.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParaProps {
    /// Horizontal alignment (`a:pPr/@algn`); `None` resolves to left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<ParaAlign>,
    /// Left margin in points (`a:pPr/@marL`, EMU); `None`/0 lets bulleted paragraphs derive 18 pt per `level`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent_pt: Option<Pt>,
    /// First-line offset from the left margin in points (`a:pPr/@indent`, EMU).
    ///
    /// Negative values produce a hanging indent; `None` or 0 emits no `indent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_line_indent_pt: Option<Pt>,
    /// Bullet or numbering; `None` = plain paragraph (`a:buNone` when a template list style would apply).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<Bullet>,
    /// List nesting level (0-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// Space before the paragraph in points (`a:spcBef/a:spcPts`); `None`
    /// leaves it to the list style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space_before_pt: Option<Pt>,
    /// Line spacing as a multiple of single spacing (`a:lnSpc/a:spcPct`;
    /// 1.0 is single); `None` leaves it to the list style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f64>,
}

// ---------------------------------------------------------------------------
// Shape properties
// ---------------------------------------------------------------------------

/// Auto-shape preset type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    /// `rect`: rectangle (`a:prstGeom/@prst`).
    #[default]
    #[serde(rename = "rect")]
    Rect,
    /// `roundRect`: rounded rectangle (serialized as `round-rect`).
    #[serde(rename = "round-rect")]
    RoundRect,
    /// `ellipse`: ellipse or circle.
    #[serde(rename = "ellipse")]
    Ellipse,
    /// `line`: straight line.
    #[serde(rename = "line")]
    Line,
    /// `homePlate`: rectangle with one pointed end (arrow-shaped label).
    #[serde(rename = "homePlate")]
    HomePlate,
    /// `chevron`: chevron arrow.
    #[serde(rename = "chevron")]
    Chevron,
    /// `pentagon`: regular pentagon.
    #[serde(rename = "pentagon")]
    Pentagon,
}

/// Outline stroke applied to a shape border.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// Line width in points, written to `a:ln/@w` in EMU.
    pub width_pt: Pt,
    /// Line color (`a:ln/a:solidFill`); `None` lowers as black.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// Dash pattern (`a:prstDash` or `a:custDash`); `None` is a solid line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<LineDash>,
    /// Line cap (`a:ln/@cap`), the shape of each dash's ends; `None` leaves
    /// it to the application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<LineCap>,
    /// How opaque the line is, from 0 (not at all) to 255
    /// (`a:srgbClr/a:alpha`); `None` is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
}

/// A line's dash pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LineDash {
    /// A preset pattern (`a:prstDash`).
    #[serde(rename = "preset")]
    Preset(PresetDash),
    /// A pattern of its own (`a:custDash`): dash and gap lengths in
    /// multiples of the line width, repeated along the line.
    #[serde(rename = "custom")]
    Custom(Vec<DashStop>),
}

/// One dash and the gap after it, in multiples of the line width
/// (`a:custDash/a:ds/@d` and `@sp`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DashStop {
    /// Dash length.
    pub dash: f64,
    /// Gap length.
    pub space: f64,
}

/// A preset dash pattern (`a:prstDash/@val`), its lengths in multiples of
/// the line width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetDash {
    /// `sysDot`: 1 on, 1 off.
    #[serde(rename = "sysDot")]
    SysDot,
    /// `dot`: 1 on, 3 off.
    #[serde(rename = "dot")]
    Dot,
    /// `sysDash`: 3 on, 1 off.
    #[serde(rename = "sysDash")]
    SysDash,
    /// `dash`: 4 on, 3 off.
    #[serde(rename = "dash")]
    Dash,
    /// `lgDash`: 8 on, 3 off.
    #[serde(rename = "lgDash")]
    LgDash,
    /// `sysDashDot`: 3 on, 1 off, 1 on, 1 off.
    #[serde(rename = "sysDashDot")]
    SysDashDot,
    /// `dashDot`: 4 on, 3 off, 1 on, 3 off.
    #[serde(rename = "dashDot")]
    DashDot,
    /// `lgDashDot`: 8 on, 3 off, 1 on, 3 off.
    #[serde(rename = "lgDashDot")]
    LgDashDot,
}

impl PresetDash {
    /// The `a:prstDash/@val` value.
    #[must_use]
    pub const fn ooxml(self) -> &'static str {
        match self {
            Self::SysDot => "sysDot",
            Self::Dot => "dot",
            Self::SysDash => "sysDash",
            Self::Dash => "dash",
            Self::LgDash => "lgDash",
            Self::SysDashDot => "sysDashDot",
            Self::DashDot => "dashDot",
            Self::LgDashDot => "lgDashDot",
        }
    }
}

/// The shape of a line's ends, and of each dash's (`a:ln/@cap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineCap {
    /// `flat`: ends where the line does.
    #[default]
    #[serde(rename = "flat")]
    Flat,
    /// `rnd`: a half circle past the end.
    #[serde(rename = "round")]
    Round,
    /// `sq`: a half square past the end.
    #[serde(rename = "square")]
    Square,
}

impl LineCap {
    /// The `a:ln/@cap` value.
    #[must_use]
    pub const fn ooxml(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Round => "rnd",
            Self::Square => "sq",
        }
    }
}

/// Solid fill for shapes and table cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    /// Fill color (`a:solidFill/a:srgbClr`); `None` emits no fill element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// How opaque the fill is, from 0 (not at all) to 255
    /// (`a:srgbClr/a:alpha`); `None` is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
}

// ---------------------------------------------------------------------------
// Vertical alignment
// ---------------------------------------------------------------------------

/// Vertical text anchor within a text body or table cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VAlign {
    /// `t`: anchor to the top (`a:bodyPr/@anchor`, `a:tcPr/@anchor`).
    #[default]
    Top,
    /// `ctr`: center vertically.
    Middle,
    /// `b`: anchor to the bottom.
    Bottom,
}

/// Text-box alignment settings for text inside a shape body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeTextStyle {
    /// Vertical anchor of the text body (`a:bodyPr/@anchor`).
    pub anchor: VAlign,
    /// Horizontal alignment of the shape's text paragraphs.
    pub align: ParaAlign,
}

// ---------------------------------------------------------------------------
// Image fit
// ---------------------------------------------------------------------------

/// How an image scales within its target frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFit {
    /// Stretch to fill the frame exactly (may distort aspect ratio).
    #[default]
    Stretch,
    /// Scale to fit within the frame while preserving aspect ratio.
    Contain,
    /// Drawn at its `bounds` inside the frame it fills, cropped by the
    /// frame: a placeholder's picture where typst drew it, whatever fit
    /// typst used.
    Bounds,
}

// ---------------------------------------------------------------------------
// Table cells
// ---------------------------------------------------------------------------

/// A single cell in a table grid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    /// Cell text as paragraphs (`a:txBody`); empty = blank cell.
    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
    /// Cell background (`a:tcPr/a:solidFill`); `None` inherits the table style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgb>,
    /// How opaque the background is, from 0 (not at all) to 255
    /// (`a:srgbClr/a:alpha`); `None` is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_alpha: Option<u8>,
    /// Vertical anchor (`a:tcPr/@anchor`); `None` omits the attribute (top).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_align: Option<VAlign>,
    /// Per-side borders (`a:lnL`, `a:lnR`, `a:lnT`, `a:lnB`); `None` inherits the table style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub borders: Option<CellBorders>,
    /// Columns this cell spans (`gridSpan`). 1 = no span (0 treated identically).
    #[serde(default, skip_serializing_if = "is_no_span")]
    pub grid_span: u32,
    /// Rows this cell spans (`rowSpan`). 1 = no span (0 treated identically).
    #[serde(default, skip_serializing_if = "is_no_span")]
    pub row_span: u32,
    /// Continuation cell merged left into a `grid_span` origin → `hMerge="1"`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub h_merge: bool,
    /// Continuation cell merged up into a `row_span` origin → `vMerge="1"`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub v_merge: bool,
    /// Text insets (`a:tcPr/@marL`, `@marT`, `@marR`, `@marB`); `None` keeps
    /// OOXML's defaults (0.1 in left and right, 0.05 in top and bottom).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margins: Option<CellMargins>,
    /// A place in a gap typst left between columns or rows (a gutter): it
    /// holds nothing, and its empty paragraph is as small as `PowerPoint`
    /// allows, so a row of gaps is as thin as typst drew it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub gap: bool,
}

/// A table cell's text insets in points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellMargins {
    /// Left inset.
    pub left_pt: Pt,
    /// Top inset.
    pub top_pt: Pt,
    /// Right inset.
    pub right_pt: Pt,
    /// Bottom inset.
    pub bottom_pt: Pt,
}

/// `true` when a span value represents no span (0 or 1) — used to keep
/// serialized table cells lean.
#[allow(clippy::trivially_copy_pass_by_ref)] // serde skip_serializing_if requires &T
const fn is_no_span(value: &u32) -> bool {
    *value <= 1
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde skip_serializing_if requires &T
const fn is_false(value: &bool) -> bool {
    !*value
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde skip_serializing_if requires &T
const fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// Border specification for all four sides of a table cell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellBorders {
    /// Left border (`a:lnL`); `None` emits nothing for this side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<BorderSide>,
    /// Right border (`a:lnR`); `None` emits nothing for this side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<BorderSide>,
    /// Top border (`a:lnT`); `None` emits nothing for this side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<BorderSide>,
    /// Bottom border (`a:lnB`); `None` emits nothing for this side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<BorderSide>,
}

/// A single border side (width, color and dash). A width of 0 is no line at
/// all (`a:noFill`), not the thinnest one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BorderSide {
    /// Border width in points, written to the side's `@w` in EMU (clamped to at least 1 EMU).
    pub width_pt: Pt,
    /// Border color (`a:solidFill/a:srgbClr`); `None` lowers as black.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    /// Dash pattern (`a:prstDash` or `a:custDash`); `None` is a solid line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<LineDash>,
    /// Line cap (`@cap`); `None` leaves it to the application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<LineCap>,
    /// How opaque the border is, from 0 (not at all) to 255
    /// (`a:srgbClr/a:alpha`); `None` is opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
}

// ---------------------------------------------------------------------------
// Placeholder content
// ---------------------------------------------------------------------------

/// Media bytes carried inline with an asset instead of a file path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddedMedia {
    /// File extension without the dot (`emf`, `wmf`, `png`, `xml`); names the media part.
    pub ext: String,
    /// Raw file contents.
    pub bytes: Vec<u8>,
}

/// Typed content for a placeholder fill.
///
/// Lets the planner carry resolved content through to the materializer
/// without re-extraction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlaceholderContent {
    /// Text body: paragraphs lowered into the placeholder's `p:txBody`.
    Text(Vec<Paragraph>),
    /// Table lowered into the placeholder as a `p:graphicFrame`.
    Table {
        /// Cells in row-major order (`grid[row][col]`).
        grid: Vec<Vec<TableCell>>,
        /// Column widths in points (`a:gridCol/@w`, EMU); empty splits the frame width equally.
        #[serde(default)]
        col_widths_pt: Vec<Pt>,
        /// Minimum row heights in points (`a:tr/@h`, EMU).
        ///
        /// The last entry repeats for any further rows; empty lets the writer
        /// derive heights from the font size or frame.
        #[serde(default)]
        row_heights_pt: Vec<Pt>,
        /// Number of leading rows declared as headers (`table.header(...)`),
        /// carried to OOXML lowering for `firstRow="1"` emission.
        #[serde(default, skip_serializing_if = "is_zero")]
        header_rows: usize,
        /// Where the table is on the slide; `None` places it at the
        /// placeholder's frame.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bounds: Option<Rect>,
    },
    /// Image placed in the placeholder as a `p:pic`.
    Picture {
        /// Handle of the image in the deck's `AssetStore`.
        asset: AssetHandle,
        /// Image frame on the slide in points.
        bounds: Rect,
        /// How the image scales inside `bounds`.
        #[serde(default)]
        fit: ImageFit,
        /// Inline image bytes for assets without a file on disk (e.g. template EMF re-embeds).
        ///
        /// `None` means the bytes come from the asset's source path.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        embedded: Option<EmbeddedMedia>,
    },
    /// A dynamic OOXML field element (e.g. slide number, date/time).
    ///
    /// The `field_type` matches the OOXML `<a:fld type="...">` attribute
    /// (e.g. `"slidenum"`, `"datetime1"`).
    FieldElement {
        /// OOXML `a:fld/@type` token, e.g. `slidenum` or `datetime1`.
        field_type: String,
    },
}

// ---------------------------------------------------------------------------
// Template placeholder geometry
// ---------------------------------------------------------------------------

/// Layout metadata carried into the planner without the full template parser.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplateLayout {
    /// Layout name exactly as declared in the template (`p:cSld/@name`), e.g. `Title and Content`.
    pub name: String,
    /// Placeholders the layout defines, with resolved frames.
    #[serde(default)]
    pub placeholders: Vec<TemplatePlaceholder>,
}

/// Minimal placeholder geometry required for planner-owned frame claims.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplatePlaceholder {
    /// Lookup name derived from the type or index (`title`, `ctrTitle`, `content_1`); matches `fills:` keys.
    pub name: String,
    /// Raw OOXML `p:ph/@type` (`title`, `body`, `ftr`, `sldNum`, …); `None` for untyped content/object placeholders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ph_type: Option<String>,
    /// Semantic category derived from `ph_type`.
    pub kind: TemplatePlaceholderKind,
    /// Placeholder frame on the slide in points.
    pub bounds: Rect,
}

/// Semantic placeholder kind mirrored from the template master.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplatePlaceholderKind {
    /// `title` or `ctrTitle` placeholder.
    Title,
    /// `body` placeholder (list-styled text).
    Body,
    /// `subTitle` placeholder.
    Subtitle,
    /// `pic` placeholder.
    Picture,
    /// `tbl` placeholder.
    Table,
    /// `ftr` placeholder.
    Footer,
    /// `dt` placeholder.
    Date,
    /// `sldNum` placeholder.
    SlideNumber,
    /// Untyped content/object placeholder (no `p:ph/@type`).
    #[default]
    Content,
    /// Any other `p:ph/@type` token, carried verbatim.
    Custom(String),
}

// ---------------------------------------------------------------------------
// Template context
// ---------------------------------------------------------------------------

/// Minimal template awareness for the planner, so it can resolve layout
/// names and know the slide dimensions without depending on the full
/// `MasterSpec` or template-loading infrastructure.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplateContext {
    /// Available layout names from the template master.
    #[serde(default)]
    pub layout_names: Vec<String>,
    /// Minimal layout and placeholder geometry for planner-owned frame claims.
    #[serde(default)]
    pub layouts: Vec<TemplateLayout>,
    /// Default layout to use when no explicit layout is specified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_layout: Option<String>,
    /// Slide dimensions from the template.
    #[serde(default)]
    pub slide_size: crate::model::Size,
    /// True when layout/placeholder geometry was parsed from a real template
    /// file; false when it was synthesized (smart-master defaults for
    /// template-less builds). Passes that trust frame geometry — e.g.
    /// placeholder-table pagination — gate on this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placeholder_geometry_from_template: bool,
}
