//! What the export couldn't carry over as typst drew it. Every case is an
//! issue with its slide and a message, and each kind has an [`Impact`]:
//! content the deck lost, content it shows differently, or text
//! `PowerPoint` sets a little differently. The CLI prints the first two as
//! warnings ([`crate::export`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Serialize;
use typst::diag::SourceDiagnostic;
use typst::ecow::{EcoString, EcoVec, eco_format};
use typst::syntax::Span;

/// The issues a warning lists, one hint each, before it counts the rest.
const EXAMPLES: usize = 5;
/// The slides a warning names before it counts the rest.
const SLIDES: usize = 8;

/// The kinds of things the deck shows differently from typst, or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IssueKind {
    /// A text box's lines land away from typst's in `PowerPoint`: a text box
    /// has one line spacing for all its lines (a direct text box single
    /// spacing, 1.2 × the font size), and typst spaced them unevenly.
    LineSpacing,
    /// A bullet's wrapped lines start under the bullet in typst; a `PowerPoint`
    /// bullet hangs them under the text.
    HangingIndent,
    /// typst drew a face a deck can't name: not a regular, bold or italic
    /// member of a family (a variable font's instance, a light face of a
    /// family that names its faces by weight).
    Face,
    /// typst spaced the letters (tracking); the deck model has no character
    /// spacing.
    Tracking,
    /// typst set the spaces between words wider or narrower than the font's
    /// (`text(spacing: ..)`); `PowerPoint` uses the font's.
    WordSpacing,
    /// typst set text off its line's baseline (`text(baseline: ..)`); the
    /// deck sets it on the baseline.
    Baseline,
    /// A bullet `PowerPoint` draws differently from typst's marker: in the
    /// text's colour and size, cut to one character, or not at all (the
    /// small squares, on `PowerPoint` for Mac).
    Bullet,
    /// A numbered list `PowerPoint` can't number as typst did.
    Numbering,
    /// A justified paragraph split at a forced line break.
    ForcedBreak,
    /// Justified lines that end further right than typst's.
    Justify,
    /// A hyphen typst added where it hyphenated a word.
    Hyphenation,
    /// Horizontal space inside a line that `PowerPoint` closes up (hidden
    /// text, `h()`, an empty inline box).
    Gap,
    /// A highlight, an overline, or an underline or strikethrough drawn in a
    /// stroke of its own, drawn as a separate shape.
    Decoration,
    /// A link the deck leaves off: one to a place inside the document.
    Link,
    /// An equation, exported as its glyphs.
    Math,
    /// A text stroke.
    TextStroke,
    /// A fill that isn't a solid opaque colour.
    Fill,
    /// A stroke the deck draws differently (dashes).
    Stroke,
    /// Rotated, skewed or unevenly scaled content.
    Transform,
    /// Content a clip cuts in typst; the deck shows all of it.
    Clip,
    /// Drawn as a picture by typst-render (curves, gradients, SVG images).
    Rasterized,
    /// A page whose size differs from the first page's.
    PageSize,
    /// Something that could not be exported at all.
    Dropped,
    /// A labelled placeholder whose content stays in text boxes where typst
    /// drew it: the layout has no such text placeholder, or it holds shapes,
    /// pictures or a table as well as text.
    Placeholder,
    /// A table drawn as shapes and text boxes, not a `PowerPoint` table:
    /// one whose cells hold shapes, pictures or another table.
    Table,
    /// A placeholder's table continued on further slides, more than typst's
    /// one page: typst lays a placeholder's content out on one page, past the
    /// placeholder if it is long.
    Continued,
    /// A placeholder's table taller than its placeholder that can't continue
    /// on further slides, running past the placeholder.
    Overflow,
    /// A chart drawn as its preview, a picture, not a `PowerPoint` chart
    /// (one whose data its label doesn't carry), or written without
    /// options it can't carry.
    Chart,
    /// An EMF or WMF picture drawn as its preview, a picture typst drew,
    /// not as its own file: its label carries no file, or one that isn't
    /// of its format, or the preview is drawn rotated, skewed or reflected.
    Media,
    /// A dictionary template the deck can't be on, or whose art its master
    /// can't carry; or a template file's layout that can't be read, or a
    /// relationship to a part the deck doesn't carry, left out.
    Template,
    /// A placeholder's text, at the size the deck writes it, taller than
    /// the placeholder's text area (or, on one line, wider): `PowerPoint`
    /// shows it overflowing the placeholder.
    Fit,
    /// The same, in a placeholder that asks for autofit: `PowerPoint`
    /// shrinks the text to fit.
    FitShrink,
    /// Text in a size `PowerPoint` doesn't have (below 1 pt or above
    /// 4000 pt), set at the nearest one it has.
    FontSize,
    /// Control characters in text, which XML can't hold: left out.
    Character,
}

