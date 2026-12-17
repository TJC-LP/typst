//! Text, paragraph, and table-cell types for PPTX export.
//!
//! These types are structurally different from their deck model
//! counterparts: IR text types use required (non-Optional) fields with
//! defaults, while model types use `Option` fields. Run bold, italic, color
//! and baseline stay `Option` here too: a placeholder run that leaves them
//! unset inherits them from the template, so lowering resolves them.
//! The `From` impls bridge the two representations.

use super::Pt;
use crate::model::{
    BaselineShift, Bullet, CellBorders, Hyperlink, ParaAlign, Rgb, VAlign,
};

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub font: String,
    pub size_pt: Pt,
    /// `None` when the source sets no weight: placeholder fills inherit the
    /// template's level style, free text renders regular.
    pub bold: Option<bool>,
    /// `None` when the source sets no style, as for `bold`.
    pub italic: Option<bool>,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: Option<Rgb>,
    /// How opaque `color` is, from 0 to 255; `None` is opaque.
    pub alpha: Option<u8>,
    pub baseline: Option<BaselineShift>,
    /// Letter spacing in pt (`a:rPr/@spc`); `None` keeps the font's.
    pub spacing_pt: Option<Pt>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParaProps {
    pub align: ParaAlign,
    pub indent_pt: Pt,
    /// Negative first-line indent for hanging indent effect (in pt).
    /// When set, `indent_pt` is the left margin and this pulls the first line back.
    pub first_line_indent_pt: Pt,
    pub bullet: Option<Bullet>,
    /// List level for placeholder fills (0-4). Used to select master body style.
    pub level: Option<u32>,
    /// Space before the paragraph in points; `None` leaves it to the list
    /// style.
    pub space_before_pt: Option<Pt>,
    /// Line spacing as a multiple of single spacing; `None` leaves it to the
    /// list style.
    pub line_spacing: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    pub props: ParaProps,
    pub runs: Vec<TextRun>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub style: TextStyle,
    pub hyperlink: Option<Hyperlink>,
    /// Whether this run represents a line break (renders as `<a:br/>` in PPTX)
    pub is_line_break: bool,
    /// An equation as `PowerPoint` math (renders as `<a14:m>`); `text` is
    /// its linear form.
    pub math: Option<crate::model::MathZone>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableCell {
    pub paragraphs: Vec<Paragraph>,
    pub fill: Option<Rgb>,
    /// How opaque `fill` is, from 0 to 255; `None` is opaque.
    pub fill_alpha: Option<u8>,
    pub v_align: Option<VAlign>,
    pub borders: Option<CellBorders>,
    /// Columns this cell spans (`gridSpan`). 1 = no span (0 treated identically).
    pub grid_span: u32,
    /// Rows this cell spans (`rowSpan`). 1 = no span (0 treated identically).
    pub row_span: u32,
    /// Continuation cell merged left into a `grid_span` origin → `hMerge="1"`.
    pub h_merge: bool,
    /// Continuation cell merged up into a `row_span` origin → `vMerge="1"`.
    pub v_merge: bool,
    /// Text insets; `None` keeps OOXML's defaults.
    pub margins: Option<crate::model::CellMargins>,
    /// A place in a gap between columns or rows: its empty paragraph is
    /// as small as `PowerPoint` allows.
    pub gap: bool,
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: "Calibri".into(),
            size_pt: 24.0, // Presentation default
            bold: None,
            italic: None,
            underline: false,
            strikethrough: false,
            color: None,
            alpha: None,
            baseline: None,
            spacing_pt: None,
        }
    }
}

// ---------------------------------------------------------------------------
// From impls: model → IR text type resolution.
//
// IR types use required fields with defaults; model types use Option.
// The forward (model→IR) direction resolves Optionals into concrete values,
// except a run's bold, italic, color and baseline, which lowering resolves.
// ---------------------------------------------------------------------------

impl From<&crate::model::TextStyle> for TextStyle {
    fn from(style: &crate::model::TextStyle) -> Self {
        Self {
            font: style.font.clone().unwrap_or_else(|| "Calibri".to_string()),
            size_pt: style.size_pt.unwrap_or(24.0),
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            strikethrough: style.strikethrough,
            color: style.color,
            alpha: style.alpha,
            baseline: style.baseline,
            spacing_pt: style.spacing_pt,
        }
    }
}

impl From<&crate::model::TextRun> for TextRun {
    fn from(run: &crate::model::TextRun) -> Self {
        Self {
            text: run.text.clone(),
            style: TextStyle::from(&run.style),
            hyperlink: run.hyperlink.clone(),
            is_line_break: run.is_line_break,
            math: run.math.clone(),
        }
    }
}

impl From<&crate::model::ParaProps> for ParaProps {
    fn from(props: &crate::model::ParaProps) -> Self {
        Self {
            align: props.align.unwrap_or(ParaAlign::Left),
            indent_pt: props.indent_pt.unwrap_or(0.0),
            first_line_indent_pt: props.first_line_indent_pt.unwrap_or(0.0),
            bullet: props.bullet.clone(),
            level: props.level,
            space_before_pt: props.space_before_pt,
            line_spacing: props.line_spacing,
        }
    }
}

impl From<&crate::model::Paragraph> for Paragraph {
    fn from(paragraph: &crate::model::Paragraph) -> Self {
        Self {
            props: ParaProps::from(&paragraph.props),
            runs: paragraph.runs.iter().map(TextRun::from).collect(),
        }
    }
}
