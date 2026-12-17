//! Semantic verification of an exported deck (`typst pptx verify`).
//!
//! Reconciles a produced `.pptx` against the *compiled* Typst document and
//! the package's own internal invariants. Everything here is semantic — no
//! byte or golden comparison (the bytes carry a timestamp and are not a
//! stable oracle) and no rendering.
//!
//! Checks:
//! - (a) **text-runs** — frame-based text reconciliation: every text-bearing
//!   frame node of the compiled document must appear among the exported
//!   `<a:t>` runs (slides, layouts, masters, notes) or chart `<a:t>`/`<c:v>`
//!   values. Missing text is ERROR (content loss).
//! - (b) **assets** — media parts, relationships, and `[Content_Types].xml`
//!   must be mutually consistent. Inconsistency is ERROR (corruption).
//! - (c) **occlusion** — a near-full-slide opaque fill ordered after content
//!   in the spTree paints over that content (the blank-layout occluder class), and a text
//!   shape whose rectangle overlaps a table's on the same slide paints text
//!   over cells or cells over text: ERROR.
//! - (d) **contrast** — a text run whose color equals its enclosing shape or
//!   cell fill is invisible: WARN.
//! - (e) **duplicates** — identical non-trivial text in multiple shapes on
//!   one slide: WARN (phantom-duplicate class).
//!
//! Exit semantics (wired in the CLI's `typst pptx` commands): 0 when clean
//! or warnings only, 2 when any ERROR-class finding exists.
//!
//! # Scope and known bounds
//!
//! Verification is **one-directional loss detection**: it proves everything
//! the compiled document claims is present in the package, not that the
//! package contains nothing extra. A clean report is *not* evidence that no
//! content was fabricated. Concretely:
//!
//! - **Invented text**: exported text with no frame claim is ignored by
//!   check (a); fabricated text is only caught when it exactly duplicates
//!   same-slide shape text (check (e), ≥8 chars). A reverse-reconciliation
//!   pass (exported-but-unclaimed slide tokens) is a candidate follow-up but
//!   needs corpus tuning against generated footers/slide numbers.
//! - **Silently omitted images**: check (b) validates package
//!   self-consistency (parts ↔ rels ↔ content-types). An exporter that
//!   coherently skips a picture (writing neither the `p:pic`, the
//!   relationship, nor the media part) passes it; a claimed-image vs
//!   exported-picture count reconciliation is a follow-up.
//! - **Token floor**: claims shorter than 2 characters are dropped by
//!   `text_recon::normalize_token` (bullet/list-glyph false-positive
//!   avoidance), so single-character corruption (e.g. a `3.` list marker
//!   renumbered to `1.`) is invisible to check (a).
//! - **Boilerplate masking**: the exported corpus folds slide, layout,
//!   master, and notes text into one bag, so a token dropped from a slide is
//!   masked when template boilerplate carries the same token. This is the
//!   deliberate false-negative bias of deck-wide counting. Text in a
//!   layout's or master's static shapes counts once for each slide that
//!   shows those shapes (`showMasterSp`), so template art the source draws
//!   on every page is not reported lost.
//! - **Occlusion scope**: check (c) inspects top-level `p:sp` and table
//!   `p:graphicFrame` elements only, not nested `grpSp` members, full-slide
//!   `p:pic`, charts, or text shapes without their own `a:xfrm`
//!   (placeholders inheriting layout geometry). Text over a table counts
//!   only when the overlap exceeds 0.5 pt on both axes. **Contrast scope**:
//!   check (d) compares literal `<a:srgbClr>` equality only; theme-relative
//!   colors are not resolved.

mod assets;
mod package;
mod slide_checks;
mod text_recon;

#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
use serde::Serialize;
use typst::layout::PageRanges;
use typst_layout::PagedDocument;

pub use self::assets::AssetsSection;
pub use self::slide_checks::{ContrastSection, DuplicatesSection, OcclusionSection};
pub use self::text_recon::{MissingToken, TextRunsSection};
use crate::support::diagnostics::Severity;

/// Version of the `--report` JSON schema.
pub const REPORT_SCHEMA_VERSION: u32 = 1;

/// Reserved section for future fit/overflow checks; always `null` in v1.
#[derive(Debug, Clone, Serialize)]
pub struct FitSection {}

/// Full verification report (the `--report` JSON payload).
#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    /// Schema version of this payload.
    pub schema_version: u32,
    /// Check (a): frame-based text-run reconciliation.
    pub text_runs: TextRunsSection,
    /// Check (b): media / rels / content-types consistency.
    pub assets: AssetsSection,
    /// Check (c): spTree occlusion.
    pub occlusion: OcclusionSection,
    /// Check (d): same-color text-on-fill.
    pub contrast: ContrastSection,
    /// Check (e): duplicate shape text.
    pub duplicates: DuplicatesSection,
    /// Reserved for future fit/overflow checks (`null` in schema v1).
    pub fit: Option<FitSection>,
}

/// One human-facing finding derived from the report.
#[derive(Debug, Clone)]
pub struct Finding {
    /// ERROR findings drive exit code 2; WARN findings are advisory.
    pub severity: Severity,
    /// Which check produced the finding.
    pub check: &'static str,
    /// Human-readable description.
    pub message: String,
}

