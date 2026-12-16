//! Reads typst's laid-out pages: paragraphs with their lines, runs and bullet
//! markers, the shapes and images around them, and the labelled placeholder
//! regions. Only public types: the frames and the tags realization left in
//! them (the realize-route spike's "frames" route).
//!
//! Each page's frame tree is walked in order with absolute transforms. Tags
//! say, for every text item, which `par`, list, placeholder and inline
//! elements (underline, link, equation, ...) it sits in. A paragraph is the
//! innermost scope that holds text: a hard frame (box, block), a scaled or
//! rotated group, a `par` or `place` element, a table cell, or a part of a
//! built-in list item. A bullet's marker is a built-in list's label, or the
//! paragraph nested in one at the start of its first line whose text is one
//! or two characters with no letter or digit.
//!
//! An equation's tags hold its content: what it draws becomes one run of
//! `PowerPoint` math built from that content (see `Walker::equation_end`).
//!
//! A table's tags say where each of its cells starts and what it spans; its
//! columns and rows follow from where the cells start, and its strokes from
//! the lines it drew along their edges (see `Walker::table`). A chart's
//! preview carries the chart's label (see [`crate::chart`]); what it draws
//! is left out, and its rectangle is the chart's. So is an EMF or WMF
//! picture's preview (see [`crate::media`]): its rectangle is the picture's.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroUsize;
use std::sync::Arc;

use typst::foundations::{Content, Packed, Smart};
use typst::introspection::{Introspector, Location, Tag};
use typst::layout::{
    Abs, Angle, Frame, FrameItem, GroupItem, HAlignment, Length, PageRanges, PlaceElem,
    Point, Rel, Sides, Sizing, TrackSizings, Transform, VAlignment,
};
use typst::math::EquationElem;
use typst::model::{
    Destination, EnumElem, LinkElem, LinkMarker, LinkTarget, ListElem, Numbering,
    ParElem, TableCell, TableElem,
};
use typst::pdf::{PdfMarkerTag, PdfMarkerTagKind, TableCellKind};
use typst::text::{
    FontFlags, HighlightElem, OverlineElem, StrikeElem, SubElem, SuperElem, TextItem,
    UnderlineElem,
};
use typst::visualize::{Geometry, Image, ImageKind, Shape};
use typst_layout::{Page, PagedDocument, PagedIntrospector};

use crate::direct::DirectBox;
use crate::math;
use crate::model::{
    BaselineShift, BorderSide, CellBorders, DslChartSpec, LineCap, LineDash, MathText,
    MathZone, ParaAlign, Rgb, ShapeKind, VAlign,
};
use crate::number;
use crate::output::ooxml::lower::MATH_FONT;
use crate::output::ooxml::serialize::is_xml_char;
use crate::raster;
use crate::report::{Issue, IssueKind};
use crate::style::{self, DecoMetrics, Link, PaintColor, Rect, RunStyle, Script};

/// Start of the slide labels the deck template writes; the full label is
/// this prefix, then `<page>:<kind>:<name>`:
///
/// - `pptx:slide:3:ph:title` on a placeholder's `place`: its text goes into
///   the layout's placeholder of that name, when the document carries its
///   template (see `deck::placeholder_fills`). The report lists the regions.
/// - `pptx:slide:3:layout:Title Slide` on an invisible `place` on the page:
///   the template layout the slide is on. Read when the document carries its
///   template.
///
/// The value has to match what the template writes.
pub(crate) const SLIDE_PREFIX: &str = "pptx:slide:";

/// The label the deck template puts on each `place` that draws its
/// template's art for the PDF preview: backgrounds, logos and rules of the
/// master and the slide's layout. When the document carries its template,
/// the deck has that art from the template's master and layouts, and what
/// these places draw is left out.
const ART_LABEL: &str = "pptx:art";

/// Start of the label the deck template puts on a hidden `place` inside a
/// placeholder to set how the placeholder behaves: `pptx:phb:af=0` turns
/// shrink-on-overflow off, `pptx:phb:as=0` the template's list style (its
/// bullets and indents). `1` turns either on. For a table in the
/// placeholder, `pptx:phb:pg=0` says not to continue it on another slide
/// and `pptx:phb:rps=<n>` to put `n` body rows on each. Read when the
/// document carries its template.
const BEHAVIOR_PREFIX: &str = "pptx:phb:";

/// A placeholder behaviour label's key and value (`pptx:phb:<key>=<value>`),
/// or `None` for any other label.
fn behavior(label: &str) -> Option<(&str, &str)> {
    label.strip_prefix(BEHAVIOR_PREFIX)?.split_once('=')
}

/// A slide label's kind and name (`pptx:slide:<page>:<kind>:<name>`), or
/// `None` for any other label.
fn slide_label(label: &str) -> Option<(&str, &str)> {
    let (_, rest) = label.strip_prefix(SLIDE_PREFIX)?.split_once(':')?;
    rest.split_once(':')
}

/// The placeholder name in a slide label (`pptx:slide:<page>:ph:<name>`), or
/// `None` for any other label.
fn placeholder_name(label: &str) -> Option<&str> {
    match slide_label(label)? {
        ("ph", name) => Some(name),
        _ => None,
    }
}

/// The layout name in a slide label (`pptx:slide:<page>:layout:<name>`), or
/// `None` for any other label.
fn layout_name(label: &str) -> Option<&str> {
    match slide_label(label)? {
        ("layout", name) => Some(name),
        _ => None,
    }
}

/// One laid-out page, read for export.
pub(crate) struct PageRead {
    pub number: usize,
    /// The template layout the page's slide label names, when the document
    /// carries its template.
    pub layout: Option<String>,
    pub width: f64,
    pub height: f64,
    pub paragraphs: Vec<Para>,
    pub graphics: Vec<Graphic>,
    pub regions: Vec<Region>,
    /// The tables drawn on the page that become `PowerPoint` tables: the
    /// cells, rows and columns of each, as typst laid them out.
    pub tables: Vec<TableRead>,
    /// The charts drawn on the page: each one's preview, which the deck
    /// replaces with a native chart.
    pub charts: Vec<ChartRead>,
    /// The direct text boxes on the page (see [`crate::direct`]), in the
    /// order they were drawn.
    pub text_boxes: Vec<DirectBox>,
    /// The page's speaker notes (see `crate::notes`).
    pub notes: Option<String>,
    /// Pictures of display equations as typst drew them, for readers
    /// without Office Math: where each is, and its PNG.
    pub equation_pictures: Vec<(Rect, Vec<u8>)>,
    /// What typst links in equations that become `PowerPoint` math or a
    /// picture (an equation in a link, a link in an equation), which a
    /// click on the math or the picture can't follow: each area's frame
    /// order, where it is, and where it goes. The deck lays a see-through
    /// shape over each that goes there.
    pub links: Vec<(usize, Rect, Link)>,
    pub issues: Vec<Issue>,
}

/// A chart: where typst drew its preview, and the chart its label
/// describes (see [`crate::chart`]).
pub(crate) struct ChartRead {
    pub order: usize,
    pub rect: Rect,
    pub spec: DslChartSpec,
}

/// A table, or the part of one on this page, as typst laid it out.
pub(crate) struct TableRead {
    /// Frame order of the first item drawn in it.
    pub order: usize,
    /// Where it is on the page.
    pub rect: Rect,
    /// The labelled placeholder it is drawn in, if any.
    pub placeholder: Option<String>,
    /// Column widths and row heights, in pt.
    pub columns: Vec<f64>,
    pub rows: Vec<f64>,
    /// Which of its rows are gaps typst left between rows (a row gutter).
    pub gap_rows: Vec<bool>,
    /// How many of its first rows are header rows (`table.header`), with
    /// the gap below them.
    pub header_rows: usize,
    /// Its cells, then a cell for each place in a gap between its columns
    /// or rows that no cell covers.
    pub cells: Vec<CellRead>,
    /// Whether its cells draw pictures or shapes, which stay on the page
    /// over the table, where typst drew them.
    pub overlaid: bool,
}

/// One cell of a [`TableRead`]: where it starts in the table's grid, what
/// it spans, and how it looks.
pub(crate) struct CellRead {
    pub row: usize,
    pub column: usize,
    pub rowspan: usize,
    pub colspan: usize,
    /// Where it is on the page.
    pub rect: Rect,
    /// Its inset: left, top, right, bottom, in pt.
    pub inset: [f64; 4],
    /// Its fill, and how opaque it is (255 is opaque).
    pub fill: Option<(Rgb, u8)>,
    /// Its alignment's horizontal part, when it centres or right-aligns its
    /// text; its vertical part.
    pub align: Option<ParaAlign>,
    pub v_align: VAlign,
    /// The table's strokes along its edges.
    pub borders: CellBorders,
    /// Whether it is a place in a gap between columns or rows, which holds
    /// nothing.
    pub gap: bool,
}

/// A labelled placeholder's extent on the page: everything drawn between
/// its `place` element's tags.
pub(crate) struct Region {
    pub name: String,
    pub label: String,
    pub rect: Rect,
    /// Shrink-on-overflow and the template's list style, as its behaviour
    /// labels set them; `None` when none does.
    pub autofit: Option<bool>,
    pub autostyle: Option<bool>,
    /// For a table in it: whether to continue it on another slide when it
    /// overflows, and how many body rows to put on each.
    pub paginate: Option<bool>,
    pub rows_per_slide: Option<usize>,
}

/// One paragraph: its lines in order, its marker if it is a bullet.
pub(crate) struct Para {
    /// Frame order of its last text item: the paragraph is drawn after
    /// everything typst drew before that.
    pub order: usize,
    /// Open `list` and `enum` elements around it.
    pub depth: usize,
    /// The innermost open list or enum.
    pub list: Option<ListRef>,
    /// The outermost open list or enum: the items of one list, nested ones
    /// included, share a text box.
    pub list_root: Option<Location>,
    pub lines: Vec<Line>,
    pub marker: Option<Marker>,
    /// The innermost hard frame around the paragraph (box, block). For text
    /// straight on the page, the page's text column: from the left edge of
    /// the leftmost line set straight on the page to the right edge of the
    /// rightmost (the frames don't keep the page's margins).
    pub container: Option<Rect>,
    /// The innermost hard frame around the paragraph, as an id that tells
    /// frames apart; `None` for text straight on the page.
    pub frame: Option<usize>,
    /// The right edge of the column a `PowerPoint` user would expect the text
    /// to wrap at: the innermost hard frame that leaves room to the right of
    /// the paragraph and isn't sized to its own text, or the page's column.
    pub room_right: f64,
    /// Whether the paragraph is a table cell's (wrapping width unknown).
    pub cell: bool,
    /// The `par` element's justify flag, when the paragraph is a `par`.
    pub justify: Option<bool>,
    pub placeholder: Option<String>,
    /// The table cell it is in, when that table becomes a `PowerPoint`
    /// table: an index into the page's `tables`, and into its `cells`.
    pub table_cell: Option<(usize, usize)>,
    /// The direct text box it is drawn in: an index into the page's
    /// `text_boxes`.
    pub text_box: Option<usize>,
    /// The turn of the turned group it is in: its lines are where they
    /// would be upright.
    pub turn: Option<Turn>,
}

/// A list or enum around a paragraph.
#[derive(Clone, Debug)]
pub(crate) struct ListRef {
    pub location: Location,
    /// For an enum: `PowerPoint`'s numbering scheme for it, or why it has none.
    pub numbering: Option<Result<&'static str, String>>,
}

/// One laid-out line: runs in reading order, on one baseline.
#[derive(Clone)]
pub(crate) struct Line {
    pub y: f64,
    pub runs: Vec<Run>,
}

/// A text item, or several neighbouring ones with the same style.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub text: String,
    pub x: f64,
    /// Its baseline.
    pub y: f64,
    /// Advance width, trailing whitespace included.
    pub width: f64,
    /// The width `PowerPoint` would need for it at most: the glyphs' own
    /// advances, without kerning, tracking or justification.
    pub natural: f64,
    /// Advance of the leading and trailing whitespace.
    pub lead_ws: f64,
    pub trail_ws: f64,
    /// What typst added to each of its spaces, in pt (see
    /// `style::Widths::spaces`); the last `trail_spaces` are its trailing
    /// whitespace's.
    pub spaces: Vec<f64>,
    pub trail_spaces: usize,
    /// The font's space advance, in pt.
    pub space: f64,
    /// How far its last visible glyph hangs past the end of its line, when
    /// it ends one (see `style::Widths::hang`).
    pub hang: f64,
    pub style: RunStyle,
    /// The weight typst drew with.
    pub weight: u16,
    /// `PowerPoint`'s line metrics for the font: Windows ascent and descent in
    /// em.
    pub ascent: f64,
    pub descent: f64,
    /// Letter spacing typst added to each glyph, in pt.
    pub tracking: f64,
    /// The face typst drew with (its PostScript name), for the report.
    pub face: String,
    /// Whether the style's family, bold and italic name that face (see
    /// `style::face_name`).
    pub exact: bool,
    /// Part of an equation.
    pub math: bool,
    /// A whole equation as `PowerPoint` math (see [`crate::math`]): the run
    /// stands for all the glyphs typst drew for it, and its text is the
    /// equation's linear form.
    pub omml: Option<MathZone>,
    /// For a display equation's run: its picture, as typst drew it, an index
    /// into the page's `equation_pictures`.
    pub picture: Option<usize>,
    /// The scale typst drew it at (a `scale` around it): its sizes are the
    /// text's own times this.
    pub scale: f64,
}

/// A bullet's marker, as typst drew it.
#[derive(Clone, Debug)]
pub(crate) struct Marker {
    pub text: String,
    pub x: f64,
    pub width: f64,
    /// How its first visible run looks.
    pub style: RunStyle,
    /// Its baseline.
    pub y: f64,
    /// A built-in list layout's label (typst's own list or enum).
    pub label: bool,
}

/// A shape's outline: its width in pt, its colour and how opaque that is
/// (255 is opaque), and its dash pattern and cap when it is dashed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outline {
    pub width: f64,
    pub color: Rgb,
    pub alpha: u8,
    pub dash: Option<(LineDash, LineCap)>,
}

/// A shape or an image, in frame order. `placeholder`: the labelled
/// placeholder it is drawn in, if any.
pub(crate) enum Graphic {
    Shape {
        order: usize,
        rect: Rect,
        kind: ShapeKind,
        /// Its fill colour, and how opaque it is (255 is opaque).
        fill: Option<(Rgb, u8)>,
        stroke: Option<Outline>,
        corner_radius: Option<f64>,
        /// A line drawn from its box's bottom-right to its top-left.
        reversed: bool,
        placeholder: Option<String>,
        /// How far typst turned it, in degrees clockwise about the centre of
        /// `rect`, which is where it would be upright.
        rotation: f64,
    },
    Picture {
        order: usize,
        rect: Rect,
        ext: &'static str,
        bytes: Vec<u8>,
        placeholder: Option<String>,
        /// As a shape's.
        rotation: f64,
        /// What it shows, as text, for a reader that can't see it.
        alt: Option<String>,
    },
}

impl Graphic {
    pub fn order(&self) -> usize {
        match self {
            Self::Shape { order, .. } | Self::Picture { order, .. } => *order,
        }
    }

    pub fn rect(&self) -> Rect {
        match self {
            Self::Shape { rect, .. } | Self::Picture { rect, .. } => *rect,
        }
    }

    pub fn placeholder(&self) -> Option<&str> {
        match self {
            Self::Shape { placeholder, .. } | Self::Picture { placeholder, .. } => {
                placeholder.as_deref()
            }
        }
    }
}

/// Content typst drew turned (`rotate`): the walker lays it out upright,
/// centred where typst drew it, and the turn takes it from there to where
/// typst drew it, a rotation about a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn(Transform);

impl Turn {
    /// The turn about `at` by `angle`, after `outer`.
    fn then(outer: Option<Self>, angle: Angle, at: Point) -> Self {
        let turn = Transform::rotate_at(angle, at.x, at.y);
        Self(outer.map_or(turn, |outer| outer.0.pre_concat(turn)))
    }

    /// How far it turns, in degrees clockwise.
    pub fn degrees(self) -> f64 {
        Angle::atan2(self.0.ky.get(), self.0.sx.get()).to_deg()
    }

    /// Where a rectangle laid out upright goes: as big, its centre where
    /// the turn takes that. Turned by [`Self::degrees`] about that centre,
    /// it is where typst drew it.
    pub fn place(self, rect: Rect) -> Rect {
        let centre =
            Point::new(Abs::pt(rect.x + rect.w / 2.0), Abs::pt(rect.y + rect.h / 2.0))
                .transform(self.0);
        Rect::new(
            centre.x.to_pt() - rect.w / 2.0,
            centre.y.to_pt() - rect.h / 2.0,
            rect.w,
            rect.h,
        )
    }

    /// The box around a rectangle laid out upright, turned.
    pub fn bounds(self, rect: Rect) -> Rect {
        transformed_rect(rect, self.0)
    }
}

/// A transform, as far as it is a turn: when it only moves, turns and
/// scales evenly (no skew, no reflection), the angle it turns by and its
/// scale.
fn similarity(ts: Transform) -> Option<(Angle, f64)> {
    let (a, b, c, d) = (ts.sx.get(), ts.ky.get(), ts.kx.get(), ts.sy.get());
    let scale = Point::new(Abs::pt(a), Abs::pt(b)).hypot().to_pt();
    let eps = 1e-6 * scale.max(1.0);
    (scale > 1e-9 && (a - d).abs() < eps && (b + c).abs() < eps)
        .then(|| (Angle::atan2(b, a), scale))
}

/// Why what a turned frame draws can't be laid out upright and turned as a
/// whole, if it can't: it holds what the deck reads off typst's layout in
/// place (a table, an equation, a labelled element of the deck template's),
/// or something skewed, reflected or scaled unevenly.
fn unturnable(items: &[(Point, FrameItem)]) -> Option<&'static str> {
    for (_, item) in items {
        match item {
            FrameItem::Group(group) => {
                if similarity(group.transform).is_none() {
                    return Some(
                        "it holds something skewed, reflected or scaled unevenly",
                    );
                }
                if let Some(why) = unturnable(group.frame.items().as_slice()) {
                    return Some(why);
                }
            }
            FrameItem::Tag(Tag::Start(elem, _)) => {
                if elem.is::<TableElem>() {
                    return Some("it holds a table");
                }
                if elem.is::<EquationElem>() {
                    return Some("it holds an equation");
                }
                if elem
                    .label()
                    .is_some_and(|l| l.resolve().as_str().starts_with("pptx:"))
                {
                    return Some("it holds a placeholder, chart, picture or text box");
                }
            }
            _ => {}
        }
    }
    None
}

/// Reads the pages `exported` selects, or every page. `templated`: the
/// document carries its template, so slides go on the layouts their labels
/// name; `leave_art`: the template's master and layouts have the art the
/// deck template draws, which is left out.
///
/// Every page is walked, for what a page takes from the others (a face's
/// metrics, a tag that opens on one page and closes on another), and only
/// the selected ones are returned.
pub(crate) fn read(
    document: &PagedDocument,
    pixel_per_pt: f64,
    templated: bool,
    leave_art: bool,
    exported: Option<&PageRanges>,
) -> Vec<PageRead> {
    let mut walker = Walker {
        pixel_per_pt,
        templated,
        leave_art: templated && leave_art,
        introspector: Some(document.introspector().clone()),
        page_count: document.pages().len(),
        exported: exported.cloned(),
        marker_dests: marker_dests(document.pages()),
        ..Walker::default()
    };
    for (index, page) in document.pages().iter().enumerate() {
        walker.page(index + 1, page);
    }
    let mut pages = walker.finish();
    if let Some(ranges) = exported {
        pages.retain(|page| exports(ranges, page.number));
    }
    pages
}

/// Whether `ranges` select the page with this number.
fn exports(ranges: &PageRanges, page: usize) -> bool {
    NonZeroUsize::new(page).is_some_and(|page| ranges.includes_page(page))
}

/// Where each link marker on `pages` goes. Typst links what it lays out
/// for one, a reference, an outline entry or a link, by a link item
/// (`FrameItem::Link`) after it in its frame and before the marker's end
/// tag; the marker's tag doesn't say where it goes. Each marker goes where
/// the first link item inside it, and in no marker inside it, goes.
fn marker_dests(pages: &[Page]) -> HashMap<Location, Destination> {
    fn walk(
        frame: &Frame,
        open: &mut Vec<Location>,
        dests: &mut HashMap<Location, Destination>,
    ) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => walk(&group.frame, open, dests),
                FrameItem::Tag(Tag::Start(elem, _)) if elem.is::<LinkMarker>() => {
                    open.extend(elem.location());
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    if let Some(i) = open.iter().rposition(|l| l == location) {
                        open.truncate(i);
                    }
                }
                FrameItem::Link(dest, _) => {
                    if let Some(&marker) = open.last() {
                        dests.entry(marker).or_insert_with(|| dest.clone());
                    }
                }
                _ => {}
            }
        }
    }
    let mut dests = HashMap::new();
    let mut open = vec![];
    for page in pages {
        walk(&page.frame, &mut open, &mut dests);
    }
    dests
}

