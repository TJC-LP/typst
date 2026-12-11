//! Exporter-local template, master, layout, and theme types for PPTX output.

use crate::model::{ParaAlign, Rgb};
use crate::output::ir::{Frame, Item, MediaId};

/// Source of template data for export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateSource {
    /// Raw XML passthrough (max fidelity).
    Passthrough(Box<TemplatePassthrough>),
}

/// Raw template XML for passthrough mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplatePassthrough {
    /// `ppt/theme/theme1.xml` contents, written verbatim.
    pub theme_xml: String,
    /// `ppt/slideMasters/slideMaster1.xml` contents (BOM stripped, minor repairs applied on write).
    pub master_xml: String,
    /// `ppt/slideMasters/_rels/slideMaster1.xml.rels` contents.
    pub master_rels: String,
    /// `(file name, XML)` for each `ppt/slideLayouts/slideLayoutN.xml`, in template order.
    pub layout_xmls: Vec<(String, String)>,
    /// `(file name, rels XML)` for each layout's `_rels/slideLayoutN.xml.rels` part.
    pub layout_rels: Vec<(String, String)>,
    /// `(package path, bytes)` for every `ppt/media/*` part in the template.
    pub media_files: Vec<(String, Vec<u8>)>,
    /// `(package path, XML)` for `ppt/tags/*.xml` parts.
    ///
    /// Only tags referenced from layout rels are written, renumbered
    /// contiguously from 1.
    pub tags_files: Vec<(String, String)>,
    /// `ppt/tableStyles.xml` contents when the template ships one.
    pub table_styles_xml: Option<String>,
    /// GUID of the default table style (`a:tblStyleLst/@def`), applied to tables without an explicit style.
    pub default_table_style_id: Option<String>,
    /// File name (in `layout_xmls`) of the layout a slide without a layout
    /// uses: the template's blank layout. `None` uses the first layout file.
    pub default_layout: Option<String>,
    /// File name (in `layout_xmls`) of each of the master's layouts
    /// ([`MasterSpec::layouts`]), by index. A layout's file number needn't
    /// be its position; a layout missing here is `slideLayout<index + 1>.xml`.
    pub layout_files: Vec<String>,
    /// Every other template part the master's and layouts' relationships
    /// reach, as `(package path, bytes)`, written as they are.
    pub extra_parts: Vec<(String, Vec<u8>)>,
    /// The content type of each of `extra_parts` but its rels parts.
    pub extra_content_types: Vec<(String, String)>,
}

impl TemplatePassthrough {
    /// The file name of the master's layout `index` ([`Self::layout_files`]).
    #[must_use]
    pub fn layout_file(&self, index: usize) -> String {
        self.layout_files
            .get(index)
            .cloned()
            .unwrap_or_else(|| format!("slideLayout{}.xml", index + 1))
    }
}

/// Slide master used for export: background, fixed shapes, and its layouts.
#[derive(Clone, Debug, PartialEq)]
pub struct MasterSpec {
    /// Display name of the master.
    pub name: String,
    /// Master background; `None` leaves `PowerPoint`'s default white background.
    pub background: Option<Background>,
    /// Shapes drawn on every slide (logos, rules, footers), as exporter-local IR items.
    pub fixed: Vec<Item>,
    /// Layouts slides can select by name, in template order.
    pub layouts: Vec<LayoutSpec>,
    /// Resolved body style levels from the template master for direct-textbox autostyle.
    pub body_style_levels: Option<Vec<BodyLevelStyle>>,
}

/// Background fill of the slide master.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Background {
    /// Solid colour fill.
    Solid(Rgb),
    /// Picture fill referencing an entry in the deck's media list.
    ///
    /// The master writer currently lowers this to a white solid fill.
    Image(MediaId),
}

/// A slide layout: a named set of placeholders a slide can fill.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutSpec {
    /// Layout name as shown in `PowerPoint`; slides select layouts by this exact string.
    pub name: String,
    /// Placeholders the layout defines, with frames already inherited from the master.
    pub placeholders: Vec<PlaceholderSpec>,
}

/// One placeholder of a layout, with its resolved frame and default text style.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceholderSpec {
    /// Name for placeholder lookup (derived from `ph_type` or idx).
    pub name: String,
    /// OOXML placeholder type attribute (None = content/object placeholder with no type).
    pub ph_type: Option<String>,
    /// Semantic kind for categorization.
    pub kind: PlaceholderKind,
    /// OOXML `p:ph/@idx`, matching slide placeholders to their layout counterpart (0 when absent).
    pub idx: u32,
    /// Position and size on the slide, in points.
    pub frame: Frame,
    /// Default text styling from template (resolved theme references).
    pub default_style: Option<PlaceholderDefaultStyle>,
    /// The placeholder's own list levels (its layout `a:lstStyle`), first
    /// level first; empty when it has none. A bullet a level sets, or
    /// `a:buNone`, wins over the master's body style at that level.
    pub levels: Vec<BodyLevelStyle>,
    /// Left text inset (`a:bodyPr/@lIns`) in points.
    pub inset_left_pt: f64,
    /// Top text inset (`a:bodyPr/@tIns`) in points.
    pub inset_top_pt: f64,
    /// Right text inset (`a:bodyPr/@rIns`) in points.
    pub inset_right_pt: f64,
    /// Bottom text inset (`a:bodyPr/@bIns`) in points.
    pub inset_bottom_pt: f64,
}

