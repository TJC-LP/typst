use serde::{Deserialize, Serialize};

use crate::model::NodeId;

/// A call to a deck package helper found in the Typst source.
///
/// Extracted syntactically from the AST (`src/input/ast`): arguments are the
/// unevaluated source text of each expression, not evaluated values.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageDirective {
    /// Stable node id: `id_prefix()` plus the call's span hash (or `-fallback-N` when the span is detached).
    pub id: NodeId,
    /// Which package helper was called.
    pub kind: PackageDirectiveKind,
    /// Call arguments in source order, as unevaluated Typst source text.
    pub arguments: Vec<PackageArgument>,
    /// Offsets from enclosing `place(dx:, dy:)` calls; `None` when the call is not inside a `place`.
    pub place_context: Option<PackagePlaceContext>,
    /// True when the call sits inside a `#let` binding: the directive marks a
    /// helper definition that renders nothing at its source location, so it
    /// must not claim a compiled anchor ahead of call-site directives
    /// (the chart analogue of the cell-less table rule).
    #[serde(default)]
    pub definition_site: bool,
}

/// One argument of a package helper call, captured as source text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageArgument {
    /// Argument name for named arguments (`fills`, `source-path`); `None` for positional ones.
    pub name: Option<String>,
    /// Unevaluated Typst source of the argument expression, e.g. `"Title and Content"` or `36pt`.
    pub value: String,
}

/// Offsets from `place(dx:, dy:)` wrappers that enclose a directive call.
///
/// Nested `place` calls are merged per axis into a `(outer) + (inner)` sum
/// expression; the position mapper evaluates it to points.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackagePlaceContext {
    /// Horizontal offset as a Typst length expression (e.g. `36pt`); `None` when no enclosing `place` sets `dx`.
    pub dx: Option<String>,
    /// Vertical offset as a Typst length expression (e.g. `48pt`); `None` when no enclosing `place` sets `dy`.
    pub dy: Option<String>,
}

/// Package helper functions recognized as directives, keyed by Typst function name.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum PackageDirectiveKind {
    /// `presentation(template, source-path:)` show rule: template identity and slide size.
    Presentation,
    /// `slide(layout, fills: (...))`: one slide bound to a template layout.
    Slide,
    /// `autostyle(enabled:, body)`: toggles template list-style inheritance for a placeholder fill.
    Autostyle,
    /// `autofit(enabled:, body)`: toggles `a:normAutofit` shrink-to-fit for a placeholder fill.
    Autofit,
    /// `direct-textbox(content, x:, y:, width:, height:, …)`: absolutely positioned text box.
    DirectTextBox,
    /// `direct-shape(kind:, x:, y:, …)`: absolutely positioned auto-shape.
    DirectShape,
    /// `direct-image(content, x:, y:)`: absolutely positioned image.
    DirectImage,
    /// `emf-image(emf-data:, media-path:, …)`: re-embeds a template EMF/WMF byte-for-byte.
    EmfImage,
    /// `pptx-chart(chart-xml:, chart-path:, …)`: passes an existing `chartSpace` part through verbatim.
    PptxChart,
    /// `bar-chart(...)`: DSL bar/column chart.
    BarChart,
    /// `line-chart(...)`: DSL line chart.
    LineChart,
    /// `pie-chart(...)`: DSL pie chart.
    PieChart,
    /// `waterfall-chart(...)`: DSL waterfall (bridge) chart.
    WaterfallChart,
    /// `range-bar-chart(...)`: DSL floating range-bar chart.
    RangeBarChart,
}

impl PackageDirectiveKind {
    /// Map a Typst callee name (kebab-case, e.g. `direct-textbox`) to its kind; `None` for non-directive calls.
    #[must_use]
    pub fn from_func_name(name: &str) -> Option<Self> {
        match name {
            "presentation" => Some(Self::Presentation),
            "slide" => Some(Self::Slide),
            "autostyle" => Some(Self::Autostyle),
            "autofit" => Some(Self::Autofit),
            "direct-textbox" => Some(Self::DirectTextBox),
            "direct-shape" => Some(Self::DirectShape),
            "direct-image" => Some(Self::DirectImage),
            "emf-image" => Some(Self::EmfImage),
            "pptx-chart" => Some(Self::PptxChart),
            "bar-chart" => Some(Self::BarChart),
            "line-chart" => Some(Self::LineChart),
            "pie-chart" => Some(Self::PieChart),
            "waterfall-chart" => Some(Self::WaterfallChart),
            "range-bar-chart" => Some(Self::RangeBarChart),
            _ => None,
        }
    }