/// What an open tag is, as far as the export cares.
#[derive(Clone, Copy, PartialEq)]
enum TagKind {
    Par,
    /// A list or an enum (`true`).
    List(bool),
    /// A labelled placeholder `place`: index into `Walker::placeholders`.
    Placeholder(usize),
    /// A `place` drawing template art, left out.
    Art,
    /// A direct text box's `place`: index into `Walker::text_boxes`.
    TextBox(usize),
    /// A table: index into `Walker::tables`, its part on the page being
    /// walked.
    Table(usize),
    /// A table cell: the table's part, and the cell's index in it.
    Cell(usize, usize),
    /// A chart's preview: index into `Walker::charts`. What it draws is
    /// left out; the deck has the chart.
    Chart(usize),
    /// An EMF or WMF picture's preview: index into `Walker::media`. What it
    /// draws is left out; the deck has the picture's own file.
    Media(usize),
    Underline,
    Strike,
    Overline,
    Highlight,
    Sub,
    Super,
    Link,
    Equation,
    Other,
}

impl TagKind {
    /// Elements whose shapes typst adds to the text (decorations).
    fn decorates(self) -> bool {
        matches!(self, Self::Underline | Self::Strike | Self::Overline | Self::Highlight)
    }
}

struct OpenTag {
    location: Location,
    kind: TagKind,
    /// For equations: index into `Walker::equations`.
    equation: Option<usize>,
    /// For `par`, `place`, `cell` and list item part tags: the scope they
    /// opened.
    scope: Option<usize>,
    /// For links: where the link goes, or `None` for a place in the
    /// document no page shows.
    link: Option<Link>,
    /// For lists and enums: index into `Walker::lists`.
    list: Option<usize>,
}

/// A list or an enum, as its tag says.
struct FoundList {
    location: Location,
    /// `None` for a bullet list.
    numbering: Option<ListNumbering>,
}

/// How `PowerPoint` can number an enum.
enum ListNumbering {
    /// From the enum's numbering pattern: a scheme, or why there is none.
    Scheme(Result<&'static str, String>),
    /// typst numbers it with a function: the scheme comes from its labels.
    Labels,
}

/// The last text item drawn, for telling its decorations apart.
#[derive(Clone, Copy)]
struct LastText {
    y: f64,
    size: f64,
    /// Its colour, and how opaque that is.
    color: Option<(Rgb, u8)>,
    script: bool,
    deco: DecoMetrics,
}

#[derive(Clone, Copy, PartialEq)]
enum ScopeKind {
    /// A hard frame group (box, block, page, ...): its direct inline text.
    Container,
    /// A `place` element, between its tags.
    Place,
    /// A typst `par` element, between its tags.
    Par,
    /// A table or grid cell, between the tags the grid layouter adds.
    Cell,
    /// A built-in list layout's item marker or body (`pdf-marker-tag`).
    Label,
    Item,
}

struct Scope {
    kind: ScopeKind,
    parent: Option<usize>,
    /// For hard frames: where the frame is on the page.
    rect: Option<Rect>,
    justify: Option<bool>,
    /// The right edge of the text drawn inside, at any depth.
    text_right: f64,
    /// Whether this is a page's own frame.
    page: bool,
}

/// One text item with its context.
#[derive(Clone)]
struct RawRun {
    order: usize,
    scope: usize,
    page: usize,
    placeholder: Option<usize>,
    depth: usize,
    /// The innermost open list or enum: index into `Walker::lists`.
    list: Option<usize>,
    /// The outermost one.
    list_root: Option<usize>,
    /// The innermost open direct text box: index into
    /// `Walker::text_boxes`.
    text_box: Option<usize>,
    /// The table cell it is in: the table's part, and the cell.
    cell: Option<(usize, usize)>,
    /// The innermost underline and strike elements around it.
    underline: Option<Location>,
    strike: Option<Location>,
    /// The turn of the turned group it is in.
    turn: Option<Turn>,
    /// Baseline in pt.
    y: f64,
    run: Run,
}

/// A chart's preview, as its label says.
struct FoundChart {
    page: usize,
    order: usize,
    rect: Option<Rect>,
    spec: DslChartSpec,
}

/// An EMF or WMF picture's preview, as its label says: the picture's
/// file, and the rectangle its preview takes.
struct FoundMedia {
    page: usize,
    order: usize,
    rect: Option<Rect>,
    ext: &'static str,
    bytes: Vec<u8>,
    placeholder: Option<String>,
}

/// A table's part on one page, as its tags and drawing say.
struct FoundTable {
    location: Location,
    page: usize,
    order: usize,
    /// The frames drawn in it on the page, outside its cells: the table's
    /// own, or its rows'.
    frames: Option<Rect>,
    cells: Vec<FoundCell>,
    placeholder: Option<usize>,
    /// Why it stays as typst drew it, as shapes and text boxes.
    why_not: Option<&'static str>,
    /// Its gutters, the gaps between its columns and between its rows, as
    /// set on it.
    gutters: [Option<TrackSizings>; 2],
}

/// A cell, as its tag says: the grid layouter tags each cell with the cell
/// as the table resolved it (its column and row, spans, fill, alignment and
/// inset), at the cell's top left.
struct FoundCell {
    column: usize,
    row: usize,
    colspan: usize,
    rowspan: usize,
    x: f64,
    y: f64,
    /// Its fill, and how opaque it is (255 is opaque).
    fill: Option<(Rgb, u8)>,
    /// Why its fill isn't one colour, if it isn't.
    fill_issue: Option<&'static str>,
    align: (Option<HAlignment>, Option<VAlignment>),
    inset: Sides<Option<Rel<Length>>>,
    header: bool,
    /// The size of the first text drawn in it, for an inset in em.
    text_size: Option<f64>,
    /// The right and bottom edges of the text drawn in it.
    text_right: f64,
    text_bottom: f64,
}

impl FoundCell {
    fn read(cell: &TableCell, at: Point) -> Option<Self> {
        let custom = |s: &Option<Smart<usize>>| match s {
            Some(Smart::Custom(v)) => Some(*v),
            _ => None,
        };
        let (fill, fill_issue) = match cell.fill.as_option() {
            Some(Smart::Custom(Some(paint))) => match style::paint_color(paint) {
                PaintColor::Solid(rgb, alpha) => (Some((rgb, alpha)), None),
                PaintColor::Gradient(rgb) => (
                    Some((rgb, 255)),
                    Some("has a gradient fill; the deck uses its first colour"),
                ),
                PaintColor::Other => {
                    (None, Some("has a tiling fill; the deck leaves it empty"))
                }
            },
            _ => (None, None),
        };
        let align = match cell.align.as_option() {
            Some(Smart::Custom(align)) => (align.x(), align.y()),
            _ => (None, None),
        };
        let inset = match cell.inset.as_option() {
            Some(Smart::Custom(inset)) => *inset,
            _ => Sides::splat(None),
        };
        Some(Self {
            column: custom(cell.x.as_option())?,
            row: custom(cell.y.as_option())?,
            colspan: cell.colspan.as_option().map_or(1, |n| n.get()),
            rowspan: cell.rowspan.as_option().map_or(1, |n| n.get()),
            x: at.x.to_pt(),
            y: at.y.to_pt(),
            fill,
            fill_issue,
            align,
            inset,
            header: matches!(
                cell.kind.as_option(),
                Some(Smart::Custom(TableCellKind::Header(..)))
            ),
            text_size: None,
            text_right: f64::NEG_INFINITY,
            text_bottom: f64::NEG_INFINITY,
        })
    }

    /// An inset side's absolute part, in pt.
    fn inset_abs(&self, side: &Option<Rel<Length>>) -> f64 {
        let size = self.text_size.unwrap_or(11.0);
        side.as_ref()
            .map_or(0.0, |r| r.abs.abs.to_pt() + r.abs.em.get() * size)
    }
}

struct FoundPlaceholder {
    label: String,
    name: String,
    page: usize,
    rect: Option<Rect>,
    autofit: Option<bool>,
    autostyle: Option<bool>,
    paginate: Option<bool>,
    rows_per_slide: Option<usize>,
}

/// An equation, while its tags are open: what it draws becomes one run of
/// `PowerPoint` math ([`crate::math`]) when its content converts. Otherwise
/// a display equation becomes a picture, and one in a line stays as its
/// glyphs.
struct FoundEquation {
    page: usize,
    /// A display equation (a block), as opposed to one in a line.
    block: bool,
    numbered: bool,
    /// The equation as OMML, or why it can't be.
    omml: Result<math::Omml, String>,
    /// What typst links of it: each link's location, the page, where it
    /// goes, and what it draws of the equation in it on that page.
    links: Vec<(Location, usize, Link, Rect)>,
    /// For a display equation typst breaks across pages, what it draws
    /// on each page after its first: each text's or line's frame order,
    /// extent, and the item where it is.
    later: BTreeMap<usize, Vec<(usize, Rect, Drawn)>>,
    /// A display equation's own paragraph scope.
    scope: Option<usize>,
    /// Where its runs start in `Walker::runs`.
    runs: usize,
    /// The baseline its start tag is on: for an equation in a line, the
    /// line's.
    tag_y: f64,
    /// The text it draws: each item's frame order, its glyphs' extent on
    /// the page, whether it is in a math face, and the item where it is.
    texts: Vec<(usize, Rect, bool, Drawn)>,
    /// The lines it draws (fraction bars, radicals' overlines): each one's
    /// extent, and the shape where it is, with whether it is detached.
    shapes: Vec<(Rect, bool, Drawn)>,
    /// The group its start tag is in, if any, and whether that group is
    /// the line the tag is on.
    start_group: (Option<usize>, bool),
    /// For each text and line it draws: the groups it is in, outermost
    /// first, and for text, its baseline.
    placed: Vec<(Vec<OpenGroup>, Option<f64>)>,
}

/// A group being walked.
#[derive(Clone)]
struct OpenGroup {
    id: usize,
    /// The group it is in, if any.
    parent: Option<usize>,
    /// For a soft frame with a baseline (a line, or a piece of one), where
    /// that baseline is on the page.
    baseline: Option<f64>,
    width: f64,
    /// As wide as the frame it is in.
    wide: bool,
}

/// A frame item where it is drawn: at a point in a frame the transform
/// places on the page.
type Drawn = (FrameItem, Point, Transform);

#[derive(Default)]
struct Walker {
    pixel_per_pt: f64,
    /// The document's introspector, which says what page a link goes to.
    introspector: Option<Arc<PagedIntrospector>>,
    /// How many pages the document has.
    page_count: usize,
    /// The pages exported, when not all are: a link to another goes
    /// nowhere in the deck.
    exported: Option<PageRanges>,
    /// Where each link marker goes (see [`marker_dests`]).
    marker_dests: HashMap<Location, Destination>,
    /// The document carries its template: read layout labels.
    templated: bool,
    /// Its master and layouts have the art the deck template draws: leave it
    /// out.
    leave_art: bool,
    page: usize,
    order: usize,
    tags: Vec<OpenTag>,
    scope_stack: Vec<usize>,
    scopes: Vec<Scope>,
    runs: Vec<RawRun>,
    placeholders: Vec<FoundPlaceholder>,
    lists: Vec<FoundList>,
    pages: BTreeMap<usize, PageRead>,
    /// Clip rectangles of the groups being walked, each with the turn of
    /// the turned groups it was open in (it is where the walk laid things
    /// out under that turn).
    clips: Vec<(Rect, Option<Turn>)>,
    /// Issues reported once per element (or scope) so far.
    reported: BTreeSet<(IssueKind, u128)>,
    last_text: Option<LastText>,
    /// Underline and strike elements drawn as shapes of their own (their
    /// stroke isn't the text's), by location hash.
    drawn: BTreeSet<u128>,
    /// Tables, a part per page each is drawn on.
    tables: Vec<FoundTable>,
    charts: Vec<FoundChart>,
    media: Vec<FoundMedia>,
    /// Direct text boxes, with the page each is on.
    text_boxes: Vec<(usize, DirectBox)>,
    /// The graphics drawn in a table, by frame order: its part, and the
    /// cell that drew it (else the table did: a fill or a stroke).
    in_table: BTreeMap<usize, (usize, Option<usize>)>,
    equations: Vec<FoundEquation>,
    /// The groups being walked, outermost first.
    groups: Vec<OpenGroup>,
    group_ids: usize,
    /// The turn of the turned groups being walked, laid out upright (see
    /// [`Turn`]).
    turn: Option<Turn>,
    /// Why a group being walked is drawn rotated, skewed or reflected and
    /// its content is not laid out upright, if it is.
    unturned: Option<&'static str>,
}

impl Walker {
    fn page(&mut self, number: usize, page: &Page) {
        self.page = number;
        let size = page.frame.size();
        let mut read = PageRead {
            number,
            layout: None,
            width: size.x.to_pt(),
            height: size.y.to_pt(),
            paragraphs: vec![],
            graphics: vec![],
            regions: vec![],
            tables: vec![],
            charts: vec![],
            text_boxes: vec![],
            notes: None,
            equation_pictures: vec![],
            links: vec![],
            issues: vec![],
        };
        // A page fill becomes a rectangle under everything else.
        if let Smart::Custom(Some(paint)) = &page.fill {
            let rect = Rect::new(0.0, 0.0, read.width, read.height);
            match style::paint_color(paint) {
                PaintColor::Solid(rgb, 255) => read.graphics.push(Graphic::Shape {
                    order: 0,
                    rect,
                    kind: ShapeKind::Rect,
                    fill: Some((rgb, 255)),
                    stroke: None,
                    corner_radius: None,
                    reversed: false,
                    placeholder: None,
                    rotation: 0.0,
                }),
                _ => read.issues.push(Issue::new(
                    number,
                    IssueKind::Fill,
                    "the page fill is not a solid opaque colour; the slide keeps its white background",
                )),
            }
        }
        self.pages.insert(number, read);
        let scope = self.open_scope(
            ScopeKind::Container,
            Some(Rect::new(0.0, 0.0, size.x.to_pt(), size.y.to_pt())),
        );
        self.scopes[scope].page = true;
        self.walk(&page.frame, Transform::identity());
        self.close_scope(scope);
    }

    /// Whether this is the first time `kind` comes up for this element on an
    /// exported page: a link, an equation or a rotated paragraph is reported
    /// once, not once per text item. A page left out reports nothing and
    /// records nothing, so a link that starts on it and goes on to an
    /// exported page is reported there.
    fn once(&mut self, kind: IssueKind, location: Location) -> bool {
        self.exported.as_ref().is_none_or(|ranges| exports(ranges, self.page))
            && self.reported.insert((kind, location.hash()))
    }

    fn issue(&mut self, kind: IssueKind, message: impl Into<String>) {
        let page = self.page;
        if let Some(read) = self.pages.get_mut(&page) {
            read.issues.push(Issue::new(page, kind, message));
        }
    }

    fn walk(&mut self, frame: &Frame, ts: Transform) {
        let mut items = frame.items();
        while let Some((pos, item)) = items.next() {
            if let Some(m) = self.in_media()
                && !matches!(item, FrameItem::Tag(_))
            {
                self.media_preview(m, item, *pos, ts);
                continue;
            }
            match item {
                FrameItem::Group(group) => {
                    let mut ts = ts
                        .pre_concat(Transform::translate(pos.x, pos.y))
                        .pre_concat(group.transform);
                    // A group typst turned: laid out upright, centred where
                    // typst drew it, and turned back in the deck.
                    let outer = (self.turn, self.unturned);
                    if !upright(ts) {
                        match self.turnable(group, ts) {
                            Ok((angle, scale)) => {
                                let half = Point::new(
                                    group.frame.width() / 2.0,
                                    group.frame.height() / 2.0,
                                );
                                let centre = half.transform(ts);
                                self.turn = Some(Turn::then(self.turn, angle, centre));
                                let s = typst::layout::Ratio::new(scale);
                                ts = Transform::translate(
                                    centre.x - half.x * scale,
                                    centre.y - half.y * scale,
                                )
                                .pre_concat(Transform::scale(s, s));
                            }
                            Err(why) => {
                                self.unturned.get_or_insert(why);
                            }
                        }
                    }
                    let rect = transformed_rect(
                        Rect::new(
                            0.0,
                            0.0,
                            group.frame.width().to_pt(),
                            group.frame.height().to_pt(),
                        ),
                        ts,
                    );
                    // Hard frames come from boxes, blocks, pages and the like;
                    // soft ones (lines, flow regions) are just positioning. A
                    // scaled or rotated group (`scale`, `rotate`) holds text
                    // of its own too.
                    let scope = (group.frame.kind().is_hard()
                        || !group.transform.is_identity())
                    .then(|| self.open_scope(ScopeKind::Container, Some(rect)));
                    if scope.is_some() {
                        self.extend_placeholders(rect);
                    }
                    // The table's own frame, or a row's.
                    if let Some((t, None)) = self.table_context() {
                        let frames = &mut self.tables[t].frames;
                        *frames = Some(frames.map_or(rect, |r| r.union(rect)));
                    }
                    let clipped = group.clip.is_some();
                    if clipped {
                        let clip = group
                            .clip
                            .as_ref()
                            .map(|c| {
                                let b = c.bbox(None);
                                transformed_rect(
                                    Rect::new(
                                        b.min.x.to_pt(),
                                        b.min.y.to_pt(),
                                        (b.max.x - b.min.x).to_pt(),
                                        (b.max.y - b.min.y).to_pt(),
                                    ),
                                    ts,
                                )
                            })
                            .unwrap_or(rect);
                        self.clips.push((clip, self.turn));
                    }
                    self.group_ids += 1;
                    let baseline = (group.frame.kind().is_soft()
                        && group.frame.has_baseline())
                    .then(|| {
                        Point::with_y(group.frame.baseline()).transform(ts).y.to_pt()
                    });
                    let width = group.frame.width().to_pt();
                    let around =
                        self.groups.last().map_or(frame.width().to_pt(), |g| g.width);
                    self.groups.push(OpenGroup {
                        id: self.group_ids,
                        parent: self.groups.last().map(|g| g.id),
                        baseline,
                        width,
                        wide: same(width, around),
                    });
                    self.walk(&group.frame, ts);
                    self.groups.pop();
                    if clipped {
                        self.clips.pop();
                    }
                    if let Some(scope) = scope {
                        self.close_scope(scope);
                    }
                    (self.turn, self.unturned) = outer;
                }
                // Template art the deck has from its template.
                FrameItem::Text(_) | FrameItem::Shape(..) | FrameItem::Image(..)
                    if self.in_art() => {}
                // A chart's preview: the deck has the chart.
                FrameItem::Image(_, size, _) if self.in_chart().is_some() => {
                    let rect = transformed_rect(
                        Rect::new(
                            pos.x.to_pt(),
                            pos.y.to_pt(),
                            size.x.to_pt(),
                            size.y.to_pt(),
                        ),
                        ts,
                    );
                    self.extend_placeholders(rect);
                    if let Some(c) = self.in_chart() {
                        let chart = &mut self.charts[c];
                        chart.rect = Some(chart.rect.map_or(rect, |r| r.union(rect)));
                    }
                }
                FrameItem::Text(_) | FrameItem::Shape(..)
                    if self.in_chart().is_some() => {}
                FrameItem::Text(text) => {
                    self.text(text, *pos, ts);
                    if let Some(e) = self.in_equation() {
                        let extent = glyph_extent(text, *pos, ts);
                        let math =
                            text.font.font().info().flags.contains(FontFlags::MATH);
                        let drawn = (item.clone(), *pos, ts);
                        if self.later_page(e, extent, drawn.clone()) {
                            continue;
                        }
                        self.equations[e].texts.push((self.order, extent, math, drawn));
                        let y = pos.transform(ts).y.to_pt();
                        self.equations[e].placed.push((self.groups.clone(), Some(y)));
                        self.equation_link(e, extent);
                    }
                }
                FrameItem::Shape(shape, span) => {
                    if let Some(e) = self.in_equation() {
                        self.equation_shape(shape, span.is_detached(), *pos, ts);
                        self.equations[e].placed.push((self.groups.clone(), None));
                    } else {
                        self.shape(shape, span.is_detached(), *pos, ts);
                    }
                }
                FrameItem::Image(image, size, _) => {
                    let size = typst::layout::Size::new(size.x, size.y);
                    self.image(image, size, *pos, ts);
                }
                FrameItem::Tag(Tag::Start(elem, _)) => {
                    self.start(elem, pos.transform(ts), items.as_slice(), ts);
                }
                FrameItem::Tag(Tag::End(location, ..)) => {
                    self.end(*location, pos.transform(ts));
                }
                // Links come from the link elements' tags, on their runs.
                FrameItem::Link(..) => {}
            }
        }
    }

    fn next_order(&mut self) -> usize {
        self.order += 1;
        self.order
    }

    fn open_scope(&mut self, kind: ScopeKind, rect: Option<Rect>) -> usize {
        let id = self.scopes.len();
        self.scopes.push(Scope {
            kind,
            parent: self.scope_stack.last().copied(),
            rect,
            justify: None,
            text_right: f64::NEG_INFINITY,
            page: false,
        });
        self.scope_stack.push(id);
        id
    }

    /// Closes `scope` and anything still open inside it.
    fn close_scope(&mut self, scope: usize) {
        if let Some(i) = self.scope_stack.iter().rposition(|&s| s == scope) {
            self.scope_stack.truncate(i);
        }
    }

