use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::styles::{
    EmbeddedMedia, Fill, Hyperlink, ImageFit, Paragraph, PlaceholderContent, ShapeKind,
    ShapeTextStyle, Stroke, TableCell, TextStyle, VAlign,
};
use crate::model::validation::{
    push_nonempty, push_nonzero, push_positive, push_rect, push_size, validation_error,
};
use crate::model::{Diagnostic, DslChartSpec, Rect, Size};

/// Stable identifier of a semantic node, shared by every stage contract.
///
/// Opaque string. The tree-first extractor derives ids from Typst source
/// spans (`{prefix}-{span:016x}`, or `{prefix}-fallback-{n}` when the span is
/// detached); the compatibility frontend reuses `AstElement` ids such as
/// `frame-shape-{page}-{idx}` or `synth-table-{n}`. Ids are unique within
/// one document and consistent between the semantic and located stages of
/// the same run.
#[derive(
    Clone,
    Debug,
    Default,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord
)]
pub struct NodeId(String);

impl NodeId {
    /// The id as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NodeId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for NodeId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Stable key of an asset, linking items and placeholder fills to the [`AssetStore`].
///
/// Opaque string. Image handles are the authored or resolved source path
/// (see [`AssetHandle::from_identity`]), or `embedded-image-{hash:016x}` for
/// images that exist only as compiled bytes; chart handles are
/// `chart-{kind}-{hash:016x}` over the chart's rendering identity.
/// [`DeckModel::validate`] rejects handles that have no store entry.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct AssetHandle(String);

impl AssetHandle {
    /// The handle as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Derive an image handle from its source-path identity.
    ///
    /// Prefers a non-empty `resolved_source_path`, then a non-empty
    /// `source_path`, then `fallback` (an embedded-bytes hash or the owning node
    /// id). Every stage uses this so one image yields one handle.
    #[must_use]
    pub fn from_identity(
        source_path: Option<&str>,
        resolved_source_path: Option<&str>,
        fallback: &str,
    ) -> Self {
        Self(
            resolved_source_path
                .filter(|path| !path.is_empty())
                .or_else(|| source_path.filter(|path| !path.is_empty()))
                .unwrap_or(fallback)
                .to_string(),
        )
    }
}

impl From<&str> for AssetHandle {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for AssetHandle {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Category of an [`AssetRef`], deciding how the exporter stages its payload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AssetKind {
    /// Raster or SVG picture used by `Picture` items and picture placeholder fills.
    Image,
    /// Reserved; not produced or consumed by the current pipeline.
    Template,
    /// Chart part: a DSL spec in `chart_source`, or raw OOXML `chartSpace` XML in `embedded`.
    Chart,
    /// Reserved; not produced or consumed by the current pipeline.
    Media,
    /// Reserved; not produced or consumed by the current pipeline.
    Binary,
}

/// Structured origin of a chart asset that is not raw OOXML.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ChartAssetSource {
    /// Native chart DSL spec, lowered to a `DrawingML` `c:chartSpace` at export time.
    Dsl(DslChartSpec),
}

/// One [`AssetStore`] entry: an asset's handle, kind, and where its bytes come from.
///
/// The exporter resolves payloads in order: `chart_source` (charts), then
/// `embedded` bytes, then [`AssetRef::preferred_source_path`] read from disk.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AssetRef {
    /// Stable key items use to reference this asset.
    pub handle: AssetHandle,
    /// Category of the asset.
    pub kind: AssetKind,
    /// Path as authored in Typst (`image("...")` or the OOXML chart path); `None` when the asset exists only as bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// Filesystem path resolved with Typst's source-file-relative rules; `None` when the frontend did not resolve one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_source_path: Option<String>,
    /// Inline bytes plus extension; OOXML charts carry their `chartSpace` XML with `ext: "xml"`. `None` means read from a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedded: Option<EmbeddedMedia>,
    /// Structured chart source for DSL charts; `None` for images and raw OOXML charts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_source: Option<ChartAssetSource>,
}

impl AssetRef {
    /// Path to read the asset from: `resolved_source_path` if non-empty, else `source_path` if non-empty.
    #[must_use]
    pub fn preferred_source_path(&self) -> Option<&str> {
        self.resolved_source_path
            .as_deref()
            .filter(|path| !path.is_empty())
            .or(self.source_path.as_deref())
            .filter(|path| !path.is_empty())
    }
}

/// Every asset referenced by a document or deck, keyed by handle.
///
/// Handles must be unique; [`DeckModel::validate`] reports duplicates and
/// item handles with no entry.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AssetStore {
    /// Entries in first-seen order; handles are unique.
    pub assets: Vec<AssetRef>,
}

/// One theme color-scheme slot and its RGB value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NamedColor {
    /// Scheme slot: `dk1`, `lt1`, `dk2`, `lt2`, `accent1`..`accent6`, `hlink`, or `fol_hlink` (OOXML `folHlink`).
    pub name: String,
    /// Color as hex `RRGGBB`, with or without a leading `#`.
    pub rgb_hex: String,
}

