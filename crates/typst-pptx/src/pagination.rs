//! Continues a placeholder's table on further slides.
//!
//! A deck template places a placeholder's content, and placed content never
//! breaks across pages: a long table runs past its placeholder, and off the
//! page. The deck gives such a table the slides it should have had instead:
//! its body rows go onto as many slides of the same layout as they need,
//! each slide with the table's header rows again and the slide's other
//! placeholder fills (its title). What typst drew outside the placeholders
//! stays on the first of them.
//!
//! A table continues when `PowerPoint`'s rows are taller than the room
//! below the table in its placeholder ([`row_heights`]): each row at least
//! as tall as typst laid it out, and as tall as one line of each cell's
//! largest text at `PowerPoint`'s single spacing, with the cell's top and
//! bottom insets. A placeholder's `rows-per-slide` label instead puts that many
//! body rows on each slide, and its `paginate` label set to off keeps the
//! table on one slide. A block of rows a cell spans stays on one slide.

use std::ops::Range;

use crate::deck::{INSET_Y, SINGLE};
use crate::model::{DeckSlide, PlaceholderContent, PlannedPlaceholderFill, TableCell};
use crate::report::{Issue, IssueKind};

/// The most slides one table goes onto. The last of them takes all the
/// rows left, and runs past its placeholder.
pub const MAX_SLIDES: usize = 100;

/// How a table's rows go onto slides.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// The table fits (or has no body rows to move).
    Fits,
    /// The header rows alone are taller than the room.
    HeaderTooTall,
    /// The table is taller than the room, but no body row can start a new
    /// slide: one row (with the header) is taller than the room.
    RowTooTall,
    /// Every place a slide could start is inside rows a cell spans.
    SpanCoversBreaks,
    /// The body rows on each slide, the header rows left out. `capped`:
    /// the last slide takes all the rows past [`MAX_SLIDES`].
    Split { chunks: Vec<Range<usize>>, capped: bool },
}

/// Plans how a table's rows go onto slides. `heights`: every row's height
/// in `PowerPoint` ([`row_heights`]), header rows first; `room`: the height
/// the table has on a slide; `rows_per_slide`: the body rows a slide takes,
/// when a label sets it, instead of measuring.
pub fn plan(
    grid: &[Vec<TableCell>],
    heights: &[f64],
    header_rows: usize,
    room: f64,
    rows_per_slide: Option<usize>,
) -> Plan {
    let header_rows = header_rows.min(grid.len());
    let plan = match rows_per_slide {
        // Gaps between rows aren't body rows.
        Some(n)
            if (header_rows..grid.len()).filter(|&r| !gap_row(grid, r)).count() <= n =>
        {
            Plan::Fits
        }
        Some(n) => fixed_chunks(grid.len(), header_rows, n),
        None => measured_chunks(heights, header_rows, room),
    };
    match plan {
        Plan::Split { .. } if (header_rows..grid.len()).any(|r| glued(grid, r)) => {
            span_chunks(grid, heights, header_rows, room, rows_per_slide)
        }
        other => other,
    }
}

/// Each row's height in `PowerPoint`: at least `laid_out` (typst's, the
/// row's `<a:tr h>`, a minimum `PowerPoint` grows a row past to fit its
/// text), and at least one line of each of its cells' largest text, with
/// the cell's top and bottom insets (`PowerPoint`'s default ones when it
/// sets none). A cell that spans rows sets none of them.
pub fn row_heights(grid: &[Vec<TableCell>], laid_out: &[f64]) -> Vec<f64> {
    grid.iter()
        .enumerate()
        .map(|(r, row)| {
            row.iter()
                .filter(|cell| cell.row_span <= 1)
                .filter_map(|cell| {
                    let size = cell
                        .paragraphs
                        .iter()
                        .flat_map(|p| &p.runs)
                        .filter_map(|run| run.style.size_pt)
                        .reduce(f64::max)?;
                    let insets = cell
                        .margins
                        .as_ref()
                        .map_or(2.0 * INSET_Y, |m| m.top_pt + m.bottom_pt);
                    Some(size * SINGLE + insets)
                })
                .fold(track(laid_out, r), f64::max)
        })
        .collect()
}