    /// An element's start tag at `at`, with the items drawn after it in
    /// its frame (`following`, at `ts`).
    fn start(
        &mut self,
        elem: &Content,
        at: Point,
        following: &[(Point, FrameItem)],
        ts: Transform,
    ) {
        let Some(location) = elem.location() else {
            return;
        };
        let label = elem.label().map(|l| l.resolve().as_str().to_string());

        let mut kind = TagKind::Other;
        let mut scope = None;
        let mut link_to = None;
        let mut list = None;
        let mut equation = None;
        let in_list = self.tags.iter().any(|t| matches!(t.kind, TagKind::List(_)));
        if let Some(par) = elem.to_packed::<ParElem>() {
            kind = TagKind::Par;
            let id = self.open_scope(ScopeKind::Par, None);
            self.scopes[id].justify = *par.justify.as_option();
            scope = Some(id);
        } else if elem.is::<PlaceElem>() {
            scope = Some(self.open_scope(ScopeKind::Place, None));
        } else if elem.elem().name() == "cell" {
            scope = Some(self.open_scope(ScopeKind::Cell, None));
        } else if let Some(part) = item_part(elem, in_list) {
            scope = Some(self.open_scope(part, None));
        } else if elem.is::<ListElem>() {
            kind = TagKind::List(false);
            list = Some(self.lists.len());
            self.lists.push(FoundList { location, numbering: None });
        } else if let Some(enumeration) = elem.to_packed::<EnumElem>() {
            kind = TagKind::List(true);
            let nested =
                self.tags.iter().filter(|t| t.kind == TagKind::List(true)).count();
            list = Some(self.lists.len());
            self.lists.push(FoundList {
                location,
                numbering: Some(enum_numbering(enumeration, nested)),
            });
        } else if elem.is::<UnderlineElem>() {
            kind = TagKind::Underline;
        } else if elem.is::<StrikeElem>() {
            kind = TagKind::Strike;
        } else if elem.is::<OverlineElem>() {
            kind = TagKind::Overline;
        } else if elem.is::<HighlightElem>() {
            kind = TagKind::Highlight;
        } else if elem.is::<SubElem>() {
            kind = TagKind::Sub;
        } else if elem.is::<SuperElem>() {
            kind = TagKind::Super;
        } else if let Some(link) = elem.to_packed::<LinkElem>() {
            kind = TagKind::Link;
            link_to = self.link(&link.dest);
        } else if elem.is::<LinkMarker>() {
            // What a link, a reference or an outline entry links. A marker
            // without a link item inside it is left to the link around it,
            // if any.
            if let Some(dest) = self.marker_dests.get(&location) {
                kind = TagKind::Link;
                link_to = self.dest_link(dest.clone());
            }
        } else if let Some(eq) = elem.to_packed::<EquationElem>() {
            kind = TagKind::Equation;
            equation = Some(self.equation_start(eq, location, at));
            scope = self.equations[equation.unwrap_or_default()].scope;
        }

        if let Some(chart) = label.as_deref().and_then(crate::chart::from_label) {
            // The chart's data, checked with the chart builder at a size
            // of its own; its exact-layout options are checked against
            // the chart once its size is known.
            match chart.and_then(|(spec, why)| {
                let mut check = spec.clone();
                check.extras = None;
                (check.width_pt, check.height_pt) = (100.0, 100.0);
                crate::input::chart_builder::build_chart_space(&check)?;
                Ok((spec, why))
            }) {
                Ok((spec, why)) => {
                    if let Some(why) = why {
                        self.issue(
                            IssueKind::Chart,
                            format!("a chart is written without some options: {why}"),
                        );
                    }
                    kind = TagKind::Chart(self.charts.len());
                    // A drawing-order slot of its own: its preview takes
                    // none, and what typst draws next is in front of it.
                    let order = self.next_order();
                    self.charts.push(FoundChart {
                        page: self.page,
                        order,
                        rect: None,
                        spec,
                    });
                }
                Err(why) => self.issue(
                    IssueKind::Chart,
                    format!("a chart is drawn as its preview, a picture: {why}"),
                ),
            }
        } else if let Some(table) = elem.to_packed::<TableElem>() {
            if let Some((outer, _)) = self.table_context() {
                self.tables[outer].why_not.get_or_insert("it holds another table");
            }
            let placeholder = self.tags.iter().rev().find_map(|t| match t.kind {
                TagKind::Placeholder(i) => Some(i),
                _ => None,
            });
            kind = TagKind::Table(self.tables.len());
            self.tables.push(FoundTable {
                location,
                page: self.page,
                order: self.order + 1,
                frames: None,
                cells: vec![],
                placeholder,
                why_not: None,
                gutters: [
                    table.column_gutter.as_option().clone(),
                    table.row_gutter.as_option().clone(),
                ],
            });
        } else if let Some(cell) = elem.to_packed::<TableCell>()
            && let Some((t, _)) = self.table_context()
        {
            match FoundCell::read(cell, at) {
                Some(found) => {
                    kind = TagKind::Cell(t, self.tables[t].cells.len());
                    self.tables[t].cells.push(found);
                }
                None => {
                    self.tables[t]
                        .why_not
                        .get_or_insert("a cell has no place in its grid");
                }
            }
        }

        if self.templated
            && let Some(label) = &label
            && elem.is::<PlaceElem>()
        {
            if label == ART_LABEL {
                if self.leave_art {
                    kind = TagKind::Art;
                }
            } else if let Some((key, value)) = behavior(label) {
                let open = self.tags.iter().rev().find_map(|t| match t.kind {
                    TagKind::Placeholder(i) => Some(i),
                    _ => None,
                });
                let switch = match value {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                };
                if let Some(found) = open.map(|i| &mut self.placeholders[i]) {
                    match key {
                        "af" => found.autofit = switch.or(found.autofit),
                        "as" => found.autostyle = switch.or(found.autostyle),
                        "pg" => found.paginate = switch.or(found.paginate),
                        "rps" => {
                            let rows = value.parse::<usize>().ok().filter(|&n| n > 0);
                            found.rows_per_slide = rows.or(found.rows_per_slide);
                        }
                        _ => {}
                    }
                }
            } else if let Some(name) = layout_name(label)
                && let Some(read) = self.pages.get_mut(&self.page)
                && read.layout.is_none()
            {
                read.layout = Some(name.to_string());
            }
        }

        if let Some(read) =
            label.as_deref().and_then(|label| crate::media::read(label, elem))
            && !self.in_art()
        {
            // The deck's picture has no rotation or flip: one drawn rotated
            // or reflected stays as its preview, which typst drew right.
            let read = read.and_then(|file| {
                if draws_upright(location, following, ts) {
                    Ok(file)
                } else {
                    Err("it is rotated, skewed or reflected, and the deck's picture \
                         can't be"
                        .into())
                }
            });
            match read {
                Ok((ext, bytes)) => {
                    kind = TagKind::Media(self.media.len());
                    let order = self.next_order();
                    self.mark_in_table(order);
                    let placeholder = self.open_placeholder();
                    self.media.push(FoundMedia {
                        page: self.page,
                        order,
                        rect: None,
                        ext,
                        bytes,
                        placeholder,
                    });
                }
                Err(why) => self.issue(
                    IssueKind::Media,
                    format!("an EMF or WMF picture is drawn as its preview: {why}"),
                ),
            }
        }

        if let Some(found) = label.as_deref().and_then(crate::direct::from_label)
            && elem.is::<PlaceElem>()
        {
            kind = TagKind::TextBox(self.text_boxes.len());
            self.text_boxes.push((self.page, found));
        }

        if let Some(label) = &label
            && let Some(name) = placeholder_name(label)
            && elem.is::<PlaceElem>()
        {
            kind = TagKind::Placeholder(self.placeholders.len());
            self.placeholders.push(FoundPlaceholder {
                label: label.clone(),
                name: name.to_string(),
                page: self.page,
                rect: None,
                autofit: None,
                autostyle: None,
                paginate: None,
                rows_per_slide: None,
            });
        }

        self.tags.push(OpenTag {
            location,
            kind,
            scope,
            link: link_to,
            list,
            equation,
        });
    }

    /// Where a link goes: its URL, or the page its destination is on, if
    /// the document has that page.
    fn link(&self, dest: &LinkTarget) -> Option<Link> {
        if let LinkTarget::Dest(Destination::Url(url)) = dest {
            return Some(Link::Url(url.as_str().to_string()));
        }
        let introspector = self.introspector.as_deref()?;
        self.dest_link(dest.resolve_late(introspector).ok()?)
    }

    /// Where a link to `dest` goes: its URL, or the page it is on, if the
    /// document has that page.
    fn dest_link(&self, dest: Destination) -> Option<Link> {
        let page = match dest {
            Destination::Url(url) => return Some(Link::Url(url.as_str().to_string())),
            Destination::Position(position) => position.page,
            Destination::Location(location) => {
                self.introspector.as_deref()?.page(location)?
            }
        };
        (page.get() <= self.page_count).then_some(Link::Page(page.get()))
    }

    fn end(&mut self, location: Location, at: Point) {
        // Tags nest, but tolerate an end without a start and starts left
        // open across groups and pages: the stack is global, not per frame.
        let Some(i) = self.tags.iter().rposition(|t| t.location == location) else {
            return;
        };
        let closed: Vec<OpenTag> = self.tags.drain(i..).rev().collect();
        for tag in closed {
            if let Some(scope) = tag.scope {
                self.close_scope(scope);
            }
            if let TagKind::Media(m) = tag.kind {
                self.media_picture(m);
            }
            if let Some(e) = tag.equation {
                self.equation_end(e, at);
            }
        }
    }

    /// An equation's start tag at `at`: its content as OMML, and for a
    /// display equation, a paragraph of its own.
    fn equation_start(
        &mut self,
        eq: &Packed<EquationElem>,
        location: Location,
        at: Point,
    ) -> usize {
        let none = typst::foundations::StyleChain::default();
        let block = eq.block.get(none);
        // Typst numbers only display equations.
        let numbered = block && eq.numbering.get_ref(none).is_some();
        // What typst links of it, in a link or with one inside, keeps the
        // link: a see-through shape over it goes there (see
        // `equation_end`).
        let omml = math::convert(eq);
        // A display equation OMML can't hold becomes a picture (see
        // `equation_end`); one in a line stays as its glyphs.
        if let Err(why) = &omml
            && !block
            && self.once(IssueKind::Math, location)
        {
            let why = why.clone();
            let place = if block { "" } else { " in a line" };
            self.issue(
                IssueKind::Math,
                format!(
                    "an equation{place} is exported as its glyphs, as PowerPoint text \
                     without typst's math layout: {why}"
                ),
            );
        }
        let scope = block.then(|| self.open_scope(ScopeKind::Par, None));
        self.equations.push(FoundEquation {
            page: self.page,
            block,
            numbered,
            omml,
            links: vec![],
            later: BTreeMap::new(),
            scope,
            runs: self.runs.len(),
            tag_y: at.y.to_pt(),
            texts: vec![],
            shapes: vec![],
            start_group: self.tag_group(at),
            placed: vec![],
        });
        self.equations.len() - 1
    }

    /// The innermost open equation that becomes `PowerPoint` math or a
    /// picture, while on the page it started on, or for a display
    /// equation, on any (see [`Self::equation_pages`]).
    fn in_equation(&self) -> Option<usize> {
        let e = self.tags.iter().rev().find_map(|t| t.equation)?;
        let found = &self.equations[e];
        (found.block || (found.omml.is_ok() && found.page == self.page)).then_some(e)
    }

    /// Whether equation `e` started on another page than this one: what it
    /// draws here is kept apart (see [`Self::equation_pages`]).
    fn later_page(&mut self, e: usize, rect: Rect, drawn: Drawn) -> bool {
        let page = self.page;
        let found = &mut self.equations[e];
        if found.page == page {
            return false;
        }
        found.later.entry(page).or_default().push((self.order, rect, drawn));
        self.equation_link(e, rect);
        true
    }

    /// The group a tag at `at` is in, if any, and whether that group is
    /// the tag's line: typst puts a line's tags on its baseline, in the
    /// line's frame, unless it moved the line's items into the frame
    /// around it (as it does with small frames).
    fn tag_group(&self, at: Point) -> (Option<usize>, bool) {
        match self.groups.last() {
            Some(g) => (Some(g.id), g.baseline.is_some_and(|b| same(b, at.y.to_pt()))),
            None => (None, false),
        }
    }

    /// Whether equation `e`, in a line, is in more than one line of its
    /// paragraph, its end tag being at `at`: whether typst's line frames
    /// say so. Typst puts a line's tags on its baseline, in the line's
    /// frame; but it moves the items of a small frame (a line, or a piece
    /// of one) into the frame around it, and puts the tags at the edges of
    /// text without a paragraph (a box's, a cell's) outside its lines.
    /// Where it does, a line may have no frame to show it.
    fn wraps(&self, e: usize, at: Point) -> bool {
        let found = &self.equations[e];
        // Both tags on one baseline: in one line.
        if found.block || same(found.tag_y, at.y.to_pt()) {
            return false;
        }
        let within = |groups: &[OpenGroup], id: Option<usize>| {
            id.is_some_and(|id| groups.iter().any(|g| g.id == id))
        };
        // What it draws both in its start tag's line and outside it.
        let (start, start_line) = found.start_group;
        if start_line {
            let (inside, outside): (Vec<_>, Vec<_>) =
                found.placed.iter().partition(|(groups, _)| within(groups, start));
            if !inside.is_empty() && !outside.is_empty() {
                return true;
            }
        }
        // Something it draws outside its end tag's line.
        let (end, end_line) = self.tag_group(at);
        if end_line && found.placed.iter().any(|(groups, _)| !within(groups, end)) {
            return true;
        }
        // What it draws in two lines of one paragraph: frames with a
        // baseline in the same frame, as wide as each other (typst makes
        // each line as wide as the paragraph), on different baselines.
        let pieces: BTreeMap<usize, &OpenGroup> = found
            .placed
            .iter()
            .flat_map(|(groups, _)| groups)
            .filter(|g| g.baseline.is_some())
            .map(|g| (g.id, g))
            .collect();
        let baseline = |g: &OpenGroup| g.baseline.unwrap_or(0.0);
        if pieces.values().any(|a| {
            pieces.values().any(|b| {
                a.id < b.id
                    && a.parent == b.parent
                    && same(a.width, b.width)
                    && !same(baseline(a), baseline(b))
            })
        }) {
            return true;
        }
        // Or in a line's frame (as wide as the frame it is in), and as text
        // on the start tag's baseline outside it: in a line typst moved
        // into the frame around it.
        pieces
            .values()
            .filter(|g| g.wide && !same(baseline(g), found.tag_y))
            .any(|line| {
                found.placed.iter().any(|(groups, y)| {
                    y.is_some_and(|y| same(y, found.tag_y))
                        && !within(groups, Some(line.id))
                        && line.parent.is_none_or(|p| within(groups, Some(p)))
                })
            })
    }

    /// A line an equation draws (a fraction bar, a radical's overline):
    /// part of the equation's math, kept aside in case the equation stays
    /// as its glyphs.
    fn equation_shape(
        &mut self,
        shape: &Shape,
        detached: bool,
        pos: Point,
        ts: Transform,
    ) {
        let Some(e) = self.in_equation() else {
            return;
        };
        let bbox = shape.bbox(true);
        let bbox = transformed_rect(
            Rect::new(
                bbox.min.x.to_pt() + pos.x.to_pt(),
                bbox.min.y.to_pt() + pos.y.to_pt(),
                (bbox.max.x - bbox.min.x).to_pt(),
                (bbox.max.y - bbox.min.y).to_pt(),
            ),
            ts,
        );
        self.extend_placeholders(bbox);
        let item = FrameItem::Shape(shape.clone(), typst::syntax::Span::detached());
        if self.later_page(e, bbox, (item.clone(), pos, ts)) {
            return;
        }
        self.equations[e].shapes.push((bbox, detached, (item, pos, ts)));
        self.equation_link(e, bbox);
    }

    /// Adds what equation `e` draws at `rect` to the area of the link it is
    /// in, if it is in one: the innermost link, reference or outline entry
    /// around it, in the equation or outside it.
    fn equation_link(&mut self, e: usize, rect: Rect) {
        let Some(tag) = self.tags.iter().rev().find(|t| t.kind == TagKind::Link) else {
            return;
        };
        let Some(link) = &tag.link else { return };
        let page = self.page;
        let links = &mut self.equations[e].links;
        match links
            .iter_mut()
            .find(|(location, p, ..)| *location == tag.location && *p == page)
        {
            Some((.., area)) => *area = area.union(rect),
            None => links.push((tag.location, page, link.clone(), rect)),
        }
    }

    /// Lays a see-through shape over each area of an equation that typst
    /// links, on its page, that goes where the link goes: `PowerPoint` math
    /// holds no click action, and a picture one only as a whole.
    fn link_areas(&mut self, links: Vec<(Location, usize, Link, Rect)>) {
        for (_, page, link, rect) in links {
            let order = self.next_order();
            if let Some(read) = self.pages.get_mut(&page) {
                read.links.push((order, rect, link));
            }
        }
    }

