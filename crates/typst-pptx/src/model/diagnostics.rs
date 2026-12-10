use serde::{Deserialize, Serialize};

use crate::model::NodeId;

/// How serious a stage diagnostic is.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    /// Informational remark; the least severe level.
    Note,
    /// Fallback taken or fidelity degraded; conversion continues.
    Warning,
    /// Seam-contract violation from a stage `validate()`, or content that could not be converted.
    Error,
}

/// Range within a Typst source file that a diagnostic points at.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceSpan {
    /// Source file path; `None` when unknown.
    pub path: Option<String>,
    /// Start offset of the range within the file.
    pub start: usize,
    /// End offset of the range within the file.
    pub end: usize,
}

/// Where a diagnostic was raised: the pipeline stage and, optionally, a source span.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceOrigin {
    /// Stage identifier, e.g. `planner`, `slide-plan`, `deck-model`, `planner-input`.
    pub stage: String,
    /// Source location, when the stage could attribute the finding to one.
    pub span: Option<SourceSpan>,
}

/// A finding carried in a stage document's `diagnostics` list.
///
/// Emitted by `SemanticDoc`, `LocatedDoc`, `SlidePlan`, and `DeckModel`
/// producers and validators.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diagnostic {
    /// How serious the finding is.
    pub severity: DiagnosticSeverity,
    /// Human-readable description.
    pub message: String,
    /// Semantic node the finding concerns, when attributable to one.
    pub node_id: Option<NodeId>,
    /// Emitting stage and source span, when known.
    pub origin: Option<SourceOrigin>,
}