/// A row's height in `heights`, the last one repeating for rows past the
/// end, as `rows:` tracks do in typst.
fn track(heights: &[f64], row: usize) -> f64 {
    heights.get(row).or_else(|| heights.last()).copied().unwrap_or(0.0)
}

/// Body rows onto slides by height: each slide takes the rows that fit the
/// room under the header rows, and at least one.
fn measured_chunks(heights: &[f64], header_rows: usize, room: f64) -> Plan {
    if heights.is_empty() || room <= 0.0 || header_rows >= heights.len() {
        return Plan::Fits;
    }
    if heights.iter().sum::<f64>() <= room {
        return Plan::Fits;
    }
    let budget = room - heights[..header_rows].iter().sum::<f64>();
    if budget <= 0.0 {
        return Plan::HeaderTooTall;
    }
    let mut chunks = vec![];
    let (mut start, mut used) = (header_rows, 0.0);
    for (r, &h) in heights.iter().enumerate().skip(header_rows) {
        if r > start && used + h > budget {
            chunks.push(start..r);
            (start, used) = (r, 0.0);
        }
        used += h;
    }
    chunks.push(start..heights.len());
    if chunks.len() <= 1 {
        return Plan::RowTooTall;
    }
    capped(chunks, heights.len())
}

/// Body rows onto slides `rows_per_slide` at a time.
fn fixed_chunks(rows: usize, header_rows: usize, rows_per_slide: usize) -> Plan {
    if rows_per_slide == 0 || rows.saturating_sub(header_rows) <= rows_per_slide {
        return Plan::Fits;
    }
    let chunks = (header_rows..rows)
        .step_by(rows_per_slide)
        .map(|start| start..(start + rows_per_slide).min(rows))
        .collect();
    capped(chunks, rows)
}

/// Like [`measured_chunks`] or [`fixed_chunks`], with the rows a cell
/// spans kept together: a block that doesn't fit what is left of a slide
/// starts the next one. A block taller than a slide on its own stays whole.
fn span_chunks(
    grid: &[Vec<TableCell>],
    heights: &[f64],
    header_rows: usize,
    room: f64,
    rows_per_slide: Option<usize>,
) -> Plan {
    let budget = room - heights[..header_rows].iter().sum::<f64>();
    let mut chunks = vec![];
    let (mut start, mut block, mut used) = (header_rows, header_rows, 0.0);
    while block < grid.len() {
        let mut end = block + 1;
        while end < grid.len() && glued(grid, end) {
            end += 1;
        }
        let h: f64 = heights[block..end].iter().sum();
        let over = match rows_per_slide {
            Some(n) => (start..end).filter(|&r| !gap_row(grid, r)).count() > n,
            None => used + h > budget,
        };
        if block > start && over {
            chunks.push(start..block);
            (start, used) = (block, 0.0);
        }
        used += h;
        block = end;
    }
    chunks.push(start..grid.len());
    if chunks.len() <= 1 {
        return Plan::SpanCoversBreaks;
    }
    capped(chunks, grid.len())
}

/// Whether a row continues a cell spanning down from the row above, so no
/// slide can start at it.
fn continues_span(grid: &[Vec<TableCell>], row: usize) -> bool {
    grid.get(row)
        .is_some_and(|cells| cells.iter().any(|cell| cell.v_merge))
}

/// Whether a row goes onto the slide of the row above it: it continues a
/// cell spanning down from there, or it is the gap below that row.
fn glued(grid: &[Vec<TableCell>], row: usize) -> bool {
    continues_span(grid, row) || gap_row(grid, row)
}