/// Semantic category of a placeholder, derived from the OOXML `p:ph/@type` attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceholderKind {
    /// `title` or `ctrTitle`: slide title.
    Title,
    /// `body`: body text.
    Body,
    /// `subTitle`: subtitle on title slides.
    Subtitle,
    /// `pic`: picture.
    Picture,
    /// `tbl`: table.
    Table,
    /// `ftr`: footer text.
    Ftr,
    /// `dt`: date and time.
    Dt,
    /// `sldNum`: slide number.
    SldNum,
    /// Content/object placeholder (no type attribute in OOXML).
    Content,
    /// Any other `type` value, carried through lower-cased.
    Custom(String),
}

/// Resolved placeholder text styling from template.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceholderDefaultStyle {
    /// Latin typeface, with theme references (`+mj-lt`/`+mn-lt`) resolved to a font name.
    pub font: Option<String>,
    /// Font size in points.
    pub size_pt: Option<f64>,
    /// Bold (`a:rPr/@b`).
    pub bold: Option<bool>,
    /// Italic (`a:rPr/@i`).
    pub italic: Option<bool>,
    /// Text colour, with scheme colours resolved to RGB.
    pub color: Option<Rgb>,
    /// Paragraph alignment (`a:pPr/@algn`).
    pub align: Option<ParaAlign>,
    /// Bullet character (`a:buChar/@char`).
    pub bullet_char: Option<char>,
    /// Bullet typeface (`a:buFont/@typeface`).
    pub bullet_font: Option<String>,
    /// Auto-numbering scheme (`a:buAutoNum/@type`, e.g. `arabicPeriod`).
    pub bullet_auto_num: Option<String>,
}

/// One resolved body-style level from the template master.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyLevelStyle {
    /// Latin typeface, with theme references resolved to a font name.
    pub font: Option<String>,
    /// Font size in points.
    pub size_pt: Option<f64>,
    /// Bold (`a:rPr/@b`).
    pub bold: Option<bool>,
    /// Italic (`a:rPr/@i`).
    pub italic: Option<bool>,
    /// Text colour, with scheme colours resolved to RGB.
    pub color: Option<Rgb>,
    /// Paragraph alignment (`a:pPr/@algn`).
    pub align: Option<ParaAlign>,
    /// Bullet character (`a:buChar/@char`).
    pub bullet_char: Option<char>,
    /// Bullet typeface (`a:buFont/@typeface`).
    pub bullet_font: Option<String>,
    /// Auto-numbering scheme (`a:buAutoNum/@type`).
    pub bullet_auto_num: Option<String>,
    /// `true` when the level declares `a:buNone` (no bullet).
    pub bullet_none: bool,
    /// Left margin (`a:pPr/@marL`) in EMU.
    pub mar_l_emu: Option<i64>,
    /// First-line indent (`a:pPr/@indent`) in EMU; negative for hanging indents.
    pub indent_emu: Option<i64>,
    /// Space before the paragraph (`a:spcBef`) in points.
    pub space_before_pt: Option<f64>,
    /// Space after the paragraph (`a:spcAft`) in points.
    pub space_after_pt: Option<f64>,
}

/// Full 12-color scheme for template themes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColorSchemeSpec {
    /// Dark 1 (`a:dk1`): primary text colour.
    pub dk1: Rgb,
    /// Light 1 (`a:lt1`): primary background colour.
    pub lt1: Rgb,
    /// Dark 2 (`a:dk2`): secondary text colour.
    pub dk2: Rgb,
    /// Light 2 (`a:lt2`): secondary background colour.
    pub lt2: Rgb,
    /// Accent 1 (`a:accent1`).
    pub accent1: Rgb,
    /// Accent 2 (`a:accent2`).
    pub accent2: Rgb,
    /// Accent 3 (`a:accent3`).
    pub accent3: Rgb,
    /// Accent 4 (`a:accent4`).
    pub accent4: Rgb,
    /// Accent 5 (`a:accent5`).
    pub accent5: Rgb,
    /// Accent 6 (`a:accent6`).
    pub accent6: Rgb,
    /// Hyperlink colour (`a:hlink`).
    pub hlink: Rgb,
    /// Followed-hyperlink colour (`a:folHlink`).
    pub fol_hlink: Rgb,
}

/// Theme fonts and colours used to write `ppt/theme/theme1.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSpec {
    /// Theme name (`a:theme/@name`).
    pub name: String,
    /// Major (heading) Latin typeface (`a:majorFont/a:latin`).
    pub major_font: String,
    /// Minor (body) Latin typeface (`a:minorFont/a:latin`).
    pub minor_font: String,
    /// Full color scheme from template (None = use defaults).
    pub color_scheme: Option<ColorSchemeSpec>,
    /// Raw theme XML for passthrough mode.
    pub raw_theme_xml: Option<String>,
}

impl Default for ThemeSpec {
    fn default() -> Self {
        Self {
            name: "typst-pptx".into(),
            major_font: "Calibri".into(),
            minor_font: "Calibri".into(),
            color_scheme: None,
            raw_theme_xml: None,
        }
    }
}