/// One theme font assignment.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FontFace {
    /// Font role, matched case-insensitively: `major` (headings) or `minor` (body).
    pub role: String,
    /// Font family name, e.g. `Calibri`.
    pub family: String,
}

/// Backend-agnostic theme: name, color scheme, and major/minor fonts.
///
/// The PPTX exporter uses it to synthesize a theme when no template theme is
/// available. Missing entries fall back to the exporter defaults
/// (`typst-pptx`, `Calibri`); a color scheme is emitted only when all twelve
/// slots are present and parseable.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeModel {
    /// Theme name; `None` falls back to `typst-pptx` at export.
    pub name: Option<String>,
    /// Color-scheme slots; all twelve must be present for a scheme to be emitted.
    pub colors: Vec<NamedColor>,
    /// Font assignments by role; a missing role falls back to `Calibri`.
    pub fonts: Vec<FontFace>,
}

/// Identity of the PPTX template a page was authored against.
///
/// Carried on `PageDirectives::template_identity`. Either field alone
/// suffices: the frontend fills `source_path` from
/// `presentation(source-path: "...")` and `template_hash` from the
/// template-hash label the deck template stamps at compile time.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TemplateIdentity {
    /// Template path as authored in `presentation(source-path: ...)`; `None` when not declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// Lowercase hex MD5 of the template file bytes, recovered from the compiled template-hash label; `None` when none matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_hash: Option<String>,
}

impl TemplateIdentity {
    /// `true` when neither field holds a non-blank value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.source_path.as_deref().is_none_or(|path| path.trim().is_empty())
            && self
                .template_hash
                .as_deref()
                .is_none_or(|hash| hash.trim().is_empty())
    }

    /// Validate the identity, recording problems as `stage` diagnostics under `path`.
    ///
    /// An empty identity is an error; each present field must be non-empty.
    pub fn validate_with_path(
        &self,
        stage: &str,
        path: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if self.is_empty() {
            diagnostics.push(validation_error(
                stage,
                format!("{path} must carry source_path or template_hash"),
            ));
            return;
        }

        if let Some(source_path) = &self.source_path {
            push_nonempty(
                stage,
                &format!("{path}.source_path"),
                source_path,
                diagnostics,
            );
        }
        if let Some(template_hash) = &self.template_hash {
            push_nonempty(
                stage,
                &format!("{path}.template_hash"),
                template_hash,
                diagnostics,
            );
        }
    }
}

/// Who owns a located fragment's content, guarding planner claims.
///
/// The planner only free-plans or claims fragments tagged `None` or
/// `FreeContent`; any other tag marks content already rendered through a
/// package directive. The current locator tags every extracted fragment
/// `FreeContent`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FragmentOwnership {
    /// Ordinary document content, eligible for placeholder claims and free text-box planning.
    FreeContent,
    /// Content rendered by a `slide(fills: ...)` placeholder fill.
    PlaceholderFill {
        /// Name of the owning placeholder (e.g. `title`, `content_1`).
        placeholder: String,
    },
    /// Content rendered by a `direct-textbox(...)` frame.
    DirectTextBox,
    /// Content rendered by a `direct-shape(...)` frame.
    DirectShape,
    /// Scaffold rendered by the companion package itself; never planned as user content.
    PackageScaffold,
}

/// Stage 1 contract: the tree-first semantic view of a Typst document.
///
/// Owns Typst semantics, typed package directives, stable node ids, and
/// asset references. Page geometry, template policy, and placeholder
/// assignment belong to later stages.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SemanticDoc {
    /// Root of the semantic node tree.
    pub root: MarkupNode,
    /// Typed package directive calls (`presentation`, `slide`, chart and direct-frame helpers) in source order.
    pub directives: Vec<crate::model::PackageDirective>,
    /// Image assets referenced by `Image` nodes, deduplicated by path.
    pub assets: AssetStore,
    /// Diagnostics raised during semantic extraction.
    pub diagnostics: Vec<Diagnostic>,
}

/// Root container of the semantic tree.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MarkupNode {
    /// Top-level nodes in source order.
    pub children: Vec<SemanticNode>,
}

/// One node of the semantic tree: a stable id, its kind, and nested children.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SemanticNode {
    /// Stable id; located fragments and planned items refer back to the node by it.
    pub id: NodeId,
    /// What the node represents, with kind-specific data.
    pub kind: MarkupNodeKind,
    /// Nested nodes in source order (inline runs of a paragraph, rows of a table, ...).
    pub children: Vec<Self>,
}