/// How much an issue changes what the deck shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Impact {
    /// Text `PowerPoint` sets a little differently from typst: its line
    /// spacing, bullets, hyphens and spaces. Nearly every deck has some;
    /// they are in the report but not printed as warnings.
    Minor,
    /// The deck shows it, but not as typst drew it: a picture where typst
    /// drew shapes, text boxes where the layout has a placeholder, styling
    /// left off or approximated.
    Degraded,
    /// Content the deck doesn't have at all.
    Lost,
}

impl IssueKind {
    /// How much an issue of this kind changes what the deck shows.
    pub fn impact(self) -> Impact {
        match self {
            Self::Dropped => Impact::Lost,
            Self::Face
            | Self::Numbering
            | Self::Decoration
            | Self::Link
            | Self::Math
            | Self::TextStroke
            | Self::Fill
            | Self::Stroke
            | Self::Transform
            | Self::Clip
            | Self::Rasterized
            | Self::PageSize
            | Self::Placeholder
            | Self::Table
            | Self::Continued
            | Self::Overflow
            | Self::Chart
            | Self::Media
            | Self::Template
            | Self::Fit
            | Self::FontSize
            | Self::Character => Impact::Degraded,
            Self::LineSpacing
            | Self::HangingIndent
            | Self::Tracking
            | Self::WordSpacing
            | Self::Baseline
            | Self::Bullet
            | Self::ForcedBreak
            | Self::Justify
            | Self::Hyphenation
            | Self::Gap
            | Self::FitShrink => Impact::Minor,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::LineSpacing => "line-spacing",
            Self::HangingIndent => "hanging-indent",
            Self::Face => "face",
            Self::Tracking => "tracking",
            Self::WordSpacing => "word-spacing",
            Self::Baseline => "baseline",
            Self::Bullet => "bullet",
            Self::Numbering => "numbering",
            Self::ForcedBreak => "forced-break",
            Self::Justify => "justify",
            Self::Hyphenation => "hyphenation",
            Self::Gap => "gap",
            Self::Decoration => "decoration",
            Self::Link => "link",
            Self::Math => "math",
            Self::TextStroke => "text-stroke",
            Self::Fill => "fill",
            Self::Stroke => "stroke",
            Self::Transform => "transform",
            Self::Clip => "clip",
            Self::Rasterized => "rasterized",
            Self::PageSize => "page-size",
            Self::Dropped => "dropped",
            Self::Placeholder => "placeholder",
            Self::Table => "table",
            Self::Continued => "continued",
            Self::Overflow => "overflow",
            Self::Chart => "chart",
            Self::Media => "media",
            Self::Template => "template",
            Self::Fit => "fit",
            Self::FitShrink => "fit-autofit",
            Self::FontSize => "font-size",
            Self::Character => "character",
        }
    }

