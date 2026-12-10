use crate::model::{Diagnostic, DiagnosticSeverity, Rect, Size, SourceOrigin};

pub fn validation_error(stage: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        severity: DiagnosticSeverity::Error,
        message: message.into(),
        node_id: None,
        origin: Some(SourceOrigin { stage: stage.to_string(), span: None }),
    }
}

pub fn push_nonzero(
    stage: &str,
    field: &str,
    value: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if value == 0 {
        diagnostics.push(validation_error(stage, format!("{field} must be > 0")));
    }
}

pub fn push_nonempty(
    stage: &str,
    field: &str,
    value: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if value.trim().is_empty() {
        diagnostics.push(validation_error(stage, format!("{field} must not be empty")));
    }
}

pub fn push_finite(
    stage: &str,
    field: &str,
    value: f64,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !value.is_finite() {
        diagnostics.push(validation_error(stage, format!("{field} must be finite")));
    }
}

pub fn push_positive(
    stage: &str,
    field: &str,
    value: f64,
    diagnostics: &mut Vec<Diagnostic>,
) {
    push_finite(stage, field, value, diagnostics);
    if value <= 0.0 {
        diagnostics.push(validation_error(stage, format!("{field} must be > 0")));
    }
}

pub fn push_rect(
    stage: &str,
    field: &str,
    rect: Rect,
    diagnostics: &mut Vec<Diagnostic>,
) {
    push_finite(stage, &format!("{field}.origin.x_pt"), rect.origin.x_pt, diagnostics);
    push_finite(stage, &format!("{field}.origin.y_pt"), rect.origin.y_pt, diagnostics);
    push_positive(stage, &format!("{field}.size.w_pt"), rect.size.w_pt, diagnostics);
    push_positive(stage, &format!("{field}.size.h_pt"), rect.size.h_pt, diagnostics);
}

pub fn push_size(
    stage: &str,
    field: &str,
    size: Size,
    diagnostics: &mut Vec<Diagnostic>,
) {
    push_positive(stage, &format!("{field}.w_pt"), size.w_pt, diagnostics);
    push_positive(stage, &format!("{field}.h_pt"), size.h_pt, diagnostics);
}