/// Kind of a [`SemanticNode`], mirroring Typst markup and the calls the extractor models.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum MarkupNodeKind {
    /// Synthetic root used by `SemanticNode::default`; the extractor's real root is [`MarkupNode`].
    Document,
    /// Paragraph grouping consecutive inline nodes, with leading and trailing spaces trimmed.
    Paragraph,
    /// Heading (`= Title`).
    Heading {
        /// Heading depth, 1-based (the number of `=` markers).
        level: usize,
    },
    /// Literal text run, smart quotes already resolved.
    Text {
        /// The text; never empty.
        text: String,
    },
    /// List container whose children are `ListItem` nodes.
    List {
        /// `true` for an enumerated list (`+` / `1.`), `false` for a bullet list (`-`).
        ordered: bool,
    },
    /// One list item; children are the item body, nested lists included.
    ListItem {
        /// Nesting depth, 0-based (top-level items are level 0).
        level: usize,
    },
    /// Table (`#table(...)`) whose children are `TableRow` nodes.
    Table {
        /// Number of rows (cells divided by columns, rounded up).
        rows: usize,
        /// Number of columns.
        cols: usize,
    },
    /// Table row; children are `TableCell` nodes.
    TableRow,
    /// Table cell; children are the cell body.
    TableCell,
    /// Image call (`#image("path")`).
    Image {
        /// Asset handle, normally the authored path; when `None` the planner derives one from `path`.
        asset: Option<AssetHandle>,
        /// Path as authored in the `image(...)` call; `None` when unknown.
        path: Option<String>,
    },
    /// Rectangle or line recovered from the compiled frame tree rather than from markup.
    Shape,
    /// Hyperlink (`#link(dest)[...]` or a bare URL); children are the visible body.
    Link {
        /// Destination as written (URL or label); shown as the body when there are no children.
        dest: String,
    },
    /// Code block.
    CodeBlock {
        /// Language tag after the opening fence; `None` when absent.
        lang: Option<String>,
    },
    /// Math equation; its single `Text` child holds the raw math source, rendered literally.
    Equation,
    /// Whitespace between inline nodes.
    Space,
    /// Paragraph break or `#linebreak()`.
    Parbreak,
    /// `#place(dx: .., dy: ..)[...]` absolute placement; children are the placed body.
    Place {
        /// Authored `dx` offset in points; `None` when not given.
        dx_pt: Option<f64>,
        /// Authored `dy` offset in points; `None` when not given.
        dy_pt: Option<f64>,
    },
    /// Inline style wrapper (`*bold*`, `_emph_`, `#text(..)`, `#underline`, `#strike`, `#super`, `#sub`).
    Styled {
        /// Style applied to every descendant run.
        style: TextStyle,
    },
    /// Function call the extractor does not model, kept for its content-block children.
    FuncCall {
        /// Callee name as written, e.g. `align` or `direct-textbox`.
        name: String,
    },
    /// Inline raw (`` `code` `` or `#raw("..")`); its `Text` children hold the verbatim text, which the planner renders in Typst's raw font. Block raw is not produced.
    Raw,
    /// Unrecognized node carrying its visible text; not produced by the current extractor, treated as text-like.
    Unknown(String),
}

/// Stage 2 contract: the semantic document plus where each node landed on the compiled pages.
///
/// Adds page placements, locator confidence, and fallback reasons; it does
/// not choose layouts or assign placeholders.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LocatedDoc {
    /// The semantic document the fragments refer to.
    pub semantic: SemanticDoc,
    /// Pages in ascending page order; pages without fragments are omitted.
    pub pages: Vec<LocatedPage>,
    /// Diagnostics raised while locating, in addition to `semantic.diagnostics`.
    pub diagnostics: Vec<Diagnostic>,
}

/// Fragments located on one compiled page.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LocatedPage {
    /// Page number, 1-based; becomes [`PlannedSlide::source_page`].
    pub page: usize,
    /// Fragments in position-mapper order; the planner sorts them by position itself.
    pub fragments: Vec<LocatedFragment>,
}

/// One positioned piece of content on a page.
///
/// Pairs a node id with its bounds and enough typed payload (asset, shape,
/// table) for the planner to route it without re-reading the compiled
/// document.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocatedFragment {
    /// Id of the positioned element; equals the matching [`SemanticNode::id`] when both stages share one source.
    pub node_id: NodeId,
    /// Semantic `Place` node a `#place` fragment was matched to by visible text; `None` otherwise or when unmatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_node_id: Option<NodeId>,
    /// Ownership tag guarding planner claims; `None` is treated like `FreeContent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<FragmentOwnership>,
    /// Image asset carried by an image fragment (handle, paths, embedded bytes); `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<AssetRef>,
    /// Geometry and styling of a frame-derived shape fragment; `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<LocatedShape>,
    /// Resolved grid of a table fragment; `None` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<LocatedTable>,
    /// Laid-out size and text bottom of a text fragment measured from the
    /// compiled frame; `None` when the text was located position-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<LocatedText>,
    /// Coarse classification (block, inline, directive).
    pub kind: LocatedFragmentKind,
    /// Position and size in points; text fragments are located position-only, so their size is zero.
    pub bounds: Rect,
    /// How the position was obtained.
    pub confidence: LocatorConfidence,
    /// Machine-readable reason when `confidence` is not `Exact`; `None` otherwise.
    ///
    /// Current values: `legacy-position-mapping` (heuristic) and
    /// `compat-introspection-anchor` (anchored).
    pub fallback_reason: Option<String>,
}