    /// An equation's end: the runs it drew on its page become one run of
    /// `PowerPoint` math, on the baseline of the line it is in, or, for a
    /// display equation, in a paragraph of its own that covers what it
    /// drew. A numbered equation's number stays text, in a paragraph of its
    /// own. A display equation OMML can't hold becomes a picture, and one
    /// in a line stays as its glyphs; so does one whose OMML, built from
    /// its content, would show something else than typst drew (as a show
    /// rule may make it).
    fn equation_end(&mut self, e: usize, at: Point) {
        let wraps = self.wraps(e, at);
        let found = &mut self.equations[e];
        if found.omml.is_err() && !found.block {
            return;
        }
        let links = std::mem::take(&mut found.links);
        if !found.later.is_empty() {
            self.equation_pages(e, links);
            return;
        }
        let omml = found.omml.clone();
        let (page, block, numbered, tag_y) =
            (found.page, found.block, found.numbered, found.tag_y);
        let shapes = std::mem::take(&mut found.shapes);
        let mut texts = std::mem::take(&mut found.texts);
        let from = found.runs.min(self.runs.len());

        let mut number = if numbered { equation_number(&texts) } else { BTreeSet::new() };
        // A number typst set against the equation (in a column too narrow
        // for both), where the number found leaves other text than its
        // content reads: the last text it draws beyond that.
        if numbered && let Ok(omml) = &omml {
            let others: Vec<_> =
                texts.iter().filter(|t| !number.contains(&t.0)).cloned().collect();
            if drawn_otherwise(omml, &others).is_some()
                && let Some(k) = (1..texts.len())
                    .find(|&k| drawn_otherwise(omml, &texts[..texts.len() - k]).is_none())
            {
                number = texts[texts.len() - k..].iter().map(|t| t.0).collect();
            }
        }
        let number_extents: BTreeMap<usize, (Rect, bool)> = texts
            .iter()
            .filter(|t| number.contains(&t.0))
            .map(|t| (t.0, (t.1, t.2)))
            .collect();
        texts.retain(|t| !number.contains(&t.0));
        // OMML built from its content shows what typst drew only if a show
        // rule didn't change it. An equation typst broke across pages
        // draws only part of it on this one.
        let omml = omml.and_then(|omml| match drawn_otherwise(&omml, &texts) {
            Some(why) if self.page == page => Err(why),
            _ => Ok(omml),
        });

        let drawn: Vec<RawRun> = self.runs.drain(from..).collect();
        let (glyphs, mut rest): (Vec<RawRun>, Vec<RawRun>) = drawn
            .into_iter()
            .partition(|r| r.page == page && !number.contains(&r.order));
        let rect = texts
            .iter()
            .map(|t| t.1)
            .chain(shapes.iter().map(|s| s.0))
            .reduce(|a, b| a.union(b));
        let (Some(first), Some(rect)) = (glyphs.first(), rect) else {
            // Nothing drawn in a math face: the equation stays as typst drew
            // it.
            self.runs.extend(rest);
            self.replay(shapes);
            return;
        };
        // The number goes in a paragraph of its own, where typst set it,
        // in the equation's face, as tall as its glyphs: a math font's line
        // metrics make room for its tallest glyphs.
        if rest.iter().any(|r| number.contains(&r.order)) {
            let scope = self.open_scope(ScopeKind::Par, None);
            self.close_scope(scope);
            for raw in rest.iter_mut().filter(|r| number.contains(&r.order)) {
                raw.scope = scope;
                let run = &mut raw.run;
                if let Some(&(extent, true)) = number_extents.get(&raw.order)
                    && run.style.size > 0.0
                {
                    run.ascent = ((raw.y - extent.y) / run.style.size).max(0.75);
                    run.descent = ((extent.bottom() - raw.y) / run.style.size).max(0.25);
                    run.style.family = MATH_FONT.into();
                    run.exact = true;
                }
            }
        }
        // How much smaller its font sets a script, and a script's script:
        // its math table's, or typst's default for a font without one.
        let (script_scale, script_script_scale) = texts
            .iter()
            .find_map(|t| match &t.3.0 {
                FrameItem::Text(item) => {
                    let math = item.font.math();
                    Some((
                        f64::from(math.script_percent_scale_down) / 100.0,
                        f64::from(math.script_script_percent_scale_down) / 100.0,
                    ))
                }
                _ => None,
            })
            .unwrap_or((0.0, 0.0));
        let items: Vec<Drawn> = texts
            .into_iter()
            .map(|t| t.3)
            .chain(shapes.iter().map(|s| s.2.clone()))
            .collect();
        let omml = match omml {
            Ok(omml) => omml,
            Err(why) if !block => {
                // An equation in a line its OMML would not show as typst drew
                // it: its glyphs.
                self.issue(
                    IssueKind::Math,
                    format!(
                        "an equation in a line is exported as its glyphs, as \
                         PowerPoint text without typst's math layout: {why}"
                    ),
                );
                self.runs.extend(glyphs.into_iter().chain(rest));
                self.replay(shapes);
                return;
            }
            Err(why) => {
                // A display equation OMML can't hold: a picture of it.
                let alt = drawn_text(&items);
                let Some(png) = self.render_equation(rect, items) else {
                    self.runs.extend(glyphs.into_iter().chain(rest));
                    self.replay(shapes);
                    return;
                };
                let order = self.next_order();
                self.mark_in_table(order);
                let placeholder = self.open_placeholder();
                if let Some(read) = self.pages.get_mut(&page) {
                    read.graphics.push(Graphic::Picture {
                        order,
                        rect,
                        ext: "png",
                        bytes: png,
                        placeholder,
                        rotation: 0.0,
                        alt: Some(alt),
                    });
                    read.issues.push(Issue::new(
                        page,
                        IssueKind::Math,
                        format!(
                            "an equation is drawn as a {:.0}×{:.0} pt picture at ({:.0}, \
                             {:.0}), which PowerPoint can't edit: {why}",
                            rect.w, rect.h, rect.x, rect.y
                        ),
                    ));
                }
                self.link_areas(links);
                self.runs.extend(rest);
                return;
            }
        };

        // An equation in a line that typst broke across lines stays as its
        // glyphs, line by line: one run of math can't wrap where typst did.
        if wraps {
            self.issue(
                IssueKind::Math,
                format!(
                    "an equation in a line that typst breaks across lines (starting {:?}) \
                     is exported as its glyphs, as PowerPoint text without typst's math \
                     layout",
                    clip_text(&first.run.text)
                ),
            );
            self.runs.extend(glyphs.into_iter().chain(rest));
            self.replay(shapes);
            return;
        }

        // Its size: its glyphs' largest; for an equation in a line whose
        // text is all stacked (a fraction), the text's before it, or with
        // none, its largest parts' size scaled up from a script's (or, in a
        // fraction in a fraction, a script's script's) as its font scales
        // one down.
        let largest = glyphs.iter().map(|r| r.run.style.size).fold(0.0, f64::max);
        let before = self.runs[..from]
            .iter()
            .rev()
            .find(|r| r.scope == first.scope && r.page == page && !r.run.math)
            .map(|r| r.run.style.size);
        let scale = match omml.depth {
            0 => 1.0,
            1 => script_scale,
            _ => script_script_scale,
        };
        let mut size = largest;
        if !block && !omml.on_baseline {
            match before {
                Some(before) => size = size.max(before),
                None if omml.stacked && scale > 0.0 => size = largest / scale,
                None => {}
            }
        }
        let left = glyphs.iter().map(|r| r.run.x).fold(f64::INFINITY, f64::min);
        let right = glyphs
            .iter()
            .map(|r| r.run.x + r.run.width - r.run.trail_ws)
            .fold(f64::NEG_INFINITY, f64::max);
        // An equation in a line sits on the line's baseline: where its
        // first glyph at its full size is, unless all of it is stacked (a
        // fraction), then where its start tag is (which, at the start of a
        // paragraph, can be above the line); for rows it stacks, the row
        // nearest its start tag. A display equation's paragraph only needs
        // to cover it.
        let on_line = glyphs
            .iter()
            .find(|r| {
                r.run.style.size >= size - 0.01
                    && r.run.text.chars().any(|c| !is_combining(c))
            })
            .map(|r| r.y);
        let row = glyphs
            .iter()
            .filter(|r| r.run.style.size >= size - 0.01)
            .map(|r| r.y)
            .min_by(|a, b| (a - tag_y).abs().total_cmp(&(b - tag_y).abs()));
        let y = match on_line {
            _ if !block && omml.breaks && row.is_some() => row.unwrap_or(tag_y),
            Some(y) if block || omml.on_baseline => y,
            _ if tag_y >= rect.y - 0.5 && tag_y <= rect.bottom() + 0.5 => tag_y,
            _ => rect.y + rect.h / 2.0 + 0.25 * size,
        };
        let display = block
            && rest.iter().all(|r| {
                r.page != page || r.scope != first.scope || r.run.text.trim().is_empty()
            });
        let picture = display
            .then(|| self.render_equation(rect, items))
            .flatten()
            .and_then(|png| {
                let read = self.pages.get_mut(&page)?;
                read.equation_pictures.push((rect, png));
                Some(read.equation_pictures.len() - 1)
            });
        let mut raw = RawRun { y, ..(*first).clone() };
        raw.order = glyphs.iter().map(|r| r.order).max().unwrap_or(first.order);
        let run = &mut raw.run;
        run.text = omml.text();
        run.x = left;
        run.y = y;
        run.width = right - left;
        run.natural = right - left;
        run.lead_ws = 0.0;
        run.trail_ws = 0.0;
        run.spaces = vec![];
        run.trail_spaces = 0;
        run.hang = 0.0;
        run.style.size = size;
        run.style.family = MATH_FONT.into();
        run.style.script = None;
        run.style.bold = false;
        run.style.italic = false;
        run.tracking = 0.0;
        run.exact = true;
        run.ascent = (y - rect.y).max(0.0) / size;
        run.descent = (rect.bottom() - y).max(0.0) / size;
        run.math = true;
        // Office Math holds no click action.
        run.style.link = None;
        run.picture = picture;
        run.omml = Some(MathZone {
            omml: omml.xml,
            display,
            plain: omml
                .pieces
                .into_iter()
                .map(|(text, shift)| MathText {
                    text,
                    baseline: shift.map(|shift| match shift {
                        math::Shift::Sup => BaselineShift::Superscript,
                        math::Shift::Sub => BaselineShift::Subscript,
                    }),
                })
                .collect(),
        });
        self.runs.push(raw);
        self.runs.extend(rest);
        self.link_areas(links);
    }

    /// The end of display equation `e`, which typst broke across pages: a
    /// picture of its part on each page, as typst drew it there. As math,
    /// each slide would show all its rows, or the first its whole and the
    /// others theirs again.
    fn equation_pages(&mut self, e: usize, links: Vec<(Location, usize, Link, Rect)>) {
        let found = &mut self.equations[e];
        let first = found.page;
        let from = found.runs.min(self.runs.len());
        // Each page's part: its texts' frame orders, its extent, its items.
        let mut parts: BTreeMap<usize, (Vec<usize>, Rect, Vec<Drawn>)> = BTreeMap::new();
        let mut add = |page: usize, order: Option<usize>, rect: Rect, drawn: Drawn| {
            let part = parts.entry(page).or_insert_with(|| (vec![], rect, vec![]));
            part.0.extend(order);
            part.1 = part.1.union(rect);
            part.2.push(drawn);
        };
        for (order, rect, _, drawn) in std::mem::take(&mut found.texts) {
            add(first, Some(order), rect, drawn);
        }
        // Each page's lines, to draw as shapes if its picture fails.
        let mut lines: BTreeMap<usize, Vec<(Rect, bool, Drawn)>> = BTreeMap::new();
        for (rect, detached, drawn) in std::mem::take(&mut found.shapes) {
            lines.entry(first).or_default().push((rect, detached, drawn.clone()));
            add(first, None, rect, drawn);
        }
        for (page, items) in std::mem::take(&mut found.later) {
            for (order, rect, drawn) in items {
                let text = matches!(drawn.0, FrameItem::Text(_));
                if !text {
                    lines.entry(page).or_default().push((rect, false, drawn.clone()));
                }
                add(page, text.then_some(order), rect, drawn);
            }
        }
        let mut drawn = BTreeSet::new();
        for (&page, (orders, rect, items)) in &parts {
            let alt = drawn_text(items);
            let Some(png) = self.render_equation(*rect, items.clone()) else {
                // Its glyphs stay text on that page, its lines shapes there.
                let at = std::mem::replace(&mut self.page, page);
                self.replay(lines.remove(&page).unwrap_or_default());
                self.page = at;
                continue;
            };
            drawn.extend(orders.iter().copied());
            let order = orders.iter().copied().min().unwrap_or_else(|| self.next_order());
            self.mark_in_table(order);
            let placeholder = self.open_placeholder();
            if let Some(read) = self.pages.get_mut(&page) {
                read.graphics.push(Graphic::Picture {
                    order,
                    rect: *rect,
                    ext: "png",
                    bytes: png,
                    placeholder,
                    rotation: 0.0,
                    alt: Some(alt),
                });
            }
        }
        if let Some(read) = self.pages.get_mut(&first) {
            read.issues.push(Issue::new(
                first,
                IssueKind::Math,
                format!(
                    "an equation typst breaks across {} pages is drawn as a picture of \
                     its part on each, which PowerPoint can't edit",
                    parts.len()
                ),
            ));
        }
        // Its glyphs are in the pictures.
        let rest: Vec<RawRun> = self.runs.drain(from..).collect();
        self.runs
            .extend(rest.into_iter().filter(|r| !drawn.contains(&r.order)));
        self.link_areas(links);
    }

    /// Draws the lines an equation kept aside after all.
    fn replay(&mut self, shapes: Vec<(Rect, bool, Drawn)>) {
        for (_, detached, (item, pos, ts)) in shapes {
            if let FrameItem::Shape(shape, _) = item {
                self.shape(&shape, detached, pos, ts);
            }
        }
    }

    /// A picture of what an equation draws (`items`), as typst drew it
    /// within `rect`: a PNG.
    fn render_equation(&self, rect: Rect, items: Vec<Drawn>) -> Option<Vec<u8>> {
        let mut frame = Frame::soft(typst::layout::Size::zero());
        for (item, pos, ts) in items {
            let mut inner = Frame::soft(typst::layout::Size::zero());
            inner.push(pos, item);
            let mut group = GroupItem::new(inner);
            group.transform = ts;
            frame.push(Point::zero(), FrameItem::Group(group));
        }
        let item = FrameItem::Group(GroupItem::new(frame));
        let ppp = raster::resolution(rect, rect, false, self.pixel_per_pt).ok()?;
        raster::render(&item, Point::zero(), Transform::identity(), rect, ppp)
            .ok()
            .flatten()
    }

    /// The EMF or WMF picture whose preview is open, if one is.
    fn in_media(&self) -> Option<usize> {
        self.tags.iter().rev().find_map(|t| match t.kind {
            TagKind::Media(m) => Some(m),
            _ => None,
        })
    }

    /// Something an EMF or WMF picture's preview draws: left out, its
    /// rectangle the picture's.
    fn media_preview(&mut self, m: usize, item: &FrameItem, pos: Point, ts: Transform) {
        let (at, size) = match item {
            FrameItem::Group(group) => {
                let ts = ts.pre_concat(Transform::translate(pos.x, pos.y));
                (ts.pre_concat(group.transform), group.frame.size())
            }
            FrameItem::Image(_, size, _) => {
                (ts.pre_concat(Transform::translate(pos.x, pos.y)), *size)
            }
            FrameItem::Shape(shape, _) => {
                let bbox = shape.bbox(true);
                let ts = ts.pre_concat(Transform::translate(
                    pos.x + bbox.min.x,
                    pos.y + bbox.min.y,
                ));
                (ts, bbox.size())
            }
            _ => return,
        };
        let rect =
            transformed_rect(Rect::new(0.0, 0.0, size.x.to_pt(), size.y.to_pt()), at);
        self.extend_placeholders(rect);
        let found = &mut self.media[m];
        found.rect = Some(found.rect.map_or(rect, |r| r.union(rect)));
    }

    /// Adds an EMF or WMF picture to its page, where its preview was.
    fn media_picture(&mut self, m: usize) {
        let found = &mut self.media[m];
        let page = found.page;
        let picture = found.rect.map(|rect| Graphic::Picture {
            order: found.order,
            rect,
            ext: found.ext,
            bytes: std::mem::take(&mut found.bytes),
            placeholder: found.placeholder.take(),
            rotation: 0.0,
            alt: None,
        });
        match (picture, self.pages.get_mut(&page)) {
            (Some(picture), Some(read)) => read.graphics.push(picture),
            (None, Some(read)) => read.issues.push(Issue::new(
                page,
                IssueKind::Media,
                "an EMF or WMF picture's label is on an element that draws nothing; the deck has no picture for it",
            )),
            _ => {}
        }
    }

    /// The innermost open table's part on this page, and the cell open in
    /// it, if any. A table that broke onto this page gets a part for it.
    fn table_context(&mut self) -> Option<(usize, Option<usize>)> {
        let (i, (t, cell)) =
            self.tags
                .iter()
                .enumerate()
                .rev()
                .find_map(|(i, tag)| match tag.kind {
                    TagKind::Table(t) => Some((i, (t, None))),
                    TagKind::Cell(t, c) => Some((i, (t, Some(c)))),
                    _ => None,
                })?;
        if cell.is_some() || self.tables[t].page == self.page {
            return Some((t, cell));
        }
        let part = self.tables.len();
        let found = &self.tables[t];
        self.tables.push(FoundTable {
            location: found.location,
            page: self.page,
            order: self.order + 1,
            frames: None,
            cells: vec![],
            placeholder: found.placeholder,
            why_not: found.why_not,
            gutters: found.gutters.clone(),
        });
        self.tags[i].kind = TagKind::Table(part);
        Some((part, None))
    }

    /// Notes a graphic drawn in a table: a fill or stroke of the table's
    /// own, or something a cell holds.
    fn mark_in_table(&mut self, order: usize) {
        if let Some((t, cell)) = self.table_context() {
            self.in_table.insert(order, (t, cell));
        }
    }

    /// The chart whose preview is open, if one is.
    fn in_chart(&self) -> Option<usize> {
        self.tags.iter().rev().find_map(|t| match t.kind {
            TagKind::Chart(c) => Some(c),
            _ => None,
        })
    }

    /// Whether a `place` drawing template art is open.
    fn in_art(&self) -> bool {
        self.tags.iter().any(|t| t.kind == TagKind::Art)
    }

    /// The name of the innermost open placeholder.
    fn open_placeholder(&self) -> Option<String> {
        self.tags.iter().rev().find_map(|t| match t.kind {
            TagKind::Placeholder(i) => Some(self.placeholders[i].name.clone()),
            _ => None,
        })
    }

    /// Grows the open placeholders' regions by a drawn rectangle.
    fn extend_placeholders(&mut self, rect: Rect) {
        for tag in &self.tags {
            if let TagKind::Placeholder(i) = tag.kind {
                let found = &mut self.placeholders[i];
                found.rect = Some(found.rect.map_or(rect, |r| r.union(rect)));
            }
        }
    }

    /// Reports content that a clip in typst cuts but `PowerPoint` won't.
    /// Whether a group drawn at `ts`, which turns it, can be laid out
    /// upright and turned in the deck as a whole: what turns it is a turn
    /// (no skew, reflection or uneven scale), nothing in it is read in place
    /// (see [`unturnable`]), and it isn't in something the deck has as a
    /// whole that it can't turn (a table, a placeholder, an equation, a
    /// direct text box, a chart's or a picture's preview). The angle, and the
    /// scale, when it can; why not, when it can't.
    fn turnable(
        &self,
        group: &GroupItem,
        ts: Transform,
    ) -> Result<(Angle, f64), &'static str> {
        if let Some(why) = self.unturned {
            return Err(why);
        }
        let Some(turn) = similarity(ts) else {
            return Err("it is skewed, reflected or scaled unevenly");
        };
        let inside = self.tags.iter().find_map(|t| match t.kind {
            TagKind::Table(_) | TagKind::Cell(..) => Some("it is in a table"),
            TagKind::Placeholder(_) => Some("it is in a placeholder"),
            TagKind::TextBox(_) => Some("it is in a text box"),
            TagKind::Equation => Some("it is in an equation"),
            TagKind::Chart(_) | TagKind::Media(_) | TagKind::Art => {
                Some("it is in a preview")
            }
            _ => None,
        });
        if let Some(why) = inside {
            return Err(why);
        }
        if let Some(why) = unturnable(group.frame.items().as_slice()) {
            return Err(why);
        }
        // Cut by a clip around it, it stays a picture cut as typst cuts it.
        if self.clipped(drawn_bounds(&group.frame, ts)) {
            return Err("it is in a clipped frame");
        }
        Ok(turn)
    }