/// Whether a row is a gap typst left between rows (a row gutter): its
/// cells are gaps, or parts of cells spanning it.
fn gap_row(grid: &[Vec<TableCell>], row: usize) -> bool {
    grid.get(row).is_some_and(|cells| {
        cells.iter().any(|cell| cell.gap)
            && cells.iter().all(|cell| cell.gap || cell.h_merge || cell.v_merge)
    })
}

/// The chunks, the last taking every row past [`MAX_SLIDES`].
fn capped(mut chunks: Vec<Range<usize>>, rows: usize) -> Plan {
    let capped = chunks.len() > MAX_SLIDES;
    if capped {
        let tail = chunks[MAX_SLIDES - 1].start;
        chunks.truncate(MAX_SLIDES - 1);
        chunks.push(tail..rows);
    }
    Plan::Split { chunks, capped }
}

/// A placeholder table fill the deck may continue, and the height it has on
/// the slide: from where the table goes to the placeholder's bottom.
pub struct Candidate {
    pub fill: usize,
    pub room: f64,
}

/// Puts a slide's placeholder tables onto as many slides as their rows
/// need ([`plan`]): each slide has every table's header rows and the body
/// rows for it, and the slide's other fills; the slide's items stay on the
/// first. A table on fewer slides than another is on the first of them.
/// Reports each table that continues, and each that should but can't.
/// `continued`: whether tables may continue (when not, one that should is
/// reported); `page`: the slide's number, for the report.
pub fn paginate(
    slide: DeckSlide,
    candidates: &[Candidate],
    continued: bool,
    page: usize,
    issues: &mut Vec<Issue>,
) -> Vec<DeckSlide> {
    let mut splits: Vec<(usize, Vec<Range<usize>>)> = vec![];
    for candidate in candidates {
        let Some(fill) = slide.fills.get(candidate.fill) else { continue };
        if let Some(chunks) = plan_fill(fill, candidate.room, continued, page, issues) {
            splits.push((candidate.fill, chunks));
        }
    }
    let Some(count) = splits.iter().map(|(_, chunks)| chunks.len()).max() else {
        return vec![slide];
    };
    (0..count)
        .map(|k| DeckSlide {
            name: slide.name.clone(),
            layout_name: slide.layout_name.clone(),
            notes: if k == 0 { slide.notes.clone() } else { None },
            fills: slide
                .fills
                .iter()
                .enumerate()
                .filter_map(|(i, fill)| match splits.iter().find(|(f, _)| *f == i) {
                    Some((_, chunks)) => chunks.get(k).map(|c| chunk(fill, c)),
                    None => Some(fill.clone()),
                })
                .collect(),
            items: if k == 0 { slide.items.clone() } else { vec![] },
        })
        .collect()
}