    /// What the deck shows instead, in one line.
    pub fn summary(self) -> &'static str {
        match self {
            Self::LineSpacing => {
                "PowerPoint spaces a text box's lines evenly (a direct text box's at 1.2 x the font size), not as typst did"
            }
            Self::HangingIndent => {
                "wrapped lines of a bullet hang under its text, not under the bullet as typst drew them"
            }
            Self::Face => {
                "text in a face the deck can't name as typst drew it; PowerPoint draws another"
            }
            Self::Tracking => {
                "letter spacing dropped (the deck model has no character spacing)"
            }
            Self::WordSpacing => {
                "word spacing dropped: PowerPoint uses the font's spaces"
            }
            Self::Baseline => "text set off its line's baseline drawn on the baseline",
            Self::Bullet => {
                "bullet in the text's colour and size, cut to one character, or not drawn by PowerPoint for Mac"
            }
            Self::Numbering => "numbered list numbered differently",
            Self::ForcedBreak => "justified paragraph split at a forced line break",
            Self::Justify => "justified lines end further right than typst's",
            Self::Hyphenation => "hyphen at a hyphenated line end may not be drawn",
            Self::Gap => "space inside a line closed up",
            Self::Decoration => {
                "highlight, overline, or underline or strikethrough in its own stroke, drawn as a separate shape"
            }
            Self::Link => "link left off; the text stays",
            Self::Math => {
                "equation exported as plain glyphs, without typst's math layout"
            }
            Self::TextStroke => "text stroke dropped",
            Self::Fill => "fill approximated with one opaque colour",
            Self::Stroke => "stroke approximated",
            Self::Transform => "rotation or skew dropped",
            Self::Clip => "clipped content shown in full",
            Self::Rasterized => "drawn as a picture, which PowerPoint can't edit",
            Self::PageSize => "slide size differs from typst's page",
            Self::Dropped => "not exported",
            Self::Placeholder => {
                "placeholder content in text boxes where typst drew it, not in the layout's placeholder"
            }
            Self::Table => "table drawn as shapes and text boxes, not a PowerPoint table",
            Self::Continued => {
                "placeholder table continued on further slides of its layout, its header rows on each"
            }
            Self::Overflow => {
                "placeholder table that can't continue on further slides runs past its placeholder"
            }
            Self::Chart => {
                "chart drawn as a picture of it, or without options the chart can't carry"
            }
            Self::Media => "EMF or WMF picture drawn as its preview, not its own file",
            Self::Template => "template read in part",
            Self::Fit => {
                "placeholder text larger than its text area; PowerPoint will clip or overflow it"
            }
            Self::FitShrink => {
                "placeholder text larger than its text area; autofit requested, PowerPoint shrinks it"
            }
            Self::FontSize => {
                "text below 1 pt or above 4000 pt, set at the nearest size PowerPoint has"
            }
            Self::Character => "control characters left out of the text",
        }
    }
}

/// One thing the deck shows differently from typst.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Issue {
    pub slide: usize,
    pub kind: IssueKind,
    pub message: String,
}

impl Issue {
    pub fn new(slide: usize, kind: IssueKind, message: impl Into<String>) -> Self {
        Self { slide, kind, message: message.into() }
    }
}

/// What one slide holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SlideReport {
    pub slide: usize,
    /// Text boxes, paragraphs in them, and of those, bulleted and numbered
    /// ones; lines across all paragraphs.
    pub text_boxes: usize,
    pub paragraphs: usize,
    pub bullets: usize,
    pub numbered: usize,
    pub lines: usize,
    pub shapes: usize,
    pub pictures: usize,
    /// Tables, written as `PowerPoint` tables.
    pub tables: usize,
    /// Charts, written as `PowerPoint` charts.
    pub charts: usize,
    /// The layout's placeholders the slide's text went into (on a
    /// template).
    pub placeholders: usize,
    /// Placeholders carrying the deck template's slide label and what
    /// they drew, for telling which text boxes came from which when their
    /// content stays in text boxes.
    pub regions: Vec<RegionReport>,
}

/// A labelled placeholder's extent on the page, `[x, y, w, h]` in pt.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionReport {
    pub name: String,
    pub label: String,
    pub bounds: [f64; 4],
}

/// The export's report.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Report {
    pub slides: Vec<SlideReport>,
    pub issues: Vec<Issue>,
    /// The template package's version stamp, when it isn't the version
    /// this exporter reads ([`crate::PACKAGE_VERSION`]).
    pub package_version: Option<VersionSkew>,
}