    /// Why content drawn rotated or skewed isn't laid out upright and
    /// turned in the deck (see [`Self::turnable`]).
    fn why_unturned(&self) -> &'static str {
        self.unturned.unwrap_or("it is skewed, reflected or scaled unevenly")
    }

    /// Where something laid out at `rect` goes, and how far it turns: in a
    /// turned group, see [`Turn::place`].
    fn turned(&self, rect: Rect) -> (Rect, f64) {
        match self.turn {
            Some(turn) => (turn.place(rect), turn.degrees()),
            None => (rect, 0.0),
        }
    }

    /// The clip of the group being walked, where the walk lays things out
    /// (none for one outside a turned group being walked).
    fn clip(&self) -> Option<Rect> {
        self.clips
            .last()
            .filter(|(_, turn)| *turn == self.turn)
            .map(|&(clip, _)| clip)
    }

    /// Whether the clip of the group being walked cuts `rect`, laid out
    /// where the walk lays things out. A clip open outside the turned
    /// groups being walked is where the page (or an outer turned group)
    /// has it: `rect` is turned there first.
    fn clipped(&self, rect: Rect) -> bool {
        let Some(&(clip, at)) = self.clips.last() else {
            return false;
        };
        let rect = if at == self.turn {
            rect
        } else {
            let from = self.turn.map_or(Transform::identity(), |t| t.0);
            let back = at.and_then(|t| t.0.invert()).unwrap_or(Transform::identity());
            transformed_rect(rect, back.pre_concat(from))
        };
        !clip.contains(rect, 0.5)
    }

    /// Whether a clip opened in the turned group being walked cuts `rect`:
    /// what it cuts is drawn as a picture cut to it upright and turned with
    /// the group, as typst cuts it, not drawn whole.
    fn cut_in_turn(&self, rect: Rect) -> bool {
        self.turn.is_some() && self.clip().is_some_and(|clip| !clip.contains(rect, 0.5))
    }

    fn check_clip(&mut self, rect: Rect, what: &str) {
        if self.clipped(rect) {
            self.issue(
                IssueKind::Clip,
                format!(
                    "{what} reaches outside a clipped frame; the deck shows all of it"
                ),
            );
        }
    }

    fn text(&mut self, text: &TextItem, pos: Point, ts: Transform) {
        let order = self.next_order();
        let at = pos.transform(ts);
        let scale = uniform_scale(ts);
        let Some(&scope) = self.scope_stack.last() else {
            return;
        };
        if scale.is_none()
            && self.once(IssueKind::Transform, Location::new(scope as u128))
        {
            self.issue(
                IssueKind::Transform,
                format!(
                    "text {:?} is drawn rotated or skewed and can't be turned in the deck ({}); it is \
                     exported unrotated at its origin",
                    clip_text(&text.text),
                    self.why_unturned()
                ),
            );
        }
        let scale = scale.unwrap_or(1.0);

        let mut marks = Marks::default();
        for tag in &self.tags {
            match tag.kind {
                TagKind::Underline => marks.underline = Some(tag.location),
                TagKind::Strike => marks.strike = Some(tag.location),
                TagKind::Overline => marks.overline = Some(tag.location),
                TagKind::Sub => marks.script = Some(Script::Sub),
                TagKind::Super => marks.script = Some(Script::Super),
                TagKind::Link => marks.link = Some((tag.link.clone(), tag.location)),
                TagKind::Equation => marks.math = true,
                _ => {}
            }
        }
        if let Some((None, location)) = marks.link
            && self.once(IssueKind::Link, location)
        {
            self.issue(
                IssueKind::Link,
                format!(
                    "{:?} links to a place in the document no page shows; the deck keeps the text without the link",
                    clip_text(&text.text)
                ),
            );
        }
        if let Some((Some(Link::Page(page)), location)) = marks.link
            && self.exported.as_ref().is_some_and(|ranges| !exports(ranges, page))
            && self.once(IssueKind::Link, location)
        {
            self.issue(
                IssueKind::Link,
                format!(
                    "{:?} links to page {page}, which isn't exported; the deck keeps the text without the link",
                    clip_text(&text.text)
                ),
            );
        }
        if text.stroke.is_some() {
            self.issue(
                IssueKind::TextStroke,
                format!(
                    "{:?} has a text stroke, which the deck model can't carry",
                    clip_text(&text.text)
                ),
            );
        }

        let placeholder = self.tags.iter().rev().find_map(|t| match t.kind {
            TagKind::Placeholder(i) => Some(i),
            _ => None,
        });
        let cell = match self.table_context() {
            Some((t, Some(c))) => Some((t, c)),
            Some((t, None)) => {
                self.tables[t]
                    .why_not
                    .get_or_insert("it draws text outside its cells");
                None
            }
            None => None,
        };
        if let Some((t, c)) = cell {
            let found = &mut self.tables[t].cells[c];
            found.text_size.get_or_insert(text.size.to_pt());
        }
        let in_cell = cell;
        let depth = self
            .tags
            .iter()
            .filter(|t| matches!(t.kind, TagKind::List(_)))
            .count();
        let list = self.tags.iter().rev().find_map(|t| t.list);
        let list_root = self.tags.iter().find_map(|t| t.list);
        let text_box = self.tags.iter().rev().find_map(|t| match t.kind {
            TagKind::TextBox(i) => Some(i),
            _ => None,
        });

        let size = text.size.to_pt() * scale;
        // Once a page each: a size PowerPoint doesn't have, and characters
        // XML can't hold, which the writer leaves out.
        let page = Location::new(self.page as u128);
        let hundredths = (size * 100.0).round();
        if !(100.0..=400_000.0).contains(&hundredths)
            && self.once(IssueKind::FontSize, page)
        {
            self.issue(
                IssueKind::FontSize,
                format!(
                    "{:?} is {size:.2} pt; PowerPoint's text is 1 to 4000 pt, so the deck sets \
                     it at {:.0} pt",
                    clip_text(&text.text),
                    size.clamp(1.0, 4000.0)
                ),
            );
        }
        if !text.text.chars().all(is_xml_char) && self.once(IssueKind::Character, page) {
            self.issue(
                IssueKind::Character,
                format!(
                    "{:?} has control characters XML can't hold; the deck leaves them out",
                    clip_text(&text.text)
                ),
            );
        }
        let font = &text.font;
        let weight = style::font_weight(font);
        // The face as PowerPoint names it, or, for a face nothing names
        // exactly, typst's family and the weight's bold.
        let (family, bold, italic, exact) = match style::face_name(font) {
            Some((family, bold, italic)) => (family, bold, italic, true),
            None => (
                font.font().info().family.clone(),
                weight >= 600,
                style::is_italic(font),
                matches!(weight, 400 | 700) && style::is_normal_width(font),
            ),
        };
        let (color, alpha, color_issue) = match style::paint_color(&text.fill) {
            PaintColor::Solid(rgb, alpha) => (Some(rgb), alpha, None),
            PaintColor::Gradient(rgb) => (
                Some(rgb),
                255,
                Some("has a gradient fill; the deck uses its first colour"),
            ),
            PaintColor::Other => {
                (None, 255, Some("has a tiling fill; the deck uses the default colour"))
            }
        };
        if let Some(why) = color_issue {
            self.issue(IssueKind::Fill, format!("{:?} {why}", clip_text(&text.text)));
        }
        let (ascent, descent) = style::line_metrics(font);
        let widths = style::glyph_widths(text);
        let width = widths.total * scale;
        let y = at.y.to_pt();
        let run = Run {
            text: text.text.to_string(),
            x: at.x.to_pt(),
            y,
            width,
            natural: widths.natural * scale,
            lead_ws: widths.leading_whitespace * scale,
            trail_ws: widths.trailing_whitespace * scale,
            spaces: widths.spaces.iter().map(|s| s * scale).collect(),
            trail_spaces: widths.trailing_spaces,
            space: style::space_advance(font) * size,
            hang: widths.hang * scale,
            style: RunStyle {
                family,
                size,
                bold,
                italic,
                color,
                alpha,
                underline: marks.underline.is_some(),
                strike: marks.strike.is_some(),
                script: marks.script,
                link: marks.link.and_then(|(link, _)| link),
            },
            weight,
            ascent,
            descent,
            tracking: widths.tracking * scale,
            scale,
            face: font
                .font()
                .post_script_name()
                .unwrap_or_else(|| font.font().info().family.clone()),
            exact,
            math: marks.math,
            omml: None,
            picture: None,
        };
        let line_box =
            Rect::new(run.x, y - ascent * size, width, (ascent + descent) * size);
        if let Some((t, c)) = in_cell {
            let found = &mut self.tables[t].cells[c];
            found.text_right = found.text_right.max(run.x + run.width - run.trail_ws);
            found.text_bottom = found.text_bottom.max(y + descent * size);
        }
        self.extend_placeholders(line_box);
        self.check_clip(line_box, &format!("text {:?}", clip_text(&text.text)));
        // The frames around it hold text up to here.
        let right = run.x + run.width - run.trail_ws;
        for &s in &self.scope_stack {
            let scope = &mut self.scopes[s];
            if scope.rect.is_some() {
                scope.text_right = scope.text_right.max(right);
            }
        }
        self.last_text = Some(LastText {
            y,
            size,
            color: color.map(|rgb| (rgb, alpha)),
            script: marks.script.is_some(),
            deco: style::deco_metrics(font, size),
        });
        if let Some(location) = marks.overline
            && self.once(IssueKind::Decoration, location)
        {
            self.issue(
                IssueKind::Decoration,
                format!(
                    "{:?} is overlined; the deck draws the overline as a separate line",
                    clip_text(&text.text)
                ),
            );
        }
        self.runs.push(RawRun {
            order,
            scope,
            page: self.page,
            placeholder,
            depth,
            list,
            list_root,
            text_box,
            cell,
            underline: marks.underline,
            strike: marks.strike,
            turn: self.turn,
            y,
            run,
        });
    }

    fn shape(&mut self, shape: &Shape, detached: bool, pos: Point, ts: Transform) {
        let order = self.next_order();
        self.mark_in_table(order);
        // typst draws a text decoration as a detached shape next to its text.
        if detached
            && self.tags.iter().any(|t| t.kind.decorates())
            && self.travels_on_run(shape, pos, ts)
        {
            return;
        }

        let bbox = shape.bbox(true);
        let bbox = transformed_rect(
            Rect::new(
                bbox.min.x.to_pt() + pos.x.to_pt(),
                bbox.min.y.to_pt() + pos.y.to_pt(),
                (bbox.max.x - bbox.min.x).to_pt(),
                (bbox.max.y - bbox.min.y).to_pt(),
            ),
            ts,
        );
        self.extend_placeholders(bbox);

        let scale = uniform_scale(ts);
        let fill = match shape.fill.as_ref().map(style::paint_color) {
            None => Ok(None),
            Some(PaintColor::Solid(rgb, alpha)) => Ok(Some((rgb, alpha))),
            Some(PaintColor::Gradient(_)) => Err("a gradient fill"),
            Some(PaintColor::Other) => Err("a tiling fill"),
        };
        let stroke = match &shape.stroke {
            None => Ok(None),
            Some(stroke) => match style::paint_color(&stroke.paint) {
                PaintColor::Solid(rgb, alpha) => {
                    if stroke.dash.as_ref().is_some_and(|d| d.phase.to_pt().abs() > 1e-6)
                    {
                        self.issue(
                            IssueKind::Stroke,
                            "a dashed stroke's dash phase is dropped: its dashes start where the line does",
                        );
                    }
                    Ok(Some(Outline {
                        width: stroke.thickness.to_pt() * scale.unwrap_or(1.0),
                        color: rgb,
                        alpha,
                        dash: style::line_dash(stroke),
                    }))
                }
                PaintColor::Gradient(_) => Err("a gradient stroke"),
                PaintColor::Other => Err("a tiling stroke"),
            },
        };

        // What the deck model can draw itself: axis-aligned rectangles,
        // rounded rectangles, ellipses and horizontal, vertical or
        // down-sloping lines, in solid colours, see-through or not.
        let native = match (scale, &fill, &stroke) {
            (Some(scale), Ok(fill), Ok(stroke)) => {
                let origin = pos.transform(ts);
                match &shape.geometry {
                    Geometry::Rect(size) => {
                        let rect = Rect::new(
                            origin.x.to_pt(),
                            origin.y.to_pt(),
                            size.x.to_pt() * scale,
                            size.y.to_pt() * scale,
                        )
                        .normalized();
                        Some((rect, ShapeKind::Rect, *fill, stroke.clone(), None, false))
                    }
                    Geometry::Line(end) => {
                        // Lengths a line drawn at a right angle (180°, say)
                        // is off by in floating point are none.
                        let length = |l: typst::layout::Abs| {
                            let l = l.to_pt() * scale;
                            if l.abs() < 1e-6 { 0.0 } else { l }
                        };
                        let (dx, dy) = (length(end.x), length(end.y));
                        // OOXML draws a line from the top-left to the
                        // bottom-right of its box, or, flipped both ways,
                        // back; a rising line needs a flip one way, which
                        // the model doesn't have. Which way it runs is
                        // where its dashes start.
                        (dx * dy >= 0.0).then(|| {
                            let rect =
                                Rect::new(origin.x.to_pt(), origin.y.to_pt(), dx, dy)
                                    .normalized();
                            let reversed = dx < 0.0 || dy < 0.0;
                            (rect, ShapeKind::Line, None, stroke.clone(), None, reversed)
                        })
                    }
                    Geometry::Curve(curve) => style::ellipse_size(curve)
                        .map(|(x, y, w, h)| (x, y, w, h, ShapeKind::Ellipse, None))
                        .or_else(|| {
                            style::round_rect_size(curve).map(|(x, y, w, h, r)| {
                                (x, y, w, h, ShapeKind::RoundRect, Some(r * scale))
                            })
                        })
                        .map(|(x, y, w, h, kind, radius)| {
                            let rect = Rect::new(
                                origin.x.to_pt() + x * scale,
                                origin.y.to_pt() + y * scale,
                                w * scale,
                                h * scale,
                            );
                            (rect, kind, *fill, stroke.clone(), radius, false)
                        }),
                }
            }
            _ => None,
        };
        let page = self.page;
        if let Some((rect, kind, fill, stroke, corner_radius, reversed)) = native {
            if fill.is_none() && stroke.is_none() {
                return;
            }
            if self.cut_in_turn(bbox) {
                let item =
                    FrameItem::Shape(shape.clone(), typst::syntax::Span::detached());
                self.rasterize(
                    order,
                    &item,
                    pos,
                    ts,
                    bbox,
                    "a turned shape that a clipped frame cuts",
                );
                return;
            }
            // A picture holds only what the clip shows; a native shape all.
            self.check_clip(bbox, "a shape");
            let placeholder = self.open_placeholder();
            let (rect, rotation) = self.turned(rect);
            let Some(read) = self.pages.get_mut(&page) else {
                return;
            };
            // typst draws a rounded rectangle's fill and its stroke as two
            // shapes, one right after the other: the deck draws one.
            let close = |a: f64, b: f64| (a - b).abs() < 0.01;
            if let (None, Some(_)) = (fill, &stroke)
                && let Some(Graphic::Shape {
                    order: before,
                    rect: filled,
                    kind: filled_kind,
                    fill: Some(_),
                    stroke: unstroked @ None,
                    corner_radius: filled_radius,
                    rotation: filled_rotation,
                    ..
                }) = read.graphics.last_mut()
                && *before + 1 == order
                && *filled_kind == kind
                && close(*filled_rotation, rotation)
                && close(filled.x, rect.x)
                && close(filled.y, rect.y)
                && close(filled.w, rect.w)
                && close(filled.h, rect.h)
                && close(filled_radius.unwrap_or(0.0), corner_radius.unwrap_or(0.0))
            {
                *unstroked = stroke;
                return;
            }
            read.graphics.push(Graphic::Shape {
                order,
                rect,
                kind,
                fill,
                stroke,
                corner_radius,
                reversed,
                placeholder,
                rotation,
            });
            return;
        }

        // Everything else is drawn by typst-render into a picture.
        let why = match (&shape.geometry, scale, fill, stroke) {
            (_, None, ..) => {
                format!(
                    "is drawn rotated or skewed and can't be turned in the deck ({})",
                    self.why_unturned()
                )
            }
            (_, _, Err(why), _) | (_, _, _, Err(why)) => format!("has {why}"),
            (Geometry::Line(_), ..) => "is a rising line".to_string(),
            (Geometry::Curve(_), ..) => "is a curve".to_string(),
            (Geometry::Rect(_), ..) => "can't be drawn natively".to_string(),
        };
        let item = FrameItem::Shape(shape.clone(), typst::syntax::Span::detached());
        self.rasterize(order, &item, pos, ts, bbox, &format!("a shape that {why}"));
    }

    /// Whether a decoration's shape travels on its run: an underline or
    /// strike line in the text's colour, at the font's thickness and place,
    /// is the run's `u` or `strike`. Everything else is drawn as a shape of
    /// its own (the deck model has no run highlight or overline), and an
    /// underline or strike drawn in a stroke of its own takes the flag off
    /// its runs. Which open decoration a line is goes by where typst draws
    /// each for the text before it, so nested decorations don't mix up.
    fn travels_on_run(&mut self, shape: &Shape, pos: Point, ts: Transform) -> bool {
        let open = |tags: &[OpenTag], kind: TagKind| {
            tags.iter().rev().find(|t| t.kind == kind).map(|t| t.location)
        };
        let Geometry::Line(_) = shape.geometry else {
            // A highlight's rectangle.
            if let Some(location) = open(&self.tags, TagKind::Highlight)
                && self.once(IssueKind::Decoration, location)
            {
                self.issue(
                    IssueKind::Decoration,
                    "highlighted text: the deck draws the highlight as a shape behind the text",
                );
            }
            return false;
        };
        let Some(last) = self.last_text else {
            return false;
        };
        let y = pos.transform(ts).y.to_pt();
        let lines = [
            (TagKind::Underline, last.deco.underline),
            (TagKind::Strike, last.deco.strike),
            (TagKind::Overline, last.deco.overline),
        ];
        let Some((kind, location, (offset, thickness))) = lines
            .into_iter()
            .filter_map(|(kind, metrics)| {
                open(&self.tags, kind).map(|l| (kind, l, metrics))
            })
            .min_by(|a, b| {
                let distance = |m: (f64, f64)| (last.y + m.0 - y).abs();
                distance(a.2).total_cmp(&distance(b.2))
            })
        else {
            return false;
        };
        // An overline is a line of its own (reported with its text).
        if kind == TagKind::Overline {
            return false;
        }
        let scale = uniform_scale(ts).unwrap_or(1.0);
        let Some(stroke) = &shape.stroke else {
            return false;
        };
        let colour = match style::paint_color(&stroke.paint) {
            PaintColor::Solid(rgb, alpha) => Some((rgb, alpha)),
            _ => None,
        };
        let drawn = stroke.thickness.to_pt() * scale;
        let own_colour = colour.is_some() && colour == last.color;
        let own_thickness = (drawn - thickness).abs() <= 0.05_f64.max(0.1 * thickness);
        // A sub- or superscript's decoration stays at the line's place.
        let own_place =
            last.script || (y - last.y - offset).abs() <= 0.3_f64.max(0.05 * last.size);
        if own_colour && own_thickness && own_place && stroke.dash.is_none() {
            return true;
        }
        self.drawn.insert(location.hash());
        if self.once(IssueKind::Decoration, location) {
            let what = if kind == TagKind::Underline {
                "an underline"
            } else {
                "a strikethrough"
            };
            let mut how = vec![];
            if !own_colour {
                how.push(colour.map_or(
                    "in a paint that isn't one colour".into(),
                    |(c, a)| {
                        format!("in #{:02x}{:02x}{:02x}{}", c.r, c.g, c.b, alpha_hex(a))
                    },
                ));
            }
            if !own_thickness {
                how.push(format!("{drawn:.1} pt thick"));
            }
            if !own_place {
                how.push(format!("{:+.1} pt from the font's place", y - last.y - offset));
            }
            if stroke.dash.is_some() {
                how.push("dashed".into());
            }
            self.issue(
                IssueKind::Decoration,
                format!(
                    "{what} drawn {}: the deck draws it as a line of its own, not on the run",
                    how.join(", ")
                ),
            );
        }
        false
    }

    fn image(
        &mut self,
        image: &Image,
        size: typst::layout::Size,
        pos: Point,
        ts: Transform,
    ) {
        let order = self.next_order();
        self.mark_in_table(order);
        let origin = pos.transform(ts);
        let rect = transformed_rect(
            Rect::new(pos.x.to_pt(), pos.y.to_pt(), size.x.to_pt(), size.y.to_pt()),
            ts,
        );
        self.extend_placeholders(rect);
        let embeddable = match image.kind() {
            ImageKind::Raster(raster) => match raster.format() {
                typst::visualize::RasterFormat::Exchange(format) => match format {
                    typst::visualize::ExchangeFormat::Png => {
                        Some(("png", raster.data().to_vec()))
                    }
                    typst::visualize::ExchangeFormat::Jpg => {
                        Some(("jpg", raster.data().to_vec()))
                    }
                    typst::visualize::ExchangeFormat::Gif => {
                        Some(("gif", raster.data().to_vec()))
                    }
                    typst::visualize::ExchangeFormat::Webp => None,
                },
                typst::visualize::RasterFormat::Pixel(_) => None,
            },
            _ => None,
        };
        let page = self.page;
        let cut = self.cut_in_turn(rect);
        match (uniform_scale(ts), embeddable) {
            (Some(scale), Some((ext, bytes))) if !cut => {
                // The file's own picture shows all of it, past any clip.
                self.check_clip(rect, "an image");
                let rect = Rect::new(
                    origin.x.to_pt(),
                    origin.y.to_pt(),
                    size.x.to_pt() * scale,
                    size.y.to_pt() * scale,
                );
                let placeholder = self.open_placeholder();
                let (rect, rotation) = self.turned(rect);
                if let Some(read) = self.pages.get_mut(&page) {
                    read.graphics.push(Graphic::Picture {
                        order,
                        rect,
                        ext,
                        bytes,
                        placeholder,
                        rotation,
                        alt: None,
                    });
                }
            }
            (scale, _) => {
                let what = match (scale, image.kind()) {
                    (Some(_), _) if cut => {
                        "a turned image that a clipped frame cuts".into()
                    }
                    (None, _) => format!(
                        "an image drawn rotated or skewed that can't be turned in the deck ({})",
                        self.why_unturned()
                    ),
                    (_, ImageKind::Svg(_)) => "an SVG image".into(),
                    (_, ImageKind::Pdf(_)) => "a PDF image".into(),
                    _ => "an image in a format PowerPoint doesn't read".into(),
                };
                let item = FrameItem::Image(
                    image.clone(),
                    size,
                    typst::syntax::Span::detached(),
                );
                self.rasterize(order, &item, pos, ts, rect, &what);
            }
        }
    }

    /// Draws one frame item with typst-render and adds the PNG as a picture.
    /// The picture holds the part of `bbox` the slide shows: inside the page
    /// and the clip of the group being walked.
    fn rasterize(
        &mut self,
        order: usize,
        item: &FrameItem,
        pos: Point,
        ts: Transform,
        bbox: Rect,
        what: &str,
    ) {
        let page = self.page;
        let Some(slide) = self
            .pages
            .get(&page)
            .map(|read| Rect::new(0.0, 0.0, read.width, read.height))
        else {
            return;
        };
        // Laid out upright in a turned group, it is not where the slide is:
        // all of it is drawn, turned in the deck.
        let slide = if self.turn.is_some() { bbox.normalized() } else { slide };
        // None of it shows: nothing to draw.
        let Some(visible) = raster::visible(bbox, slide, self.clip()) else {
            return;
        };
        let drawn = raster::resolution(
            bbox,
            visible,
            raster::draws_whole(item),
            self.pixel_per_pt,
        )
        .and_then(|ppp| {
            raster::render(item, pos, ts, visible, ppp)
                .map(|png| png.map(|png| (png, ppp)))
        });
        let (bbox, rotation) = self.turned(visible);
        match drawn {
            Ok(Some((png, ppp))) => {
                let dpi = if ppp < self.pixel_per_pt {
                    format!(" at {:.0} dpi", ppp * 72.0)
                } else {
                    String::new()
                };
                self.issue(
                    IssueKind::Rasterized,
                    format!(
                        "{what}: drawn as a {:.0}×{:.0} pt picture at ({:.0}, {:.0}){dpi}, which PowerPoint can't edit",
                        bbox.w, bbox.h, bbox.x, bbox.y
                    ),
                );
                let placeholder = self.open_placeholder();
                if let Some(read) = self.pages.get_mut(&page) {
                    read.graphics.push(Graphic::Picture {
                        order,
                        rect: bbox,
                        ext: "png",
                        bytes: png,
                        placeholder,
                        rotation,
                        alt: None,
                    });
                }
            }
            // Nothing visible (an empty bounding box).
            Ok(None) => {}
            Err(err) => self
                .issue(IssueKind::Dropped, format!("{what} could not be drawn: {err}")),
        }
    }

    fn finish(mut self) -> Vec<PageRead> {
        // A run in a face the deck can't name exactly (a variable font's
        // instance, a face outside the regular, bold and italic scheme) is
        // laid out by PowerPoint with the face the deck names: take its
        // metrics from a run drawn in that face, where there is one.
        let mut canonical: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        for raw in &self.runs {
            if raw.run.exact {
                canonical
                    .entry(raw.run.style.family.clone())
                    .or_insert((raw.run.ascent, raw.run.descent));
            }
        }
        for raw in &mut self.runs {
            if !raw.run.exact
                && let Some(&(ascent, descent)) = canonical.get(&raw.run.style.family)
            {
                raw.run.ascent = ascent;
                raw.run.descent = descent;
            }
            // An underline or strike typst drew in a stroke of its own is a
            // line of its own, not the run's.
            let drawn =
                |l: Option<Location>| l.is_some_and(|l| self.drawn.contains(&l.hash()));
            if drawn(raw.underline) {
                raw.run.style.underline = false;
            }
            if drawn(raw.strike) {
                raw.run.style.strike = false;
            }
        }

        // Tables: each part whose cells hold text, and pictures and shapes
        // apart from it, becomes a PowerPoint table, read off its cells and
        // the strokes typst drew; the fills and strokes it drew go, the
        // pictures and shapes stay over it. Others stay as typst drew them.
        let mut tables: BTreeMap<usize, (usize, Vec<Rect>)> = BTreeMap::new();
        for t in 0..self.tables.len() {
            if let Some((index, contents)) = self.table(t) {
                tables.insert(t, (index, contents));
            }
        }

        // Paragraphs: scopes that hold text, in the order they opened (so a
        // parent comes before the marker box inside it).
        let mut by_scope: BTreeMap<usize, Vec<RawRun>> = BTreeMap::new();
        for run in self.runs.drain(..) {
            by_scope.entry(run.scope).or_default().push(run);
        }

        // Parent: the nearest enclosing scope that holds text itself.
        let parent_of = |scope: usize| {
            let mut s = self.scopes[scope].parent;
            while let Some(p) = s {
                if by_scope.contains_key(&p) {
                    return Some(p);
                }
                s = self.scopes[p].parent;
            }
            None
        };

        struct Draft {
            scope: usize,
            page: usize,
            cell: Option<(usize, usize)>,
            placeholder: Option<usize>,
            depth: usize,
            list: Option<usize>,
            list_root: Option<usize>,
            text_box: Option<usize>,
            turn: Option<Turn>,
            order: usize,
            lines: Vec<Line>,
            text: String,
        }
        let mut drafts: Vec<Draft> = vec![];
        let mut ids: BTreeMap<usize, usize> = BTreeMap::new();
        for (&scope, runs) in &by_scope {
            ids.insert(scope, drafts.len());
            let first = &runs[0];
            let lines = group_lines(runs);
            let text: String = lines
                .iter()
                .map(|l| l.runs.iter().map(|r| r.text.as_str()).collect::<String>())
                .collect::<Vec<_>>()
                .join(" ");
            drafts.push(Draft {
                scope,
                page: first.page,
                cell: first.cell,
                placeholder: first.placeholder,
                depth: runs.iter().map(|r| r.depth).max().unwrap_or(0),
                list: first.list,
                list_root: first.list_root,
                text_box: first.text_box,
                turn: first.turn,
                order: runs.iter().map(|r| r.order).max().unwrap_or(0),
                lines,
                text,
            });
        }

        // Nesting and markers. A marker is a built-in list layout's label,
        // which belongs to the paragraph after it on the same page and
        // placeholder, or a paragraph nested in another whose text is a lone
        // symbol at the start of the other's first line (the bullet in its
        // box). A lone symbol elsewhere is an inline box in the text.
        //
        // An item with no text of its own (one that only holds a nested
        // list, say) has a label and no paragraph: another label, or a
        // paragraph outside its list, follows it. Its label is dropped, as
        // a paragraph of its own would be a stray bullet.
        let mut parents: Vec<Option<usize>> =
            drafts.iter().map(|d| parent_of(d.scope).map(|p| ids[&p])).collect();
        let is_label = |d: &Draft| self.scopes[d.scope].kind == ScopeKind::Label;
        let mut is_marker = vec![false; drafts.len()];
        for i in 0..drafts.len() {
            if is_label(&drafts[i]) {
                let same_place = |j: usize| {
                    drafts[j].page == drafts[i].page
                        && drafts[j].placeholder == drafts[i].placeholder
                };
                let next =
                    (i + 1 < drafts.len()).then_some(i + 1).filter(|&j| same_place(j));
                let after = (i + 1..drafts.len())
                    .find(|&j| !is_label(&drafts[j]))
                    .filter(|&j| same_place(j));
                let empty = next.is_some_and(|j| is_label(&drafts[j]))
                    || after.is_some_and(|j| drafts[j].list != drafts[i].list);
                if empty {
                    is_marker[i] = true;
                    parents[i] = None;
                } else {
                    parents[i] = after;
                }
            }
        }
        let mut marker_of: Vec<Option<usize>> = vec![None; drafts.len()];
        for (i, parent) in parents.iter().enumerate() {
            let Some(parent) = *parent else {
                continue;
            };
            let text = drafts[i].text.trim();
            let symbol = (1..=2).contains(&text.chars().count())
                && !text.chars().any(char::is_alphanumeric)
                && drafts[i].turn == drafts[parent].turn
                && starts_first_line(&drafts[i].lines, &drafts[parent].lines);
            if (is_label(&drafts[i]) || symbol) && marker_of[parent].is_none() {
                marker_of[parent] = Some(i);
                is_marker[i] = true;
            }
        }
        // The same for a marker typst drew as a lone symbol of its own: one
        // in a list that marks no paragraph, with a deeper list's item next,
        // is an item's that holds only that list.
        for i in 0..drafts.len() {
            let text = drafts[i].text.trim();
            let lone = (1..=2).contains(&text.chars().count())
                && !text.chars().any(char::is_alphanumeric);
            let deeper_next = drafts.get(i + 1).is_some_and(|next| {
                next.page == drafts[i].page
                    && next.placeholder == drafts[i].placeholder
                    && next.depth > drafts[i].depth
            });
            if lone
                && !is_marker[i]
                && drafts[i].list.is_some()
                && parents[i].is_none()
                && !marker_of.contains(&Some(i))
                && deeper_next
            {
                is_marker[i] = true;
            }
        }

        // An enum typst numbers with a function: one scheme from all of its
        // labels.
        let mut labels: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (i, draft) in drafts.iter().enumerate() {
            if is_marker[i]
                && is_label(draft)
                && let Some(list) = draft.list
            {
                labels.entry(list).or_default().push(draft.text.trim().to_string());
            }
        }
        for (list, texts) in labels {
            if let Some(numbering @ ListNumbering::Labels) =
                &mut self.lists[list].numbering
            {
                let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
                *numbering = ListNumbering::Scheme(number::guess(&texts));
            }
        }

        // The column of text set straight on each page: typst set it inside
        // the page's margins, which the frames don't keep.
        let mut columns: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for draft in &drafts {
            if !self.on_page(draft.scope) {
                continue;
            }
            for line in &draft.lines {
                if let Some((left, right)) = line_extent(line) {
                    let column = columns.entry(draft.page).or_insert((left, right));
                    *column = (column.0.min(left), column.1.max(right));
                }
            }
        }

        // Direct text boxes: each page's, in order, by their index here.
        let mut box_index: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, (page, found)) in self.text_boxes.drain(..).enumerate() {
            if let Some(read) = self.pages.get_mut(&page) {
                box_index.insert(i, read.text_boxes.len());
                read.text_boxes.push(found);
            }
        }

        for (i, draft) in drafts.iter().enumerate() {
            if is_marker[i] {
                continue;
            }
            let scope = &self.scopes[draft.scope];
            let marker = marker_of[i].and_then(|m| {
                let mdraft = &drafts[m];
                let run = mdraft
                    .lines
                    .first()?
                    .runs
                    .iter()
                    .find(|r| !r.text.trim().is_empty())?;
                let lead = run.lead_ws;
                Some(Marker {
                    text: mdraft.text.trim().to_string(),
                    x: run.x + lead,
                    width: run.width - lead - run.trail_ws,
                    style: run.style.clone(),
                    y: mdraft.lines[0].y,
                    label: is_label(mdraft),
                })
            });
            let container_scope = self.container_of(draft.scope);
            let page_height = self.pages.get(&draft.page).map_or(0.0, |p| p.height);
            let column = columns
                .get(&draft.page)
                .map(|&(left, right)| Rect::new(left, 0.0, right - left, page_height));
            // A table cell's text sits in the cell, inside its inset.
            let table_cell = draft.cell.and_then(|(t, c)| {
                tables.get(&t).map(|(index, contents)| (*index, c, contents[c]))
            });
            let container = if let Some((.., contents)) = table_cell {
                Some(contents)
            } else if self.on_page(draft.scope) {
                column
            } else {
                container_scope.and_then(|s| self.scopes[s].rect)
            };
            let right = draft
                .lines
                .iter()
                .filter_map(|l| l.runs.last().map(|r| r.x + r.width - r.trail_ws))
                .fold(f64::NEG_INFINITY, f64::max);
            let room_right = match table_cell {
                Some((.., contents)) => contents.right(),
                None => self.room_right(container_scope, right, column.map(Rect::right)),
            };
            let list = draft.list.map(|l| {
                let found = &self.lists[l];
                ListRef {
                    location: found.location,
                    numbering: found.numbering.as_ref().map(|n| match n {
                        ListNumbering::Scheme(scheme) => scheme.clone(),
                        ListNumbering::Labels => Err("its labels can't be read".into()),
                    }),
                }
            });
            let para = Para {
                order: draft.order,
                depth: draft.depth,
                list,
                list_root: draft.list_root.map(|l| self.lists[l].location),
                lines: draft.lines.clone(),
                marker,
                container,
                frame: container_scope.filter(|_| !self.on_page(draft.scope)),
                room_right,
                cell: scope.kind == ScopeKind::Cell,
                justify: self.justify_of(draft.scope),
                placeholder: draft.placeholder.map(|p| self.placeholders[p].name.clone()),
                table_cell: table_cell.map(|(index, c, _)| (index, c)),
                text_box: draft.text_box.and_then(|b| box_index.get(&b).copied()),
                turn: draft.turn,
            };
            if let Some(read) = self.pages.get_mut(&draft.page) {
                read.paragraphs.push(para);
            }
        }

        for found in self.charts.drain(..) {
            if let (Some(rect), Some(read)) =
                (found.rect, self.pages.get_mut(&found.page))
            {
                let mut spec = found.spec;
                // To a thousandth of a point: typst's lengths carry noise in
                // their last digits, which would show in the plot area's
                // fractions.
                spec.width_pt = (rect.w * 1000.0).round() / 1000.0;
                spec.height_pt = (rect.h * 1000.0).round() / 1000.0;
                crate::chart::fit_plot_area(&mut spec);
                // Options that don't fit the chart (a plot area outside
                // it, say) leave it without them.
                if spec.extras.is_some()
                    && let Err(err) =
                        crate::input::chart_builder::build_chart_space(&spec)
                {
                    spec.extras = None;
                    read.issues.push(Issue::new(
                        found.page,
                        IssueKind::Chart,
                        format!(
                            "a chart is written without its exact-layout options, which don't fit it: {err}"
                        ),
                    ));
                }
                read.charts.push(ChartRead { order: found.order, rect, spec });
            }
        }

        for found in &self.placeholders {
            if let (Some(rect), Some(read)) =
                (found.rect, self.pages.get_mut(&found.page))
            {
                read.regions.push(Region {
                    name: found.name.clone(),
                    label: found.label.clone(),
                    rect,
                    autofit: found.autofit,
                    autostyle: found.autostyle,
                    paginate: found.paginate,
                    rows_per_slide: found.rows_per_slide,
                });
            }
        }

        let mut pages: Vec<PageRead> = self.pages.into_values().collect();
        for page in &mut pages {
            page.graphics.sort_by_key(Graphic::order);
        }
        pages
    }

    /// Reads table part `t` as a `PowerPoint` table into its page's
    /// `tables`, and takes the fills and strokes typst drew for it off the
    /// page. Returns its index there and each cell's text area (the cell
    /// inside its inset), or `None` when it stays as typst drew it.
    fn table(&mut self, t: usize) -> Option<(usize, Vec<Rect>)> {
        if self.tables[t].cells.is_empty() {
            return None;
        }
        let page = self.tables[t].page;
        let in_table = &self.in_table;
        let mine = |g: &Graphic, cell: bool| {
            in_table
                .get(&g.order())
                .is_some_and(|&(part, c)| part == t && c.is_some() == cell)
        };
        let graphics = &self.pages.get(&page)?.graphics;
        // What a cell draws (a picture, a shape) goes over the table where
        // typst drew it, and the cell's text is written from where typst
        // put its first line. Text in the same lines as a picture would go
        // under it, or where the picture was, in the table's cell; and text
        // both above and below one would be written one line after another,
        // on or under it. Either keeps the table as typst drew it.
        let runs = &self.runs;
        // The top and bottom of each line of text in cell `c`.
        let text_of = |c: usize| {
            runs.iter().filter(move |raw| raw.cell == Some((t, c))).map(|raw| {
                let size = raw.run.style.size;
                (raw.y - raw.run.ascent * size, raw.y + raw.run.descent * size)
            })
        };
        let in_cell: Vec<&Graphic> = graphics.iter().filter(|g| mine(g, true)).collect();
        let overlaid = !in_cell.is_empty();
        // The cells that draw something over the table, with the top and
        // bottom of what they draw.
        let mut drawing: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        let mut beside_text = false;
        for g in &in_cell {
            let Some(&(_, Some(c))) = in_table.get(&g.order()) else { continue };
            let rect = g.rect();
            beside_text |= text_of(c)
                .any(|(top, bottom)| bottom.min(rect.bottom()) - top.max(rect.y) > 0.5);
            let span = drawing.entry(c).or_insert((rect.y, rect.bottom()));
            *span = (span.0.min(rect.y), span.1.max(rect.bottom()));
        }
        // A cell whose text isn't all above or all below what it draws.
        let between_text = drawing.iter().any(|(&c, &(top, bottom))| {
            !text_of(c).all(|(_, b)| b <= top + 0.5)
                && !text_of(c).all(|(t, _)| t >= bottom - 0.5)
        });
        // The strokes along each cell's edges.
        let lines: Vec<(Rect, &Outline)> = graphics
            .iter()
            .filter(|g| mine(g, false))
            .filter_map(|g| match g {
                Graphic::Shape {
                    rect,
                    kind: ShapeKind::Line,
                    stroke: Some(outline),
                    ..
                } => Some((*rect, outline)),
                _ => None,
            })
            .collect();
        // Where it ends: a stroke's line (not its ends, which reach past the
        // edge by half the stroke), a fill's or a frame's edge.
        let ends = |vertical: bool| {
            graphics
                .iter()
                .filter(|g| mine(g, false))
                .filter_map(|g| match g {
                    Graphic::Shape { kind: ShapeKind::Line, rect, .. } => {
                        match (vertical, rect.w < 0.01, rect.h < 0.01) {
                            (true, true, _) => Some(rect.x),
                            (false, _, true) => Some(rect.y),
                            _ => None,
                        }
                    }
                    g if vertical => Some(g.rect().right()),
                    g => Some(g.rect().bottom()),
                })
                .reduce(f64::max)
        };
        let drawn = (ends(true), ends(false));
        // Where each of its fills and strokes ends, right and bottom: a
        // fill's edge, a stroke's line (not its ends). A gap between its
        // columns or rows starts there.
        let mut edges = [vec![], vec![]];
        for g in graphics.iter().filter(|g| mine(g, false)) {
            match g {
                Graphic::Shape { kind: ShapeKind::Line, rect, stroke, .. } => {
                    let half = stroke.as_ref().map_or(0.0, |s| s.width / 2.0);
                    if rect.w < 0.01 {
                        edges[0].push(rect.x);
                        edges[1].push(rect.bottom() - half);
                    } else if rect.h < 0.01 {
                        edges[0].push(rect.right() - half);
                        edges[1].push(rect.y);
                    }
                }
                Graphic::Shape { kind: ShapeKind::Rect, fill: Some(_), rect, .. } => {
                    edges[0].push(rect.right());
                    edges[1].push(rect.bottom());
                }
                _ => {}
            }
        }
        let found = &self.tables[t];
        let mut why_not = found.why_not;
        if beside_text {
            why_not = Some("a cell holds a shape or a picture beside its text");
        } else if between_text {
            why_not = Some("a cell holds a shape or a picture between its text");
        }
        let frames = found.frames;
        let drawn = (
            drawn.0.into_iter().chain(frames.map(Rect::right)).reduce(f64::max),
            drawn.1.into_iter().chain(frames.map(Rect::bottom)).reduce(f64::max),
        );
        let grid = match why_not {
            Some(why) => Err(why),
            None => Grid::new(found, drawn, &edges),
        };
        let grid = match grid {
            Ok(grid) => grid,
            Err(why) => {
                self.issue_on(
                    page,
                    IssueKind::Table,
                    format!("a table stays as typst drew it: {why}"),
                );
                return None;
            }
        };

        let mut cells = vec![];
        let mut contents = vec![];
        let mut fill_issues = vec![];
        for (c, (cell, rect)) in found.cells.iter().zip(&grid.rects).enumerate() {
            let size = cell.text_size.unwrap_or(11.0);
            let side = |v: &Option<Rel<Length>>, of: f64| {
                v.as_ref().map_or(0.0, |r| {
                    r.abs.abs.to_pt() + r.abs.em.get() * size + r.rel.get() * of
                })
            };
            let inset = [
                side(&cell.inset.left, rect.w),
                side(&cell.inset.top, rect.h),
                side(&cell.inset.right, rect.w),
                side(&cell.inset.bottom, rect.h),
            ];
            contents.push(Rect::new(
                rect.x + inset[0],
                rect.y + inset[1],
                (rect.w - inset[0] - inset[2]).max(0.0),
                (rect.h - inset[1] - inset[3]).max(0.0),
            ));
            if let Some(why) = cell.fill_issue {
                fill_issues.push(why);
            }
            let [row, rowspan, column, colspan] = grid.cells[cells.len()];
            cells.push(CellRead {
                row,
                column,
                rowspan,
                colspan,
                rect: *rect,
                inset,
                fill: cell.fill,
                align: match cell.align.0 {
                    Some(HAlignment::Center) => Some(ParaAlign::Center),
                    Some(HAlignment::Right | HAlignment::End) => Some(ParaAlign::Right),
                    _ => None,
                },
                // A cell that draws a picture or a shape above or below its
                // text keeps its text where typst put it, from the top: in
                // the middle or at the bottom of the cell, it could go under
                // the picture.
                v_align: match cell.align.1 {
                    _ if drawing.contains_key(&c) => VAlign::Top,
                    Some(VAlignment::Horizon) => VAlign::Middle,
                    Some(VAlignment::Bottom) => VAlign::Bottom,
                    _ => VAlign::Top,
                },
                borders: borders(*rect, &lines),
                gap: false,
            });
        }
        // The gaps between columns and rows: empty, with the strokes typst
        // drew along them.
        for &(row, column, rect) in &grid.gap_cells {
            cells.push(CellRead {
                row,
                column,
                rowspan: 1,
                colspan: 1,
                rect,
                inset: [0.0; 4],
                fill: None,
                align: None,
                v_align: VAlign::Top,
                borders: borders(rect, &lines),
                gap: true,
            });
        }
        let [_, gap_rows] = grid.gaps;
        let table = TableRead {
            order: found.order,
            rect: grid.rect,
            placeholder: found.placeholder.map(|p| self.placeholders[p].name.clone()),
            columns: grid.columns,
            rows: grid.rows,
            gap_rows,
            header_rows: grid.header_rows,
            cells,
            overlaid,
        };
        let in_table = &self.in_table;
        let read = self.pages.get_mut(&page)?;
        read.graphics.retain(|g| in_table.get(&g.order()) != Some(&(t, None)));
        for why in fill_issues {
            read.issues.push(Issue::new(
                page,
                IssueKind::Fill,
                format!("a table cell {why}"),
            ));
        }
        read.tables.push(table);
        Some((read.tables.len() - 1, contents))
    }

    fn issue_on(&mut self, page: usize, kind: IssueKind, message: String) {
        if let Some(read) = self.pages.get_mut(&page) {
            read.issues.push(Issue::new(page, kind, message));
        }
    }

    /// The innermost hard-frame scope at or above `scope`.
    fn container_of(&self, scope: usize) -> Option<usize> {
        let mut s = Some(scope);
        while let Some(id) = s {
            if self.scopes[id].kind == ScopeKind::Container {
                return Some(id);
            }
            s = self.scopes[id].parent;
        }
        None
    }

    /// Whether the scope's text is set straight on its page, with no hard
    /// frame around it but the page's.
    fn on_page(&self, scope: usize) -> bool {
        self.container_of(scope).is_some_and(|c| self.scopes[c].page)
    }

    /// The `par` justify flag of the paragraph's own `par` scope, if any.
    fn justify_of(&self, scope: usize) -> Option<bool> {
        (self.scopes[scope].kind == ScopeKind::Par)
            .then_some(self.scopes[scope].justify)
            .flatten()
    }

    /// The right edge of the column a paragraph ending at `right` would wrap
    /// at: the innermost hard frame, from `scope` up, that reaches at least
    /// 2 pt past `right` and isn't sized to the text in it (a list item's or
    /// an auto-width box's frame ends where its widest line does). A page's
    /// frame stands for its text column, which ends at `column`.
    fn room_right(&self, scope: Option<usize>, right: f64, column: Option<f64>) -> f64 {
        let mut s = scope;
        while let Some(id) = s {
            let scope = &self.scopes[id];
            if scope.page {
                return column.unwrap_or(right).max(right);
            }
            if let Some(rect) = scope.rect {
                let edge = rect.right();
                let sized_to_text = (edge - scope.text_right).abs() <= 0.5;
                if edge >= right + 2.0 && !sized_to_text {
                    return edge;
                }
            }
            s = scope.parent;
        }
        right
    }
}