/// Shape payload of a fragment recovered from the compiled frame tree.
///
/// Produced for rectangle and line frame geometries; curves are skipped with
/// a warning.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocatedShape {
    /// Geometry kind (`Rect` or `Line` for frame-derived shapes).
    pub kind: ShapeKind,
    /// Outline width and color; `None` for no outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Stroke>,
    /// Solid fill; `None` for no fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    /// Corner radius in points for rounded rectangles; `None` for square corners.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius_pt: Option<f64>,
    /// Text inside the shape; empty for a text-less shape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<Paragraph>,
    /// Anchor and alignment of the shape text; `None` anchors it in the middle (`anchor="ctr"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<ShapeTextStyle>,
}

/// Laid-out metrics of a text fragment, read from the compiled frame.
///
/// Carried by the headings, paragraphs and list items the frame locates. The
/// fragment origin stays what the locator found (the block top of a heading
/// or paragraph, the first baseline of a list item matched by its rendered
/// text); `bottom_pt` closes the text below it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocatedText {
    /// Font size most of the fragment's text is laid out at, in points.
    pub size_pt: f64,
    /// Last baseline of the fragment's text, in points from the page top.
    /// Typst's default `bottom-edge: "baseline"` ends the line box there.
    pub bottom_pt: f64,
}

/// Resolved table payload of a fragment: cell grid plus track sizes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocatedTable {
    /// Cell rows, one entry per column; positions covered by a span hold empty continuation cells.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grid: Vec<Vec<TableCell>>,
    /// Column widths in points, one per column; empty splits the frame width evenly at export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub col_widths_pt: Vec<f64>,
    /// Minimum row heights in points; the last entry repeats for extra rows; empty sizes rows from content at export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_heights_pt: Vec<f64>,
    /// Number of leading rows declared as headers (`table.header(...)`).
    ///
    /// Carried through to OOXML lowering so `<a:tblPr>` can flag
    /// `firstRow="1"` and header semantics survive a PPTX round-trip.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub header_rows: usize,
}

/// Coarse classification of a located fragment, from its source element kind.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LocatedFragmentKind {
    /// Block-level element (heading, paragraph, list item, table, image, shape, ...).
    Block,
    /// Inline element: text run, link, space, or paragraph break.
    Inline,
    /// `#place(...)` directive anchor; its body is routed via `semantic_node_id`, not free-planned.
    Directive,
}

/// How reliably a fragment's bounds reflect the compiled layout.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LocatorConfidence {
    /// Position is authoritative; `fallback_reason` is `None`.
    Exact,
    /// Position anchored to an introspected compiled element (image, shape, table, `#place`).
    Anchored,
    /// Position recovered by the legacy text position mapper.
    Heuristic,
}

/// One slide of a [`SlidePlan`]: layout choice, placeholder routing, and absolute items.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PlannedSlide {
    /// Source page number, 1-based.
    ///
    /// Placeholder-table pagination fans one page into several slides sharing
    /// this value; [`SlidePlan::validate`] reports such duplicates.
    pub source_page: usize,
    /// Template layout name (e.g. `Title and Content`).
    ///
    /// `None` when no layout was authored or inferred; the exporter then applies
    /// its default layout.
    pub layout_name: Option<String>,
    /// Content routed into the layout's placeholders.
    pub fills: Vec<PlannedPlaceholderFill>,
    /// Free-positioned items in draw order; empty on pagination continuation slides.
    pub absolute_items: Vec<PlannedItem>,
    /// Planner decisions that were not explicitly authored, kept for diagnostics.
    pub fallbacks: Vec<PlanningFallback>,
}

/// Content routed into one layout placeholder of a planned slide.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlannedPlaceholderFill {
    /// Placeholder name as authored (`title`, `content_1`, `ctrTitle`, ...), matched against the layout at export.
    pub placeholder: String,
    /// Semantic node ids claimed into this fill; may be empty when `content` is already resolved.
    pub node_ids: Vec<NodeId>,
    /// Resolved content for this fill, allowing the planner to carry typed
    /// content through to the materializer without re-extraction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<PlaceholderContent>,
    /// Inherit template body list style formatting when available.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub autostyle: bool,
    /// Enable `PowerPoint` auto-shrink-to-fit behavior for text placeholder content.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub autofit: bool,
    /// Distribute a placeholder table taller than its frame across
    /// continuation slides. An authored `paginate: false` clears
    /// this to keep the whole table on one slide (and kill phantom near-empty
    /// continuation slides).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub paginate: bool,
    /// Authored `rows-per-slide` override: chunk an overflowing placeholder
    /// table into fixed body-row counts instead of measuring frame capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_per_slide: Option<usize>,
}

