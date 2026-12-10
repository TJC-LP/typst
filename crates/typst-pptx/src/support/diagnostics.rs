//! Process-wide diagnostics sink with severity levels.
//!
//! Conversion code reports issues here instead of raw `tracing::warn!` so the
//! CLI can render an end-of-run summary and turn previously-silent content
//! loss into a non-zero exit code. Every record is still forwarded to
//! `tracing` at the matching level, so log-based workflows keep working.
//!
//! Severity contract:
//!
//! - [`Severity::Error`] — content loss or corruption: something the user
//!   authored will be missing or broken in the produced PPTX. The CLI exits
//!   with code 2 when any error was recorded.
//! - [`Severity::Warn`] — degraded fidelity (styling dropped, geometry
//!   approximated) without losing content. Exit code stays 0 unless
//!   `--strict-warnings` promotes warnings to exit code 3.
//! - [`Severity::Info`] — expected environmental noise, e.g. the unknown
//!   system-font floor (the embedded compiler loads no host fonts). Only
//!   surfaced as a one-line count in the end-of-run summary.
//!
//! The sink is a process-global; `reset()` at the start of a CLI run scopes
//! the summary to that run. Library consumers can ignore it behaviorally —
//! the sink only accumulates strings and never affects conversion — but a
//! long-lived embedder that converts repeatedly should call [`reset`]
//! between conversions: records otherwise accumulate without bound and a
//! later [`summary`] would mix runs.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

/// Diagnostic severity, ordered `Info < Warn < Error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Expected environmental noise; summarized as a count only.
    Info,
    /// Degraded fidelity without content loss.
    Warn,
    /// Content loss or corruption in the produced output.
    Error,
}

impl Severity {
    /// Short uppercase label used in summaries (`INFO` / `WARN` / `ERROR`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A single recorded diagnostic.
#[derive(Debug, Clone)]
pub struct Diagnostic {
    /// How serious the finding is (drives the CLI exit code).
    pub severity: Severity,
    /// Stable machine-readable grouping key (e.g. `content-loss`, `font`).
    pub category: &'static str,
    /// Human-readable description of the specific occurrence.
    pub message: String,
}

static SINK: Mutex<Vec<Diagnostic>> = Mutex::new(Vec::new());

fn record(severity: Severity, category: &'static str, message: String) {
    match severity {
        Severity::Info => tracing::info!("[{category}] {message}"),
        Severity::Warn => tracing::warn!("[{category}] {message}"),
        Severity::Error => tracing::error!("[{category}] {message}"),
    }
    if let Ok(mut sink) = SINK.lock() {
        sink.push(Diagnostic { severity, category, message });
    }
}

/// Record an ERROR diagnostic: content loss or corruption in the output.
pub fn error(category: &'static str, message: impl Into<String>) {
    record(Severity::Error, category, message.into());
}

/// Record a WARN diagnostic: degraded fidelity without content loss.
pub fn warn(category: &'static str, message: impl Into<String>) {
    record(Severity::Warn, category, message.into());
}

/// Record an INFO diagnostic: expected environmental noise.
pub fn info(category: &'static str, message: impl Into<String>) {
    record(Severity::Info, category, message.into());
}

/// Clear all recorded diagnostics. The CLI calls this once at startup so the
/// end-of-run summary is scoped to the current invocation.
pub fn reset() {
    if let Ok(mut sink) = SINK.lock() {
        sink.clear();
    }
}

/// Snapshot of every diagnostic recorded since the last [`reset`].
#[must_use]
pub fn snapshot() -> Vec<Diagnostic> {
    SINK.lock().map(|sink| sink.clone()).unwrap_or_default()
}

/// Aggregated end-of-run view of the sink.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    /// Total count per severity.
    pub by_severity: BTreeMap<Severity, usize>,
    /// Count per (severity, category), sorted for deterministic rendering.
    pub by_category: BTreeMap<(Severity, &'static str), usize>,
    /// Messages of every ERROR diagnostic, in emission order.
    pub error_messages: Vec<String>,
}

impl Summary {
    /// True when at least one ERROR was recorded.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.by_severity.get(&Severity::Error).copied().unwrap_or(0) > 0
    }

    /// True when at least one WARN was recorded.
    #[must_use]
    pub fn has_warnings(&self) -> bool {
        self.by_severity.get(&Severity::Warn).copied().unwrap_or(0) > 0
    }

    /// True when nothing at all was recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_severity.values().all(|count| *count == 0)
    }

    /// Multi-line human-readable summary block for the end of a CLI run.
    #[must_use]
    pub fn render(&self) -> String {
        use std::fmt::Write as _;

        const MAX_LISTED_ERRORS: usize = 20;

        let count_for =
            |severity: Severity| self.by_severity.get(&severity).copied().unwrap_or(0);
        let mut out = format!(
            "diagnostics: {} error(s), {} warning(s), {} info",
            count_for(Severity::Error),
            count_for(Severity::Warn),
            count_for(Severity::Info),
        );
        // Highest severity first: errors are the reason the exit code is 2.
        for severity in [Severity::Error, Severity::Warn, Severity::Info] {
            for (&(sev, category), count) in &self.by_category {
                if sev == severity {
                    let _ = write!(out, "\n  {} {category} \u{d7}{count}", sev.label());
                }
            }
        }
        for message in self.error_messages.iter().take(MAX_LISTED_ERRORS) {
            let _ = write!(out, "\n  ERROR: {message}");
        }
        if self.error_messages.len() > MAX_LISTED_ERRORS {
            let _ = write!(
                out,
                "\n  ... and {} more error(s)",
                self.error_messages.len() - MAX_LISTED_ERRORS
            );
        }
        out
    }
}

/// Aggregate all diagnostics recorded since the last [`reset`].
#[must_use]
pub fn summary() -> Summary {
    let mut result = Summary::default();
    for diagnostic in snapshot() {
        *result.by_severity.entry(diagnostic.severity).or_insert(0) += 1;
        *result
            .by_category
            .entry((diagnostic.severity, diagnostic.category))
            .or_insert(0) += 1;
        if diagnostic.severity == Severity::Error {
            result.error_messages.push(diagnostic.message);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // The sink is process-global and other tests in this binary may emit
    // diagnostics concurrently, so assertions here use a category unique to
    // this test and count relative deltas rather than absolute totals.
    #[test]
    fn records_and_summarizes_by_severity_and_category() {
        const CATEGORY: &str = "diagnostics-self-test";
        error(CATEGORY, "lost a paragraph");
        warn(CATEGORY, "dropped a stroke");
        info(CATEGORY, "unknown font family: examplefont");

        let all = snapshot();
        let mine: Vec<_> = all.iter().filter(|diag| diag.category == CATEGORY).collect();
        assert_eq!(mine.len(), 3);
        assert_eq!(mine[0].severity, Severity::Error);
        assert_eq!(mine[1].severity, Severity::Warn);
        assert_eq!(mine[2].severity, Severity::Info);

        let summary = summary();
        assert!(summary.has_errors());
        assert!(
            summary
                .error_messages
                .iter()
                .any(|message| message == "lost a paragraph")
        );
        assert_eq!(
            summary.by_category.get(&(Severity::Error, CATEGORY)).copied(),
            Some(1)
        );
        let rendered = summary.render();
        assert!(rendered.contains("ERROR diagnostics-self-test"));
        assert!(rendered.contains("ERROR: lost a paragraph"));
    }

    #[test]
    fn severity_orders_info_warn_error() {
        assert!(Severity::Info < Severity::Warn);
        assert!(Severity::Warn < Severity::Error);
    }
}