/// A table part's grid, as typst laid it out: column widths and row
/// heights from where its cells start, and each cell's rectangle and place
/// in the part's own rows (a part on a later page starts with the rows it
/// repeats). A gap typst left between two columns or rows (a gutter) is a
/// column or row of its own, which no cell starts in: a `PowerPoint` table
/// has no gaps, and its cells would take them in.
struct Grid {
    rect: Rect,
    columns: Vec<f64>,
    rows: Vec<f64>,
    /// Which of its columns and rows are gaps.
    gaps: [Vec<bool>; 2],
    header_rows: usize,
    rects: Vec<Rect>,
    /// Per cell: its row, rowspan, column and colspan in the grid's rows
    /// and columns, the gaps it spans included.
    cells: Vec<[usize; 4]>,
    /// Where a gap's column or row has no cell over it: its row, column
    /// and rectangle.
    gap_cells: Vec<(usize, usize, Rect)>,
}

impl Grid {
    /// `drawn`: where what the table drew outside its cells (its frames,
    /// fills and strokes) ends, right and bottom. `edges`: where each of
    /// its fills and strokes ends, right and bottom (see [`gap_start`]).
    fn new(
        found: &FoundTable,
        drawn: (Option<f64>, Option<f64>),
        edges: &[Vec<f64>; 2],
    ) -> Result<Self, &'static str> {
        const NO_GRID: &str = "its cells aren't in rows and columns";
        let cells = &found.cells;
        let n = cells.iter().map(|c| c.column + c.colspan).max().ok_or(NO_GRID)?;
        // Its rows here, in order: those a cell starts in.
        let rows: BTreeSet<usize> = cells.iter().map(|c| c.row).collect();
        let rows: Vec<usize> = rows.into_iter().collect();
        let mut tops = vec![f64::INFINITY; rows.len()];
        let mut lefts = vec![None::<f64>; n + 1];
        for c in cells {
            let r = rows.binary_search(&c.row).map_err(|_| NO_GRID)?;
            tops[r] = tops[r].min(c.y);
            let left = lefts[c.column].get_or_insert(c.x);
            *left = left.min(c.x);
        }
        // It ends where what it drew ends, or the text of its last column and
        // row and their insets.
        let right = cells
            .iter()
            .filter(|c| c.column + c.colspan == n)
            .map(|c| c.text_right + c.inset_abs(&c.inset.right))
            .chain(drawn.0)
            .fold(f64::NEG_INFINITY, f64::max);
        //
        // At the bottom, what it drew below its last row's top is that
        // row's edge: its text ends at its last baseline (typst's default
        // bottom edge), above the descent counted here.
        let last = *rows.last().ok_or(NO_GRID)?;
        let text_bottom = cells
            .iter()
            .filter(|c| c.row + c.rowspan > last)
            .map(|c| c.text_bottom + c.inset_abs(&c.inset.bottom))
            .fold(f64::NEG_INFINITY, f64::max);
        let bottom = match drawn.1 {
            Some(drawn) if drawn > tops[rows.len() - 1] => drawn,
            drawn => drawn.map_or(text_bottom, |d| d.max(text_bottom)),
        };
        let left = cells.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
        let known = lefts.iter().map(Option::is_some).collect::<Vec<_>>();
        lefts[0] = Some(left);
        lefts[n] = Some(right);
        // A column no cell starts in shares the room before the next
        // evenly.
        let mut bounds = vec![0.0; n + 1];
        let mut last = 0;
        for i in 1..=n {
            if let Some(x) = lefts[i] {
                let from = lefts[last].ok_or(NO_GRID)?;
                for (k, bound) in bounds.iter_mut().enumerate().take(i + 1).skip(last) {
                    *bound = from + (x - from) * (k - last) as f64 / (i - last) as f64;
                }
                last = i;
            }
        }
        let mut row_bounds = tops.clone();
        row_bounds.push(bottom);
        // Its columns and rows start one after the other, left to right and
        // top to bottom (not so in a right-to-left table, whose first
        // column is on the right).
        let increasing = |starts: &[f64]| starts.windows(2).all(|w| w[0] + 0.1 < w[1]);
        if !increasing(&bounds) || !increasing(&row_bounds) {
            return Err(NO_GRID);
        }

