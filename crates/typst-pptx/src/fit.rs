//! Whether a placeholder's text fits the placeholder's text area.
//!
//! A layout's placeholders have a fixed size. A fill longer than the
//! template's designer assumed overflows it in `PowerPoint`, and the PDF
//! preview doesn't show that when the deck template shrinks overflowing
//! text to fit it: the deck has the text at its own size ([`mod@crate::deck`]
//! writes each run's size before a scale around it). The check is
//! diagnostic only: it never changes the deck.
//!
//! - **Text area.** The layout placeholder's frame less its text insets
//!   (`<a:bodyPr>`'s, or `PowerPoint`'s defaults), where `PowerPoint` sets
//!   the text.
//! - **Measurement.** Each line as typst laid it out: its baseline, its
//!   right end, and its runs' sizes. Space above the first line counts, as
//!   it takes up the text area too. A line typst drew under a `scale` is
//!   measured at the text's own size, which the deck writes: its distance
//!   from the text area's corner divided by the scale. The deck template
//!   lays scaled text out wider, so the text's height at its own size,
//!   wrapped at the text area's width, is at least that: such a height is
//!   an estimate, printed with a `~`, and its overflow as "at least".
//! - **Thresholds.** A fill is reported when its text is taller than the
//!   text area by more than [`TOLERANCE`], or, when it is one line (a
//!   title), wider by more than that. Wrapped text is never wider than its
//!   column except for a word that doesn't break, which `PowerPoint` breaks
//!   anyway, so only one line's width counts.
//! - **Severity.** A warning ([`IssueKind::Fit`]), unless the fill asks for
//!   autofit (`autofit(...)`, a `pptx:phb:af=1` label): then `PowerPoint`
//!   shrinks it, and the report keeps it as [`IssueKind::FitShrink`]
//!   without a warning. The deck asks for shrink-on-overflow on every fill
//!   by default, but `PowerPoint` applies it only when the text is next
//!   edited, so the default stays a warning.
//! - **Estimate.** The largest size the text would fit at, by scaling: the
//!   size most of its characters are in, times the text area's height over
//!   the text's (and width over width, for one line too wide), rounded down
//!   to 0.5 pt. Text set smaller wraps a little shorter, so it may fit a
//!   little larger.

use std::collections::HashMap;

use crate::report::{Issue, IssueKind};

/// Overflow (in pt) below which text is taken to fit: rounding in the
/// frames and line metrics never adds up to more.
pub const TOLERANCE: f64 = 2.0;

/// typst's default top edge of a line, the font's cap height, in em: about
/// where its first line's text begins above the baseline.
const CAP_HEIGHT: f64 = 0.7;

/// A placeholder's text area, in pt on the slide.
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// One laid-out line of a fill, as typst drew it.
#[derive(Clone, Debug, Default)]
pub struct Line {
    /// Its baseline.
    pub baseline: f64,
    /// Where its text ends, without trailing whitespace.
    pub right: f64,
    /// The scale typst drew it at (1 for none).
    pub scale: f64,
    /// Its runs' own sizes (before the scale), each with its character count.
    pub sizes: Vec<(f64, usize)>,
}

impl Line {
    /// The largest size typst drew the line at, in pt.
    fn drawn_size(&self) -> f64 {
        self.sizes
            .iter()
            .map(|(size, _)| size * self.scale)
            .fold(0.0, f64::max)
    }
}

/// Text that doesn't fit its text area.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The text's extent at its own size, from the text area's corner.
    pub content_w: f64,
    pub content_h: f64,
    /// `content_h` was measured under a scale: a lower bound.
    pub estimated: bool,
    pub area_w: f64,
    pub area_h: f64,
    /// Which way it overflows by more than [`TOLERANCE`].
    pub taller: bool,
    pub wider: bool,
    /// The largest size it would fit at, by scaling, if known.
    pub fits_at: Option<f64>,
}