/// A template package stamped with a version other than the one this
/// exporter reads: the labels it writes may not be the ones the exporter
/// expects.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VersionSkew {
    /// The version the package stamped on the document.
    pub stamped: String,
    /// The version this exporter reads ([`crate::PACKAGE_VERSION`]).
    pub expected: String,
}

impl VersionSkew {
    /// The skew in one line.
    pub fn message(&self) -> String {
        format!(
            "the template package is version {}, but this exporter reads version {}",
            self.stamped, self.expected
        )
    }
}

impl Report {
    /// Issues by kind, with counts, for printing.
    pub fn by_kind(&self) -> BTreeMap<IssueKind, Vec<&Issue>> {
        let mut out: BTreeMap<IssueKind, Vec<&Issue>> = BTreeMap::new();
        for issue in &self.issues {
            out.entry(issue.kind).or_default().push(issue);
        }
        out
    }

    /// A short, human-readable summary: what the deck holds, then each kind
    /// of issue with a count and its first examples.
    pub fn summary(&self, examples: usize) -> String {
        let total =
            |f: fn(&SlideReport) -> usize| self.slides.iter().map(f).sum::<usize>();
        let mut out = format!(
            "{} slides: {} text boxes ({} paragraphs, {} bulleted, {} numbered, {} lines), {} shapes, {} pictures, {} tables, {} charts\n",
            self.slides.len(),
            total(|s| s.text_boxes),
            total(|s| s.paragraphs),
            total(|s| s.bullets),
            total(|s| s.numbered),
            total(|s| s.lines),
            total(|s| s.shapes),
            total(|s| s.pictures),
            total(|s| s.tables),
            total(|s| s.charts),
        );
        if let Some(skew) = &self.package_version {
            let _ = writeln!(out, "{}", skew.message());
        }
        let kinds = self.by_kind();
        if kinds.is_empty() {
            out.push_str("everything exported as typst drew it\n");
            return out;
        }
        out.push_str("not exported as typst drew it:\n");
        for (kind, issues) in &kinds {
            let slides: std::collections::BTreeSet<usize> =
                issues.iter().map(|i| i.slide).collect();
            let _ = writeln!(
                out,
                "  {:<15} {} on {} slide{}: {}",
                kind.name(),
                issues.len(),
                slides.len(),
                if slides.len() == 1 { "" } else { "s" },
                kind.summary()
            );
            for issue in issues.iter().take(examples) {
                let _ = writeln!(out, "      slide {}: {}", issue.slide, issue.message);
            }
            if issues.len() > examples {
                let _ = writeln!(out, "      ... and {} more", issues.len() - examples);
            }
        }
        out
    }

    /// The report as warnings, for a caller that prints typst's
    /// diagnostics: a package version other than the one this exporter
    /// reads; each piece of content the deck lost, one warning each; each
    /// placeholder whose text doesn't fit it ([`IssueKind::Fit`]), one
    /// warning each; and each other kind of content it shows differently,
    /// one warning per kind that names its slides and has the first issues
    /// as hints. What text `PowerPoint` sets a little differently
    /// ([`Impact::Minor`]) isn't warned about.
    pub fn warnings(&self) -> EcoVec<SourceDiagnostic> {
        let mut out = EcoVec::new();
        if let Some(skew) = &self.package_version {
            out.push(
                SourceDiagnostic::warning(
                    Span::detached(),
                    eco_format!("PowerPoint export: {}", skew.message()),
                )
                .with_hint(
                    "the labels it writes may be read differently; use the template \
                     package version this exporter reads",
                ),
            );
        }
        for issue in self.issues.iter().filter(|i| i.kind.impact() == Impact::Lost) {
            out.push(
                SourceDiagnostic::warning(
                    Span::detached(),
                    eco_format!(
                        "PowerPoint export, slide {}: content lost: {}",
                        issue.slide,
                        issue.message
                    ),
                )
                .with_hint("the slide is written without it"),
            );
        }
        for issue in self.issues.iter().filter(|i| i.kind == IssueKind::Fit) {
            out.push(SourceDiagnostic::warning(
                Span::detached(),
                eco_format!(
                    "PowerPoint export, slide {}: {}",
                    issue.slide,
                    issue.message
                ),
            ));
        }
        for (kind, issues) in self.by_kind() {
            if kind.impact() != Impact::Degraded || kind == IssueKind::Fit {
                continue;
            }
            let slides: BTreeSet<usize> = issues.iter().map(|i| i.slide).collect();
            let count = match issues.len() {
                1 => EcoString::new(),
                n => eco_format!(" ({n} times)"),
            };
            let mut warning = SourceDiagnostic::warning(
                Span::detached(),
                eco_format!(
                    "PowerPoint export, {}: {}{count}",
                    slide_list(&slides),
                    kind.summary()
                ),
            );
            for issue in issues.iter().take(EXAMPLES) {
                warning.hint(eco_format!("slide {}: {}", issue.slide, issue.message));
            }
            if issues.len() > EXAMPLES {
                warning.hint(eco_format!("and {} more", issues.len() - EXAMPLES));
            }
            out.push(warning);
        }
        out
    }
}