        // Where each column and row ends: before the gap to the next one,
        // where typst left one. A gap shows where something the table drew
        // ends before the next one starts; where nothing does, the gutter
        // set on the table says how wide it is, when that is a length. A
        // gutter of a fraction or a ratio, with nothing drawn along it,
        // can't be read: the cell before it would take it in, and its text,
        // aligned right or centred, would move by it.
        let size = cells.iter().find_map(|c| c.text_size).unwrap_or(11.0);
        let ends = |starts: &[f64],
                    edges: &[f64],
                    axis: usize,
                    track: &dyn Fn(usize) -> usize,
                    known: &dyn Fn(usize) -> bool| {
            (0..starts.len() - 1)
                .map(|i| {
                    let next = starts[i + 1];
                    // Between columns no cell starts in, there is nothing
                    // to tell a gap by.
                    if i + 2 == starts.len() || !known(i) {
                        return Ok(next);
                    }
                    let gutter = found.gutters[axis].as_ref();
                    let end = gap_start(edges, starts[i], next)
                        .or_else(|| {
                            fixed_gutter(gutter, track(i), size).map(|g| next - g)
                        })
                        .ok_or(
                            "it has gutters between its columns or rows whose size \
                             can't be read",
                        )?;
                    Ok(end.max(starts[i]).min(next))
                })
                .collect::<Result<Vec<f64>, &'static str>>()
        };
        let column_ends =
            ends(&bounds, &edges[0], 0, &|i| i, &|i| known[i] && known[i + 1])?;
        let row_ends = ends(&row_bounds, &edges[1], 1, &|r| rows[r], &|_| true)?;

        // The grid's tracks, gaps included: each one's start and size, and
        // where each column and row of the table's is among them.
        let tracks = |starts: &[f64], ends: &[f64]| {
            let mut out = vec![];
            let mut at = vec![];
            for (i, &end) in ends.iter().enumerate() {
                at.push(out.len());
                out.push((starts[i], end - starts[i], false));
                let gap = starts[i + 1] - end;
                if gap > 0.1 {
                    out.push((end, gap, true));
                }
            }
            (out, at)
        };
        let (columns, column_at) = tracks(&bounds, &column_ends);
        let (heights, row_at) = tracks(&row_bounds, &row_ends);
        if columns.iter().chain(&heights).any(|t| t.1.is_nan() || t.1 <= 0.1) {
            return Err(NO_GRID);
        }

        let mut rects = vec![];
        let mut spans = vec![];
        let mut covered = BTreeSet::new();
        for c in cells {
            let r = rows.binary_search(&c.row).map_err(|_| NO_GRID)?;
            let span =
                rows[r..].iter().take_while(|&&row| row < c.row + c.rowspan).count();
            let (last_row, last_column) = (r + span - 1, c.column + c.colspan - 1);
            rects.push(Rect::new(
                bounds[c.column],
                row_bounds[r],
                column_ends[last_column] - bounds[c.column],
                row_ends[last_row] - row_bounds[r],
            ));
            let cell = [
                row_at[r],
                row_at[last_row] + 1 - row_at[r],
                column_at[c.column],
                column_at[last_column] + 1 - column_at[c.column],
            ];
            for row in cell[0]..cell[0] + cell[1] {
                for column in cell[2]..cell[2] + cell[3] {
                    covered.insert((row, column));
                }
            }
            spans.push((r, cell));
        }
        let mut gap_cells = vec![];
        for (row, &(y, h, row_gap)) in heights.iter().enumerate() {
            for (column, &(x, w, column_gap)) in columns.iter().enumerate() {
                if (row_gap || column_gap) && !covered.contains(&(row, column)) {
                    gap_cells.push((row, column, Rect::new(x, y, w, h)));
                }
            }
        }
        // Its header rows, and the gap below them, which typst repeats
        // with them.
        let header_rows = (0..rows.len())
            .take_while(|&r| {
                cells
                    .iter()
                    .zip(&spans)
                    .filter(|(_, s)| s.0 == r)
                    .all(|(c, _)| c.header)
            })
            .count();
        let header_rows = match header_rows {
            0 => 0,
            h => row_at.get(h).copied().unwrap_or(heights.len()),
        };
        Ok(Self {
            rect: Rect::new(
                bounds[0],
                row_bounds[0],
                bounds[n] - bounds[0],
                bottom - row_bounds[0],
            ),
            gaps: [
                columns.iter().map(|t| t.2).collect(),
                heights.iter().map(|t| t.2).collect(),
            ],
            columns: columns.iter().map(|t| t.1).collect(),
            rows: heights.iter().map(|t| t.1).collect(),
            header_rows,
            rects,
            cells: spans.into_iter().map(|s| s.1).collect(),
            gap_cells,
        })
    }
}

/// Where a gap between a column or row starting at `from` and the next,
/// starting at `to`, starts: where the last of the table's fills and
/// strokes that end between them (`edges`) ends. `None` when none does,
/// or the gap is too thin to tell.
fn gap_start(edges: &[f64], from: f64, to: f64) -> Option<f64> {
    edges
        .iter()
        .copied()
        .filter(|&e| e > from + 0.1 && e < to - 0.1)
        .reduce(f64::max)
}

/// The size of a table's `n`th gutter, in pt, where its sizing fixes one:
/// none, `auto` (a gutter holds nothing to size it by) or a length (an em
/// at the text's `size`); the last of its tracks repeats, as typst repeats
/// it. `None` for a size relative to the
/// room the table has, or a fraction of what is left of it.
fn fixed_gutter(gutter: Option<&TrackSizings>, n: usize, size: f64) -> Option<f64> {
    let Some(tracks) = gutter.map(|g| &g.0) else {
        return Some(0.0);
    };
    match tracks.get(n).or(tracks.last()) {
        None | Some(Sizing::Auto) => Some(0.0),
        Some(Sizing::Rel(r)) if r.rel.is_zero() => {
            Some(r.abs.abs.to_pt() + r.abs.em.get() * size)
        }
        Some(_) => None,
    }
}

/// The strokes typst drew along a cell's edges: a horizontal or vertical
/// line on an edge that covers at least half of it.
fn borders(cell: Rect, lines: &[(Rect, &Outline)]) -> CellBorders {
    let mut borders = CellBorders::default();
    for &(line, outline) in lines {
        let width = outline.width;
        let (dash, cap) = outline.dash.clone().unzip();
        let side = Some(BorderSide {
            width_pt: width,
            color: Some(outline.color),
            dash,
            cap,
            alpha: (outline.alpha < 255).then_some(outline.alpha),
        });
        let near = |a: f64, b: f64| (a - b).abs() <= 0.5 + width / 2.0;
        let covers = |from: f64, to: f64, start: f64, len: f64| {
            (to.min(start + len) - from.max(start)) >= len / 2.0
        };
        if line.h < 0.01 && covers(line.x, line.right(), cell.x, cell.w) {
            if near(line.y, cell.y) {
                borders.top = side.clone();
            }
            if near(line.y, cell.bottom()) {
                borders.bottom = side.clone();
            }
        } else if line.w < 0.01 && covers(line.y, line.bottom(), cell.y, cell.h) {
            if near(line.x, cell.x) {
                borders.left = side.clone();
            }
            if near(line.x, cell.right()) {
                borders.right = side.clone();
            }
        }
    }
    borders
}

#[derive(Default)]
struct Marks {
    underline: Option<Location>,
    strike: Option<Location>,
    overline: Option<Location>,
    script: Option<Script>,
    /// The link around the text, with its location: `Some(None)` for one
    /// to a place in the document no page shows.
    link: Option<(Option<Link>, Location)>,
    math: bool,
}

/// How `PowerPoint` can number an enum: by the symbol its numbering pattern
/// uses at the enum's nesting depth (`nested` enums around it), between the
/// pattern's first prefix and its suffix, as typst's enum layout draws its
/// labels.
fn enum_numbering(enumeration: &EnumElem, nested: usize) -> ListNumbering {
    if nested > 0 && enumeration.full.as_option() == &Some(true) {
        return ListNumbering::Scheme(Err(
            "typst numbers the items with their parents' numbers (`full`)".into(),
        ));
    }
    match enumeration.numbering.as_option() {
        None => ListNumbering::Scheme(Ok("arabicPeriod")),
        Some(Numbering::Pattern(pattern)) => {
            let piece = pattern.pieces.get(nested).or(pattern.pieces.last());
            let prefix = pattern.pieces.first().map_or("", |(prefix, _)| prefix.as_str());
            let symbol = piece.and_then(|(_, system)| system.shorthand()).unwrap_or("?");
            ListNumbering::Scheme(number::from_pattern(symbol, prefix, &pattern.suffix))
        }
        Some(Numbering::Func(_)) => ListNumbering::Labels,
    }
}

/// Where a line's text starts and ends, without leading and trailing
/// whitespace or the glyph typst let hang past its end; `None` for a blank
/// line.
fn line_extent(line: &Line) -> Option<(f64, f64)> {
    let first = line.runs.iter().find(|r| !r.text.trim().is_empty())?;
    let last = line.runs.iter().rev().find(|r| !r.text.trim().is_empty())?;
    Some((first.x + first.lead_ws, last.x + last.width - last.trail_ws - last.hang))
}

/// Whether a nested paragraph sits where a bullet's marker does: on its
/// parent's first line, ending where that line's text starts or before it.
fn starts_first_line(marker: &[Line], parent: &[Line]) -> bool {
    let (Some(m), Some(p)) = (marker.first(), parent.first()) else {
        return false;
    };
    let Some(run) = m.runs.iter().find(|r| !r.text.trim().is_empty()) else {
        return false;
    };
    let size = p.runs.iter().map(|r| r.style.size).fold(0.0, f64::max);
    let start = p.runs.first().map_or(f64::INFINITY, |r| r.x);
    same_line((p.y, size), (m.y, run.style.size))
        && run.x + run.width - run.trail_ws <= start + 1.0
}

/// Groups one paragraph's runs into lines, in reading order, and merges
/// neighbouring runs with the same style on the same baseline. Words typst
/// set apart without a space between them (a term and its description,
/// `h()`) get one: `PowerPoint` would close the gap up and run them together.
fn group_lines(runs: &[RawRun]) -> Vec<Line> {
    let items: Vec<(f64, f64)> = runs.iter().map(|r| (r.y, r.run.style.size)).collect();
    line_groups(&items)
        .into_iter()
        .map(|indices| {
            let mut line: Vec<&RawRun> = indices.iter().map(|&i| &runs[i]).collect();
            // The line's baseline: its largest run's (the first of them),
            // not a sub- or superscript's or a raised glyph's.
            let base = line
                .iter()
                .filter(|r| r.run.style.script.is_none())
                .fold(None::<&&RawRun>, |best, r| match best {
                    Some(b) if b.run.style.size >= r.run.style.size => Some(b),
                    _ => Some(r),
                })
                .unwrap_or(&line[0])
                .y;
            line.sort_by(|a, b| a.run.x.total_cmp(&b.run.x));
            let mut merged: Vec<Run> = vec![];
            for raw in line {
                let run = &raw.run;
                match merged.last_mut() {
                    Some(last)
                        if last.style == run.style
                            && last.weight == run.weight
                            && last.face == run.face
                            && (run.y - last.y).abs() <= 0.3
                            && (run.x - (last.x + last.width)).abs() < 0.5 =>
                    {
                        let blank = run.text.trim().is_empty();
                        last.text.push_str(&run.text);
                        last.width = run.x + run.width - last.x;
                        last.natural += run.natural;
                        last.trail_ws =
                            run.trail_ws + if blank { last.trail_ws } else { 0.0 };
                        last.spaces.extend(&run.spaces);
                        last.trail_spaces =
                            run.trail_spaces + if blank { last.trail_spaces } else { 0 };
                        last.tracking = last.tracking.max(run.tracking);
                        if !blank {
                            last.hang = run.hang;
                        }
                    }
                    Some(last) => {
                        let gap = run.x - (last.x + last.width);
                        if gap > 0.2 * last.style.size
                            && !last.text.ends_with(char::is_whitespace)
                            && !run.text.starts_with(char::is_whitespace)
                        {
                            last.text.push(' ');
                            last.width += last.space;
                            last.natural += last.space;
                            last.trail_ws += last.space;
                        }
                        merged.push(run.clone());
                    }
                    None => merged.push(run.clone()),
                }
            }
            Line { y: base, runs: merged }
        })
        .collect()
}

/// Splits runs, given as (baseline, size) in frame order, into lines, top
/// to bottom. A line is anchored at its largest run; a run joins the nearest
/// line it shares (see [`same_line`]), and anchors it if it is larger.
fn line_groups(items: &[(f64, f64)]) -> Vec<Vec<usize>> {
    let mut lines: Vec<(f64, f64, Vec<usize>)> = vec![];
    for (i, &(y, size)) in items.iter().enumerate() {
        let nearest = lines
            .iter_mut()
            .filter(|(line_y, line_size, _)| same_line((*line_y, *line_size), (y, size)))
            .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()));
        match nearest {
            Some((line_y, line_size, members)) => {
                if size > *line_size {
                    (*line_y, *line_size) = (y, size);
                }
                members.push(i);
            }
            None => lines.push((y, size, vec![i])),
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines.into_iter().map(|(_, _, members)| members).collect()
}

/// Whether two runs, as (baseline, size), share a line: the smaller run's
/// baseline lies from 0.9 em of the larger one's size above the larger one's
/// baseline to 0.55 em of its own size below. A sub- or superscript, or a
/// raised glyph such as a radical sign, stays on its line, whichever comes
/// first; the next line, at least typst's cap height plus its leading away,
/// starts a new one, and so does a small line set under a large one (a
/// caption under a figure).
fn same_line(a: (f64, f64), b: (f64, f64)) -> bool {
    let ((big_y, big), (small_y, small)) = if a.1 >= b.1 { (a, b) } else { (b, a) };
    small_y >= big_y - 0.9 * big && small_y <= big_y + 0.55 * small
}

/// A built-in list layout's item part: its marker (`ListItemLabel`) or its
/// body. A label is a marker only inside a list or an enum: a bibliography's
/// prefixes are list item labels too. A terms list's term is part of its
/// item's text, not a marker.
fn item_part(elem: &Content, in_list: bool) -> Option<ScopeKind> {
    match elem.to_packed::<PdfMarkerTag>()?.kind {
        PdfMarkerTagKind::ListItemLabel if in_list => Some(ScopeKind::Label),
        PdfMarkerTagKind::ListItemBody | PdfMarkerTagKind::TermsItemBody => {
            Some(ScopeKind::Item)
        }
        _ => None,
    }
}

/// An alpha as the end of a `#rrggbbaa` colour, or nothing for opaque.
fn alpha_hex(alpha: u8) -> String {
    if alpha == 255 { String::new() } else { format!("{alpha:02x}") }
}

/// The scale of a transform that only scales uniformly and translates.
fn uniform_scale(ts: Transform) -> Option<f64> {
    let (sx, sy) = (ts.sx.get(), ts.sy.get());
    (ts.kx.get().abs() < 1e-9
        && ts.ky.get().abs() < 1e-9
        && sx > 0.0
        && (sx - sy).abs() < 1e-6)
        .then_some(sx)
}

/// The bounding box of a rectangle after a transform.
/// Whether what an element draws, the items after its start tag up to its
/// end tag (`location`), is only moved and scaled: not rotated, skewed or
/// reflected, so a picture in its rectangle, stretched, shows it.
fn draws_upright(
    location: Location,
    items: &[(Point, FrameItem)],
    ts: Transform,
) -> bool {
    for (pos, item) in items {
        match item {
            FrameItem::Tag(Tag::End(end, ..)) if *end == location => return true,
            FrameItem::Tag(_) | FrameItem::Link(..) => {}
            FrameItem::Group(group) => {
                let ts = ts
                    .pre_concat(Transform::translate(pos.x, pos.y))
                    .pre_concat(group.transform);
                if !upright(ts)
                    || !draws_upright(location, group.frame.items().as_slice(), ts)
                {
                    return false;
                }
            }
            FrameItem::Text(_) | FrameItem::Shape(..) | FrameItem::Image(..) => {
                if !upright(ts) {
                    return false;
                }
            }
        }
    }
    true
}

/// Whether `ts` only moves and scales, by positive factors.
fn upright(ts: Transform) -> bool {
    const EPS: f64 = 1e-9;
    ts.kx.get().abs() < EPS
        && ts.ky.get().abs() < EPS
        && ts.sx.get() > EPS
        && ts.sy.get() > EPS
}

/// Why OMML built from an equation's content would not show what typst
/// drew for it (`texts`), if it would not: typst drew other characters
/// (other text, more or fewer of it), as a show rule may make it, or some
/// in another colour, where `PowerPoint` sets the equation in one.
fn drawn_otherwise(
    omml: &math::Omml,
    texts: &[(usize, Rect, bool, Drawn)],
) -> Option<String> {
    let items: Vec<&TextItem> = texts
        .iter()
        .filter_map(|t| match &t.3.0 {
            FrameItem::Text(item) => Some(item),
            _ => None,
        })
        .collect();
    // What shows: not spaces, variation selectors or invisible operators,
    // which neither draws.
    let shown = |text: &str| -> Vec<char> {
        let invisible = |c: char| {
            c.is_whitespace()
                || matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{200B}'..='\u{200D}')
                || matches!(c, '\u{2060}'..='\u{2064}')
        };
        let dotless = |c: char| match c {
            '𝚤' => 'ı',
            '𝚥' => 'ȷ',
            c => c,
        };
        let mut chars: Vec<char> =
            text.chars().filter(|&c| !invisible(c)).map(dotless).collect();
        chars.sort_unstable();
        chars
    };
    let typst: String = items.iter().map(|item| item.text.as_str()).collect();
    let mut drawn = shown(&typst);
    let mut content = shown(&omml.drawn);
    // Typst draws a dotless letter as its letter, upright, italic or bold,
    // in the font's dotless form.
    for (dotless, forms) in [('ı', ['i', '𝐢', '𝑖', '𝒊']), ('ȷ', ['j', '𝐣', '𝑗', '𝒋'])]
    {
        while let Some(i) = content.iter().position(|&c| c == dotless) {
            let Some(k) = drawn
                .iter()
                .position(|&c| c == dotless)
                .or_else(|| drawn.iter().position(|c| forms.contains(c)))
            else {
                break;
            };
            content.remove(i);
            drawn.remove(k);
        }
    }
    if drawn != content {
        return Some(format!(
            "typst draws {:?}, but the PowerPoint math built from its content \
             would read {:?}",
            clip_text(&typst),
            clip_text(&omml.drawn)
        ));
    }
    let mut fills = items.iter().map(|item| &item.fill);
    let first = fills.next()?;
    fills.any(|fill| fill != first).then(|| {
        "typst draws some of it in another colour, which PowerPoint math sets as \
         the equation's"
            .to_string()
    })
}