/// A free-positioned item planned at absolute slide coordinates.
///
/// Bounds are in points from the slide's top-left corner. Items keep their
/// semantic node ids so the deck builder can resolve text and table content
/// the planner left empty.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum PlannedItem {
    /// Text box.
    TextBox {
        /// Semantic nodes whose text fills the box; resolves `paragraphs` when empty and names the slide.
        node_ids: Vec<NodeId>,
        /// Position and size in points.
        bounds: Rect,
        /// Resolved paragraphs; empty means "resolve from `node_ids`" when lowering to a [`DeckItem`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        /// Whether text wrapping is enabled.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wrap: Option<bool>,
        /// Vertical alignment of text within the text body.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        v_align: Option<VAlign>,
        /// Inherit template body list style formatting when available.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        autostyle: bool,
        /// Enable `PowerPoint` auto-shrink-to-fit behavior.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        autofit: bool,
    },
    /// Picture referencing an image asset.
    Picture {
        /// Handle of the image asset in the store.
        asset: AssetHandle,
        /// Position and size in points.
        bounds: Rect,
        /// How the image scales within `bounds`.
        #[serde(default)]
        fit: ImageFit,
        /// Image bytes carried inline (exact-image targets); `None` defers to the asset store.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        embedded: Option<EmbeddedMedia>,
    },
    /// Geometric shape with optional text.
    Shape {
        /// Semantic node the shape came from; `None` when it has none (e.g. frame-derived decoration).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node_id: Option<NodeId>,
        /// Position and size in points.
        bounds: Rect,
        /// Geometry kind.
        kind: ShapeKind,
        /// Outline; `None` for no outline.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<Stroke>,
        /// Fill; `None` for no fill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        /// Corner radius in points for rounded rectangles; `None` for square corners.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius_pt: Option<f64>,
        /// Text inside the shape; empty for a text-less shape.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        /// Anchor and alignment of the shape text; `None` anchors it in the middle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_style: Option<ShapeTextStyle>,
    },
    /// Native chart referencing a chart asset.
    Chart {
        /// Handle of the chart asset (`chart-{kind}-{hash}`) in the store.
        asset: AssetHandle,
        /// Position and size in points.
        bounds: Rect,
    },
    /// Table.
    Table {
        /// Semantic `Table` node, used to resolve `grid` when it is empty; `None` when unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        node_id: Option<NodeId>,
        /// Position and size in points.
        bounds: Rect,
        /// Cell rows; empty means "resolve from `node_id`" when lowering to a [`DeckItem`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        grid: Vec<Vec<TableCell>>,
        /// Column widths in points; empty splits the frame width evenly at export.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        col_widths_pt: Vec<f64>,
        /// Minimum row heights in points; empty sizes rows from content at export.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        row_heights_pt: Vec<f64>,
        /// Number of leading header rows (see [`LocatedTable::header_rows`]).
        #[serde(default, skip_serializing_if = "is_zero")]
        header_rows: usize,
    },
    /// Items lowered into one group shape (`p:grpSp`); must not be empty.
    Group {
        /// Child items in draw order.
        items: Vec<Self>,
    },
}

impl PlannedItem {
    /// Construct a `TextBox` item.
    #[must_use]
    pub const fn textbox(
        node_ids: Vec<NodeId>,
        bounds: Rect,
        paragraphs: Vec<Paragraph>,
        wrap: Option<bool>,
        v_align: Option<VAlign>,
        autostyle: bool,
        autofit: bool,
    ) -> Self {
        Self::TextBox {
            node_ids,
            bounds,
            paragraphs,
            wrap,
            v_align,
            autostyle,
            autofit,
        }
    }
}

/// A planner decision that was not explicitly authored, recorded for diagnostics.
///
/// Deduplicated per slide on `(rule, reason)`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanningFallback {
    /// Rule identifier.
    ///
    /// One of `layout-selection`, `placeholder-assignment`,
    /// `placeholder-target-range`, `placeholder-frame-claim`, `direct-frame`,
    /// `chart-placement`, or `placeholder-table-pagination`.
    pub rule: String,
    /// Human-readable explanation, normally prefixed with the page number.
    pub reason: String,
}

/// Stage 3 contract: the planner's slide-by-slide routing decisions.
///
/// Owns layout choice, placeholder routing, absolute item routing, and
/// recorded fallbacks; it holds no XML, package parts, or staged bytes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SlidePlan {
    /// Planned slides in presentation order.
    pub slides: Vec<PlannedSlide>,
    /// Diagnostics raised while planning.
    pub diagnostics: Vec<Diagnostic>,
}

/// Stage 4 contract: the canonical, backend-agnostic deck handed to exporters.
///
/// Owns slide semantics, stable asset handles with provenance, and an
/// optional theme. Raw OOXML, staged bytes, and template passthrough blobs
/// live in the exporter's `PreparedPptxExport`, not here.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DeckModel {
    /// Slide size in points (e.g. 960 x 540 for 16:9).
    pub size: Size,
    /// Slides in presentation order.
    pub slides: Vec<DeckSlide>,
    /// Every asset referenced by `slides`; item handles must resolve here.
    pub assets: AssetStore,
    /// Theme used when no template theme is available; `None` yields the exporter default.
    ///
    /// The planner currently leaves this `None`.
    pub theme: Option<ThemeModel>,
    /// Accumulated diagnostics from the semantic, locator, and planner stages.
    pub diagnostics: Vec<Diagnostic>,
}