impl Fit {
    /// Measures `lines` against `area`: `None` when they fit, or there are
    /// none.
    pub fn check(area: Area, lines: &[Line]) -> Option<Self> {
        if lines.is_empty() {
            return None;
        }
        let scale = |line: &Line| if line.scale > 0.0 { line.scale } else { 1.0 };
        let estimated = lines.iter().any(|line| scale(line) < 1.0 - 1e-6);
        // Distances from the text area's corner, at the text's own size.
        let bottom = lines
            .iter()
            .map(|line| (line.baseline - area.top) / scale(line))
            .fold(f64::NEG_INFINITY, f64::max);
        let first = &lines[0];
        let above = ((area.top - (first.baseline - CAP_HEIGHT * first.drawn_size()))
            / scale(first))
        .max(0.0);
        let content_h = bottom.max(0.0) + above;
        let content_w = lines
            .iter()
            .map(|line| (line.right - area.left) / scale(line))
            .fold(0.0, f64::max);
        let taller = content_h - area.height > TOLERANCE;
        let wider = lines.len() == 1 && content_w - area.width > TOLERANCE;
        if !taller && !wider {
            return None;
        }
        let mut ratio = area.height / content_h;
        if wider {
            ratio = ratio.min(area.width / content_w);
        }
        let fits_at = dominant_size(lines)
            .filter(|size| *size > 0.0 && ratio > 0.0 && ratio < 1.0)
            .map(|size| (size * ratio * 2.0).floor() / 2.0);
        Some(Self {
            content_w,
            content_h,
            estimated,
            area_w: area.width,
            area_h: area.height,
            taller,
            wider,
            fits_at,
        })
    }

    /// "30pt taller", "60pt wider", or both. A height measured under a
    /// scale is a lower bound: "at least ~30pt taller".
    pub fn overflow(&self) -> String {
        let approx = if self.estimated { "at least ~" } else { "" };
        let taller = format!("{approx}{:.0}pt taller", self.content_h - self.area_h);
        let wider = format!("{:.0}pt wider", self.content_w - self.area_w);
        match (self.taller, self.wider) {
            (true, true) => format!("{taller}, {wider}"),
            (true, false) => taller,
            _ => wider,
        }
    }

    /// The fill's issue: a [`IssueKind::Fit`] warning, or with autofit
    /// asked for, a [`IssueKind::FitShrink`].
    pub fn issue(&self, slide: usize, placeholder: &str, autofit: bool) -> Issue {
        let fits = self
            .fits_at
            .map(|size| format!(" (fits at ~{size}pt, estimate)"))
            .unwrap_or_default();
        let approx = if self.estimated { "~" } else { "" };
        let head = format!(
            "fill '{placeholder}' content is {:.0}\u{d7}{approx}{:.0}pt but the placeholder \
             text area is {:.0}\u{d7}{:.0}pt ({})",
            self.content_w,
            self.content_h,
            self.area_w,
            self.area_h,
            self.overflow(),
        );
        if autofit {
            Issue::new(
                slide,
                IssueKind::FitShrink,
                format!(
                    "{head}; autofit requested; PowerPoint will shrink the text{fits}"
                ),
            )
        } else {
            Issue::new(
                slide,
                IssueKind::Fit,
                format!(
                    "{head}; PowerPoint will clip or overflow it \u{2014} shorten the \
                     content, reduce the font size, or wrap the fill in autofit(...){fits}"
                ),
            )
        }
    }
}