/// The text in `items`, in the order typst drew it, for a picture of them:
/// each row (text on a baseline a line or more from the last) apart.
fn drawn_text(items: &[Drawn]) -> String {
    let mut out = String::new();
    let mut last: Option<f64> = None;
    for (item, pos, ts) in items {
        let FrameItem::Text(text) = item else { continue };
        let y = pos.transform(*ts).y.to_pt();
        if last.is_some_and(|last| (y - last).abs() > 0.9 * text.size.to_pt()) {
            out.push(' ');
        }
        out.push_str(&text.text);
        last = Some(y);
    }
    out
}

/// A numbered display equation's number, among the text it draws (each
/// item's frame order, extent and where it is drawn): typst lays the
/// number out apart and adds it to the equation's frame last, so it is the
/// last text drawn, with the text right beside it on its baseline (a
/// number in more than one face). Typst keeps it half an em or more away
/// from the equation's own text, whatever face that text is in, unless
/// the column is too narrow for both (see `Walker::equation_end`).
fn equation_number(texts: &[(usize, Rect, bool, Drawn)]) -> BTreeSet<usize> {
    let baseline = |t: &(usize, Rect, bool, Drawn)| t.3.1.transform(t.3.2).y.to_pt();
    let size = |t: &(usize, Rect, bool, Drawn)| match &t.3.0 {
        FrameItem::Text(text) => text.size.to_pt(),
        _ => 0.0,
    };
    let Some(last) = texts.last() else {
        return BTreeSet::new();
    };
    let mut span = last.1;
    let mut number = BTreeSet::from([last.0]);
    for t in texts.iter().rev().skip(1) {
        let touching = t.1.right() >= span.x - 0.1 * size(t) && t.1.x <= span.right();
        if !touching || (baseline(t) - baseline(last)).abs() > 0.01 {
            break;
        }
        span = span.union(t.1);
        number.insert(t.0);
    }
    // The equation's own text, if it has any, is apart from it.
    let gap = 0.25 * size(last);
    let apart = texts
        .iter()
        .filter(|t| !number.contains(&t.0))
        .all(|t| t.1.right() <= span.x - gap || t.1.x >= span.right() + gap);
    if apart && number.len() < texts.len() { number } else { BTreeSet::new() }
}

/// Whether `c` is a combining mark (an accent typst draws over a base).
fn is_combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}')
}

/// The box around a frame drawn at `ts` and all it draws, past its edges
/// too (but not past a clip in it).
fn drawn_bounds(frame: &Frame, ts: Transform) -> Rect {
    let size = frame.size();
    let mut bounds =
        transformed_rect(Rect::new(0.0, 0.0, size.x.to_pt(), size.y.to_pt()), ts);
    for (pos, item) in frame.items() {
        let drawn = match item {
            FrameItem::Group(group) => {
                let ts = ts
                    .pre_concat(Transform::translate(pos.x, pos.y))
                    .pre_concat(group.transform);
                match &group.clip {
                    Some(clip) => {
                        let b = clip.bbox(None);
                        transformed_rect(
                            Rect::new(
                                b.min.x.to_pt(),
                                b.min.y.to_pt(),
                                (b.max.x - b.min.x).to_pt(),
                                (b.max.y - b.min.y).to_pt(),
                            ),
                            ts,
                        )
                    }
                    None => drawn_bounds(&group.frame, ts),
                }
            }
            FrameItem::Text(text) => glyph_extent(text, *pos, ts),
            FrameItem::Shape(shape, _) => {
                let b = shape.bbox(true);
                transformed_rect(
                    Rect::new(
                        (pos.x + b.min.x).to_pt(),
                        (pos.y + b.min.y).to_pt(),
                        (b.max.x - b.min.x).to_pt(),
                        (b.max.y - b.min.y).to_pt(),
                    ),
                    ts,
                )
            }
            FrameItem::Image(_, size, _) => transformed_rect(
                Rect::new(pos.x.to_pt(), pos.y.to_pt(), size.x.to_pt(), size.y.to_pt()),
                ts,
            ),
            FrameItem::Link(..) | FrameItem::Tag(_) => continue,
        };
        bounds = bounds.union(drawn);
    }
    bounds
}

/// Where a text item's glyphs are on the page: across its advance, and
/// from its glyphs' top to their bottom (the font's ascender and descender
/// for text without outlines).
fn glyph_extent(text: &TextItem, pos: Point, ts: Transform) -> Rect {
    let bbox = text.bbox();
    let (top, bottom) = (bbox.min.y.min(bbox.max.y), bbox.min.y.max(bbox.max.y));
    let (top, bottom) = if top.to_pt().is_finite() && bottom.to_pt().is_finite() {
        (top.to_pt(), bottom.to_pt())
    } else {
        let metrics = text.font.metrics();
        let size = text.size.to_pt();
        (-metrics.ascender.get() * size, metrics.descender.get().abs() * size)
    };
    let width = text.width().to_pt();
    let rect = Rect::new(pos.x.to_pt(), pos.y.to_pt() + top, width, bottom - top);
    transformed_rect(rect, ts)
}

fn transformed_rect(rect: Rect, ts: Transform) -> Rect {
    let corners = [
        (rect.x, rect.y),
        (rect.x + rect.w, rect.y),
        (rect.x, rect.y + rect.h),
        (rect.x + rect.w, rect.y + rect.h),
    ]
    .map(|(x, y)| {
        Point::new(typst::layout::Abs::pt(x), typst::layout::Abs::pt(y)).transform(ts)
    });
    let (mut x0, mut y0, mut x1, mut y1) =
        (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in corners {
        x0 = x0.min(p.x.to_pt());
        y0 = y0.min(p.y.to_pt());
        x1 = x1.max(p.x.to_pt());
        y1 = y1.max(p.y.to_pt());
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Whether two lengths (in points) are the same, but for rounding.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Text clipped to 30 characters for messages.
pub(crate) fn clip_text(text: &str) -> String {
    let mut out: String = text.chars().take(30).collect();
    if text.chars().count() > 30 {
        out.push('…');
    }
    out
}

/// A text dump of every page's frame tree with its tags, for debugging the
/// walk (the CLI's `--dump-frames`).
pub fn dump(document: &PagedDocument) -> String {
    use std::fmt::Write as _;
    fn walk(out: &mut String, frame: &Frame, ts: Transform, indent: usize) {
        let pad = "  ".repeat(indent);
        for (pos, item) in frame.items() {
            let at = pos.transform(ts);
            let (x, y) = (at.x.to_pt(), at.y.to_pt());
            match item {
                FrameItem::Group(group) => {
                    let kind = if group.frame.kind().is_hard() { "hard" } else { "soft" };
                    let transform =
                        if group.transform.is_identity() { "" } else { " transformed" };
                    let clip = if group.clip.is_some() { " clipped" } else { "" };
                    let _ = writeln!(
                        out,
                        "{pad}group {kind}{transform}{clip} at ({x:.2}, {y:.2}) size {:.2}x{:.2}",
                        group.frame.width().to_pt(),
                        group.frame.height().to_pt()
                    );
                    let ts = ts
                        .pre_concat(Transform::translate(pos.x, pos.y))
                        .pre_concat(group.transform);
                    walk(out, &group.frame, ts, indent + 1);
                }
                FrameItem::Text(text) => {
                    let _ = writeln!(
                        out,
                        "{pad}text {:?} at ({x:.2}, {y:.2}) {} {} {:.1}pt",
                        text.text.as_str(),
                        text.font.font().info().family,
                        style::font_weight(&text.font),
                        text.size.to_pt()
                    );
                }
                FrameItem::Tag(Tag::Start(elem, _)) => {
                    let label = elem
                        .label()
                        .map(|l| format!(" <{}>", l.resolve().as_str()))
                        .unwrap_or_default();
                    let _ = writeln!(out, "{pad}start {}{label}", elem.elem().name());
                }
                FrameItem::Tag(Tag::End(..)) => {
                    let _ = writeln!(out, "{pad}end");
                }
                FrameItem::Shape(shape, _) => {
                    let kind = match shape.geometry {
                        Geometry::Line(_) => "line",
                        Geometry::Rect(_) => "rect",
                        Geometry::Curve(_) => "curve",
                    };
                    let _ = writeln!(out, "{pad}shape {kind} at ({x:.2}, {y:.2})");
                }
                FrameItem::Image(_, size, _) => {
                    let _ = writeln!(
                        out,
                        "{pad}image at ({x:.2}, {y:.2}) size {:.2}x{:.2}",
                        size.x.to_pt(),
                        size.y.to_pt()
                    );
                }
                FrameItem::Link(..) => {}
            }
        }
    }
    let mut out = String::new();
    for (i, page) in document.pages().iter().enumerate() {
        let _ = writeln!(out, "=== page {}", i + 1);
        walk(&mut out, &page.frame, Transform::identity(), 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(
        text: &str,
        x: f64,
        width: f64,
        y: f64,
        weight: u16,
        script: Option<Script>,
    ) -> RawRun {
        let size = if script.is_some() { 11.0 } else { 17.0 };
        RawRun {
            order: 0,
            scope: 0,
            page: 1,
            placeholder: None,
            depth: 0,
            list: None,
            list_root: None,
            text_box: None,
            cell: None,
            underline: None,
            strike: None,
            turn: None,
            y,
            run: Run {
                text: text.into(),
                x,
                y,
                width,
                natural: width,
                lead_ws: 0.0,
                trail_ws: 0.0,
                spaces: vec![],
                trail_spaces: 0,
                space: 0.278 * size,
                hang: 0.0,
                style: RunStyle {
                    family: "Arial".into(),
                    size,
                    bold: weight >= 600,
                    italic: false,
                    color: Some(Rgb { r: 0, g: 0, b: 0 }),
                    alpha: 255,
                    underline: false,
                    strike: false,
                    script,
                    link: None,
                },
                weight,
                ascent: 0.905,
                descent: 0.212,
                tracking: 0.0,
                scale: 1.0,
                face: "ArialMT".into(),
                exact: true,
                math: false,
                omml: None,
                picture: None,
            },
        }
    }

    #[test]
    fn runs_merge_by_drawn_style() {
        // Neighbouring items in one style merge; a heavier face, a
        // superscript and a gap each start a run of their own. The line's
        // baseline is its main text's, not the superscript's.
        let runs = [
            raw("Margin ", 10.0, 50.0, 100.0, 700, None),
            raw("grew ", 60.0, 40.0, 100.0, 700, None),
            raw("180 bps", 100.0, 60.0, 100.0, 900, None),
            raw("x", 160.0, 8.0, 100.0, 700, None),
            raw("2", 168.0, 6.0, 92.0, 700, Some(Script::Super)),
            raw("later", 200.0, 30.0, 100.0, 700, None),
        ];
        let lines = group_lines(&runs);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].y, 100.0);
        let texts: Vec<&str> = lines[0].runs.iter().map(|r| r.text.as_str()).collect();
        // The gap before "later" holds no space: one goes after the "2".
        assert_eq!(texts, vec!["Margin grew ", "180 bps", "x", "2 ", "later"]);
        assert!((lines[0].runs[0].width - 90.0).abs() < 1e-9);
        assert!((lines[0].runs[0].natural - 90.0).abs() < 1e-9);
    }

    #[test]
    fn words_set_apart_keep_a_space() {
        // A term list's item: the bold term, typst's 0.6 em gap, the
        // description. Words with a space between them stay as they are.
        let runs = [
            raw("Revenue", 40.0, 83.4, 54.33, 700, None),
            raw("grew 12% ", 135.37, 90.0, 54.33, 400, None),
            raw("a word", 300.0, 50.0, 54.33, 400, None),
        ];
        let lines = group_lines(&runs);
        let texts: Vec<&str> = lines[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, vec!["Revenue ", "grew 12% ", "a word"]);
        let term = &lines[0].runs[0];
        assert!((term.trail_ws - 0.278 * 17.0).abs() < 1e-9);
        assert!((term.natural - (83.4 + 0.278 * 17.0)).abs() < 1e-9);
    }

    #[test]
    fn raised_text_is_a_run_of_its_own() {
        // `text(baseline: -8pt)` in the middle of a line, same style.
        let runs = [
            raw("Revenue", 40.0, 80.06, 54.33, 400, None),
            raw("(1)", 120.06, 24.44, 46.33, 400, None),
            raw(" grew 12%.", 144.5, 90.0, 54.33, 400, None),
        ];
        let lines = group_lines(&runs);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].y, 54.33);
        let texts: Vec<&str> = lines[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, vec!["Revenue", "(1)", " grew 12%."]);
    }

    #[test]
    fn a_marker_starts_its_paragraphs_first_line() {
        let line = |runs: Vec<RawRun>| group_lines(&runs);
        // A glyph bullet: the ■ box, then a space and the text.
        let marker = line(vec![raw("■", 54.97, 7.78, 126.31, 400, None)]);
        let text = line(vec![
            raw(" ", 62.75, 4.72, 126.31, 700, None),
            raw("Revenue grew 12%", 67.47, 200.0, 126.31, 700, None),
        ]);
        assert!(starts_first_line(&marker, &text));
        // An arrow in a box in the middle of a sentence.
        let arrow = line(vec![raw("↑", 125.62, 10.0, 54.33, 400, None)]);
        let sentence = line(vec![
            raw("Revenue ", 40.0, 85.62, 54.33, 400, None),
            raw(" 12% year over year.", 135.62, 180.0, 54.33, 400, None),
        ]);
        assert!(!starts_first_line(&arrow, &sentence));
        // A symbol on another line isn't a marker either.
        let below = line(vec![raw("•", 20.0, 6.0, 160.0, 400, None)]);
        assert!(!starts_first_line(&below, &text));
    }

    #[test]
    fn lines_by_band() {
        // Two lines of 17 pt text 23.2 pt apart, a superscript and a
        // subscript on the first, a raised radical sign on the second.
        let items = [
            (126.31, 17.0),
            (118.2, 11.0),
            (128.66, 11.0),
            (149.53, 17.0),
            (139.4, 17.0),
        ];
        assert_eq!(line_groups(&items), vec![vec![0, 1, 2], vec![3, 4]]);
        // Lines set solid (no leading): 0.72 em apart, still two lines.
        assert_eq!(line_groups(&[(100.0, 10.0), (107.2, 10.0)]), vec![vec![0], vec![1]]);
        // Frame order needn't be reading order.
        assert_eq!(line_groups(&[(200.0, 10.0), (100.0, 10.0)]), vec![vec![1], vec![0]]);
        // A 10 pt caption after a line break under a 40 pt figure, in either order,
        // and a caption over one: lines of their own.
        assert_eq!(line_groups(&[(68.65, 40.0), (83.62, 10.0)]), vec![vec![0], vec![1]]);
        assert_eq!(line_groups(&[(83.62, 10.0), (68.65, 40.0)]), vec![vec![1], vec![0]]);
        assert_eq!(line_groups(&[(50.0, 10.0), (90.0, 40.0)]), vec![vec![0], vec![1]]);
        // A superscript before its line's text (a footnote mark), and a
        // label and a large figure on one baseline: one line each.
        assert_eq!(line_groups(&[(95.6, 4.8), (98.0, 8.0)]), vec![vec![0, 1]]);
        assert_eq!(line_groups(&[(100.0, 10.0), (100.0, 40.0)]), vec![vec![0, 1]]);
    }

    #[test]
    fn placeholder_labels() {
        assert_eq!(layout_name("pptx:slide:3:layout:Title Slide"), Some("Title Slide"));
        assert_eq!(layout_name("pptx:slide:3:layout:a:b"), Some("a:b"));
        assert_eq!(layout_name("pptx:slide:3:ph:title"), None);
        assert_eq!(placeholder_name("pptx:slide:3:ph:title"), Some("title"));
        assert_eq!(placeholder_name("pptx:slide:12:ph:content_1"), Some("content_1"));
        assert_eq!(placeholder_name("pptx:slide:3:layout:Title Slide"), None);
        assert_eq!(placeholder_name("pptx:slide:3"), None);
        assert_eq!(placeholder_name("slide:3:ph:title"), None);
    }

    #[test]
    fn uniform_scales_only() {
        let pt = typst::layout::Abs::pt;
        assert_eq!(uniform_scale(Transform::translate(pt(5.0), pt(7.0))), Some(1.0));
        let half = Transform::scale(
            typst::layout::Ratio::new(0.5),
            typst::layout::Ratio::new(0.5),
        );
        assert_eq!(uniform_scale(half), Some(0.5));
        let squash = Transform::scale(
            typst::layout::Ratio::new(1.0),
            typst::layout::Ratio::new(0.5),
        );
        assert_eq!(uniform_scale(squash), None);
        assert_eq!(
            uniform_scale(Transform::rotate(typst::layout::Angle::deg(30.0))),
            None
        );
    }

    #[test]
    fn upright_transforms() {
        use typst::layout::{Abs, Angle, Ratio};
        assert!(upright(Transform::identity()));
        assert!(upright(
            Transform::translate(Abs::pt(10.0), Abs::pt(5.0))
                .pre_concat(Transform::scale(Ratio::new(1.5), Ratio::new(0.5)))
        ));
        // A full turn leaves rounding noise, not a rotation.
        assert!(upright(Transform::rotate(Angle::deg(360.0))));
        for rotated in [30.0, 90.0, 180.0, -45.0] {
            assert!(!upright(Transform::rotate(Angle::deg(rotated))), "{rotated}");
        }
        assert!(!upright(Transform::scale(Ratio::new(-1.0), Ratio::one())));
        assert!(!upright(Transform::scale(Ratio::one(), Ratio::new(-0.5))));
        assert!(!upright(Transform::scale(Ratio::zero(), Ratio::one())));
        assert!(!upright(Transform::skew(Angle::deg(10.0), Angle::zero())));
    }

    #[test]
    fn turns_are_rotations_and_even_scales() {
        use typst::layout::Ratio;
        let deg = |t: Transform| {
            similarity(t).map(|(a, s)| (a.to_deg().round(), (s * 1e9).round() / 1e9))
        };
        assert_eq!(deg(Transform::rotate(Angle::deg(30.0))), Some((30.0, 1.0)));
        let turned_and_grown = Transform::translate(Abs::pt(10.0), Abs::pt(20.0))
            .pre_concat(Transform::rotate(Angle::deg(-45.0)))
            .pre_concat(Transform::scale(Ratio::new(2.0), Ratio::new(2.0)));
        let (angle, scale) = similarity(turned_and_grown).unwrap();
        assert!((angle.to_deg() + 45.0).abs() < 1e-9 && (scale - 2.0).abs() < 1e-9);
        // Reflected both ways is half a turn; one way, a reflection.
        assert_eq!(
            deg(Transform::scale(Ratio::new(-1.0), Ratio::new(-1.0))),
            Some((180.0, 1.0))
        );
        assert_eq!(deg(Transform::scale(Ratio::new(-1.0), Ratio::one())), None);
        assert_eq!(deg(Transform::scale(Ratio::new(2.0), Ratio::one())), None);
        assert_eq!(deg(Transform::skew(Angle::deg(10.0), Angle::zero())), None);
        assert_eq!(deg(Transform::scale(Ratio::zero(), Ratio::zero())), None);
    }

    #[test]
    fn a_turn_places_upright_boxes_about_their_centres() {
        let close = |a: Rect, b: Rect| {
            [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)]
                .iter()
                .all(|(p, q)| (p - q).abs() < 1e-9)
        };
        let at = Point::new(Abs::pt(100.0), Abs::pt(50.0));
        let quarter = Turn::then(None, Angle::deg(90.0), at);
        assert!((quarter.degrees() - 90.0).abs() < 1e-9);
        // Centred on the turn's point: it stays, turned about its centre.
        let centred = Rect::new(90.0, 40.0, 20.0, 20.0);
        assert!(close(quarter.place(centred), centred));
        // Elsewhere: its centre goes round the point, a quarter clockwise
        // (y grows down the page).
        let off = Rect::new(0.0, 0.0, 10.0, 10.0);
        let placed = quarter.place(off);
        assert!(close(placed, Rect::new(140.0, -50.0, 10.0, 10.0)), "{placed:?}");
        // The box around it turned is as big, turned a quarter.
        let wide = Rect::new(80.0, 45.0, 40.0, 10.0);
        assert!(close(quarter.bounds(wide), Rect::new(95.0, 30.0, 10.0, 40.0)));
        // A turn inside another adds to it.
        let both = Turn::then(Some(quarter), Angle::deg(30.0), at);
        assert!((both.degrees() - 120.0).abs() < 1e-9);
        let back = Turn::then(Some(quarter), Angle::deg(-90.0), at);
        assert!(back.degrees().abs() < 1e-9);
        assert!(close(back.place(off), off));
    }
}