/// Plans one fill's table ([`plan`]) and reports it. The body rows on each
/// slide when it continues.
fn plan_fill(
    fill: &PlannedPlaceholderFill,
    room: f64,
    continued: bool,
    page: usize,
    issues: &mut Vec<Issue>,
) -> Option<Vec<Range<usize>>> {
    let Some(PlaceholderContent::Table { grid, row_heights_pt, header_rows, .. }) =
        &fill.content
    else {
        return None;
    };
    if !fill.paginate {
        return None;
    }
    let heights = row_heights(grid, row_heights_pt);
    let name = &fill.placeholder;
    let total: f64 = heights.iter().sum();
    let header_rows = (*header_rows).min(grid.len());
    let cant = |why: String| {
        Issue::new(
            page,
            IssueKind::Overflow,
            format!(
                "the table in placeholder {name:?} (~{total:.0} pt) is taller than the {room:.0} pt it has, and {why}; it stays on one slide and runs past the placeholder"
            ),
        )
    };
    match plan(grid, &heights, header_rows, room, fill.rows_per_slide) {
        Plan::Fits => None,
        Plan::HeaderTooTall => {
            issues.push(cant(format!("its {header_rows} header rows alone don't fit")));
            None
        }
        Plan::RowTooTall => {
            issues.push(cant("one body row with the header rows doesn't fit".into()));
            None
        }
        Plan::SpanCoversBreaks => {
            issues.push(cant("cells span every row a slide could start at".into()));
            None
        }
        Plan::Split { chunks, .. } if !continued => {
            issues.push(cant(format!(
                "would continue on {} slides, but the slides keep the template's art as typst drew it, which further slides wouldn't have",
                chunks.len()
            )));
            None
        }
        Plan::Split { chunks, capped } => {
            let how = match fill.rows_per_slide {
                Some(n) => format!("at {n} body rows a slide"),
                None => format!("as it is ~{total:.0} pt tall and has {room:.0} pt"),
            };
            let header = if header_rows > 0 { ", its header rows on each" } else { "" };
            let cap = if capped {
                format!(
                    "; the last of the {MAX_SLIDES} slides takes the {} rows left and runs past the placeholder",
                    chunks.last().map_or(0, ExactSizeIterator::len)
                )
            } else {
                String::new()
            };
            issues.push(Issue::new(
                page,
                IssueKind::Continued,
                format!(
                    "the table in placeholder {name:?} ({} rows) continues on {} slides {how}{header}{cap}",
                    grid.len(),
                    chunks.len()
                ),
            ));
            Some(chunks)
        }
    }
}

