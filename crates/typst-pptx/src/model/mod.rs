//! The deck model: the slides, items, styles and assets the exporter builds
//! from typst's pages and the writer turns into a `.pptx` file, with the
//! stage contracts and package directives around it.
//!
//! It depends on nothing but serde (no Typst, no XML parser, no files): plain
//! data and its validation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod diagnostics;
mod directives;
mod geometry;
mod planner_input;
mod stages;
mod styles;
mod validation;

pub use diagnostics::{Diagnostic, DiagnosticSeverity, SourceOrigin, SourceSpan};
pub use directives::{
    CHART_DIRECTIVE_FUNC_NAMES, PackageArgument, PackageDirective, PackageDirectiveKind,
    PackagePlaceContext, presentation_source_path,
};
pub use geometry::{PAGE_BACKGROUND_COVERAGE, Point, Pt, Rect, Size};
pub use planner_input::{
    DirectShapeFrameSpec, DirectShapeStyle, DirectTextBoxFrameSpec, DirectTextBoxStyle,
    DslChartExtras, DslChartSeries, DslChartSpec, DslChartTarget, DslPlotArea,
    DslPointOverride, ExactImageTarget, OoxmlChartTarget, PageDirectives,
    PlaceholderTarget,
};
pub use stages::{
    AssetHandle, AssetKind, AssetRef, AssetStore, ChartAssetSource, DeckItem, DeckModel,
    DeckSlide, DeckTextBox, FontFace, FragmentOwnership, LocatedDoc, LocatedFragment,
    LocatedFragmentKind, LocatedPage, LocatedShape, LocatedTable, LocatedText,
    LocatorConfidence, MarkupNode, MarkupNodeKind, NamedColor, NodeId, PlannedItem,
    PlannedPlaceholderFill, PlannedSlide, PlanningFallback, SemanticDoc, SemanticNode,
    SlidePlan, TemplateIdentity, ThemeModel,
};
pub use styles::{
    BaselineShift, BorderSide, Bullet, BulletKind, CellBorders, CellMargins, DashStop,
    EmbeddedMedia, Fill, Hyperlink, ImageFit, LineCap, LineDash, MathText, MathZone,
    ParaAlign, ParaProps, Paragraph, PlaceholderContent, PresetDash, Rgb, ShapeKind,
    ShapeTextStyle, Stroke, TableCell, TemplateContext, TemplateLayout,
    TemplatePlaceholder, TemplatePlaceholderKind, TextRun, TextStyle, VAlign,
};

#[cfg(test)]
mod tests {
    mod json_stage_fixtures;
    mod validation;
}