/// "slide 3", "slides 2 and 5", "slides 1, 2 and 7", and past [`SLIDES`]
/// slides, "slides 1, 2, .., 8 and 4 more".
fn slide_list(slides: &BTreeSet<usize>) -> EcoString {
    let numbers: Vec<String> = slides.iter().take(SLIDES).map(usize::to_string).collect();
    let more = slides.len().saturating_sub(SLIDES);
    match (numbers.as_slice(), more) {
        ([one], 0) => eco_format!("slide {one}"),
        ([init @ .., last], 0) => eco_format!("slides {} and {last}", init.join(", ")),
        (all, more) => eco_format!("slides {} and {more} more", all.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use typst::diag::Severity;

    use super::*;

    fn report(issues: Vec<Issue>) -> Report {
        Report { issues, ..Report::default() }
    }

    /// Each warning's message and hints, in order.
    fn printed(report: &Report) -> Vec<(String, Vec<String>)> {
        report
            .warnings()
            .iter()
            .map(|w| {
                assert_eq!(w.severity, Severity::Warning);
                assert!(w.span.is_detached());
                (w.message.to_string(), w.hints.iter().map(|h| h.v.to_string()).collect())
            })
            .collect()
    }

    #[test]
    fn every_kind_has_an_impact() {
        // Only what the deck doesn't have is lost; spacing, bullets and
        // hyphens are minor; the rest is degraded.
        assert_eq!(IssueKind::Dropped.impact(), Impact::Lost);
        for kind in [IssueKind::LineSpacing, IssueKind::Bullet, IssueKind::Hyphenation] {
            assert_eq!(kind.impact(), Impact::Minor, "{kind:?}");
        }
        for kind in [
            IssueKind::Rasterized,
            IssueKind::Placeholder,
            IssueKind::Table,
            IssueKind::Chart,
            IssueKind::Template,
            IssueKind::Link,
        ] {
            assert_eq!(kind.impact(), Impact::Degraded, "{kind:?}");
        }
    }

    #[test]
    fn a_clean_report_warns_about_nothing() {
        assert!(Report::default().warnings().is_empty());
        // Minor issues stay in the report but aren't printed.
        let minor = report(vec![
            Issue::new(1, IssueKind::LineSpacing, "\"Revenue\": line 2 lands +1.0 pt"),
            Issue::new(2, IssueKind::HangingIndent, "a bullet"),
        ]);
        assert!(minor.warnings().is_empty());
    }

    #[test]
    fn lost_content_is_one_warning_each() {
        let report = report(vec![
            Issue::new(4, IssueKind::Dropped, "a gradient could not be drawn: too large"),
            Issue::new(6, IssueKind::Dropped, "an image could not be drawn: bad data"),
        ]);
        assert_eq!(
            printed(&report),
            [
                (
                    "PowerPoint export, slide 4: content lost: a gradient could not be drawn: too large".into(),
                    vec!["the slide is written without it".to_string()],
                ),
                (
                    "PowerPoint export, slide 6: content lost: an image could not be drawn: bad data".into(),
                    vec!["the slide is written without it".to_string()],
                ),
            ]
        );
    }

    #[test]
    fn degraded_content_is_one_warning_per_kind() {
        let report = report(vec![
            Issue::new(2, IssueKind::Rasterized, "a curve: drawn as a picture"),
            Issue::new(5, IssueKind::Rasterized, "a gradient: drawn as a picture"),
            Issue::new(5, IssueKind::Rasterized, "an SVG image: drawn as a picture"),
            Issue::new(
                3,
                IssueKind::Table,
                "a table stays as typst drew it: it holds another table",
            ),
            Issue::new(3, IssueKind::LineSpacing, "minor"),
        ]);
        assert_eq!(
            printed(&report),
            [
                (
                    "PowerPoint export, slides 2 and 5: drawn as a picture, which PowerPoint can't edit (3 times)".into(),
                    vec![
                        "slide 2: a curve: drawn as a picture".to_string(),
                        "slide 5: a gradient: drawn as a picture".into(),
                        "slide 5: an SVG image: drawn as a picture".into(),
                    ],
                ),
                (
                    "PowerPoint export, slide 3: table drawn as shapes and text boxes, not a PowerPoint table".into(),
                    vec!["slide 3: a table stays as typst drew it: it holds another table".to_string()],
                ),
            ]
        );
    }

    #[test]
    fn long_lists_are_cut_short() {
        let report = report(
            (1..=12)
                .map(|slide| {
                    Issue::new(slide, IssueKind::Placeholder, format!("p{slide}"))
                })
                .collect(),
        );
        let warnings = printed(&report);
        let (message, hints) = &warnings[0];
        assert_eq!(
            message,
            "PowerPoint export, slides 1, 2, 3, 4, 5, 6, 7, 8 and 4 more: placeholder content \
             in text boxes where typst drew it, not in the layout's placeholder (12 times)"
        );
        assert_eq!(hints.len(), EXAMPLES + 1);
        assert_eq!(hints[0], "slide 1: p1");
        assert_eq!(hints[EXAMPLES], "and 7 more");
    }

    #[test]
    fn each_fill_that_doesnt_fit_is_a_warning() {
        let report = report(vec![
            Issue::new(2, IssueKind::Fit, "fill 'body' content is 1x2pt"),
            Issue::new(2, IssueKind::FitShrink, "fill 'title' content is 3x4pt"),
            Issue::new(4, IssueKind::Fit, "fill 'title' content is 5x6pt"),
        ]);
        assert_eq!(
            printed(&report),
            [
                (
                    "PowerPoint export, slide 2: fill 'body' content is 1x2pt".into(),
                    vec![]
                ),
                (
                    "PowerPoint export, slide 4: fill 'title' content is 5x6pt".into(),
                    vec![]
                ),
            ]
        );
        // With autofit asked for, it is in the report but not warned about.
        assert_eq!(IssueKind::FitShrink.impact(), Impact::Minor);
        assert!(report.summary(3).contains("fit-autofit"));
    }

    #[test]
    fn slide_lists() {
        let list = |slides: &[usize]| slide_list(&slides.iter().copied().collect());
        assert_eq!(list(&[3]), "slide 3");
        assert_eq!(list(&[2, 5]), "slides 2 and 5");
        assert_eq!(list(&[1, 2, 7]), "slides 1, 2 and 7");
        assert_eq!(
            list(&(1..=9).collect::<Vec<_>>()),
            "slides 1, 2, 3, 4, 5, 6, 7, 8 and 1 more"
        );
    }

    #[test]
    fn a_version_skew_warns_first() {
        let report = Report {
            issues: vec![Issue::new(1, IssueKind::Dropped, "x")],
            package_version: Some(VersionSkew {
                stamped: "0.0.0-stale".into(),
                expected: "1.0.0".into(),
            }),
            ..Report::default()
        };
        let warnings = printed(&report);
        assert_eq!(warnings.len(), 2);
        assert_eq!(
            warnings[0].0,
            "PowerPoint export: the template package is version 0.0.0-stale, but this \
             exporter reads version 1.0.0"
        );
        assert!(report.summary(3).contains("0.0.0-stale"));
    }
}