/// One slide of a [`DeckModel`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct DeckSlide {
    /// Slide name, derived from the title fill or the first text box; `None` leaves it unnamed.
    pub name: Option<String>,
    /// Template layout name; `None` uses the exporter default layout.
    pub layout_name: Option<String>,
    /// Placeholder fills, carried over unchanged from the plan.
    pub fills: Vec<PlannedPlaceholderFill>,
    /// Free-positioned items in draw order (first is bottom-most).
    pub items: Vec<DeckItem>,
    /// Speaker notes, one paragraph a line; `None` gives the slide no notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// A free-positioned item of a [`DeckSlide`], fully resolved for export.
///
/// Unlike [`PlannedItem`], text and table content is materialized and every
/// asset handle must exist in the deck's [`AssetStore`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum DeckItem {
    /// Text box with resolved paragraphs.
    TextBox(DeckTextBox),
    /// Picture referencing an image asset.
    Picture {
        /// Handle of the image asset in the store.
        asset: AssetHandle,
        /// Position and size in points.
        bounds: Rect,
        /// How the image scales within `bounds`.
        #[serde(default)]
        fit: ImageFit,
        /// Image bytes carried inline; `None` defers to the asset store.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        embedded: Option<EmbeddedMedia>,
        /// What the picture shows, for a reader that can't see it
        /// (`p:cNvPr/@descr`); `None` for no description.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alt: Option<String>,
        /// Clockwise turn in degrees about the centre of `bounds`
        /// (`a:xfrm/@rot`); 0 is upright.
        #[serde(default, skip_serializing_if = "is_upright")]
        rotation_deg: f64,
    },
    /// Geometric shape with optional text.
    Shape {
        /// Position and size in points.
        bounds: Rect,
        /// Geometry kind.
        kind: ShapeKind,
        /// Outline; `None` for no outline.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<Stroke>,
        /// Fill; `None` for no fill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<Fill>,
        /// Corner radius in points for rounded rectangles; `None` for square corners.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        corner_radius_pt: Option<f64>,
        /// A line drawn from its box's bottom-right corner to its top-left
        /// (`a:xfrm/@flipH` and `@flipV`), where its dashes start; `false`
        /// draws it from the top-left.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reversed: bool,
        /// Text inside the shape; empty for a text-less shape.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paragraphs: Vec<Paragraph>,
        /// Anchor and alignment of the shape text; `None` anchors it in the middle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_style: Option<ShapeTextStyle>,
        /// Where clicking the shape goes (`p:cNvPr/a:hlinkClick`); `None`
        /// for nowhere.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<Hyperlink>,
        /// Clockwise turn in degrees about the centre of `bounds`
        /// (`a:xfrm/@rot`); 0 is upright.
        #[serde(default, skip_serializing_if = "is_upright")]
        rotation_deg: f64,
    },
    /// Native chart referencing a chart asset.
    Chart {
        /// Handle of the chart asset in the store.
        asset: AssetHandle,
        /// Position and size in points.
        bounds: Rect,
    },
    /// Table with resolved cells.
    Table {
        /// Position and size in points.
        bounds: Rect,
        /// Cell rows, one entry per column.
        #[serde(default)]
        grid: Vec<Vec<TableCell>>,
        /// Column widths in points; empty splits the frame width evenly at export.
        #[serde(default)]
        col_widths_pt: Vec<f64>,
        /// Minimum row heights in points; empty sizes rows from content at export.
        #[serde(default)]
        row_heights_pt: Vec<f64>,
        /// Number of leading header rows (see [`LocatedTable::header_rows`]).
        #[serde(default, skip_serializing_if = "is_zero")]
        header_rows: usize,
    },
    /// Items lowered into one group shape (`p:grpSp`); must not be empty.
    Group {
        /// Child items in draw order.
        items: Vec<Self>,
    },
}

/// Text box content and geometry behind [`DeckItem::TextBox`].
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeckTextBox {
    /// Position and size in points.
    ///
    /// Fragment-derived boxes (`wrap == None`) reach the deck with unmeasured
    /// extents, which the deck builder widens to the slide edge and heightens
    /// from the text.
    pub bounds: Rect,
    /// Semantic nodes the text came from (provenance only; the exporter does not read them).
    pub node_ids: Vec<NodeId>,
    /// Resolved paragraph content (empty until the planner populates it).
    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
    /// Whether text wrapping is enabled.
    ///
    /// `None` exports as wrapping enabled and marks a fragment-derived box whose
    /// extents are unmeasured (see `bounds`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    /// Vertical alignment of text within the text body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_align: Option<VAlign>,
    /// Inherit template body list style formatting when available.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autostyle: bool,
    /// Enable `PowerPoint` auto-shrink-to-fit behavior.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autofit: bool,
    /// Text insets; `None` keeps OOXML's defaults (7.2 pt left and right,
    /// 3.6 pt top and bottom). A box drawn at the slide's edge keeps its
    /// frame on the slide with a smaller inset on that side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insets: Option<crate::model::CellMargins>,
    /// What readers without Office Math show instead of the box, when its
    /// text is an equation: a picture of the equation as typst drew it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Box<DeckItem>>,
    /// Clockwise turn in degrees about the centre of `bounds`
    /// (`a:xfrm/@rot`); 0 is upright.
    #[serde(default, skip_serializing_if = "is_upright")]
    pub rotation_deg: f64,
}