    /// Prefix of the `NodeId`s minted for this kind, e.g. `slide-directive`.
    #[must_use]
    pub const fn id_prefix(self) -> &'static str {
        match self {
            Self::Presentation => "presentation-directive",
            Self::Slide => "slide-directive",
            Self::Autostyle => "autostyle-directive",
            Self::Autofit => "autofit-directive",
            Self::DirectTextBox => "direct-textbox-directive",
            Self::DirectShape => "direct-shape-directive",
            Self::DirectImage => "direct-image-directive",
            Self::EmfImage => "emf-image-directive",
            Self::PptxChart => "pptx-chart-directive",
            Self::BarChart => "bar-chart-directive",
            Self::LineChart => "line-chart-directive",
            Self::PieChart => "pie-chart-directive",
            Self::WaterfallChart => "waterfall-chart-directive",
            Self::RangeBarChart => "range-bar-chart-directive",
        }
    }

    /// `true` for chart kinds: the DSL charts and the `pptx-chart` passthrough.
    #[must_use]
    pub const fn is_chart(self) -> bool {
        matches!(
            self,
            Self::BarChart
                | Self::LineChart
                | Self::PieChart
                | Self::PptxChart
                | Self::WaterfallChart
                | Self::RangeBarChart
        )
    }
}

/// Typst function names of every chart directive, for scanning placeholder-fill source text.
pub const CHART_DIRECTIVE_FUNC_NAMES: &[&str] = &[
    "bar-chart",
    "line-chart",
    "pie-chart",
    "pptx-chart",
    "waterfall-chart",
    "range-bar-chart",
];

/// Template path from the `source-path:` argument of the `presentation(...)` directive.
///
/// Returns the unescaped string literal, or `None` when there is no
/// `presentation` directive, no `source-path` argument, or the value is not
/// a string literal.
#[must_use]
pub fn presentation_source_path(directives: &[PackageDirective]) -> Option<String> {
    directives
        .iter()
        .find(|directive| directive.kind == PackageDirectiveKind::Presentation)
        .and_then(|directive| {
            directive
                .arguments
                .iter()
                .find(|arg| arg.name.as_deref() == Some("source-path"))
        })
        .and_then(|arg| parse_typst_string_literal(&arg.value))
}

fn parse_typst_string_literal(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() < 2 {
        return None;
    }

    let quote = trimmed.chars().next()?;
    if !matches!(quote, '"' | '\'') || !trimmed.ends_with(quote) {
        return None;
    }

    let inner = &trimmed[1..trimmed.len().saturating_sub(1)];
    let mut result = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => result.push('\n'),
                Some('r') => result.push('\r'),
                Some('t') => result.push('\t'),
                Some('\\') | None => result.push('\\'),
                Some('"') => result.push('"'),
                Some('\'') => result.push('\''),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
            }
        } else {
            result.push(ch);
        }
    }

    Some(result)
}

#[cfg(test)]
mod tests {
    use super::{
        PackageArgument, PackageDirective, PackageDirectiveKind, presentation_source_path,
    };
    use crate::model::NodeId;

    #[test]
    fn helper_extracts_presentation_source_path() {
        let directives = vec![PackageDirective {
            id: NodeId::from("presentation-1"),
            kind: PackageDirectiveKind::Presentation,
            arguments: vec![PackageArgument {
                name: Some("source-path".to_string()),
                value: "\"template.pptx\"".to_string(),
            }],
            place_context: None,
            definition_site: false,
        }];

        assert_eq!(
            presentation_source_path(&directives).as_deref(),
            Some("template.pptx")
        );
    }

    #[test]
    fn directive_kind_maps_known_package_helpers() {
        assert_eq!(
            PackageDirectiveKind::from_func_name("direct-textbox"),
            Some(PackageDirectiveKind::DirectTextBox)
        );
        assert_eq!(
            PackageDirectiveKind::from_func_name("pie-chart"),
            Some(PackageDirectiveKind::PieChart)
        );
        assert_eq!(PackageDirectiveKind::from_func_name("unknown"), None);
    }
}