impl VerifyReport {
    /// Flatten all sections into severity-tagged findings (errors first).
    #[must_use]
    pub fn findings(&self) -> Vec<Finding> {
        let mut findings: Vec<Finding> = Vec::new();
        for missing in &self.text_runs.missing {
            findings.push(Finding {
                severity: Severity::Error,
                check: "text-runs",
                message: format!(
                    "text {token:?} claimed \u{d7}{claimed} by compiled page {page}, found \
                     \u{d7}{found} in exported XML",
                    token = missing.token,
                    claimed = missing.claimed,
                    page = missing.page,
                    found = missing.found,
                ),
            });
        }
        for message in &self.assets.errors {
            findings.push(Finding {
                severity: Severity::Error,
                check: "assets",
                message: message.clone(),
            });
        }
        for message in &self.occlusion.errors {
            findings.push(Finding {
                severity: Severity::Error,
                check: "occlusion",
                message: message.clone(),
            });
        }
        for message in &self.assets.warnings {
            findings.push(Finding {
                severity: Severity::Warn,
                check: "assets",
                message: message.clone(),
            });
        }
        for message in &self.contrast.warnings {
            findings.push(Finding {
                severity: Severity::Warn,
                check: "contrast",
                message: message.clone(),
            });
        }
        for message in &self.duplicates.warnings {
            findings.push(Finding {
                severity: Severity::Warn,
                check: "duplicates",
                message: message.clone(),
            });
        }
        findings
    }

    /// True when any ERROR-class finding exists (drives exit code 2).
    #[must_use]
    pub const fn has_errors(&self) -> bool {
        !self.text_runs.missing.is_empty()
            || !self.assets.errors.is_empty()
            || !self.occlusion.errors.is_empty()
    }

    /// Count of ERROR-class findings.
    #[must_use]
    pub const fn error_count(&self) -> usize {
        self.text_runs.missing.len()
            + self.assets.errors.len()
            + self.occlusion.errors.len()
    }

    /// Count of WARN-class findings.
    #[must_use]
    pub const fn warning_count(&self) -> usize {
        self.assets.warnings.len()
            + self.contrast.warnings.len()
            + self.duplicates.warnings.len()
    }

    /// Multi-line human summary of all checks and findings.
    #[must_use]
    pub fn render_human(&self) -> String {
        use std::fmt::Write as _;

        let mut out = String::new();
        let _ = writeln!(
            out,
            "  text-runs:  {}/{} claimed token occurrence(s) found across {} page(s) / {} slide(s)",
            self.text_runs.matched_tokens,
            self.text_runs.claimed_tokens,
            self.text_runs.pages,
            self.text_runs.slides,
        );
        let _ = writeln!(
            out,
            "  assets:     {} media part(s), {} rels part(s), {} error(s), {} warning(s)",
            self.assets.media_parts,
            self.assets.rels_parts,
            self.assets.errors.len(),
            self.assets.warnings.len(),
        );
        let _ = writeln!(
            out,
            "  occlusion:  {} slide(s) checked, {} error(s)",
            self.occlusion.slides_checked,
            self.occlusion.errors.len(),
        );
        let _ =
            writeln!(out, "  contrast:   {} warning(s)", self.contrast.warnings.len());
        let _ =
            writeln!(out, "  duplicates: {} warning(s)", self.duplicates.warnings.len());
        for finding in self.findings() {
            let _ = writeln!(
                out,
                "  {} [{}] {}",
                finding.severity.label(),
                finding.check,
                finding.message
            );
        }
        let _ = write!(
            out,
            "verify: {} error(s), {} warning(s)",
            self.error_count(),
            self.warning_count()
        );
        out
    }

    /// Pretty-printed JSON payload for `--report`.
    ///
    /// # Errors
    /// Returns an error if serialization fails (it cannot for these types,
    /// but the signature stays honest).
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("serializing verify report")
    }
}

/// Verify already-produced PPTX bytes against an already-compiled document.
///
/// The caller compiles the document the way it was exported (same world:
/// root, fonts, packages, inputs); tests use this directly to verify
/// doctored packages without touching the filesystem. `pages` are the
/// pages the deck was exported with ([`crate::PptxOptions::pages`]): only
/// their text is claimed.
///
/// # Errors
/// Returns an error if the PPTX bytes are not a readable zip archive.
pub fn verify_pptx_bytes(
    document: &PagedDocument,
    pptx_bytes: &[u8],
    pages: Option<&PageRanges>,
) -> Result<VerifyReport> {
    let package = package::PptxPackage::from_bytes(pptx_bytes)?;
    let inventory = text_recon::compiled_text_inventory(document, pages);
    let text_runs = text_recon::reconcile(&inventory, &package);
    let assets = assets::check_assets(&package);
    let slide_checks = slide_checks::check_slides(&package);
    Ok(VerifyReport {
        schema_version: REPORT_SCHEMA_VERSION,
        text_runs,
        assets,
        occlusion: slide_checks.occlusion,
        contrast: slide_checks.contrast,
        duplicates: slide_checks.duplicates,
        fit: None,
    })
}

/// Run only check (a) — frame-based claimed-vs-emitted text accounting —
/// against an already-compiled document.
///
/// This is the loss authority for `typst pptx export`'s exit code: the
/// exporter's report cannot know whether another export path carried a
/// piece of content, so its issues are warnings and this accounting decides
/// what was actually lost. Source tokens are never used — only compiled
/// frame nodes count.
///
/// `pages` are the pages the deck was exported with, as for
/// [`verify_pptx_bytes`].
///
/// # Errors
/// Returns an error if the PPTX bytes are not a readable zip archive.
pub fn text_accounting(
    document: &PagedDocument,
    pptx_bytes: &[u8],
    pages: Option<&PageRanges>,
) -> Result<TextRunsSection> {
    let package = package::PptxPackage::from_bytes(pptx_bytes)?;
    let inventory = text_recon::compiled_text_inventory(document, pages);
    Ok(text_recon::reconcile(&inventory, &package))
}
