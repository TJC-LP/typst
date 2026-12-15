//! Shared table row-height rendering model.
//!
//! `PowerPoint` treats `<a:tr h="...">` as a *minimum*: rows always grow to
//! fit their content. Everything this converter knows about a row's eventual
//! rendered height therefore comes from one model — the row's largest font
//! at single line spacing, plus the default top and bottom cell insets —
//! shared by the graphic-frame extent estimate
//! (`output::ooxml::lower::estimate_table_frame_height`) and the emitted
//! per-row `<a:tr h>` floor, so the two can never drift apart.

/// `PowerPoint`'s single line spacing, in em.
const SINGLE_LINE: f64 = 1.2;

/// The top plus bottom insets of a cell that sets none: OOXML's default of
/// 0.05 in each.
pub const DEFAULT_CELL_INSETS_Y_PT: f64 = 2.0 * 3.6;

/// The height `PowerPoint` renders a single-line row at: the row's largest
/// font at single line spacing, plus the default top and bottom insets.
/// 9pt text → 18pt rows.
#[must_use]
pub fn single_line_row_height_pt(max_font_pt: f64) -> f64 {
    max_font_pt * SINGLE_LINE + DEFAULT_CELL_INSETS_Y_PT
}

/// Estimate the height `PowerPoint` will render a table row at.
///
/// `min_h_pt` is the authored `<a:tr h>` minimum (0 when unspecified);
/// `max_font_pt` is the largest run font size across the row's cells (0 when
/// no run declares one); `insets_y_pt` the largest top plus bottom inset of
/// its cells ([`DEFAULT_CELL_INSETS_Y_PT`] for a cell that sets none).
/// Without a font signal the authored minimum is the only information
/// available.
#[must_use]
pub fn estimated_row_render_height_pt(
    min_h_pt: f64,
    max_font_pt: f64,
    insets_y_pt: f64,
) -> f64 {
    if max_font_pt > 0.0 {
        min_h_pt.max(max_font_pt * SINGLE_LINE + insets_y_pt)
    } else {
        min_h_pt
    }
}

/// Resolve the `<a:tr h>` minimum the writer emits for a row.
///
/// An author-specified row height (a fixed `rows:` track, `> 0`) is emitted
/// verbatim — explicit `rows:` stays exact. Otherwise the row falls to the
/// height of a single line ([`single_line_row_height_pt`]), so a table with
/// no `rows:` spec renders single-line rows instead of collapsing to a
/// near-zero minimum. With neither an authored
/// minimum nor a font signal, `fallback_pt` (the writer's frame-derived
/// estimate) is used.
#[must_use]
pub fn emitted_row_min_height_pt(
    authored_min_pt: f64,
    max_font_pt: f64,
    fallback_pt: f64,
) -> f64 {
    if authored_min_pt > 0.0 {
        authored_min_pt
    } else if max_font_pt > 0.0 {
        single_line_row_height_pt(max_font_pt)
    } else {
        fallback_pt
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DEFAULT_CELL_INSETS_Y_PT, emitted_row_min_height_pt,
        estimated_row_render_height_pt,
    };

    #[test]
    fn a_rows_own_insets_set_its_height() {
        // 9pt text in cells with 0.27pt top and no bottom inset: 11.07pt,
        // not the 18pt of the default insets; an authored 10.4pt minimum
        // grows to it.
        let h = estimated_row_render_height_pt(10.4, 9.0, 0.27);
        assert!((h - 11.07).abs() < 1e-9, "{h}");
        let h = estimated_row_render_height_pt(12.0, 9.0, 0.27);
        assert!((h - 12.0).abs() < 1e-9, "{h}");
    }

    #[test]
    fn font_signal_sets_the_single_line_row_height() {
        // 24pt font → 24 × 1.2 + 7.2 = 36pt row, larger than a 30pt authored
        // minimum.
        let h = estimated_row_render_height_pt(30.0, 24.0, DEFAULT_CELL_INSETS_Y_PT);
        assert!((h - 36.0).abs() < 1e-9, "{h}");
    }

    #[test]
    fn nine_point_text_renders_an_eighteen_point_row() {
        // 9pt × 1.2 + 2 × 3.6pt insets = 18pt.
        let h = estimated_row_render_height_pt(0.0, 9.0, DEFAULT_CELL_INSETS_Y_PT);
        assert!((h - 18.0).abs() < 1e-9, "{h}");
    }

    #[test]
    fn authored_minimum_dominates_small_fonts() {
        let h = estimated_row_render_height_pt(120.0, 10.0, DEFAULT_CELL_INSETS_Y_PT);
        assert!((h - 120.0).abs() < f64::EPSILON);
    }

    #[test]
    fn no_font_signal_keeps_the_minimum() {
        let h = estimated_row_render_height_pt(24.0, 0.0, DEFAULT_CELL_INSETS_Y_PT);
        assert!((h - 24.0).abs() < f64::EPSILON);
    }

    #[test]
    fn emitted_min_keeps_explicit_row_height_exact() {
        // A fixed `rows:` track below the font floor stays exact — PowerPoint
        // grows the row to fit at render time.
        let h = emitted_row_min_height_pt(10.0, 9.0, 0.0);
        assert!((h - 10.0).abs() < f64::EPSILON);
    }

    #[test]
    fn emitted_min_floors_default_rows_to_the_font_height() {
        // No authored minimum → 9pt text floors to 18pt.
        let h = emitted_row_min_height_pt(0.0, 9.0, 5.0);
        assert!((h - 18.0).abs() < 1e-9, "{h}");
    }

    #[test]
    fn emitted_min_uses_fallback_without_authored_or_font_signal() {
        let h = emitted_row_min_height_pt(0.0, 0.0, 42.0);
        assert!((h - 42.0).abs() < f64::EPSILON);
    }
}