const fn default_true() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_upright(degrees: &f64) -> bool {
    *degrees == 0.0
}

impl DeckTextBox {
    /// Construct a text box from its parts.
    #[must_use]
    pub const fn new(
        bounds: Rect,
        node_ids: Vec<NodeId>,
        paragraphs: Vec<Paragraph>,
        wrap: Option<bool>,
        v_align: Option<VAlign>,
        autostyle: bool,
        autofit: bool,
    ) -> Self {
        Self {
            bounds,
            node_ids,
            paragraphs,
            wrap,
            v_align,
            autostyle,
            autofit,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        }
    }
}

fn validate_placeholder_fill(
    stage: &str,
    path: &str,
    fill: &PlannedPlaceholderFill,
    diagnostics: &mut Vec<Diagnostic>,
) {
    push_nonempty(stage, &format!("{path}.placeholder"), &fill.placeholder, diagnostics);
    if fill.node_ids.is_empty() && fill.content.is_none() {
        diagnostics.push(validation_error(
            stage,
            format!("{path} must carry node_ids or resolved content"),
        ));
    }
}

fn validate_planned_item(
    stage: &str,
    path: &str,
    item: &PlannedItem,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        PlannedItem::TextBox { bounds, .. }
        | PlannedItem::Shape { bounds, .. }
        | PlannedItem::Table { bounds, .. }
        | PlannedItem::Picture { bounds, .. }
        | PlannedItem::Chart { bounds, .. } => {
            push_rect(stage, &format!("{path}.bounds"), *bounds, diagnostics);
        }
        PlannedItem::Group { items } => {
            if items.is_empty() {
                diagnostics.push(validation_error(
                    stage,
                    format!("{path}.items must not be empty"),
                ));
            }
            for (idx, child) in items.iter().enumerate() {
                validate_planned_item(
                    stage,
                    &format!("{path}.items[{idx}]"),
                    child,
                    diagnostics,
                );
            }
            return;
        }
    }

    match item {
        PlannedItem::Picture { asset, .. } | PlannedItem::Chart { asset, .. } => {
            push_nonempty(stage, &format!("{path}.asset"), asset.as_str(), diagnostics);
        }
        PlannedItem::Shape { corner_radius_pt, .. } => {
            if let Some(radius) = corner_radius_pt {
                push_positive(
                    stage,
                    &format!("{path}.corner_radius_pt"),
                    *radius,
                    diagnostics,
                );
            }
        }
        PlannedItem::Table { col_widths_pt, row_heights_pt, .. } => {
            for (idx, width) in col_widths_pt.iter().enumerate() {
                push_positive(
                    stage,
                    &format!("{path}.col_widths_pt[{idx}]"),
                    *width,
                    diagnostics,
                );
            }
            for (idx, height) in row_heights_pt.iter().enumerate() {
                push_positive(
                    stage,
                    &format!("{path}.row_heights_pt[{idx}]"),
                    *height,
                    diagnostics,
                );
            }
        }
        PlannedItem::TextBox { .. } | PlannedItem::Group { .. } => {}
    }
}

fn validate_deck_item(
    stage: &str,
    path: &str,
    item: &DeckItem,
    asset_handles: &HashSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match item {
        DeckItem::TextBox(textbox) => {
            push_rect(stage, &format!("{path}.bounds"), textbox.bounds, diagnostics);
            if let Some(fallback) = &textbox.fallback {
                validate_deck_item(
                    stage,
                    &format!("{path}.fallback"),
                    fallback,
                    asset_handles,
                    diagnostics,
                );
            }
        }
        DeckItem::Picture { asset, bounds, .. } | DeckItem::Chart { asset, bounds } => {
            push_rect(stage, &format!("{path}.bounds"), *bounds, diagnostics);
            push_nonempty(stage, &format!("{path}.asset"), asset.as_str(), diagnostics);
            if !asset_handles.contains(asset.as_str()) {
                diagnostics.push(validation_error(
                    stage,
                    format!(
                        "{path}.asset references missing asset handle '{}'",
                        asset.as_str()
                    ),
                ));
            }
        }
        DeckItem::Shape { bounds, corner_radius_pt, .. } => {
            push_rect(stage, &format!("{path}.bounds"), *bounds, diagnostics);
            if let Some(radius) = corner_radius_pt {
                push_positive(
                    stage,
                    &format!("{path}.corner_radius_pt"),
                    *radius,
                    diagnostics,
                );
            }
        }
        DeckItem::Table { bounds, col_widths_pt, row_heights_pt, .. } => {
            push_rect(stage, &format!("{path}.bounds"), *bounds, diagnostics);
            for (idx, width) in col_widths_pt.iter().enumerate() {
                push_positive(
                    stage,
                    &format!("{path}.col_widths_pt[{idx}]"),
                    *width,
                    diagnostics,
                );
            }
            for (idx, height) in row_heights_pt.iter().enumerate() {
                push_positive(
                    stage,
                    &format!("{path}.row_heights_pt[{idx}]"),
                    *height,
                    diagnostics,
                );
            }
        }
        DeckItem::Group { items } => {
            if items.is_empty() {
                diagnostics.push(validation_error(
                    stage,
                    format!("{path}.items must not be empty"),
                ));
            }
            for (idx, child) in items.iter().enumerate() {
                validate_deck_item(
                    stage,
                    &format!("{path}.items[{idx}]"),
                    child,
                    asset_handles,
                    diagnostics,
                );
            }
        }
    }
}