/// A copy of a table fill with its header rows and the body rows in
/// `rows`, but for a gap below the last of them; its frame as tall as
/// typst laid those rows out.
fn chunk(fill: &PlannedPlaceholderFill, rows: &Range<usize>) -> PlannedPlaceholderFill {
    let mut out = fill.clone();
    if let Some(PlaceholderContent::Table {
        grid,
        col_widths_pt,
        row_heights_pt,
        header_rows,
        bounds,
    }) = &fill.content
    {
        let mut rows = rows.clone();
        while rows.len() > 1 && gap_row(grid, rows.end - 1) {
            rows.end -= 1;
        }
        let header_rows = (*header_rows).min(grid.len());
        let kept: Vec<usize> = (0..header_rows).chain(rows.clone()).collect();
        let heights: Vec<f64> = if row_heights_pt.is_empty() {
            vec![]
        } else {
            kept.iter().map(|&r| track(row_heights_pt, r)).collect()
        };
        let bounds = bounds.map(|b| {
            crate::model::Rect::from_origin_size(
                b.origin,
                crate::model::Size { w_pt: b.size.w_pt, h_pt: heights.iter().sum() },
            )
        });
        out.content = Some(PlaceholderContent::Table {
            grid: kept.iter().map(|&r| grid[r].clone()).collect(),
            col_widths_pt: col_widths_pt.clone(),
            row_heights_pt: heights,
            header_rows,
            bounds,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        DeckItem, ParaProps, Paragraph, Point, Rect, Size, TextRun, TextStyle,
    };

    fn cell(text: &str, size_pt: Option<f64>) -> TableCell {
        TableCell {
            paragraphs: vec![Paragraph {
                props: ParaProps::default(),
                runs: vec![TextRun {
                    text: text.into(),
                    style: TextStyle { size_pt, ..TextStyle::default() },
                    ..TextRun::default()
                }],
            }],
            ..TableCell::default()
        }
    }

    /// `rows` one-cell rows at `size_pt`.
    fn grid(rows: usize, size_pt: Option<f64>) -> Vec<Vec<TableCell>> {
        (0..rows).map(|r| vec![cell(&format!("r{r}"), size_pt)]).collect()
    }

    fn table_fill(
        grid: Vec<Vec<TableCell>>,
        row_heights_pt: Vec<f64>,
        header_rows: usize,
    ) -> PlannedPlaceholderFill {
        let h = row_heights_pt.iter().sum();
        PlannedPlaceholderFill {
            placeholder: "body".into(),
            node_ids: vec![],
            content: Some(PlaceholderContent::Table {
                grid,
                col_widths_pt: vec![100.0],
                row_heights_pt,
                header_rows,
                bounds: Some(Rect::from_origin_size(
                    Point { x_pt: 72.0, y_pt: 160.0 },
                    Size { w_pt: 100.0, h_pt: h },
                )),
            }),
            autostyle: true,
            autofit: true,
            paginate: true,
            rows_per_slide: None,
        }
    }

    fn title_fill() -> PlannedPlaceholderFill {
        PlannedPlaceholderFill {
            placeholder: "title".into(),
            node_ids: vec![],
            content: Some(PlaceholderContent::Text(vec![])),
            autostyle: true,
            autofit: true,
            paginate: true,
            rows_per_slide: None,
        }
    }

    fn slide(fills: Vec<PlannedPlaceholderFill>, items: Vec<DeckItem>) -> DeckSlide {
        DeckSlide {
            name: None,
            layout_name: Some("Layout".into()),
            notes: None,
            fills,
            items,
        }
    }

    /// Splits `fills` on a slide with 320 pt for the table in fill `table`.
    fn run(
        fills: Vec<PlannedPlaceholderFill>,
        table: usize,
    ) -> (Vec<DeckSlide>, Vec<Issue>) {
        let mut issues = vec![];
        let slides = paginate(
            slide(fills, vec![]),
            &[Candidate { fill: table, room: 320.0 }],
            true,
            1,
            &mut issues,
        );
        (slides, issues)
    }

    /// The fill's table on a slide: its rows' first texts.
    fn rows(slide: &DeckSlide, fill: usize) -> Vec<String> {
        let Some(PlaceholderContent::Table { grid, .. }) = &slide.fills[fill].content
        else {
            panic!("no table");
        };
        grid.iter()
            .map(|row| row[0].paragraphs[0].runs[0].text.clone())
            .collect()
    }

    fn texts(names: &[usize]) -> Vec<String> {
        names.iter().map(|r| format!("r{r}")).collect()
    }

    #[test]
    fn a_table_that_fits_stays_on_one_slide() {
        let (slides, issues) = run(vec![table_fill(grid(5, Some(12.0)), vec![], 1)], 0);
        assert_eq!(slides.len(), 1);
        assert!(issues.is_empty());
    }

    #[test]
    fn a_long_table_continues_in_chunks_of_rows() {
        // 24 pt rows (12 pt × 1.2 + 7.2 pt insets ≈ 21.6, at least typst's
        // 24): 13 a slide.
        let (slides, issues) =
            run(vec![table_fill(grid(30, Some(12.0)), vec![24.0], 0)], 0);
        assert_eq!(slides.len(), 3);
        assert_eq!(rows(&slides[0], 0), texts(&(0..13).collect::<Vec<_>>()));
        assert_eq!(rows(&slides[2], 0), texts(&(26..30).collect::<Vec<_>>()));
        assert!(issues.iter().any(|i| i.kind == IssueKind::Continued
            && i.message.contains("continues on 3 slides")));
    }

    /// A header row, the gap below it, and `rows` body rows at 12 pt with
    /// a gap between each two: typst's rows with a row gutter.
    fn gapped(rows: usize) -> (Vec<Vec<TableCell>>, Vec<f64>) {
        let gap = TableCell { gap: true, ..cell("gap", None) };
        let mut grid = vec![vec![cell("head", Some(12.0))], vec![gap.clone()]];
        let mut heights = vec![24.0, 6.0];
        for r in 0..rows {
            if r > 0 {
                grid.push(vec![gap.clone()]);
                heights.push(6.0);
            }
            grid.push(vec![cell(&format!("r{r}"), Some(12.0))]);
            heights.push(24.0);
        }
        (grid, heights)
    }

    #[test]
    fn a_gap_between_rows_stays_with_the_row_above_it() {
        let (grid, heights) = gapped(30);
        let (slides, _) = run(vec![table_fill(grid, heights, 2)], 0);
        assert!(slides.len() > 1);
        let mut body = vec![];
        for s in &slides {
            let r = rows(s, 0);
            // The header and its gap, then a body row; no gap at the end.
            assert_eq!(r[..3], ["head", "gap", r[2].as_str()]);
            assert!(r[2].starts_with('r') && r.last().unwrap().starts_with('r'), "{r:?}");
            body.extend(r.into_iter().skip(2).filter(|t| t != "gap"));
        }
        assert_eq!(body, texts(&(0..30).collect::<Vec<_>>()));
    }

    #[test]
    fn rows_per_slide_counts_body_rows_not_gaps() {
        let (grid, heights) = gapped(6);
        let mut fill = table_fill(grid.clone(), heights.clone(), 2);
        fill.rows_per_slide = Some(6);
        let (slides, issues) = run(vec![fill], 0);
        assert_eq!(slides.len(), 1);
        assert!(issues.is_empty(), "{issues:?}");
        let mut fill = table_fill(grid, heights, 2);
        fill.rows_per_slide = Some(3);
        let (slides, _) = run(vec![fill], 0);
        assert_eq!(slides.len(), 2);
        assert_eq!(rows(&slides[0], 0), ["head", "gap", "r0", "gap", "r1", "gap", "r2"]);
        assert_eq!(rows(&slides[1], 0), ["head", "gap", "r3", "gap", "r4", "gap", "r5"]);
    }

    #[test]
    fn header_rows_repeat_on_every_slide() {
        let (slides, _) = run(vec![table_fill(grid(30, Some(12.0)), vec![24.0], 2)], 0);
        assert_eq!(slides.len(), 3);
        for s in &slides {
            let r = rows(s, 0);
            assert_eq!(r[..2], texts(&[0, 1]));
            let Some(PlaceholderContent::Table { header_rows, .. }) = &s.fills[0].content
            else {
                panic!()
            };
            assert_eq!(*header_rows, 2);
        }
        // 12 body rows under the 48 pt header.
        assert_eq!(rows(&slides[0], 0).len(), 2 + 11);
    }

    #[test]
    fn a_chunks_frame_and_row_heights_are_its_rows() {
        let heights: Vec<f64> = (0..10).map(|r| 40.0 + f64::from(r)).collect();
        let (slides, _) = run(vec![table_fill(grid(10, Some(10.0)), heights, 1)], 0);
        assert!(slides.len() > 1);
        let Some(PlaceholderContent::Table { row_heights_pt, bounds, grid, .. }) =
            &slides[1].fills[0].content
        else {
            panic!()
        };
        assert_eq!(row_heights_pt.len(), grid.len());
        assert_eq!(row_heights_pt[0], 40.0);
        let b = bounds.unwrap();
        assert_eq!(b.origin.y_pt, 160.0);
        assert!((b.size.h_pt - row_heights_pt.iter().sum::<f64>()).abs() < 1e-9);
    }

    #[test]
    fn the_title_goes_onto_every_slide_and_items_onto_the_first() {
        let item = DeckItem::Shape {
            bounds: Rect::from_origin_size(
                Point { x_pt: 0.0, y_pt: 0.0 },
                Size { w_pt: 10.0, h_pt: 10.0 },
            ),
            kind: crate::model::ShapeKind::Rect,
            stroke: None,
            fill: None,
            corner_radius_pt: None,
            reversed: false,
            paragraphs: vec![],
            text_style: None,
            rotation_deg: 0.0,
            link: None,
        };
        let mut issues = vec![];
        let slides = paginate(
            slide(
                vec![title_fill(), table_fill(grid(30, Some(12.0)), vec![24.0], 0)],
                vec![item],
            ),
            &[Candidate { fill: 1, room: 320.0 }],
            true,
            1,
            &mut issues,
        );
        assert_eq!(slides.len(), 3);
        for (k, s) in slides.iter().enumerate() {
            assert_eq!(s.fills.len(), 2);
            assert_eq!(s.fills[0].placeholder, "title");
            assert_eq!(s.layout_name.as_deref(), Some("Layout"));
            assert_eq!(s.items.len(), usize::from(k == 0));
        }
    }

    #[test]
    fn rows_per_slide_sets_the_body_rows_a_slide() {
        let mut fill = table_fill(grid(8, Some(12.0)), vec![24.0], 1);
        fill.rows_per_slide = Some(3);
        let (slides, issues) = run(vec![fill], 0);
        // 7 body rows, 3 a slide.
        assert_eq!(slides.len(), 3);
        assert_eq!(rows(&slides[0], 0), texts(&[0, 1, 2, 3]));
        assert_eq!(rows(&slides[1], 0), texts(&[0, 4, 5, 6]));
        assert_eq!(rows(&slides[2], 0), texts(&[0, 7]));
        assert!(issues.iter().any(|i| i.message.contains("at 3 body rows a slide")));
    }

    #[test]
    fn rows_per_slide_with_room_to_spare_stays_on_one_slide() {
        let mut fill = table_fill(grid(4, Some(12.0)), vec![24.0], 1);
        fill.rows_per_slide = Some(3);
        assert_eq!(run(vec![fill], 0).0.len(), 1);
    }

    #[test]
    fn paginate_off_keeps_a_long_table_on_one_slide() {
        let mut fill = table_fill(grid(30, Some(12.0)), vec![24.0], 0);
        fill.paginate = false;
        fill.rows_per_slide = Some(3);
        let (slides, issues) = run(vec![fill], 0);
        assert_eq!(slides.len(), 1);
        assert!(issues.is_empty());
    }

    #[test]
    fn a_table_that_may_not_continue_is_reported() {
        let mut issues = vec![];
        let slides = paginate(
            slide(vec![table_fill(grid(30, Some(12.0)), vec![24.0], 0)], vec![]),
            &[Candidate { fill: 0, room: 320.0 }],
            false,
            1,
            &mut issues,
        );
        assert_eq!(slides.len(), 1);
        assert!(issues.iter().any(|i| i.kind == IssueKind::Overflow
            && i.message.contains("would continue on 3 slides")));
    }

    #[test]
    fn a_header_taller_than_the_room_is_reported() {
        let (slides, issues) =
            run(vec![table_fill(grid(4, Some(12.0)), vec![200.0], 2)], 0);
        assert_eq!(slides.len(), 1);
        assert!(
            issues.iter().any(|i| i.kind == IssueKind::Overflow
                && i.message.contains("header rows alone"))
        );
    }

    #[test]
    fn one_row_taller_than_the_room_is_reported() {
        let (slides, issues) =
            run(vec![table_fill(grid(2, Some(12.0)), vec![20.0, 400.0], 1)], 0);
        assert_eq!(slides.len(), 1);
        assert!(
            issues
                .iter()
                .any(|i| i.kind == IssueKind::Overflow
                    && i.message.contains("one body row"))
        );
    }

    #[test]
    fn rows_a_cell_spans_stay_on_one_slide() {
        // Rows 3 to 6 are one spanned block: measured, a slide would start
        // inside it.
        let mut g = grid(12, Some(12.0));
        for row in &mut g[4..7] {
            row[0].v_merge = true;
        }
        let heights = vec![50.0; 12];
        let p = plan(&g, &row_heights(&g, &heights), 0, 320.0, None);
        let Plan::Split { chunks, .. } = p else { panic!("{p:?}") };
        for c in &chunks {
            assert!(!continues_span(&g, c.start), "{chunks:?}");
        }
        assert_eq!(chunks[0], 0..3);
        let (slides, _) = run(vec![table_fill(g, heights, 0)], 0);
        assert_eq!(slides.len(), chunks.len());
    }

    #[test]
    fn rows_per_slide_moves_a_spanned_block_to_the_next_slide() {
        let mut g = grid(6, Some(12.0));
        g[3][0].v_merge = true;
        // Blocks: 1, 2-3, 4, 5 (header 0); two a slide would split 2-3.
        let p = plan(&g, &row_heights(&g, &[24.0]), 1, 320.0, Some(2));
        assert_eq!(p, Plan::Split { chunks: vec![1..2, 2..4, 4..6], capped: false });
    }

    #[test]
    fn a_span_over_every_break_is_reported() {
        let mut g = grid(10, Some(12.0));
        for row in &mut g[2..] {
            row[0].v_merge = true;
        }
        let (slides, issues) = run(vec![table_fill(g, vec![50.0], 1)], 0);
        assert_eq!(slides.len(), 1);
        assert!(issues.iter().any(
            |i| i.kind == IssueKind::Overflow && i.message.contains("span every row")
        ));
    }

    #[test]
    fn the_slides_are_capped() {
        let rows = MAX_SLIDES + 20;
        let p = plan(&grid(rows, Some(12.0)), &vec![400.0; rows], 0, 320.0, None);
        // Every row is taller than the room: one a slide, then the cap.
        let Plan::Split { chunks, capped } = p else { panic!("{p:?}") };
        assert!(capped);
        assert_eq!(chunks.len(), MAX_SLIDES);
        assert_eq!(chunks.last().unwrap().clone(), MAX_SLIDES - 1..rows);
        let p = fixed_chunks(rows + 1, 1, 1);
        assert!(matches!(p, Plan::Split { capped: true, .. }));
    }

    #[test]
    fn rows_without_text_or_height_fit() {
        let g: Vec<Vec<TableCell>> =
            (0..30).map(|_| vec![TableCell::default()]).collect();
        let heights = row_heights(&g, &[]);
        assert_eq!(plan(&g, &heights, 0, 320.0, None), Plan::Fits);
    }

    #[test]
    fn a_rows_line_takes_its_cells_insets() {
        // 20 pt text without insets: 24 pt, over typst's 22.
        let mut g = grid(1, Some(20.0));
        g[0][0].margins = Some(crate::model::CellMargins {
            left_pt: 5.0,
            top_pt: 0.0,
            right_pt: 5.0,
            bottom_pt: 0.0,
        });
        let h = row_heights(&g, &[22.0]);
        assert!((h[0] - 24.0).abs() < 1e-9, "{h:?}");
        // A cell spanning rows sets no row's height.
        g[0][0].row_span = 2;
        assert_eq!(row_heights(&g, &[22.0]), vec![22.0]);
    }

    #[test]
    fn a_row_is_at_least_one_line_of_its_text() {
        // 9 pt text: 9 × 1.2 + 7.2 = 18 pt, over typst's 12 pt.
        let h = row_heights(&grid(1, Some(9.0)), &[12.0]);
        assert!((h[0] - 18.0).abs() < 1e-9);
        // A row typst made taller (wrapped text) keeps its height.
        let h = row_heights(&grid(1, Some(9.0)), &[40.0]);
        assert!((h[0] - 40.0).abs() < 1e-9);
    }

    #[test]
    fn two_tables_on_one_slide_continue_side_by_side() {
        let mut issues = vec![];
        let mut short = table_fill(grid(8, Some(12.0)), vec![24.0], 0);
        short.rows_per_slide = Some(4);
        short.placeholder = "left".into();
        let long = table_fill(grid(30, Some(12.0)), vec![24.0], 0);
        let slides = paginate(
            slide(vec![short, long], vec![]),
            &[Candidate { fill: 0, room: 320.0 }, Candidate { fill: 1, room: 320.0 }],
            true,
            1,
            &mut issues,
        );
        assert_eq!(slides.len(), 3);
        assert_eq!(slides[0].fills.len(), 2);
        assert_eq!(slides[1].fills.len(), 2);
        // The short one is done after two slides.
        assert_eq!(slides[2].fills.len(), 1);
        assert_eq!(slides[2].fills[0].placeholder, "body");
    }
}
