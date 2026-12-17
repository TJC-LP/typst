//! Exporter-facing presentation item types.
//!
//! These types are consumed by the PPTX writer via `ExportContext`.
//! They reference media and charts by positional index (`MediaId`, `ChartId`)
//! rather than by `AssetHandle`, because the writer emits sequential
//! `ppt/media/imageN` and `ppt/charts/chartN` parts.

use super::{ChartId, Frame, MediaId, Paragraph, TableCell, TextDirection};
use crate::model::{
    Fill, Hyperlink, ImageFit, ShapeKind, ShapeTextStyle, Stroke, VAlign,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slide {
    pub name: Option<String>,
    pub notes: Option<String>,
    pub items: Vec<Item>,
    pub layout: Option<(usize, usize)>, // (master_idx, layout_idx)
    pub fills: Vec<PlaceholderFill>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceholderFill {
    pub ph_name: String,
    pub content: Item,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    TextBox(TextBox),
    Picture(Picture),
    Shape(Shape),
    Table(Table),
    Chart(Chart),
    Group(Group),
    /// A dynamic OOXML field element (e.g. slide number).
    ///
    /// Rendered as `<a:fld type="...">` inside a placeholder shape.
    /// The `field_type` matches the OOXML field type attribute (e.g. `"slidenum"`).
    FieldElement {
        field_type: String,
    },
}

/// A chart embedded as a native `PowerPoint` chart object.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// Position and size in points.
    pub frame: Frame,
    /// Index into DeckIR.charts for the chart XML data.
    pub chart_id: ChartId,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBox {
    pub frame: Frame,
    pub paragraphs: Vec<Paragraph>,
    pub wrap: bool,
    pub text_dir: TextDirection,
    pub v_align: Option<VAlign>,
    /// Opt into template body lstStyle inheritance for direct textboxes.
    pub autostyle: bool,
    /// Emit `PowerPoint` auto-fit on the textbox body.
    pub autofit: bool,
    /// Text insets; `None` keeps OOXML's defaults.
    pub insets: Option<crate::model::CellMargins>,
    /// What readers without Office Math show instead, when the box holds an
    /// equation: a picture of it.
    pub fallback: Option<Box<Item>>,
    /// Clockwise turn in degrees about the frame's centre; 0 is upright.
    pub rotation_deg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub frame: Frame,
    pub media_id: MediaId,
    pub fit: ImageFit,
    /// Natural (intrinsic) image dimensions in points, used for contain-mode inset calculation.
    pub natural_w_pt: Option<f64>,
    pub natural_h_pt: Option<f64>,
    pub alt: Option<String>,
    /// Clockwise turn in degrees about the frame's centre; 0 is upright.
    pub rotation_deg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub frame: Frame,
    pub kind: ShapeKind,
    pub stroke: Option<Stroke>,
    pub fill: Option<Fill>,
    /// Corner radius for roundRect shapes (in points)
    pub corner_radius_pt: Option<f64>,
    /// A line drawn from the frame's bottom-right to its top-left.
    pub reversed: bool,
    /// Text content inside the shape (for shapes with text)
    pub paragraphs: Option<Vec<Paragraph>>,
    /// Text styling options for shape text
    pub text_style: Option<ShapeTextStyle>,
    /// Clockwise turn in degrees about the frame's centre; 0 is upright.
    pub rotation_deg: f64,
    /// Where clicking the shape goes; lowered to `a:hlinkClick` on its
    /// `p:cNvPr`.
    pub link: Option<Hyperlink>,
}

/// Horizontal alignment for tables within placeholders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableHAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Vertical alignment for tables within placeholders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableVAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub frame: Frame,
    pub grid: Vec<Vec<TableCell>>,
    pub col_widths_pt: Vec<super::Pt>,
    pub row_heights_pt: Vec<super::Pt>,
    /// Horizontal alignment within placeholder (for placeholder fills)
    pub h_align: TableHAlign,
    /// Vertical alignment within placeholder (for placeholder fills)
    pub v_align: TableVAlign,
    /// Number of leading rows declared as headers (`table.header(...)`).
    ///
    /// When non-zero and no template table style applies, the writer flags
    /// `firstRow="1"` on `<a:tblPr>` so header semantics survive a PPTX
    /// round-trip.
    pub header_rows: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub items: Vec<Item>,
}