/// The size most of the characters are in, in pt (the larger on a tie).
fn dominant_size(lines: &[Line]) -> Option<f64> {
    let mut by_size: HashMap<u64, usize> = HashMap::new();
    for (size, chars) in lines.iter().flat_map(|line| &line.sizes) {
        let key = ((size * 10.0).round() / 10.0).to_bits();
        *by_size.entry(key).or_default() += chars;
    }
    by_size
        .into_iter()
        .max_by(|(a_size, a), (b_size, b)| {
            a.cmp(b)
                .then(f64::from_bits(*a_size).total_cmp(&f64::from_bits(*b_size)))
        })
        .map(|(size, _)| f64::from_bits(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f64, height: f64) -> Area {
        Area { left: 0.0, top: 0.0, width, height }
    }

    /// `count` lines of `size` pt text, `pitch` apart, the last ending at
    /// `bottom`, `width` wide.
    fn lines(count: usize, size: f64, pitch: f64, bottom: f64, width: f64) -> Vec<Line> {
        (0..count)
            .map(|i| Line {
                baseline: bottom - pitch * (count - 1 - i) as f64,
                right: width,
                scale: 1.0,
                sizes: vec![(size, 40)],
            })
            .collect()
    }

    #[test]
    fn content_within_tolerance_is_not_reported() {
        assert_eq!(
            Fit::check(area(700.0, 300.0), &lines(8, 18.0, 30.0, 301.5, 690.0)),
            None
        );
        assert_eq!(Fit::check(area(700.0, 300.0), &[]), None);
    }

    #[test]
    fn taller_content_reports_height_overflow_and_scaled_estimate() {
        let fit = Fit::check(area(700.0, 230.0), &lines(12, 18.0, 21.0, 260.0, 412.0))
            .expect("30pt of overflow must be reported");
        assert!(fit.taller && !fit.wider && !fit.estimated);
        assert_eq!(fit.overflow(), "30pt taller");
        // 18 × (230 / 260) = 15.92, rounded down to 0.5 pt.
        assert_eq!(fit.fits_at, Some(15.5));
    }

    #[test]
    fn width_overflow_only_counts_for_one_line() {
        let single = Fit::check(area(700.0, 53.0), &lines(1, 37.0, 0.0, 44.0, 760.0))
            .expect("a one-line title wider than its text area must be reported");
        assert!(single.wider && !single.taller);
        assert_eq!(single.overflow(), "60pt wider");
        // 37 × (700 / 760) = 34.08, rounded down to 34.
        assert_eq!(single.fits_at, Some(34.0));

        // Wrapped text is never wider than its column but for a word that
        // doesn't break, which PowerPoint breaks anyway.
        assert_eq!(
            Fit::check(area(700.0, 300.0), &lines(3, 18.0, 30.0, 200.0, 760.0)),
            None
        );
    }

    #[test]
    fn space_above_the_text_counts() {
        // `v(400pt) X` in a 300 pt text area: X is off the slide.
        let fit = Fit::check(area(700.0, 300.0), &lines(1, 18.0, 0.0, 413.0, 12.0))
            .expect("a line below the text area must be reported");
        assert!(fit.taller);
        assert!((fit.content_h - 413.0).abs() < 0.01, "{}", fit.content_h);
    }

    #[test]
    fn text_above_the_text_area_counts() {
        // Text centred in a box too short for it starts above the area.
        let lines = lines(4, 20.0, 24.0, 60.0, 300.0);
        let fit = Fit::check(area(700.0, 40.0), &lines).expect("overflow");
        // 60 below the top, and the first line's cap height (14) above
        // its baseline at -12: 26 above.
        assert!((fit.content_h - 86.0).abs() < 0.01, "{}", fit.content_h);
    }

    #[test]
    fn scaled_text_is_measured_at_its_own_size() {
        // The deck template shrank the text to 50% to fit 300 pt; the deck
        // writes it at 28 pt, twice as tall at least.
        let scaled: Vec<Line> = lines(10, 28.0, 14.0 * 1.2, 296.0, 800.0)
            .into_iter()
            .map(|line| Line { scale: 0.5, ..line })
            .collect();
        let fit = Fit::check(area(814.0, 300.0), &scaled).expect("overflow");
        assert!(fit.taller && fit.estimated);
        assert!((fit.content_h - 592.0).abs() < 0.01, "{}", fit.content_h);
        assert!(
            fit.overflow().starts_with("at least ~292pt taller"),
            "{}",
            fit.overflow()
        );
        // 28 × 300 / 592 = 14.19.
        assert_eq!(fit.fits_at, Some(14.0));
    }

    #[test]
    fn the_estimate_uses_the_size_most_text_is_in() {
        let mut lines = lines(2, 18.0, 300.0, 400.0, 100.0);
        lines[0].sizes = vec![(24.0, 5), (18.0, 3)];
        lines[1].sizes = vec![(18.0, 120)];
        assert_eq!(dominant_size(&lines), Some(18.0));
    }

    #[test]
    fn messages() {
        let fit =
            Fit::check(area(700.0, 230.0), &lines(12, 18.0, 21.0, 260.0, 412.0)).unwrap();
        let warn = fit.issue(3, "body", false);
        assert_eq!(warn.kind, IssueKind::Fit);
        assert_eq!(warn.slide, 3);
        assert_eq!(
            warn.message,
            "fill 'body' content is 412\u{d7}260pt but the placeholder text area is \
             700\u{d7}230pt (30pt taller); PowerPoint will clip or overflow it \u{2014} \
             shorten the content, reduce the font size, or wrap the fill in autofit(...) \
             (fits at ~15.5pt, estimate)"
        );
        let info = fit.issue(3, "body", true);
        assert_eq!(info.kind, IssueKind::FitShrink);
        assert!(
            info.message
                .ends_with("(30pt taller); autofit requested; PowerPoint will shrink the text (fits at ~15.5pt, estimate)"),
            "{}",
            info.message
        );
    }
}