impl SlidePlan {
    /// Validate seam-level invariants for the planner output contract.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        let mut seen_pages = HashSet::new();
        let stage = "slide-plan";

        for (slide_idx, slide) in self.slides.iter().enumerate() {
            let path = format!("slides[{slide_idx}]");
            push_nonzero(
                stage,
                &format!("{path}.source_page"),
                slide.source_page,
                &mut diagnostics,
            );
            if !seen_pages.insert(slide.source_page) {
                diagnostics.push(validation_error(
                    stage,
                    format!("{path}.source_page duplicates page {}", slide.source_page),
                ));
            }
            if let Some(layout_name) = &slide.layout_name {
                push_nonempty(
                    stage,
                    &format!("{path}.layout_name"),
                    layout_name,
                    &mut diagnostics,
                );
            }
            for (fill_idx, fill) in slide.fills.iter().enumerate() {
                validate_placeholder_fill(
                    stage,
                    &format!("{path}.fills[{fill_idx}]"),
                    fill,
                    &mut diagnostics,
                );
            }
            for (item_idx, item) in slide.absolute_items.iter().enumerate() {
                validate_planned_item(
                    stage,
                    &format!("{path}.absolute_items[{item_idx}]"),
                    item,
                    &mut diagnostics,
                );
            }
            for (fb_idx, fallback) in slide.fallbacks.iter().enumerate() {
                push_nonempty(
                    stage,
                    &format!("{path}.fallbacks[{fb_idx}].rule"),
                    &fallback.rule,
                    &mut diagnostics,
                );
                push_nonempty(
                    stage,
                    &format!("{path}.fallbacks[{fb_idx}].reason"),
                    &fallback.reason,
                    &mut diagnostics,
                );
            }
        }

        diagnostics
    }
}

impl DeckModel {
    /// Validate seam-level invariants for the exporter-facing deck contract.
    #[must_use]
    pub fn validate(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        let stage = "deck-model";
        push_size(stage, "size", self.size, &mut diagnostics);

        let mut asset_handles = HashSet::new();
        for (idx, asset) in self.assets.assets.iter().enumerate() {
            let path = format!("assets.assets[{idx}]");
            push_nonempty(
                stage,
                &format!("{path}.handle"),
                asset.handle.as_str(),
                &mut diagnostics,
            );
            if !asset_handles.insert(asset.handle.as_str().to_string()) {
                diagnostics.push(validation_error(
                    stage,
                    format!("{path}.handle duplicates '{}'", asset.handle.as_str()),
                ));
            }
        }

        for (slide_idx, slide) in self.slides.iter().enumerate() {
            let path = format!("slides[{slide_idx}]");
            if let Some(layout_name) = &slide.layout_name {
                push_nonempty(
                    stage,
                    &format!("{path}.layout_name"),
                    layout_name,
                    &mut diagnostics,
                );
            }
            for (fill_idx, fill) in slide.fills.iter().enumerate() {
                validate_placeholder_fill(
                    stage,
                    &format!("{path}.fills[{fill_idx}]"),
                    fill,
                    &mut diagnostics,
                );
            }
            for (item_idx, item) in slide.items.iter().enumerate() {
                validate_deck_item(
                    stage,
                    &format!("{path}.items[{item_idx}]"),
                    item,
                    &asset_handles,
                    &mut diagnostics,
                );
            }
        }

        diagnostics
    }
}

impl Default for SemanticNode {
    fn default() -> Self {
        Self {
            id: NodeId::from("root"),
            kind: MarkupNodeKind::Document,
            children: Vec::new(),
        }
    }
}

impl Default for LocatedFragment {
    fn default() -> Self {
        Self {
            node_id: NodeId::from("fragment"),
            semantic_node_id: None,
            ownership: None,
            asset: None,
            shape: None,
            table: None,
            text: None,
            kind: LocatedFragmentKind::Block,
            bounds: Rect::default(),
            confidence: LocatorConfidence::Exact,
            fallback_reason: None,
        }
    }
}
