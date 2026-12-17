//! Lowering from exporter-local IR to OOXML AST.
//!
//! This module converts exporter-local IR types (coordinates in points) to OOXML AST
//! elements (coordinates in EMU). It handles:
//!
//! - `TextBox` → `p:sp` with `p:txBody`
//! - Picture → `p:pic` with `p:blipFill`
//! - Table → `p:graphicFrame` with `a:tbl`
//! - Shape → `p:sp` with preset geometry
//! - Paragraphs and text runs with styling

use crate::model::{
    Bullet, BulletKind, CellBorders, Hyperlink, ImageFit, MathZone, ParaAlign, ShapeKind,
    VAlign,
};
use crate::output::ir::{
    Chart, Frame, Group, Item, Paragraph, Picture, Shape, Table, TableCell, TableHAlign,
    TableVAlign, TextBox, TextDirection, TextRun,
};
use crate::output::pptx::{BodyLevelStyle, PlaceholderDefaultStyle};

use super::drawing_ml as a;

/// Compute `fillRect` insets for contain mode (letterboxing).
///
/// Returns `(l, t, r, b)` in 1/1000th of a percent (0–100 000 range).
/// The image is scaled to fit within the frame while preserving aspect ratio.
fn compute_contain_insets(
    natural_w: f64,
    natural_h: f64,
    frame_w: f64,
    frame_h: f64,
) -> (i64, i64, i64, i64) {
    if natural_w <= 0.0 || natural_h <= 0.0 || frame_w <= 0.0 || frame_h <= 0.0 {
        return (0, 0, 0, 0);
    }
    let image_ratio = natural_w / natural_h;
    let frame_ratio = frame_w / frame_h;

    if (image_ratio - frame_ratio).abs() < 0.001 {
        // Aspect ratios effectively match — no insets needed.
        (0, 0, 0, 0)
    } else if image_ratio > frame_ratio {
        // Image is wider than the frame → letterbox top/bottom.
        let scaled_h = frame_w / image_ratio;
        let gap_frac = 1.0 - scaled_h / frame_h;
        let half = rounded_i64(gap_frac * 100_000.0 / 2.0);
        (0, half, 0, half)
    } else {
        // Image is taller than the frame → letterbox left/right.
        let scaled_w = frame_h * image_ratio;
        let gap_frac = 1.0 - scaled_w / frame_w;
        let half = rounded_i64(gap_frac * 100_000.0 / 2.0);
        (half, 0, half, 0)
    }
}

fn apply_bullet_font(mut p_pr: a::PPrBuilder, bullet: &Bullet) -> a::PPrBuilder {
    if let Some(font) = bullet.font.as_deref() {
        p_pr = p_pr.bu_font(font);
    }
    p_pr
}

fn bullet_auto_num<'a>(bullet: &'a Bullet, fallback: &'a str) -> &'a str {
    bullet.auto_num.as_deref().unwrap_or(fallback)
}

const fn rounded_i64(value: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    {
        value.round() as i64
    }
}

/// Build the appropriate `p:blipFill` element for a picture.
fn blip_fill_for_picture(pic: &Picture, r_id: &str, target_frame: &Frame) -> Element {
    if pic.fit == ImageFit::Contain
        && let (Some(nw), Some(nh)) = (pic.natural_w_pt, pic.natural_h_pt)
    {
        let (l, t, r, b) =
            compute_contain_insets(nw, nh, target_frame.w_pt, target_frame.h_pt);
        if l != 0 || t != 0 || r != 0 || b != 0 {
            return p::blip_fill_contain(r_id, l, t, r, b);
        }
    }
    p::blip_fill(r_id)
}

/// A placeholder picture drawn at `bounds` ([`ImageFit::Bounds`]) in its
/// placeholder's `frame`: the part of it the frame shows, `None` when that
/// is the frame itself (the picture keeps the layout's position), and the
/// `a:srcRect` crop, in thousandths of a percent of the picture, that
/// leaves that part. `None` when the frame shows none of it.
#[allow(clippy::type_complexity)]
fn bounds_in_frame(
    bounds: &Frame,
    frame: &Frame,
) -> Option<(Option<Frame>, (i64, i64, i64, i64))> {
    let left = bounds.x_pt.max(frame.x_pt);
    let top = bounds.y_pt.max(frame.y_pt);
    let right = (bounds.x_pt + bounds.w_pt).min(frame.x_pt + frame.w_pt);
    let bottom = (bounds.y_pt + bounds.h_pt).min(frame.y_pt + frame.h_pt);
    if right <= left || bottom <= top || bounds.w_pt <= 0.0 || bounds.h_pt <= 0.0 {
        return None;
    }
    let shown = Frame {
        x_pt: left,
        y_pt: top,
        w_pt: right - left,
        h_pt: bottom - top,
    };
    // Half a point is the layout's position.
    let close = |a: f64, b: f64| (a - b).abs() <= 0.5;
    let whole = close(shown.x_pt, frame.x_pt)
        && close(shown.y_pt, frame.y_pt)
        && close(shown.w_pt, frame.w_pt)
        && close(shown.h_pt, frame.h_pt);
    let cut = |gap: f64, of: f64| {
        let v = rounded_i64(gap / of * 100_000.0);
        if v.abs() < 50 { 0 } else { v }
    };
    let crop = (
        cut(left - bounds.x_pt, bounds.w_pt),
        cut(top - bounds.y_pt, bounds.h_pt),
        cut(bounds.x_pt + bounds.w_pt - right, bounds.w_pt),
        cut(bounds.y_pt + bounds.h_pt - bottom, bounds.h_pt),
    );
    Some(((!whole).then_some(shown), crop))
}

/// Text body insets in points, derived from placeholder spec.
#[derive(Debug, Clone, Copy, Default)]
pub struct TextBodyInsets {
    pub left_pt: f64,
    pub top_pt: f64,
    pub right_pt: f64,
    pub bottom_pt: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlaceholderTextStyleContext<'a> {
    pub template_style: Option<&'a PlaceholderDefaultStyle>,
    pub insets: Option<TextBodyInsets>,
    pub inherit_body_list_style: bool,
}
use super::ids::{RelType, RelationshipManager, ShapeIdAllocator};
use super::presentation_ml as p;
use super::{Element, pt_to_emu, pt_to_hundredths};

/// Lower a `TextBox` to a `p:sp` element.
pub fn lower_textbox(
    tb: &TextBox,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("TextBox {shape_id}");

    // Build shape properties with transform and geometry
    let sp_pr = p::sp_pr()
        .with_child(a::xfrm_rotated(
            pt_to_emu(tb.frame.x_pt),
            pt_to_emu(tb.frame.y_pt),
            pt_to_emu(tb.frame.w_pt),
            pt_to_emu(tb.frame.h_pt),
            tb.rotation_deg,
        ))
        .with_child(a::prst_geom("rect"));

    // Build text body
    let wrap = if tb.wrap { "square" } else { "none" };
    let mut body_pr_builder = a::body_pr().wrap(wrap);
    if let Some(v_align) = tb.v_align {
        let anchor = match v_align {
            VAlign::Top => "t",
            VAlign::Middle => "ctr",
            VAlign::Bottom => "b",
        };
        body_pr_builder = body_pr_builder.anchor(anchor);
    }
    if let Some(ins) = tb.insets {
        body_pr_builder = body_pr_builder
            .l_ins(pt_to_emu(ins.left_pt))
            .t_ins(pt_to_emu(ins.top_pt))
            .r_ins(pt_to_emu(ins.right_pt))
            .b_ins(pt_to_emu(ins.bottom_pt));
    }
    let body_pr = body_pr_builder.build();

    let inherit_list_style = tb.autostyle && body_style_levels.is_some();
    let lst =
        body_style_levels
            .filter(|_| tb.autostyle)
            .map_or_else(a::lst_style, |levels| {
                let tb_size = tb
                    .paragraphs
                    .iter()
                    .flat_map(|p| &p.runs)
                    .find(|r| !r.is_line_break)
                    .map(|r| r.style.size_pt);
                let template_size = levels.first().and_then(|l| l.size_pt);
                let scale = match (tb_size, template_size) {
                    (Some(tb_sz), Some(template_sz)) if template_sz > 0.0 => {
                        tb_sz / template_sz
                    }
                    _ => 1.0,
                };
                a::lst_style_from_body_levels(levels, scale)
            });

    let mut body_pr_elem = body_pr;
    if tb.autofit {
        body_pr_elem = body_pr_elem.with_child(Element::empty(Some("a"), "normAutofit"));
    }

    let mut tx_body = p::tx_body().with_child(body_pr_elem).with_child(lst);

    // Add paragraphs
    for para in &tb.paragraphs {
        tx_body = tx_body.with_child(lower_textbox_paragraph(
            para,
            tb.text_dir,
            rels,
            inherit_list_style,
        ));
    }

    // Build the shape
    p::sp()
        .with_child(p::nv_sp_pr(shape_id, &name).build())
        .with_child(sp_pr)
        .with_child(tx_body)
}

fn lower_textbox_paragraph(
    para: &Paragraph,
    text_dir: TextDirection,
    rels: &mut RelationshipManager,
    inherit_list_style: bool,
) -> Element {
    let mut p_elem = a::p();
    let mut p_pr = a::p_pr();

    let algn = match para.props.align {
        ParaAlign::Left => "l",
        ParaAlign::Center => "ctr",
        ParaAlign::Right => "r",
        ParaAlign::Justify => "just",
    };
    p_pr = p_pr.algn(algn);

    if text_dir == TextDirection::Rtl {
        p_pr = p_pr.rtl(true);
    }

    p_pr = apply_textbox_bullet_props(p_pr, para, inherit_list_style);

    if let Some(multiple) = para.props.line_spacing {
        p_pr = p_pr.ln_spc_pct((multiple * 100_000.0).round() as i64);
    }
    if let Some(space) = para.props.space_before_pt.filter(|s| *s > 0.0) {
        p_pr = p_pr.spc_bef((space * 100.0).round() as i64);
    }

    if para.props.first_line_indent_pt != 0.0 {
        let mar_l = pt_to_emu(para.props.indent_pt);
        let indent = pt_to_emu(para.props.first_line_indent_pt);
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }
        p_pr = p_pr.indent(indent);
    }

    p_elem = p_elem.with_child(p_pr.build());

    let merged = merge_runs(&para.runs, None);
    for run in &merged {
        if run.is_line_break {
            p_elem = p_elem.with_child(a::br());
        } else {
            p_elem = p_elem.with_child(lower_text_run(run, rels));
        }
    }

    if merged.is_empty() {
        p_elem = p_elem.with_child(a::end_para_r_pr("en-US"));
    }

    p_elem
}

fn apply_textbox_bullet_props(
    mut p_pr: a::PPrBuilder,
    para: &Paragraph,
    inherit_list_style: bool,
) -> a::PPrBuilder {
    if let Some(level) = para.props.level {
        p_pr = p_pr.lvl(level);
    }

    if inherit_list_style && para.props.level.is_some() {
        if let Some(bullet) = para.props.bullet.as_ref() {
            p_pr = apply_bullet_font(p_pr, bullet);
            match bullet.kind {
                BulletKind::Decimal => {
                    p_pr = p_pr.bu_auto_num_at(
                        bullet_auto_num(bullet, "arabicPeriod"),
                        bullet.start_at,
                    );
                }
                BulletKind::Unordered => {
                    if let Some(ch) = bullet.char_override {
                        p_pr = p_pr.bu_char(ch);
                    }
                }
            }
        }
    } else if inherit_list_style && para.props.bullet.is_none() {
        // Suppress template-inherited bullets for non-bulleted paragraphs
        // (e.g. footnotes, headers) when the textbox lstStyle defines bullets.
        // Also zero out marL/indent so lstStyle indents don't push plain text
        // right, unless the paragraph sets a margin of its own.
        p_pr = p_pr.bu_none().mar_l(pt_to_emu(para.props.indent_pt)).indent(0);
    } else if let Some(bullet) = &para.props.bullet {
        let mar_l = pt_to_emu(explicit_bullet_margin_pt(para));
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }

        p_pr = apply_bullet_font(p_pr, bullet);
        match bullet.kind {
            BulletKind::Unordered => {
                p_pr = p_pr.bu_char(bullet.char_override.unwrap_or('•'));
            }
            BulletKind::Decimal => {
                p_pr = p_pr.bu_auto_num_at(
                    bullet_auto_num(bullet, "arabicPeriod"),
                    bullet.start_at,
                );
            }
        }
    } else if para.props.first_line_indent_pt == 0.0 && para.props.indent_pt > 0.0 {
        // A paragraph without a bullet set in from the box's left edge (an
        // item of a list without markers, say), which the hanging indent
        // below doesn't place.
        p_pr = p_pr.mar_l(pt_to_emu(para.props.indent_pt));
    }
    p_pr
}

/// Lower a Picture to a `p:pic` element.
pub fn lower_picture(
    pic: &Picture,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    media_target: &str,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("Picture {shape_id}");

    // Add image relationship
    let r_id = rels.add(RelType::Image, media_target.to_string(), false);

    // Build shape properties with transform and preset geometry (required for PowerPoint)
    let sp_pr = p::sp_pr()
        .with_child(a::xfrm_rotated(
            pt_to_emu(pic.frame.x_pt),
            pt_to_emu(pic.frame.y_pt),
            pt_to_emu(pic.frame.w_pt),
            pt_to_emu(pic.frame.h_pt),
            pic.rotation_deg,
        ))
        .with_child(a::prst_geom("rect"));

    let fill = blip_fill_for_picture(pic, &r_id, &pic.frame);

    p::pic()
        .with_child(p::nv_pic_pr(shape_id, &name, pic.alt.as_deref()))
        .with_child(fill)
        .with_child(sp_pr)
}

/// A run that renders nothing — empty text and not a line break.
///
/// Such runs still set the paragraph's line box via their `rPr sz` in
/// `PowerPoint` and `LibreOffice`, which is how an empty Typst cell (`[]`) —
/// whose synthesized run defaults to 24pt — ballooned its whole row to 2-3×
/// the height of its content siblings.
const fn is_phantom_run(run: &TextRun) -> bool {
    !run.is_line_break && run.text.is_empty()
}

/// The size of a gap cell's paragraph mark: the smallest OOXML allows.
const GAP_FONT_PT: f64 = 1.0;

/// Largest font among runs that actually render content in `row` (0 when
/// the row has none).
fn row_content_font_pt(row: &[TableCell]) -> f64 {
    row.iter()
        .flat_map(|cell| &cell.paragraphs)
        .flat_map(|para| &para.runs)
        .filter(|run| !is_phantom_run(run))
        .map(|run| run.style.size_pt)
        .fold(0.0_f64, f64::max)
}

/// Largest run font size across a table row's cells including phantom runs
/// (0 when none declares one). Only meaningful as the last-resort height
/// signal for a table with no rendered content at all.
fn row_declared_font_pt(row: &[TableCell]) -> f64 {
    row.iter()
        .flat_map(|cell| &cell.paragraphs)
        .flat_map(|para| &para.runs)
        .map(|run| run.style.size_pt)
        .fold(0.0_f64, f64::max)
}

/// The size at which phantom runs and empty-paragraph marks in `row` are
/// emitted: the row's effective font — its largest content font, falling
/// back to the table's for all-empty (spacer) rows. `None` for a table with
/// no rendered content anywhere: no better signal exists, so declared run
/// sizes are left untouched.
fn row_phantom_font_pt(tbl: &Table, row: &[TableCell]) -> Option<f64> {
    let row_font = row_content_font_pt(row);
    if row_font > 0.0 {
        return Some(row_font);
    }
    if gap_row(row) {
        return Some(GAP_FONT_PT);
    }
    let table_font = tbl
        .grid
        .iter()
        .map(|r| row_content_font_pt(r))
        .fold(0.0_f64, f64::max);
    (table_font > 0.0).then_some(table_font)
}

/// Whether a row is a gap typst left between rows: its cells are gaps, or
/// parts of cells spanning it. It is as thin as its marks let it be, so
/// every mark in it, a spanning cell's included, is [`GAP_FONT_PT`].
fn gap_row(row: &[TableCell]) -> bool {
    row.iter().any(|cell| cell.gap)
        && row.iter().all(|cell| cell.gap || cell.h_merge || cell.v_merge)
}

/// Font-height budget for this row. A vertically merged cell's line box
/// belongs to the whole span, so distribute its budget across the covered
/// rows. Continuations must not each gain an ordinary empty row's font floor.
fn row_max_font_pt(tbl: &Table, row_idx: usize, row: &[TableCell]) -> f64 {
    if gap_row(row) {
        return GAP_FONT_PT;
    }
    let fallback =
        row_phantom_font_pt(tbl, row).unwrap_or_else(|| row_declared_font_pt(row));
    row.iter()
        .enumerate()
        .filter(|(_, cell)| !cell.h_merge)
        .map(|(col_idx, cell)| {
            let origin = if cell.v_merge {
                tbl.grid[..row_idx]
                    .iter()
                    .rev()
                    .filter_map(|previous| previous.get(col_idx))
                    .find(|previous| !previous.v_merge)
                    .unwrap_or(cell)
            } else {
                cell
            };
            let content_font = row_content_font_pt(std::slice::from_ref(origin));
            let font = if content_font > 0.0 { content_font } else { fallback };
            if origin.row_span > 1 {
                // This budget also sizes generated continuation paragraph
                // marks. OOXML ST_TextFontSize permits no value below 1pt.
                // Keep the same floor in row/frame estimates, without
                // changing the font authored on an ordinary content cell.
                (font / f64::from(origin.row_span)).max(1.0)
            } else {
                font
            }
        })
        .fold(0.0_f64, f64::max)
}

/// The `<a:tr h>` minimum the writer emits for `row_idx`.
///
/// Author-specified `rows:` tracks (a positive height, or a later track
/// repeated for extra grid rows) are emitted verbatim; rows with no authored
/// height fall to the font-derived floor, and only a table with neither an
/// authored height nor a font signal uses the frame-derived estimate.
#[allow(clippy::cast_precision_loss)] // grid counts easily fit in f64
fn emitted_row_height_pt(tbl: &Table, row_idx: usize, row: &[TableCell]) -> f64 {
    let authored_min_pt = tbl
        .row_heights_pt
        .get(row_idx)
        .or_else(|| tbl.row_heights_pt.last())
        .copied()
        .unwrap_or(0.0);
    let fallback_pt = if tbl.grid.is_empty() {
        tbl.frame.h_pt
    } else {
        tbl.frame.h_pt / tbl.grid.len() as f64
    };
    crate::core::table_metrics::emitted_row_min_height_pt(
        authored_min_pt,
        row_max_font_pt(tbl, row_idx, row),
        fallback_pt,
    )
}

/// The largest top plus bottom inset of a row's cells: their own margins
/// (`marT`/`marB`), or `PowerPoint`'s defaults for a cell that sets none.
/// A cell merged into the one on its left adds nothing.
fn row_insets_y_pt(row: &[TableCell]) -> f64 {
    row.iter()
        .filter(|cell| !cell.h_merge)
        .map(|cell| {
            cell.margins
                .map_or(crate::core::table_metrics::DEFAULT_CELL_INSETS_Y_PT, |m| {
                    m.top_pt + m.bottom_pt
                })
        })
        .reduce(f64::max)
        .unwrap_or(crate::core::table_metrics::DEFAULT_CELL_INSETS_Y_PT)
}

/// Estimate the rendered frame height for a table.
///
/// OOXML `<a:tr h="…">` values are *minimum* row heights — `PowerPoint` expands
/// each row to fit its content.  The graphicFrame's `<a:ext cy="…">` must be at
/// least as tall as the sum of the *rendered* row heights, otherwise `PowerPoint`
/// flags the file as needing repair.
///
/// Each row's rendered height comes from the shared `core::table_metrics`
/// model (its emitted `<a:tr h>` minimum grown to at least a single line
/// with its cells' own top and bottom insets), so the frame extents and the
/// emitted minimums never disagree.
fn estimate_table_frame_height(tbl: &Table) -> i64 {
    let mut total_emu: i64 = 0;
    for (row_idx, row) in tbl.grid.iter().enumerate() {
        let min_h_pt = emitted_row_height_pt(tbl, row_idx, row);
        let rendered_h_pt = crate::core::table_metrics::estimated_row_render_height_pt(
            min_h_pt,
            row_max_font_pt(tbl, row_idx, row),
            row_insets_y_pt(row),
        );
        total_emu += pt_to_emu(rendered_h_pt);
    }
    // Never shrink below the original frame height.
    total_emu.max(pt_to_emu(tbl.frame.h_pt))
}

/// Build the `<a:tblPr>` element for a table.
///
/// With a template `table_style_id`, reference the style and enable
/// `firstRow` + `bandRow` so `PowerPoint` applies the style's header and
/// banding formatting.
///
/// Without one (the synthetic-styling path), still emit `firstRow="1"` when
/// the source table declared header rows via `table.header(...)`, so header
/// semantics survive a PPTX import round-trip. Rendering is
/// unaffected: synthetic header cells carry explicit `solidFill` + `b="1"`
/// direct formatting, which wins the style cascade, and the shipped
/// `tableStyles.xml` defines no styles for the flag to activate.
fn table_properties(tbl: &Table, table_style_id: Option<&str>) -> Element {
    table_style_id.map_or_else(
        || {
            if tbl.header_rows > 0 {
                a::tbl_pr_builder().first_row(true).build()
            } else {
                a::tbl_pr()
            }
        },
        |style_id| {
            a::tbl_pr_builder()
                .table_style_id(style_id)
                .first_row(true) // Enable firstRow styling for header detection
                .band_row(true) // Enable banded rows
                .build()
        },
    )
}

/// Lower a Table to a `p:graphicFrame` element.
///
/// # Arguments
/// * `table_style_id` - Optional GUID for template table style (e.g., `{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}`)
///
/// # Panics
///
/// Panics if `row_heights_pt` is non-empty but missing the last element (shouldn't happen).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn lower_table(
    tbl: &Table,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    table_style_id: Option<&str>,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("Table {shape_id}");

    // Calculate column widths
    let num_cols = tbl.grid.first().map_or(0, std::vec::Vec::len);
    let col_widths: Vec<i64> = if tbl.col_widths_pt.is_empty() {
        let col_w =
            if num_cols > 0 { pt_to_emu(tbl.frame.w_pt / num_cols as f64) } else { 0 };
        vec![col_w; num_cols]
    } else {
        tbl.col_widths_pt.iter().map(|&w| pt_to_emu(w)).collect()
    };

    // Build table grid with column identity extensions
    let mut tbl_grid = a::tbl_grid();
    for (col_idx, &w) in col_widths.iter().enumerate() {
        tbl_grid = tbl_grid.with_child(a::grid_col(w, 20000 + col_idx as u32));
    }

    // Build table properties - use template style if available
    let tbl_pr = table_properties(tbl, table_style_id);

    // Build table rows with row identity extensions
    let mut tbl_elem = a::tbl().with_child(tbl_pr).with_child(tbl_grid);

    for (row_idx, row) in tbl.grid.iter().enumerate() {
        let phantom_font_pt =
            row_phantom_font_pt(tbl, row).map(|_| row_max_font_pt(tbl, row_idx, row));
        let mut tr = a::tr(pt_to_emu(emitted_row_height_pt(tbl, row_idx, row)));
        for cell in row {
            let font = if cell.gap { Some(GAP_FONT_PT) } else { phantom_font_pt };
            tr = tr.with_child(lower_table_cell(cell, rels, font));
        }
        tr = tr.with_child(a::tr_row_id_ext(10000 + row_idx as u32));
        tbl_elem = tbl_elem.with_child(tr);
    }

    // Compute frame height from estimated rendered row heights.
    // <a:tr h="…"> is a MINIMUM row height — PowerPoint expands rows to fit
    // their content, but the graphicFrame's <a:ext cy="…"> must already be
    // large enough or PowerPoint triggers the repair dialog.
    let frame_h_emu = estimate_table_frame_height(tbl);

    // Build graphic frame
    let graphic_data = a::graphic_data_table().with_child(tbl_elem);
    let graphic = a::graphic().with_child(graphic_data);

    p::graphic_frame()
        .with_child(p::nv_graphic_frame_pr(shape_id, &name))
        .with_child(p::xfrm(
            pt_to_emu(tbl.frame.x_pt),
            pt_to_emu(tbl.frame.y_pt),
            pt_to_emu(tbl.frame.w_pt),
            frame_h_emu,
        ))
        .with_child(graphic)
}

// =============================================================================
// Charts
// =============================================================================

/// Lower a Chart to a `p:graphicFrame` element.
///
/// Charts are embedded as native `PowerPoint` chart objects using `p:graphicFrame`
/// with a `c:chart` reference inside `a:graphicData`.
pub fn lower_chart(
    chart: &Chart,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    chart_target: &str,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("Chart {shape_id}");

    // Add chart relationship
    let r_id = rels.add(RelType::Chart, chart_target.to_string(), false);

    // Build graphic data with chart reference
    let graphic_data = p::graphic_data_chart(&r_id);
    let graphic = a::graphic().with_child(graphic_data);

    // Build graphic frame with transform
    p::graphic_frame()
        .with_child(p::nv_graphic_frame_pr(shape_id, &name))
        .with_child(p::xfrm(
            pt_to_emu(chart.frame.x_pt),
            pt_to_emu(chart.frame.y_pt),
            pt_to_emu(chart.frame.w_pt),
            pt_to_emu(chart.frame.h_pt),
        ))
        .with_child(graphic)
}

// =============================================================================
// Type-string variants (for template placeholder types like "ctrTitle")
// =============================================================================

/// Lower a `TextBox` for placeholder fill with optional template styling defaults.
///
/// When `template_style` is provided, uses those values as defaults for text that
/// doesn't have explicit formatting. Content formatting always takes precedence.
/// When `insets` is provided, applies text body insets from the placeholder spec.
pub fn lower_textbox_for_placeholder_with_style(
    tb: &TextBox,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    ph_type: Option<&str>,
    ph_idx: u32,
    style_ctx: PlaceholderTextStyleContext<'_>,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("PH Text {shape_id}");

    // For placeholder fills, spPr is empty
    let sp_pr = p::sp_pr();

    // Build text body with optional insets
    // Only emit insets if they differ from OOXML defaults (7.2pt L/R, 3.6pt T/B)
    // to preserve PowerPoint's inheritance from layout/master
    let wrap = if tb.wrap { "square" } else { "none" };
    let mut body_pr_builder = a::body_pr().wrap(wrap);
    if let Some(v_align) = tb.v_align {
        let anchor = match v_align {
            VAlign::Top => "t",
            VAlign::Middle => "ctr",
            VAlign::Bottom => "b",
        };
        body_pr_builder = body_pr_builder.anchor(anchor);
    }
    if let Some(ins) = style_ctx.insets {
        const DEFAULT_LR: f64 = 7.2;
        const DEFAULT_TB: f64 = 3.6;
        const EPSILON: f64 = 0.01;

        // Only emit non-default insets
        if (ins.left_pt - DEFAULT_LR).abs() > EPSILON {
            body_pr_builder = body_pr_builder.l_ins(pt_to_emu(ins.left_pt));
        }
        if (ins.top_pt - DEFAULT_TB).abs() > EPSILON {
            body_pr_builder = body_pr_builder.t_ins(pt_to_emu(ins.top_pt));
        }
        if (ins.right_pt - DEFAULT_LR).abs() > EPSILON {
            body_pr_builder = body_pr_builder.r_ins(pt_to_emu(ins.right_pt));
        }
        if (ins.bottom_pt - DEFAULT_TB).abs() > EPSILON {
            body_pr_builder = body_pr_builder.b_ins(pt_to_emu(ins.bottom_pt));
        }
    }
    let mut body_pr_elem = body_pr_builder.build();
    if tb.autofit {
        body_pr_elem = body_pr_elem.with_child(Element::empty(Some("a"), "normAutofit"));
    }

    let mut tx_body = p::tx_body().with_child(body_pr_elem).with_child(a::lst_style());

    for para in &tb.paragraphs {
        tx_body = tx_body.with_child(lower_paragraph_with_defaults(
            para,
            tb.text_dir,
            rels,
            style_ctx.template_style,
            style_ctx.inherit_body_list_style && tb.autostyle,
        ));
    }

    p::sp()
        .with_child(
            p::nv_sp_pr(shape_id, &name)
                .with_sp_locks(true)
                .with_ph_optional_type(ph_type, ph_idx)
                .build(),
        )
        .with_child(sp_pr)
        .with_child(tx_body)
}

/// Lower a Picture for placeholder fill using explicit type string.
///
/// `ph_type` is `Option<&str>` to support content placeholders with no type attribute.
/// `ph_frame` provides the placeholder's frame for contain-mode inset calculation.
pub fn lower_picture_for_placeholder_with_type(
    pic: &Picture,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    media_target: &str,
    ph_type: Option<&str>,
    ph_idx: u32,
    ph_frame: Option<&Frame>,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("PH Picture {shape_id}");

    let r_id = rels.add(RelType::Image, media_target.to_string(), false);

    // For placeholder fills, spPr is empty
    let mut sp_pr = p::sp_pr();

    // Use placeholder frame for contain inset calculation, fall back to picture's own frame
    let target_frame = ph_frame.unwrap_or(&pic.frame);
    let mut fill = blip_fill_for_picture(pic, &r_id, target_frame);

    // A picture drawn at its bounds: where it shows in the placeholder,
    // cropped to that.
    if pic.fit == ImageFit::Bounds
        && let Some((shown, (l, t, r, b))) = bounds_in_frame(&pic.frame, target_frame)
    {
        if let Some(shown) = shown {
            sp_pr = sp_pr.with_child(a::xfrm(
                pt_to_emu(shown.x_pt),
                pt_to_emu(shown.y_pt),
                pt_to_emu(shown.w_pt),
                pt_to_emu(shown.h_pt),
            ));
        }
        if l != 0 || t != 0 || r != 0 || b != 0 {
            fill = p::blip_fill_cropped(&r_id, l, t, r, b);
        }
    }

    p::pic()
        .with_child(p::nv_pic_pr_with_ph_optional_type(shape_id, &name, ph_type, ph_idx))
        .with_child(fill)
        .with_child(sp_pr)
}

/// Lower a Table for placeholder fill using explicit type string.
///
/// `ph_type` is `Option<&str>` to support content placeholders with no type attribute.
/// `ph_frame` provides the placeholder's position/size from the layout.
///
/// # Panics
///
/// Panics if `row_heights_pt` is non-empty but missing the last element (shouldn't happen).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn lower_table_for_placeholder_with_type(
    tbl: &Table,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    ph_type: Option<&str>,
    ph_idx: u32,
    table_style_id: Option<&str>,
    ph_frame: &Frame,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("PH Table {shape_id}");

    // Use placeholder width for column sizing
    let num_cols = tbl.grid.first().map_or(0, std::vec::Vec::len);
    let col_widths: Vec<i64> = if tbl.col_widths_pt.is_empty() {
        let col_w =
            if num_cols > 0 { pt_to_emu(ph_frame.w_pt / num_cols as f64) } else { 0 };
        vec![col_w; num_cols]
    } else {
        tbl.col_widths_pt.iter().map(|&w| pt_to_emu(w)).collect()
    };

    let mut tbl_grid = a::tbl_grid();
    for (col_idx, &w) in col_widths.iter().enumerate() {
        tbl_grid = tbl_grid.with_child(a::grid_col(w, 20000 + col_idx as u32));
    }

    // Build table properties - use template style if available
    let tbl_pr = table_properties(tbl, table_style_id);

    let mut tbl_elem = a::tbl().with_child(tbl_pr).with_child(tbl_grid);

    for (row_idx, row) in tbl.grid.iter().enumerate() {
        let phantom_font_pt =
            row_phantom_font_pt(tbl, row).map(|_| row_max_font_pt(tbl, row_idx, row));
        let mut tr = a::tr(pt_to_emu(emitted_row_height_pt(tbl, row_idx, row)));
        for cell in row {
            let font = if cell.gap { Some(GAP_FONT_PT) } else { phantom_font_pt };
            tr = tr.with_child(lower_table_cell(cell, rels, font));
        }
        tr = tr.with_child(a::tr_row_id_ext(10000 + row_idx as u32));
        tbl_elem = tbl_elem.with_child(tr);
    }

    let graphic_data = a::graphic_data_table().with_child(tbl_elem);
    let graphic = a::graphic().with_child(graphic_data);

    // Calculate table dimensions
    let table_width_emu: i64 = col_widths.iter().sum();
    let placeholder_width_emu = pt_to_emu(ph_frame.w_pt);
    let placeholder_height_emu = pt_to_emu(ph_frame.h_pt);

    // Estimate the rendered table height. Placeholder-fill tables carry a
    // zero-height model frame, so summing empty `row_heights_pt` used to emit
    // `<a:ext cy="0"/>` — `PowerPoint` then has no box to reflow the table in.
    // The estimator respects authored row minimums and grows
    // rows to fit their largest font, exactly like the free-table writer.
    let table_height_emu = estimate_table_frame_height(tbl);

    // Calculate x offset based on horizontal alignment
    let x_offset_emu = match tbl.h_align {
        TableHAlign::Left => 0,
        TableHAlign::Center => (placeholder_width_emu - table_width_emu) / 2,
        TableHAlign::Right => placeholder_width_emu - table_width_emu,
    };

    // Calculate y offset based on vertical alignment
    let y_offset_emu = match tbl.v_align {
        TableVAlign::Top => 0,
        TableVAlign::Middle => (placeholder_height_emu - table_height_emu) / 2,
        TableVAlign::Bottom => placeholder_height_emu - table_height_emu,
    };

    // Use placeholder's position with alignment offsets
    p::graphic_frame()
        .with_child(p::nv_graphic_frame_pr_with_ph_optional_type(
            shape_id, &name, ph_type, ph_idx,
        ))
        .with_child(p::xfrm(
            pt_to_emu(ph_frame.x_pt) + x_offset_emu,
            pt_to_emu(ph_frame.y_pt) + y_offset_emu,
            table_width_emu,
            table_height_emu,
        ))
        .with_child(graphic)
}

/// Lower a `TableCell` to an `a:tc` element.
///
/// `phantom_font_pt` is the row's effective font (see
/// [`row_phantom_font_pt`]): content-less paragraphs and phantom runs are
/// emitted at that size so an empty cell adds no extra row height.
fn lower_table_cell(
    cell: &TableCell,
    rels: &mut RelationshipManager,
    phantom_font_pt: Option<f64>,
) -> Element {
    // Build text body for cell
    let mut tx_body = a::tx_body()
        .with_child(a::body_pr().build())
        .with_child(a::lst_style());

    for para in &cell.paragraphs {
        tx_body = tx_body.with_child(lower_cell_paragraph(para, rels, phantom_font_pt));
    }

    // Build cell properties
    let tc_pr = build_cell_props(cell);

    // Span/merge attributes. The origin of a span carries
    // gridSpan/rowSpan; covered positions are continuation cells marked
    // hMerge/vMerge. A span of <= 1 emits no attribute (the OOXML default).
    let mut tc = a::tc();
    if cell.grid_span > 1 {
        tc = tc.with_attr("gridSpan", cell.grid_span.to_string());
    }
    if cell.row_span > 1 {
        tc = tc.with_attr("rowSpan", cell.row_span.to_string());
    }
    if cell.h_merge {
        tc = tc.with_attr("hMerge", "1");
    }
    if cell.v_merge {
        tc = tc.with_attr("vMerge", "1");
    }

    tc.with_child(tx_body).with_child(tc_pr)
}

/// Lower one table-cell paragraph, normalizing content-less text so the
/// cell adds no extra row height.
///
/// With a row font signal (`phantom_font_pt`):
/// - a paragraph whose runs are all phantom (or that has no runs) drops the
///   phantom runs and emits a paragraph mark sized to the row —
///   `<a:endParaRPr sz="…">`, the shape `PowerPoint` itself writes for
///   empty cells;
/// - phantom runs sitting next to real content are re-sized to the row font
///   so their `rPr sz` cannot stretch the line box.
///
/// Without a signal (a table with no rendered content anywhere) paragraphs
/// pass through unchanged.
fn lower_cell_paragraph(
    para: &Paragraph,
    rels: &mut RelationshipManager,
    phantom_font_pt: Option<f64>,
) -> Element {
    let Some(font_pt) = phantom_font_pt else {
        return lower_paragraph(para, TextDirection::Ltr, rels);
    };

    if para.runs.iter().all(is_phantom_run) {
        let empty = Paragraph { props: para.props.clone(), runs: Vec::new() };
        return lower_paragraph_impl(&empty, TextDirection::Ltr, rels, Some(font_pt));
    }

    if para.runs.iter().any(is_phantom_run) {
        let resized = Paragraph {
            props: para.props.clone(),
            runs: para
                .runs
                .iter()
                .map(|run| {
                    if is_phantom_run(run) {
                        let mut run = run.clone();
                        run.style.size_pt = font_pt;
                        run
                    } else {
                        run.clone()
                    }
                })
                .collect(),
        };
        return lower_paragraph(&resized, TextDirection::Ltr, rels);
    }

    lower_paragraph(para, TextDirection::Ltr, rels)
}

/// Build table cell properties. Cells without insets of their own keep
/// OOXML's defaults (0.1 in left and right, 0.05 in top and bottom).
fn build_cell_props(cell: &TableCell) -> Element {
    let mut builder = a::tc_pr();
    if let Some(m) = cell.margins {
        builder = builder.margins(
            pt_to_emu(m.left_pt),
            pt_to_emu(m.top_pt),
            pt_to_emu(m.right_pt),
            pt_to_emu(m.bottom_pt),
        );
    }

    // Vertical alignment
    if let Some(v_align) = cell.v_align {
        let anchor = match v_align {
            VAlign::Top => "t",
            VAlign::Middle => "ctr",
            VAlign::Bottom => "b",
        };
        builder = builder.anchor(anchor);
    }

    // Fill color
    if let Some(rgb) = cell.fill {
        builder = builder.solid_fill_alpha(rgb.r, rgb.g, rgb.b, cell.fill_alpha);
    }

    // Borders
    if let Some(borders) = &cell.borders {
        builder = add_borders(builder, borders);
    }

    builder.build()
}

/// Add borders to cell properties builder.
fn add_borders(mut builder: a::TcPrBuilder, borders: &CellBorders) -> a::TcPrBuilder {
    if let Some(b) = &borders.left {
        builder = builder.ln_l(border_side(b));
    }
    if let Some(b) = &borders.right {
        builder = builder.ln_r(border_side(b));
    }
    if let Some(b) = &borders.top {
        builder = builder.ln_t(border_side(b));
    }
    if let Some(b) = &borders.bottom {
        builder = builder.ln_b(border_side(b));
    }
    builder
}

/// A border side's line: a solid one, or none at all for a zero width.
fn border_side(side: &crate::model::BorderSide) -> Element {
    if side.width_pt <= 0.0 {
        return a::no_border_line();
    }
    let (r, g, b) = side.color.map_or((0, 0, 0), |c| (c.r, c.g, c.b));
    a::with_dash(
        a::border_line_alpha(pt_to_emu(side.width_pt).max(1), r, g, b, side.alpha),
        side.dash.as_ref(),
        side.cap,
    )
}

/// Lower a Shape to a `p:sp` element.
#[allow(clippy::cast_possible_truncation)] // corner radius adjustment fits in i64
pub fn lower_shape(
    shape: &Shape,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
) -> Element {
    let shape_id = ids.allocate();
    let name = format!("Shape {shape_id}");

    let preset = match shape.kind {
        ShapeKind::Rect => "rect",
        ShapeKind::RoundRect => "roundRect",
        ShapeKind::Ellipse => "ellipse",
        ShapeKind::Line => "line",
        ShapeKind::HomePlate => "homePlate",
        ShapeKind::Chevron => "chevron",
        ShapeKind::Pentagon => "pentagon",
    };

    // Build preset geometry with optional corner radius adjustment
    let prst_geom = shape.corner_radius_pt.map_or_else(
        || a::prst_geom(preset),
        |radius_pt| {
            // Calculate adjustment value for roundRect (0-50000 range)
            // PowerPoint expects the adjustment as a percentage of the shorter dimension
            let min_dim = shape.frame.w_pt.min(shape.frame.h_pt);
            let adj_val = if min_dim > 0.0 {
                ((radius_pt / min_dim) * 100_000.0).min(50_000.0) as i64
            } else {
                16667 // Default ~16.67%
            };
            a::prst_geom_with_adj(preset, adj_val)
        },
    );

    // A line flipped both ways runs from the frame's bottom-right corner
    // to its top-left, and its dashes start there.
    let xfrm = a::xfrm_rotated(
        pt_to_emu(shape.frame.x_pt),
        pt_to_emu(shape.frame.y_pt),
        pt_to_emu(shape.frame.w_pt),
        pt_to_emu(shape.frame.h_pt),
        shape.rotation_deg,
    );
    let xfrm = if shape.reversed {
        xfrm.with_attr("flipH", "1").with_attr("flipV", "1")
    } else {
        xfrm
    };

    // Build shape properties
    let mut sp_pr = p::sp_pr().with_child(xfrm).with_child(prst_geom);

    // Add fill
    if let Some(fill) = &shape.fill
        && let Some(rgb) = fill.color
    {
        sp_pr = sp_pr.with_child(a::solid_fill_rgba(rgb.r, rgb.g, rgb.b, fill.alpha));
    }

    // Add stroke
    if let Some(stroke) = &shape.stroke {
        let (r, g, b) = stroke.color.map_or((0, 0, 0), |c| (c.r, c.g, c.b));
        sp_pr = sp_pr.with_child(a::with_dash(
            a::ln_with_fill_alpha(pt_to_emu(stroke.width_pt), r, g, b, stroke.alpha),
            stroke.dash.as_ref(),
            stroke.cap,
        ));
    }

    let mut nv_sp_pr = p::nv_sp_pr(shape_id, &name);
    if let Some(link) = &shape.link {
        nv_sp_pr = nv_sp_pr.with_click(shape_click(link, rels));
    }
    let mut sp = p::sp().with_child(nv_sp_pr.build()).with_child(sp_pr);

    // Add text body if paragraphs are present
    if let Some(ref paragraphs) = shape.paragraphs {
        let anchor = shape.text_style.as_ref().map_or("ctr", |s| match s.anchor {
            VAlign::Top => "t",
            VAlign::Middle => "ctr",
            VAlign::Bottom => "b",
        });

        let mut tx_body = p::tx_body().with_child(a::body_pr_anchor(anchor));

        // Add lstStyle (empty but required)
        tx_body = tx_body.with_child(a::lst_style());

        // Add paragraphs
        for para in paragraphs {
            tx_body = tx_body.with_child(lower_paragraph(para, TextDirection::Ltr, rels));
        }

        sp = sp.with_child(tx_body);
    }

    sp
}

/// Merge adjacent non-line-break text runs that share the same style and hyperlink.
///
/// The Typst engine emits one `TextRun` per word/character (each positioned
/// separately).  Keeping them separate in OOXML bloats the XML and triggers
/// `PowerPoint`'s repair dialog (which coalesces them anyway).
///
/// Bold and italic compare as [`run_flag_override`] reduces them against
/// `template_style` (none for free text), so an unset run and an explicitly
/// regular one still merge wherever they lower to the same `a:rPr`.
fn merge_runs(
    runs: &[TextRun],
    template_style: Option<&PlaceholderDefaultStyle>,
) -> Vec<TextRun> {
    let bold_default = template_style.and_then(|style| style.bold);
    let italic_default = template_style.and_then(|style| style.italic);
    let mut merged: Vec<TextRun> = Vec::with_capacity(runs.len());
    for run in runs {
        if run.is_line_break {
            merged.push(run.clone());
            continue;
        }
        let mut run = run.clone();
        run.style.bold = run_flag_override(run.style.bold, bold_default);
        run.style.italic = run_flag_override(run.style.italic, italic_default);
        let can_merge = merged.last().is_some_and(|prev: &TextRun| {
            !prev.is_line_break
                && prev.math.is_none()
                && run.math.is_none()
                && prev.style == run.style
                && prev.hyperlink == run.hyperlink
        });
        if can_merge {
            merged.last_mut().unwrap().text.push_str(&run.text);
        } else {
            merged.push(run);
        }
    }
    merged
}

/// Lower a Paragraph to an `a:p` element.
pub fn lower_paragraph(
    para: &Paragraph,
    text_dir: TextDirection,
    rels: &mut RelationshipManager,
) -> Element {
    lower_paragraph_impl(para, text_dir, rels, None)
}

/// [`lower_paragraph`] with an optional explicit size for the paragraph
/// mark of an empty paragraph. Table cells pass the row's effective font so
/// the `<a:endParaRPr>` line box matches the row instead of falling back to
/// the presentation default; everything else passes `None`.
fn lower_paragraph_impl(
    para: &Paragraph,
    text_dir: TextDirection,
    rels: &mut RelationshipManager,
    empty_para_sz_pt: Option<f64>,
) -> Element {
    let mut p_elem = a::p();

    // Build paragraph properties
    let mut p_pr = a::p_pr();

    // Alignment
    let algn = match para.props.align {
        ParaAlign::Left => "l",
        ParaAlign::Center => "ctr",
        ParaAlign::Right => "r",
        ParaAlign::Justify => "just",
    };
    p_pr = p_pr.algn(algn);

    // RTL
    if text_dir == TextDirection::Rtl {
        p_pr = p_pr.rtl(true);
    }

    // Bullet and indentation
    if let Some(bullet) = &para.props.bullet {
        // Add left margin for bullets
        let mar_l = pt_to_emu(para.props.indent_pt);
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }

        p_pr = apply_bullet_font(p_pr, bullet);
        match bullet.kind {
            BulletKind::Unordered => {
                p_pr = p_pr.bu_char(bullet.char_override.unwrap_or('•'));
            }
            BulletKind::Decimal => {
                p_pr = p_pr.bu_auto_num_at(
                    bullet_auto_num(bullet, "arabicPeriod"),
                    bullet.start_at,
                );
            }
        }
    }

    // Hanging indent (marL + negative indent for first line)
    if para.props.first_line_indent_pt != 0.0 {
        let mar_l = pt_to_emu(para.props.indent_pt);
        let indent = pt_to_emu(para.props.first_line_indent_pt);
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }
        p_pr = p_pr.indent(indent);
    }

    p_elem = p_elem.with_child(p_pr.build());

    // Merge adjacent runs with identical formatting
    let merged = merge_runs(&para.runs, None);

    // Add runs
    for run in &merged {
        if run.is_line_break {
            p_elem = p_elem.with_child(a::br());
        } else {
            p_elem = p_elem.with_child(lower_text_run(run, rels));
        }
    }

    // Only emit endParaRPr for empty paragraphs (paragraphs with runs don't need it)
    if merged.is_empty() {
        p_elem = p_elem.with_child(empty_para_sz_pt.map_or_else(
            || a::end_para_r_pr("en-US"),
            |sz_pt| a::end_para_r_pr_sized("en-US", pt_to_hundredths(sz_pt)),
        ));
    }

    p_elem
}

/// Lower a `TextRun` to an `a:r` element, or an equation's to `a14:m`.
pub fn lower_text_run(run: &TextRun, rels: &mut RelationshipManager) -> Element {
    if let Some(math) = &run.math {
        return lower_math(math, run);
    }
    let mut r_pr = a::r_pr()
        .sz(pt_to_hundredths(run.style.size_pt))
        // Always set b, i, u, strike explicitly to match old behavior
        .b(run.style.bold.unwrap_or(false))
        .i(run.style.italic.unwrap_or(false))
        .u(if run.style.underline { "sng" } else { "none" })
        .strike(if run.style.strikethrough { "sngStrike" } else { "noStrike" })
        .lang("en-US")
        .dirty(false);

    // Color
    if let Some(rgb) = run.style.color {
        r_pr = r_pr.solid_fill_alpha(rgb.r, rgb.g, rgb.b, run.style.alpha);
    }

    if let Some(spacing) = run.style.spacing_pt {
        r_pr = r_pr.spc(pt_to_hundredths(spacing));
    }
    if let Some(baseline) = run.style.baseline {
        r_pr = r_pr.baseline(baseline.to_ooxml());
    }

    // Font (only if not default)
    if run.style.font != "Calibri" {
        r_pr = r_pr.latin(&run.style.font);
    }

    // Hyperlink: after the fonts, as the schema orders `a:rPr`'s children.
    if let Some(link) = &run.hyperlink {
        r_pr = link_click(r_pr, link, rels);
    }

    a::r().with_child(r_pr.build()).with_child(a::t(&run.text))
}

/// A run's click action over its relationship: an external URL, or a jump
/// to another slide of the deck.
fn link_click(
    r_pr: a::RPrBuilder,
    link: &Hyperlink,
    rels: &mut RelationshipManager,
) -> a::RPrBuilder {
    match link {
        Hyperlink::Url(url) => {
            let r_id = rels.add(RelType::Hyperlink, url.clone(), true);
            r_pr.hlink_click(&r_id)
        }
        Hyperlink::Slide { slide } => {
            let r_id = rels.add(RelType::Slide, slide_target(*slide), false);
            r_pr.slide_jump_click(&r_id)
        }
    }
}

/// A shape's click action over its relationship (`a:hlinkClick` in its
/// `p:cNvPr`): an external URL, or a jump to another slide of the deck.
fn shape_click(link: &Hyperlink, rels: &mut RelationshipManager) -> Element {
    let click = Element::empty(Some("a"), "hlinkClick");
    match link {
        Hyperlink::Url(url) => {
            let r_id = rels.add(RelType::Hyperlink, url.clone(), true);
            click.with_ns_attr("r", "id", r_id)
        }
        Hyperlink::Slide { slide } => {
            let r_id = rels.add(RelType::Slide, slide_target(*slide), false);
            click
                .with_ns_attr("r", "id", r_id)
                .with_attr("action", "ppaction://hlinksldjump")
        }
    }
}

/// The target of a relationship from a slide to slide `number` (from 1),
/// relative to the slides' folder, as `PowerPoint` writes it.
pub fn slide_target(number: usize) -> String {
    format!("slide{number}.xml")
}

/// The typeface `PowerPoint` sets its math in.
pub const MATH_FONT: &str = "Cambria Math";

/// An equation as `PowerPoint` stores one in a paragraph: an `a14:m` that
/// holds the Office Math, a display equation in a math paragraph
/// (`m:oMathPara`) centred in the text box. Each math run is set in the
/// run's size and colour, in `PowerPoint`'s math font. The slide writer
/// wraps a shape that holds one in `mc:AlternateContent`, with a fallback
/// for readers without Office 2010's math.
fn lower_math(math: &MathZone, run: &TextRun) -> Element {
    let mut r_pr = a::r_pr().lang("en-US").sz(pt_to_hundredths(run.style.size_pt));
    if let Some(rgb) = run.style.color {
        r_pr = r_pr.solid_fill_alpha(rgb.r, rgb.g, rgb.b, run.style.alpha);
    }
    let r_pr = super::serialize_fragment(&r_pr.latin(MATH_FONT).build());
    let omml = math.omml.replace("<a:rPr/>", &r_pr);
    let omml = if math.display {
        format!(
            "<m:oMathPara><m:oMathParaPr><m:jc m:val=\"centerGroup\"/></m:oMathParaPr>{omml}</m:oMathPara>"
        )
    } else {
        omml
    };
    Element {
        ns_prefix: Some("a14"),
        name: "m",
        attributes: vec![],
        content: super::ElementContent::RawXml(omml),
    }
    .with_ns_attr("xmlns", "a14", super::namespaces::uri::DRAWING_ML_2010)
    .with_ns_attr("xmlns", "m", super::namespaces::uri::MATH)
}

/// Whether an element holds an equation (`a14:m`).
#[must_use]
pub fn has_math(element: &Element) -> bool {
    if element.ns_prefix == Some("a14") && element.name == "m" {
        return true;
    }
    match &element.content {
        super::ElementContent::Children(children) => children.iter().any(has_math),
        _ => false,
    }
}

// =============================================================================
// Template-aware lowering (applies template defaults when content uses defaults)
// =============================================================================

/// Apply bullet properties for placeholder content that inherits body list style.
///
/// When the slide layout provides a body list style, we only need to emit
/// overrides: `buNone` for non-bulleted paragraphs, explicit numbering for
/// ordered lists, or a custom character for unordered lists.
fn apply_inherited_bullet_props(
    mut p_pr: a::PPrBuilder,
    para: &Paragraph,
) -> a::PPrBuilder {
    match para.props.bullet.as_ref() {
        // If bullet is explicitly None, emit buNone to override master's bullet.
        // This is needed for header text that shouldn't have bullets.
        None => {
            p_pr = p_pr.bu_none();
        }
        Some(bullet) => match bullet.kind {
            // For ordered placeholder content, force decimal numbering even with lvl set.
            BulletKind::Decimal => {
                p_pr = apply_bullet_font(p_pr, bullet);
                p_pr = p_pr.bu_auto_num_at(
                    bullet_auto_num(bullet, "arabicPeriod"),
                    bullet.start_at,
                );
            }
            // For unordered lists with a custom marker, emit it explicitly.
            // Otherwise, let the master/body style provide the marker glyph.
            BulletKind::Unordered => {
                p_pr = apply_bullet_font(p_pr, bullet);
                if let Some(ch) = bullet.char_override {
                    p_pr = p_pr.bu_char(ch);
                }
            }
        },
    }
    p_pr
}

/// Apply explicit paragraph properties when no inheritable body style is available.
///
/// Emits alignment, RTL direction, bullet characters/numbering, and left margin
/// directly on the paragraph so the content is self-contained.
fn apply_explicit_paragraph_props(
    mut p_pr: a::PPrBuilder,
    para: &Paragraph,
    text_dir: TextDirection,
    template_style: Option<&PlaceholderDefaultStyle>,
) -> a::PPrBuilder {
    let algn = match para.props.align {
        ParaAlign::Left => "l",
        ParaAlign::Center => "ctr",
        ParaAlign::Right => "r",
        ParaAlign::Justify => "just",
    };
    p_pr = p_pr.algn(algn);

    if text_dir == TextDirection::Rtl {
        p_pr = p_pr.rtl(true);
    }

    // Handle bullets and indentation for non-placeholder content
    if let Some(ref bullet) = para.props.bullet {
        let mar_l = pt_to_emu(explicit_bullet_margin_pt(para));
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }

        p_pr = apply_bullet_font(p_pr, bullet);
        match bullet.kind {
            BulletKind::Unordered => {
                let bullet_char = bullet
                    .char_override
                    .or_else(|| {
                        let style = template_style?;
                        style.bullet_char
                    })
                    .unwrap_or('•');
                p_pr = p_pr.bu_char(bullet_char);
            }
            BulletKind::Decimal => {
                let auto_num = bullet
                    .auto_num
                    .as_deref()
                    .or_else(|| {
                        let style = template_style?;
                        style.bullet_auto_num.as_deref()
                    })
                    .unwrap_or("arabicPeriod");
                p_pr = p_pr.bu_auto_num_at(auto_num, bullet.start_at);
            }
        }
    }
    p_pr
}

/// Lower a Paragraph with optional template styling defaults.
fn lower_paragraph_with_defaults(
    para: &Paragraph,
    text_dir: TextDirection,
    rels: &mut RelationshipManager,
    template_style: Option<&PlaceholderDefaultStyle>,
    inherit_body_list_style: bool,
) -> Element {
    let mut p_elem = a::p();

    // Apply paragraph properties
    let mut p_pr = a::p_pr();

    // If we have a level set, keep it on the paragraph regardless of whether
    // the slide can inherit list styling from the master. This preserves the
    // semantic nesting depth while allowing an explicit bullet fallback when
    // body styles are unavailable.
    if let Some(level) = para.props.level {
        p_pr = p_pr.lvl(level);
    }

    if para.props.level.is_some() && inherit_body_list_style {
        p_pr = apply_inherited_bullet_props(p_pr, para);
    } else {
        p_pr = apply_explicit_paragraph_props(p_pr, para, text_dir, template_style);
        // When inheriting body list style but the paragraph has no level,
        // emit buNone to suppress template-inherited bullets (e.g. for
        // header and footnote placeholders whose template defines bullets).
        if inherit_body_list_style && para.props.bullet.is_none() {
            p_pr = p_pr.bu_none().mar_l(0).indent(0);
        }
    }

    // Hanging indent (marL + negative indent for first line).
    // Apply regardless of level so placeholder paragraphs can opt into hanging indent.
    if para.props.first_line_indent_pt != 0.0 {
        let mar_l = pt_to_emu(para.props.indent_pt);
        let indent = pt_to_emu(para.props.first_line_indent_pt);
        if mar_l > 0 {
            p_pr = p_pr.mar_l(mar_l);
        }
        p_pr = p_pr.indent(indent);
    }

    p_elem = p_elem.with_child(p_pr.build());

    // Merge adjacent runs with identical formatting
    let merged = merge_runs(&para.runs, template_style);

    // Lower runs with template defaults
    for run in &merged {
        if run.is_line_break {
            p_elem = p_elem.with_child(a::br());
        } else {
            p_elem = p_elem.with_child(lower_text_run_with_defaults(
                run,
                rels,
                template_style,
            ));
        }
    }

    // Only emit endParaRPr for empty paragraphs
    if merged.is_empty() {
        p_elem = p_elem.with_child(a::end_para_r_pr("en-US"));
    }

    p_elem
}

const PLACEHOLDER_LIST_INDENT_PER_LEVEL_PT: f64 = 18.0;

fn explicit_bullet_margin_pt(para: &Paragraph) -> f64 {
    if para.props.indent_pt != 0.0 {
        return para.props.indent_pt;
    }

    para.props
        .level
        .map_or(0.0, |level| f64::from(level) * PLACEHOLDER_LIST_INDENT_PER_LEVEL_PT)
}

/// The `b`/`i` value a placeholder run writes against the template's
/// `default`: a value the source set that is `true` or differs from the
/// default. A run whose source set no weight or style writes nothing and
/// inherits the placeholder's level style, which the Typst preview applies
/// through the template's own rules.
fn run_flag_override(value: Option<bool>, default: Option<bool>) -> Option<bool> {
    value.filter(|&value| default.is_some_and(|default| default != value) || value)
}

/// Lower a `TextRun` with optional template styling defaults.
///
/// For placeholder fills, we emit MINIMAL styling to let `PowerPoint` inherit from
/// the master/layout. Only content-specific overrides (bold/italic/underline for
/// inline emphasis) are emitted.
fn lower_text_run_with_defaults(
    run: &TextRun,
    rels: &mut RelationshipManager,
    template_style: Option<&PlaceholderDefaultStyle>,
) -> Element {
    if let Some(math) = &run.math {
        return lower_math(math, run);
    }
    // Without a resolved placeholder default style, there is nothing meaningful
    // to inherit from, so emit the full run styling just like a free textbox.
    let Some(template_style) = template_style else {
        return lower_text_run(run, rels);
    };

    let mut r_pr = a::r_pr().lang("en-US").dirty(false);

    if let Some(bold) = run_flag_override(run.style.bold, template_style.bold) {
        r_pr = r_pr.b(bold);
    }
    if let Some(italic) = run_flag_override(run.style.italic, template_style.italic) {
        r_pr = r_pr.i(italic);
    }

    // Underline/strike are run-local semantics rather than placeholder defaults,
    // so always emit them explicitly.
    r_pr = r_pr.u(if run.style.underline { "sng" } else { "none" });
    r_pr = r_pr.strike(if run.style.strikethrough { "sngStrike" } else { "noStrike" });

    // Font size: emit when it differs from template default
    if template_style
        .size_pt
        .is_none_or(|default| (default - run.style.size_pt).abs() > 0.01)
    {
        r_pr = r_pr.sz(pt_to_hundredths(run.style.size_pt));
    }

    if let Some(rgb) = run.style.color
        && (template_style.color != Some(rgb) || run.style.alpha.is_some_and(|a| a < 255))
    {
        r_pr = r_pr.solid_fill_alpha(rgb.r, rgb.g, rgb.b, run.style.alpha);
    }

    if let Some(spacing) = run.style.spacing_pt {
        r_pr = r_pr.spc(pt_to_hundredths(spacing));
    }
    if let Some(baseline) = run.style.baseline {
        r_pr = r_pr.baseline(baseline.to_ooxml());
    }

    // The placeholder's font is the template's (or, when it names none, the
    // theme's): a run that kept a font of its own (raw text's monospace,
    // say) writes it.
    let templates = |font: &str| font.eq_ignore_ascii_case(&run.style.font);
    if run.style.font != "Calibri"
        && !template_style.font.as_deref().is_some_and(templates)
    {
        r_pr = r_pr.latin(&run.style.font);
    }

    // Hyperlinks still need relationship
    if let Some(link) = &run.hyperlink {
        r_pr = link_click(r_pr, link, rels);
    }

    a::r().with_child(r_pr.build()).with_child(a::t(&run.text))
}

/// Lower an Item to the appropriate OOXML element.
pub fn lower_item(
    item: &Item,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    media_targets: &[String],
    chart_targets: &[String],
    table_style_id: Option<&str>,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> Element {
    match item {
        Item::TextBox(tb) => lower_textbox(tb, ids, rels, body_style_levels),
        Item::Picture(pic) => {
            let target = media_targets
                .get(pic.media_id)
                .map_or("../media/image1.png", std::string::String::as_str);
            lower_picture(pic, ids, rels, target)
        }
        Item::Table(tbl) => lower_table(tbl, ids, rels, table_style_id),
        Item::Shape(shape) => lower_shape(shape, ids, rels),
        Item::Chart(chart) => {
            let target = chart_targets
                .get(chart.chart_id)
                .map_or("../charts/chart1.xml", std::string::String::as_str);
            lower_chart(chart, ids, rels, target)
        }
        Item::Group(group) => lower_group(
            group,
            ids,
            rels,
            media_targets,
            chart_targets,
            table_style_id,
            body_style_levels,
        ),
        // FieldElement items are lowered at the placeholder fill level, not
        // as standalone items.  If one reaches this path, emit an empty shape
        // to avoid breaking the slide tree.
        Item::FieldElement { .. } => Element::empty(Some("p"), "sp"),
    }
}

/// Lower a Group to a `p:grpSp` element.
fn lower_group(
    group: &Group,
    ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    media_targets: &[String],
    chart_targets: &[String],
    table_style_id: Option<&str>,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> Element {
    // Calculate bounding box from children
    let (x, y, cx, cy) = calculate_group_bounds(&group.items);

    let shape_id = ids.allocate();

    let mut grp_sp = Element::new(Some("p"), "grpSp")
        .with_child(
            Element::new(Some("p"), "nvGrpSpPr")
                .with_child(
                    Element::empty(Some("p"), "cNvPr")
                        .with_attr("id", shape_id.to_string())
                        .with_attr("name", format!("Group {shape_id}")),
                )
                .with_child(Element::empty(Some("p"), "cNvGrpSpPr"))
                .with_child(Element::empty(Some("p"), "nvPr")),
        )
        .with_child(p::grp_sp_pr(x, y, cx, cy));

    // Add child items
    for child in &group.items {
        grp_sp = grp_sp.with_child(lower_item(
            child,
            ids,
            rels,
            media_targets,
            chart_targets,
            table_style_id,
            body_style_levels,
        ));
    }

    grp_sp
}

/// Calculate bounding box for a group of items.
fn calculate_group_bounds(items: &[Item]) -> (i64, i64, i64, i64) {
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;

    for item in items {
        let frame = match item {
            Item::TextBox(tb) => &tb.frame,
            Item::Picture(pic) => &pic.frame,
            Item::Table(tbl) => &tbl.frame,
            Item::Shape(shape) => &shape.frame,
            Item::Chart(chart) => &chart.frame,
            Item::Group(_) | Item::FieldElement { .. } => continue,
        };

        min_x = min_x.min(frame.x_pt);
        min_y = min_y.min(frame.y_pt);
        max_x = max_x.max(frame.x_pt + frame.w_pt);
        max_y = max_y.max(frame.y_pt + frame.h_pt);
    }

    if (min_x - f64::MAX).abs() < f64::EPSILON {
        (0, 0, 0, 0)
    } else {
        (
            pt_to_emu(min_x),
            pt_to_emu(min_y),
            pt_to_emu(max_x - min_x),
            pt_to_emu(max_y - min_y),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::default_trait_access)]

    use super::*;
    use crate::model::{
        BaselineShift, BorderSide, Bullet, DashStop, Fill, LineCap, LineDash, PresetDash,
        Rgb, Stroke,
    };
    use crate::output::ir::{Frame, ParaProps, TableHAlign, TableVAlign, TextStyle};
    use crate::output::ooxml::serialize::serialize_fragment;

    fn default_text_style() -> TextStyle {
        TextStyle::default()
    }

    #[test]
    fn test_lower_textbox() {
        let tb = TextBox {
            frame: Frame { x_pt: 100.0, y_pt: 100.0, w_pt: 200.0, h_pt: 50.0 },
            paragraphs: vec![Paragraph {
                props: Default::default(),
                runs: vec![TextRun {
                    text: "Hello".to_string(),
                    style: default_text_style(),
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: false,
            autofit: false,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_textbox(&tb, &mut ids, &mut rels, None);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<p:sp>"));
        assert!(xml.contains("<p:txBody>"));
        assert!(xml.contains("<a:t>Hello</a:t>"));
        assert!(xml.contains("wrap=\"square\""));
    }

    #[test]
    fn test_lower_textbox_with_formatting() {
        let tb = TextBox {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 20.0 },
            paragraphs: vec![Paragraph {
                props: Default::default(),
                runs: vec![TextRun {
                    text: "Bold".to_string(),
                    style: TextStyle {
                        bold: Some(true),
                        italic: Some(true),
                        color: Some(Rgb { r: 255, g: 0, b: 0 }),
                        ..default_text_style()
                    },
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: false,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: false,
            autofit: false,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_textbox(&tb, &mut ids, &mut rels, None);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("b=\"1\""));
        assert!(xml.contains("i=\"1\""));
        assert!(xml.contains("<a:solidFill>"));
        assert!(xml.contains("val=\"FF0000\""));
    }

    #[test]
    fn test_lower_textbox_with_hyperlink() {
        let tb = TextBox {
            frame: Frame::default(),
            paragraphs: vec![Paragraph {
                props: Default::default(),
                runs: vec![TextRun {
                    text: "Link".to_string(),
                    style: default_text_style(),
                    hyperlink: Some(Hyperlink::Url("https://example.com".to_string())),
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: false,
            autofit: false,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_textbox(&tb, &mut ids, &mut rels, None);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<a:hlinkClick"));
        assert!(xml.contains("r:id=\"rId1\""));
        assert_eq!(rels.len(), 1);
    }

    #[test]
    fn lower_text_run_writes_a_see_through_colour() {
        let run = TextRun {
            text: "Faint".to_string(),
            style: TextStyle {
                color: Some(Rgb { r: 0, g: 0, b: 0 }),
                alpha: Some(102),
                ..default_text_style()
            },
            ..TextRun::default()
        };
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_text_run(&run, &mut rels));
        assert!(
            xml.contains(
                r#"<a:solidFill><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:solidFill>"#
            ),
            "{xml}"
        );
    }

    #[test]
    fn lower_text_run_puts_the_link_after_the_font() {
        // `a:rPr`'s children follow the schema's sequence: the fill, the
        // fonts, then `a:hlinkClick`.
        let run = TextRun {
            text: "Link".to_string(),
            style: TextStyle {
                font: "Arial".to_string(),
                color: Some(Rgb { r: 0, g: 0, b: 255 }),
                ..default_text_style()
            },
            hyperlink: Some(Hyperlink::Url("https://example.com".to_string())),
            is_line_break: false,
            math: None,
        };
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_text_run(&run, &mut rels));
        let fill = xml.find("<a:solidFill>").expect("a fill");
        let latin = xml.find("<a:latin").expect("a font");
        let link = xml.find("<a:hlinkClick").expect("a link");
        assert!(fill < latin && latin < link, "{xml}");
        // The link keeps the run's colour instead of the theme's.
        assert!(
            xml.contains(
                "<a:hlinkClick r:id=\"rId1\"><a:extLst>\
                 <a:ext uri=\"{A12FA001-AC4F-418D-AE19-62706E023703}\">\
                 <ahyp:hlinkClr xmlns:ahyp=\"http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor\" val=\"tx\"/>\
                 </a:ext></a:extLst></a:hlinkClick>"
            ),
            "{xml}"
        );
    }

    #[test]
    fn lower_text_run_jumps_to_a_slide() {
        // A link to another slide: a slide relationship, inside the
        // package, and the click action `PowerPoint` writes for it.
        let run = TextRun {
            text: "Results".to_string(),
            style: default_text_style(),
            hyperlink: Some(Hyperlink::Slide { slide: 3 }),
            is_line_break: false,
            math: None,
        };
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_text_run(&run, &mut rels));
        assert!(
            xml.contains(
                "<a:hlinkClick r:id=\"rId1\" action=\"ppaction://hlinksldjump\"><a:extLst>"
            ),
            "{xml}"
        );
        let rels = serialize_fragment(&rels.to_rels_element());
        assert!(rels.contains("Target=\"slide3.xml\""), "{rels}");
        assert!(rels.contains("relationships/slide\""), "{rels}");
        assert!(!rels.contains("TargetMode"), "{rels}");
    }

    #[test]
    fn lower_text_run_emits_ooxml_baseline_attribute() {
        let cases = [
            (BaselineShift::Superscript, "baseline=\"30000\""),
            (BaselineShift::Subscript, "baseline=\"-25000\""),
            (BaselineShift::Percent(12_000), "baseline=\"12000\""),
        ];

        for (baseline, expected) in cases {
            let run = TextRun {
                text: "2".to_string(),
                style: TextStyle { baseline: Some(baseline), ..default_text_style() },
                hyperlink: None,
                is_line_break: false,
                math: None,
            };
            let mut rels = RelationshipManager::new();
            let xml = serialize_fragment(&lower_text_run(&run, &mut rels));

            assert!(
                xml.contains(expected),
                "expected {expected} for {baseline:?} in:\n{xml}"
            );
        }
    }

    #[test]
    fn a_picture_at_its_bounds_in_a_placeholder() {
        let frame = Frame { x_pt: 100.0, y_pt: 400.0, w_pt: 200.0, h_pt: 100.0 };
        let at = |x_pt, y_pt, w_pt, h_pt| Frame { x_pt, y_pt, w_pt, h_pt };
        // Filling the frame (to half a point): the layout's position.
        assert_eq!(
            bounds_in_frame(&at(100.2, 400.0, 199.7, 100.0), &frame),
            Some((None, (0, 0, 0, 0)))
        );
        // Inside it: its own position, uncropped.
        let inside = at(100.0, 400.0, 60.0, 100.0);
        assert_eq!(bounds_in_frame(&inside, &frame), Some((Some(inside), (0, 0, 0, 0))));
        // Past it: the frame's position, cropped to what it shows.
        assert_eq!(
            bounds_in_frame(&at(50.0, 400.0, 400.0, 100.0), &frame),
            Some((None, (12_500, 0, 37_500, 0)))
        );
        // Partly past it: the part it shows, cropped.
        assert_eq!(
            bounds_in_frame(&at(250.0, 450.0, 100.0, 100.0), &frame),
            Some((Some(at(250.0, 450.0, 50.0, 50.0)), (0, 0, 50_000, 50_000)))
        );
        // Outside it.
        assert_eq!(bounds_in_frame(&at(0.0, 0.0, 10.0, 10.0), &frame), None);
    }

    #[test]
    fn test_lower_textbox_autostyle_emits_lst_style_and_autofit() {
        let tb = TextBox {
            frame: Frame::default(),
            paragraphs: vec![Paragraph {
                props: ParaProps {
                    align: ParaAlign::Left,
                    indent_pt: 0.0,
                    first_line_indent_pt: 0.0,
                    bullet: None,
                    level: Some(0),
                    space_before_pt: None,
                    line_spacing: None,
                },
                runs: vec![TextRun {
                    text: "Autostyled bullet".to_string(),
                    style: TextStyle { size_pt: 10.0, ..default_text_style() },
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: true,
            autofit: true,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };
        let body_levels = [BodyLevelStyle {
            font: Some("Georgia".to_string()),
            size_pt: Some(20.0),
            bold: None,
            italic: None,
            color: Some(Rgb { r: 1, g: 2, b: 3 }),
            align: Some(ParaAlign::Left),
            bullet_char: Some('•'),
            bullet_font: Some("Arial".to_string()),
            bullet_auto_num: None,
            bullet_none: false,
            mar_l_emu: Some(228_600),
            indent_emu: Some(-228_600),
            space_before_pt: Some(0.0),
            space_after_pt: Some(0.0),
        }];

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_textbox(&tb, &mut ids, &mut rels, Some(&body_levels));
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<a:normAutofit"));
        assert!(xml.contains("<a:lvl1pPr"));
        assert!(xml.contains("<a:buChar char=\"•\""));
        assert!(xml.contains("lvl=\"0\""));
    }

    #[test]
    fn test_lower_placeholder_textbox_respects_autostyle_and_autofit_flags() {
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();

        let autostyled = TextBox {
            frame: Frame::default(),
            paragraphs: vec![Paragraph {
                props: ParaProps {
                    align: ParaAlign::Left,
                    indent_pt: 18.0,
                    first_line_indent_pt: -18.0,
                    bullet: Some(Bullet {
                        kind: BulletKind::Unordered,
                        char_override: None,
                        font: None,
                        auto_num: None,
                        start_at: None,
                    }),
                    level: Some(0),
                    space_before_pt: None,
                    line_spacing: None,
                },
                runs: vec![TextRun {
                    text: "Autostyled placeholder bullet".to_string(),
                    style: default_text_style(),
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: true,
            autofit: true,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };
        let explicit = TextBox {
            autostyle: false,
            autofit: false,
            ..autostyled.clone()
        };
        let style_ctx = PlaceholderTextStyleContext {
            template_style: None,
            insets: None,
            inherit_body_list_style: true,
        };

        let autostyled_xml =
            serialize_fragment(&lower_textbox_for_placeholder_with_style(
                &autostyled,
                &mut ids,
                &mut rels,
                Some("body"),
                1,
                style_ctx,
            ));
        let explicit_xml = serialize_fragment(&lower_textbox_for_placeholder_with_style(
            &explicit,
            &mut ids,
            &mut rels,
            Some("body"),
            1,
            style_ctx,
        ));

        assert!(autostyled_xml.contains("<a:normAutofit"));
        assert!(autostyled_xml.contains("lvl=\"0\""));
        assert!(!autostyled_xml.contains("<a:buChar"));

        assert!(!explicit_xml.contains("<a:normAutofit"));
        assert!(explicit_xml.contains("<a:buChar char=\"•\""));
    }

    /// Regression: non-bulleted paragraphs in autostyled direct textboxes must
    /// emit buNone + marL=0 + indent=0 so the template lstStyle bullet indent
    /// doesn't push plain text rightward (e.g. headers, footnotes).
    #[test]
    fn autostyled_textbox_non_bullet_paragraph_suppresses_indent() {
        let tb = TextBox {
            frame: Frame::default(),
            paragraphs: vec![Paragraph {
                props: ParaProps {
                    align: ParaAlign::Left,
                    bullet: None,
                    level: None,
                    ..ParaProps::default()
                },
                runs: vec![TextRun {
                    text: "Plain header text".to_string(),
                    style: TextStyle { size_pt: 10.0, ..TextStyle::default() },
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: true,
            autofit: true,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };
        let body_levels = [BodyLevelStyle {
            font: Some("Georgia".to_string()),
            size_pt: Some(20.0),
            bold: None,
            italic: None,
            color: Some(Rgb { r: 1, g: 2, b: 3 }),
            align: Some(ParaAlign::Left),
            bullet_char: Some('•'),
            bullet_font: Some("Arial".to_string()),
            bullet_auto_num: None,
            bullet_none: false,
            mar_l_emu: Some(228_600),
            indent_emu: Some(-228_600),
            space_before_pt: None,
            space_after_pt: None,
        }];

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_textbox(&tb, &mut ids, &mut rels, Some(&body_levels));
        let xml = serialize_fragment(&elem);

        assert!(
            xml.contains("<a:buNone"),
            "non-bulleted paragraph must emit buNone to suppress lstStyle bullets:\n{xml}"
        );
        assert!(
            xml.contains("marL=\"0\""),
            "non-bulleted paragraph must zero marL to suppress lstStyle indent:\n{xml}"
        );
        assert!(
            xml.contains("indent=\"0\""),
            "non-bulleted paragraph must zero indent to suppress lstStyle hanging indent:\n{xml}"
        );
    }

    /// A text box paragraph's own margin survives the template's list
    /// style, and its space before is written.
    #[test]
    fn textbox_paragraph_keeps_its_margin_and_space_before() {
        let paragraph = |space: Option<f64>| Paragraph {
            props: ParaProps {
                indent_pt: 24.0,
                space_before_pt: space,
                ..ParaProps::default()
            },
            runs: vec![TextRun {
                text: "Note".to_string(),
                style: TextStyle { size_pt: 10.0, ..TextStyle::default() },
                hyperlink: None,
                is_line_break: false,
                math: None,
            }],
        };
        let tb = TextBox {
            frame: Frame::default(),
            paragraphs: vec![paragraph(Some(12.5)), paragraph(None)],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: true,
            autofit: false,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };
        let body_levels = [BodyLevelStyle {
            bullet_char: Some('•'),
            mar_l_emu: Some(228_600),
            indent_emu: Some(-228_600),
            ..BodyLevelStyle::default()
        }];
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_textbox(
            &tb,
            &mut ids,
            &mut rels,
            Some(&body_levels),
        ));
        assert_eq!(xml.matches(r#"marL="304800" indent="0""#).count(), 2, "{xml}");
        assert_eq!(
            xml.matches(r#"<a:spcBef><a:spcPts val="1250"/></a:spcBef>"#).count(),
            1
        );
    }

    /// Regression: same buNone + marL=0 fix for placeholder fills (e.g. a
    /// template's description/body placeholder filled with plain text).
    #[test]
    fn placeholder_non_bullet_paragraph_suppresses_indent_when_inheriting_body_style() {
        let tb = TextBox {
            frame: Frame::default(),
            paragraphs: vec![Paragraph {
                props: ParaProps {
                    align: ParaAlign::Left,
                    bullet: None,
                    level: None,
                    ..ParaProps::default()
                },
                runs: vec![TextRun {
                    text: "Description text".to_string(),
                    style: default_text_style(),
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle: true,
            autofit: false,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        };
        let style_ctx = PlaceholderTextStyleContext {
            template_style: None,
            insets: None,
            inherit_body_list_style: true,
        };
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_textbox_for_placeholder_with_style(
            &tb,
            &mut ids,
            &mut rels,
            Some("body"),
            13,
            style_ctx,
        ));

        assert!(
            xml.contains("<a:buNone"),
            "placeholder non-bulleted paragraph must emit buNone:\n{xml}"
        );
        assert!(
            xml.contains("marL=\"0\""),
            "placeholder non-bulleted paragraph must zero marL:\n{xml}"
        );
    }

    #[test]
    fn test_lower_picture() {
        let pic = Picture {
            frame: Frame { x_pt: 50.0, y_pt: 50.0, w_pt: 300.0, h_pt: 200.0 },
            media_id: 0,
            fit: ImageFit::Stretch,
            natural_w_pt: None,
            natural_h_pt: None,
            alt: Some("Test image".to_string()),
            rotation_deg: 0.0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_picture(&pic, &mut ids, &mut rels, "../media/image1.png");
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<p:pic>"));
        assert!(xml.contains("<p:blipFill>"));
        assert!(xml.contains("r:embed=\"rId1\""));
        assert!(xml.contains("descr=\"Test image\""));

        // Verify preset geometry is included (required for PowerPoint to render images)
        assert!(
            xml.contains(r#"<a:prstGeom prst="rect">"#),
            "Picture should have preset geometry for PowerPoint compatibility"
        );
        assert!(
            xml.contains("<a:avLst/>"),
            "Preset geometry should have empty adjustment list"
        );
    }

    #[test]
    fn test_lower_table() {
        let tbl = Table {
            frame: Frame { x_pt: 100.0, y_pt: 100.0, w_pt: 400.0, h_pt: 100.0 },
            grid: vec![vec![
                TableCell {
                    paragraphs: vec![Paragraph {
                        props: Default::default(),
                        runs: vec![TextRun {
                            text: "Cell 1".to_string(),
                            style: default_text_style(),
                            hyperlink: None,
                            is_line_break: false,
                            math: None,
                        }],
                    }],
                    fill: None,
                    v_align: None,
                    borders: None,
                    ..Default::default()
                },
                TableCell {
                    paragraphs: vec![Paragraph {
                        props: Default::default(),
                        runs: vec![TextRun {
                            text: "Cell 2".to_string(),
                            style: default_text_style(),
                            hyperlink: None,
                            is_line_break: false,
                            math: None,
                        }],
                    }],
                    fill: None,
                    v_align: None,
                    borders: None,
                    ..Default::default()
                },
            ]],
            col_widths_pt: vec![200.0, 200.0],
            row_heights_pt: vec![100.0],
            h_align: TableHAlign::default(),
            v_align: TableVAlign::default(),
            header_rows: 0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_table(&tbl, &mut ids, &mut rels, None);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<p:graphicFrame>"));
        assert!(xml.contains("<a:tbl>"));
        assert!(xml.contains("<a:gridCol"));
        assert!(xml.contains("<a:tr"));
        assert!(xml.contains("<a:tc>"));
        assert!(xml.contains("Cell 1"));
        assert!(xml.contains("Cell 2"));
    }

    #[test]
    fn test_lower_table_keeps_default_cell_insets() {
        // Cells set no insets of their own, so PowerPoint applies OOXML's
        // defaults (0.1 in left and right, 0.05 in top and bottom).
        let tbl = Table {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 200.0, h_pt: 40.0 },
            grid: vec![vec![TableCell {
                paragraphs: vec![Paragraph {
                    props: Default::default(),
                    runs: vec![TextRun {
                        text: "Cell".to_string(),
                        style: default_text_style(),
                        hyperlink: None,
                        is_line_break: false,
                        math: None,
                    }],
                }],
                ..Default::default()
            }]],
            col_widths_pt: vec![200.0],
            row_heights_pt: vec![40.0],
            h_align: TableHAlign::default(),
            v_align: TableVAlign::default(),
            header_rows: 0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        for side in ["marL", "marR", "marT", "marB"] {
            assert!(!xml.contains(side), "no {side} on the cell:\n{xml}");
        }
    }

    #[test]
    fn test_lower_table_floors_default_row_height_to_font() {
        // With no authored `rows:` and 9pt text, each row's emitted
        // `<a:tr h>` minimum floors to a single line (9 × 1.2 + 7.2 = 18pt →
        // 228600 EMU) instead of collapsing to the zero-frame estimate.
        let cell = |text: &str| TableCell {
            paragraphs: vec![Paragraph {
                props: Default::default(),
                runs: vec![TextRun {
                    text: text.to_string(),
                    style: TextStyle { size_pt: 9.0, ..TextStyle::default() },
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            ..Default::default()
        };
        let tbl = Table {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 200.0, h_pt: 0.0 },
            grid: vec![vec![cell("A")], vec![cell("B")]],
            col_widths_pt: vec![200.0],
            row_heights_pt: Vec::new(),
            h_align: TableHAlign::default(),
            v_align: TableVAlign::default(),
            header_rows: 0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        assert!(xml.contains("h=\"228600\""), "9pt row floors to 18pt:\n{xml}");
    }

    /// A cell whose single run has the given text at `size_pt` (empty text =
    /// the phantom run an empty Typst cell `[]` reaches the writer as, with
    /// the 24pt model default).
    fn sized_cell(text: &str, size_pt: f64) -> TableCell {
        TableCell {
            paragraphs: vec![Paragraph {
                props: Default::default(),
                runs: vec![TextRun {
                    text: text.to_string(),
                    style: TextStyle { size_pt, ..TextStyle::default() },
                    hyperlink: None,
                    is_line_break: false,
                    math: None,
                }],
            }],
            ..Default::default()
        }
    }

    fn table_with_grid(grid: Vec<Vec<TableCell>>) -> Table {
        Table {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 200.0, h_pt: 0.0 },
            grid,
            col_widths_pt: vec![200.0],
            row_heights_pt: Vec::new(),
            h_align: TableHAlign::default(),
            v_align: TableVAlign::default(),
            header_rows: 0,
        }
    }

    #[test]
    fn test_frame_height_uses_the_cells_own_insets() {
        // A long placeholder table's rows as typst laid them out: 10.4pt
        // each, 9pt text, cells with a 0.27pt top and no bottom inset. Its
        // frame is the rows PowerPoint draws (9 × 1.2 + 0.27 = 11.07pt each),
        // not 18pt rows with the default insets.
        let margins = crate::model::CellMargins {
            left_pt: 5.0,
            top_pt: 0.27,
            right_pt: 5.0,
            bottom_pt: 0.0,
        };
        let row = || {
            let mut cell = sized_cell("Row", 9.0);
            cell.margins = Some(margins);
            vec![cell]
        };
        let mut tbl = table_with_grid((0..40).map(|_| row()).collect());
        tbl.row_heights_pt = vec![10.4; 40];
        let expected = 40 * pt_to_emu(9.0 * 1.2 + 0.27);
        assert_eq!(estimate_table_frame_height(&tbl), expected);
        // A cell that sets no insets keeps the defaults: 18pt rows.
        for row in &mut tbl.grid {
            row[0].margins = None;
        }
        assert_eq!(estimate_table_frame_height(&tbl), 40 * pt_to_emu(18.0));
    }

    #[test]
    fn test_rowspan_continuations_share_one_implicit_line_height() {
        let mut origin = sized_cell("Spanning text", 9.0);
        origin.row_span = 3;
        let mut continuation = sized_cell("", 24.0);
        continuation.v_merge = true;
        let tbl = table_with_grid(vec![
            vec![origin],
            vec![continuation.clone()],
            vec![continuation],
        ]);
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        // The span's 9pt line is shared, 3pt per row; each row keeps its own
        // default insets: 3 × 1.2 + 7.2 = 10.8pt (137160 EMU).
        assert_eq!(xml.matches("<a:tr h=\"137160\"").count(), 3, "{xml}");
        assert_eq!(estimate_table_frame_height(&tbl), 411_480);
        assert!(xml.contains("rowSpan=\"3\""));
        assert_eq!(xml.matches("vMerge=\"1\"").count(), 2);
        assert!(xml.contains("sz=\"900\""), "authored text keeps its font");
    }

    #[test]
    fn test_long_rowspan_generated_fonts_respect_ooxml_minimum() {
        let mut origin = sized_cell("Twenty-row span", 14.0);
        origin.row_span = 20;
        let mut continuation = sized_cell("", 24.0);
        continuation.v_merge = true;
        let mut grid = vec![vec![origin]];
        grid.extend(std::iter::repeat_n(vec![continuation], 19));
        let tbl = table_with_grid(grid);
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        assert_eq!(
            xml.matches("<a:endParaRPr lang=\"en-US\" sz=\"100\"").count(),
            19,
            "every generated continuation mark must use at least 1pt: {xml}"
        );
        assert!(!xml.contains("sz=\"70\""), "sub-1pt marks are invalid");
        assert!(xml.contains("sz=\"1400\""), "authored font stays 14pt");
        // 1pt per row (the OOXML minimum) plus the default insets:
        // 1.2 + 7.2 = 8.4pt (106680 EMU).
        assert_eq!(xml.matches("<a:tr h=\"106680\"").count(), 20);
        assert_eq!(estimate_table_frame_height(&tbl), 2_133_600);
        assert!(xml.contains("rowSpan=\"20\""));
        assert_eq!(xml.matches("vMerge=\"1\"").count(), 19);
    }

    #[test]
    fn test_empty_cell_emits_sized_end_para_r_pr_instead_of_phantom_run() {
        // An empty Typst cell (`[]`) reaches the writer as a run
        // with empty text whose size defaulted to 24pt, ballooning the row
        // to 2-3× its content siblings in PowerPoint/LibreOffice. The cell
        // must instead emit a run-less paragraph whose mark is sized to the
        // row's effective font.
        let tbl = table_with_grid(vec![vec![
            sized_cell("full", 9.0),
            sized_cell("", 24.0),
            sized_cell("full", 9.0),
        ]]);

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        assert!(
            xml.contains("<a:endParaRPr lang=\"en-US\" sz=\"900\" dirty=\"0\"/>"),
            "empty cell carries a paragraph mark sized to the row font:\n{xml}"
        );
        assert!(
            !xml.contains("sz=\"2400\""),
            "the phantom 24pt default must not be emitted:\n{xml}"
        );
        assert!(
            !xml.contains("<a:t></a:t>") && !xml.contains("<a:t/>"),
            "no empty run survives in the cell:\n{xml}"
        );
    }

    #[test]
    fn test_empty_cell_rows_emit_equal_heights() {
        // The `<a:tr h>` floor must not grow on rows containing an
        // empty cell — all three 9pt body rows emit the same 18pt minimum
        // (228600 EMU), not 24 × 1.2 + 7.2 = 36pt (457200 EMU).
        let tbl = table_with_grid(vec![
            vec![
                sized_cell("full", 9.0),
                sized_cell("full", 9.0),
                sized_cell("full", 9.0),
            ],
            vec![sized_cell("full", 9.0), sized_cell("", 24.0), sized_cell("full", 9.0)],
            vec![sized_cell("full", 9.0), sized_cell("full", 9.0), sized_cell("", 24.0)],
        ]);

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        assert_eq!(
            xml.matches("<a:tr h=\"228600\">").count(),
            3,
            "all rows share the 9pt-derived floor:\n{xml}"
        );
        assert!(
            !xml.contains("h=\"457200\""),
            "no row balloons to the 24pt-derived floor:\n{xml}"
        );
    }

    #[test]
    fn test_all_empty_row_falls_back_to_table_content_font() {
        // A spacer row of only empty cells takes the table-wide
        // content font (9pt → 18pt floor + sz="900" marks), not the 24pt
        // phantom default.
        let tbl = table_with_grid(vec![
            vec![sized_cell("full", 9.0)],
            vec![sized_cell("", 24.0)],
        ]);

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));

        assert_eq!(
            xml.matches("<a:tr h=\"228600\">").count(),
            2,
            "spacer row shares the table content-font floor:\n{xml}"
        );
        assert!(
            xml.contains("<a:endParaRPr lang=\"en-US\" sz=\"900\" dirty=\"0\"/>"),
            "spacer-row mark sized to the table content font:\n{xml}"
        );
    }

    #[test]
    fn a_row_of_gaps_is_as_thin_as_typst_drew_it() {
        // Gaps take no font from the table's text: their marks are 1 pt,
        // in a row of gaps and in a gap column beside text alike.
        let gap = TableCell {
            paragraphs: vec![Paragraph::default()],
            gap: true,
            margins: Some(crate::model::CellMargins::default()),
            ..Default::default()
        };
        let mut tbl = table_with_grid(vec![
            vec![sized_cell("A", 18.0), gap.clone(), sized_cell("B", 18.0)],
            vec![gap.clone(), gap.clone(), gap.clone()],
            vec![sized_cell("C", 18.0), gap.clone(), sized_cell("D", 18.0)],
        ]);
        tbl.col_widths_pt = vec![50.0, 6.0, 50.0];
        tbl.row_heights_pt = vec![30.0, 6.0, 30.0];
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));
        assert_eq!(xml.matches("<a:endParaRPr lang=\"en-US\" sz=\"100\"").count(), 5);
        assert!(xml.contains("<a:tr h=\"76200\">"), "the gap row keeps 6pt:\n{xml}");
        // The frame: two 30pt rows and the 6pt gap.
        assert_eq!(estimate_table_frame_height(&tbl), pt_to_emu(66.0));

        // A cell spanning the gap row writes its mark there at 1 pt too: a
        // mark sized from the cell's own text would make the row taller.
        let covered = TableCell {
            paragraphs: vec![Paragraph::default()],
            v_merge: true,
            margins: Some(crate::model::CellMargins::default()),
            ..Default::default()
        };
        let mut tall = sized_cell("A", 20.0);
        tall.row_span = 3;
        let mut tbl = table_with_grid(vec![
            vec![tall, gap.clone(), sized_cell("B", 20.0)],
            vec![covered.clone(), gap.clone(), gap.clone()],
            vec![covered, gap.clone(), sized_cell("D", 20.0)],
        ]);
        tbl.col_widths_pt = vec![50.0, 2.0, 50.0];
        tbl.row_heights_pt = vec![30.0, 2.0, 30.0];
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));
        let rows: Vec<&str> = xml.split("<a:tr ").skip(1).collect();
        assert!(rows[1].starts_with("h=\"25400\">"), "the gap row keeps 2pt:\n{xml}");
        assert_eq!(rows[1].matches("<a:endParaRPr").count(), 3, "{xml}");
        assert_eq!(
            rows[1].matches("<a:endParaRPr lang=\"en-US\" sz=\"100\"").count(),
            3,
            "{xml}"
        );
    }

    #[test]
    fn lower_table_writes_a_see_through_cell_fill() {
        let tbl = Table {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 20.0 },
            grid: vec![vec![TableCell {
                fill: Some(Rgb { r: 0, g: 0x80, b: 0 }),
                fill_alpha: Some(51),
                ..Default::default()
            }]],
            col_widths_pt: vec![100.0],
            row_heights_pt: vec![20.0],
            ..Default::default()
        };
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_table(&tbl, &mut ids, &mut rels, None));
        assert!(
            xml.contains(
                r#"<a:solidFill><a:srgbClr val="008000"><a:alpha val="20000"/></a:srgbClr></a:solidFill>"#
            ),
            "{xml}"
        );
    }

    #[test]
    fn test_lower_table_with_style_id() {
        let tbl = Table {
            frame: Frame { x_pt: 100.0, y_pt: 100.0, w_pt: 400.0, h_pt: 100.0 },
            grid: vec![vec![TableCell {
                paragraphs: vec![Paragraph {
                    props: Default::default(),
                    runs: vec![TextRun {
                        text: "Header".to_string(),
                        style: default_text_style(),
                        hyperlink: None,
                        is_line_break: false,
                        math: None,
                    }],
                }],
                fill: None,
                v_align: None,
                borders: None,
                ..Default::default()
            }]],
            col_widths_pt: vec![400.0],
            row_heights_pt: vec![100.0],
            h_align: TableHAlign::default(),
            v_align: TableVAlign::default(),
            header_rows: 0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_table(
            &tbl,
            &mut ids,
            &mut rels,
            Some("{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"),
        );
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<a:tblPr"));
        assert!(xml.contains("firstRow=\"1\""));
        assert!(xml.contains("bandRow=\"1\""));
        assert!(xml.contains(
            "<a:tableStyleId>{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}</a:tableStyleId>"
        ));
    }

    #[test]
    fn test_lower_shape() {
        let shape = Shape {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 100.0 },
            kind: ShapeKind::Ellipse,
            stroke: Some(Stroke {
                width_pt: 2.0,
                color: Some(Rgb { r: 0, g: 0, b: 0 }),
                ..Stroke::default()
            }),
            fill: Some(Fill {
                color: Some(Rgb { r: 255, g: 255, b: 0 }),
                alpha: None,
            }),
            corner_radius_pt: None,
            reversed: false,
            paragraphs: None,
            text_style: None,
            rotation_deg: 0.0,
            link: None,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_shape(&shape, &mut ids, &mut rels);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<p:sp>"));
        assert!(xml.contains("prst=\"ellipse\""));
        assert!(xml.contains("<a:solidFill>"));
        assert!(xml.contains("val=\"FFFF00\"")); // Yellow fill
        assert!(xml.contains("<a:ln")); // Stroke
    }

    #[test]
    fn lower_shape_writes_its_click_action() {
        let lower = |link: Option<Hyperlink>| {
            let shape = Shape {
                frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 40.0, h_pt: 20.0 },
                kind: ShapeKind::Rect,
                stroke: None,
                fill: Some(Fill {
                    color: Some(Rgb { r: 255, g: 255, b: 255 }),
                    alpha: Some(0),
                }),
                corner_radius_pt: None,
                reversed: false,
                paragraphs: None,
                text_style: None,
                rotation_deg: 0.0,
                link,
            };
            let mut ids = ShapeIdAllocator::new();
            let mut rels = RelationshipManager::new();
            let xml = serialize_fragment(&lower_shape(&shape, &mut ids, &mut rels));
            (xml, serialize_fragment(&rels.to_rels_element()))
        };
        let (xml, rels) = lower(Some(Hyperlink::Url("https://example.com".into())));
        assert!(
            xml.contains(
                r#"<p:cNvPr id="1" name="Shape 1"><a:hlinkClick r:id="rId1"/></p:cNvPr>"#
            ),
            "{xml}"
        );
        assert!(
            rels.contains(r#"Target="https://example.com" TargetMode="External""#),
            "{rels}"
        );
        let (xml, rels) = lower(Some(Hyperlink::Slide { slide: 3 }));
        assert!(
            xml.contains(
                r#"<a:hlinkClick r:id="rId1" action="ppaction://hlinksldjump"/>"#
            ),
            "{xml}"
        );
        assert!(rels.contains(r#"Target="slide3.xml""#), "{rels}");
        let (xml, _) = lower(None);
        assert!(!xml.contains("hlinkClick"), "{xml}");
    }

    #[test]
    fn lower_shape_writes_dash_after_the_fill() {
        let lower = |dash: LineDash, cap: LineCap| {
            let shape = Shape {
                frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 0.0 },
                kind: ShapeKind::Line,
                stroke: Some(Stroke {
                    width_pt: 2.0,
                    color: Some(Rgb { r: 0x12, g: 0x34, b: 0x56 }),
                    dash: Some(dash),
                    cap: Some(cap),
                    alpha: None,
                }),
                fill: None,
                corner_radius_pt: None,
                reversed: false,
                paragraphs: None,
                text_style: None,
                rotation_deg: 0.0,
                link: None,
            };
            let mut ids = ShapeIdAllocator::new();
            let mut rels = RelationshipManager::new();
            serialize_fragment(&lower_shape(&shape, &mut ids, &mut rels))
        };

        let xml = lower(LineDash::Preset(PresetDash::SysDot), LineCap::Round);
        assert!(
            xml.contains(
                r#"<a:ln w="25400" cap="rnd"><a:solidFill><a:srgbClr val="123456"/></a:solidFill><a:prstDash val="sysDot"/></a:ln>"#
            ),
            "{xml}"
        );

        let custom =
            vec![DashStop { dash: 2.0, space: 1.5 }, DashStop { dash: 0.5, space: 1.0 }];
        let xml = lower(LineDash::Custom(custom), LineCap::Flat);
        assert!(
            xml.contains(
                r#"cap="flat"><a:solidFill><a:srgbClr val="123456"/></a:solidFill><a:custDash><a:ds d="200000" sp="150000"/><a:ds d="50000" sp="100000"/></a:custDash></a:ln>"#
            ),
            "{xml}"
        );
    }

    #[test]
    fn lower_shape_writes_see_through_fills_and_strokes() {
        let shape = Shape {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 50.0 },
            kind: ShapeKind::Rect,
            stroke: Some(Stroke {
                width_pt: 2.0,
                color: Some(Rgb { r: 0, g: 0, b: 0xff }),
                alpha: Some(64),
                ..Stroke::default()
            }),
            fill: Some(Fill {
                color: Some(Rgb { r: 0xff, g: 0, b: 0 }),
                alpha: Some(128),
            }),
            corner_radius_pt: None,
            reversed: false,
            paragraphs: None,
            text_style: None,
            rotation_deg: 0.0,
            link: None,
        };
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let xml = serialize_fragment(&lower_shape(&shape, &mut ids, &mut rels));
        assert!(
            xml.contains(
                r#"<a:solidFill><a:srgbClr val="FF0000"><a:alpha val="50196"/></a:srgbClr></a:solidFill><a:ln"#
            ),
            "{xml}"
        );
        assert!(
            xml.contains(
                r#"<a:ln w="25400"><a:solidFill><a:srgbClr val="0000FF"><a:alpha val="25098"/></a:srgbClr></a:solidFill></a:ln>"#
            ),
            "{xml}"
        );

        // Opaque, by saying so or not, writes no alpha.
        let opaque = Shape {
            fill: Some(Fill {
                color: Some(Rgb { r: 0xff, g: 0, b: 0 }),
                alpha: Some(255),
            }),
            stroke: None,
            ..shape
        };
        let xml = serialize_fragment(&lower_shape(&opaque, &mut ids, &mut rels));
        assert!(!xml.contains("a:alpha"), "{xml}");
    }

    #[test]
    fn lower_shape_flips_a_reversed_line() {
        let lower = |reversed: bool| {
            let shape = Shape {
                frame: Frame { x_pt: 10.0, y_pt: 20.0, w_pt: 100.0, h_pt: 50.0 },
                kind: ShapeKind::Line,
                stroke: Some(Stroke {
                    width_pt: 2.0,
                    color: Some(Rgb { r: 0, g: 0, b: 0 }),
                    dash: Some(LineDash::Preset(PresetDash::Dash)),
                    cap: Some(LineCap::Flat),
                    alpha: None,
                }),
                fill: None,
                corner_radius_pt: None,
                reversed,
                paragraphs: None,
                text_style: None,
                rotation_deg: 0.0,
                link: None,
            };
            let mut ids = ShapeIdAllocator::new();
            let mut rels = RelationshipManager::new();
            serialize_fragment(&lower_shape(&shape, &mut ids, &mut rels))
        };
        let xml = lower(true);
        assert!(
            xml.contains(r#"<a:xfrm flipH="1" flipV="1"><a:off x="127000" y="254000"/>"#),
            "{xml}"
        );
        let xml = lower(false);
        assert!(xml.contains(r#"<a:xfrm><a:off x="127000" y="254000"/>"#), "{xml}");
    }

    #[test]
    fn lower_table_writes_dashed_borders() {
        let side = BorderSide {
            width_pt: 1.0,
            color: Some(Rgb { r: 0, g: 0, b: 0 }),
            dash: Some(LineDash::Preset(PresetDash::Dash)),
            cap: Some(LineCap::Flat),
            alpha: None,
        };
        let xml = serialize_fragment(&border_side(&side));
        assert_eq!(
            xml,
            r#"<a:ln w="12700" cap="flat"><a:solidFill><a:srgbClr val="000000"/></a:solidFill><a:prstDash val="dash"/></a:ln>"#
        );

        let see_through = BorderSide { alpha: Some(191), ..side };
        assert_eq!(
            serialize_fragment(&border_side(&see_through)),
            r#"<a:ln w="12700" cap="flat"><a:solidFill><a:srgbClr val="000000"><a:alpha val="74902"/></a:srgbClr></a:solidFill><a:prstDash val="dash"/></a:ln>"#
        );
    }

    #[test]
    fn lower_shape_emits_supported_preset_geometry() {
        for (kind, expected) in [
            (ShapeKind::HomePlate, "homePlate"),
            (ShapeKind::Chevron, "chevron"),
            (ShapeKind::Pentagon, "pentagon"),
        ] {
            let shape = Shape {
                frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 100.0, h_pt: 100.0 },
                kind,
                stroke: None,
                fill: None,
                corner_radius_pt: None,
                reversed: false,
                paragraphs: None,
                text_style: None,
                rotation_deg: 0.0,
                link: None,
            };

            let mut ids = ShapeIdAllocator::new();
            let mut rels = RelationshipManager::new();
            let elem = lower_shape(&shape, &mut ids, &mut rels);
            let xml = serialize_fragment(&elem);

            assert!(
                xml.contains(&format!("prst=\"{expected}\"")),
                "expected native preset geometry {expected} in:\n{xml}"
            );
            assert!(
                !xml.contains("prst=\"rect\""),
                "preset shape must not collapse to rect:\n{xml}"
            );
        }
    }

    #[test]
    fn test_lower_paragraph_with_bullet() {
        let para = Paragraph {
            props: ParaProps {
                align: ParaAlign::Left,
                indent_pt: 18.0,
                first_line_indent_pt: 0.0,
                bullet: Some(Bullet {
                    kind: BulletKind::Unordered,
                    ..Default::default()
                }),
                level: None,
                space_before_pt: None,
                line_spacing: None,
            },
            runs: vec![TextRun {
                text: "Item".to_string(),
                style: default_text_style(),
                hyperlink: None,
                is_line_break: false,
                math: None,
            }],
        };

        let mut rels = RelationshipManager::new();
        let elem = lower_paragraph(&para, TextDirection::Ltr, &mut rels);
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("<a:buChar char=\"•\""));
        assert!(xml.contains("marL="));
    }

    #[test]
    fn test_lower_paragraph_with_defaults_level_preserves_hanging_indent() {
        let para = Paragraph {
            props: ParaProps {
                align: ParaAlign::Left,
                indent_pt: 15.0,
                first_line_indent_pt: -15.0,
                bullet: None,
                level: Some(0),
                space_before_pt: None,
                line_spacing: None,
            },
            runs: vec![TextRun {
                text: "1. Item".to_string(),
                style: default_text_style(),
                hyperlink: None,
                is_line_break: false,
                math: None,
            }],
        };

        let mut rels = RelationshipManager::new();
        let elem = lower_paragraph_with_defaults(
            &para,
            TextDirection::Ltr,
            &mut rels,
            None,
            true,
        );
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("lvl=\"0\""));
        assert!(xml.contains("marL=\"190500\""));
        assert!(xml.contains("indent=\"-190500\""));
    }

    #[test]
    fn test_lower_paragraph_with_defaults_level_decimal_bullet_override() {
        let para = Paragraph {
            props: ParaProps {
                align: ParaAlign::Left,
                indent_pt: 0.0,
                first_line_indent_pt: 0.0,
                bullet: Some(Bullet { kind: BulletKind::Decimal, ..Default::default() }),
                level: Some(0),
                space_before_pt: None,
                line_spacing: None,
            },
            runs: vec![TextRun {
                text: "First item".to_string(),
                style: default_text_style(),
                hyperlink: None,
                is_line_break: false,
                math: None,
            }],
        };

        let mut rels = RelationshipManager::new();
        let elem = lower_paragraph_with_defaults(
            &para,
            TextDirection::Ltr,
            &mut rels,
            None,
            true,
        );
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("lvl=\"0\""));
        assert!(xml.contains("<a:buAutoNum type=\"arabicPeriod\""));
        assert!(!xml.contains("<a:buNone"));
    }

    #[test]
    fn test_lower_paragraph_with_defaults_falls_back_to_explicit_bullets_without_body_styles()
     {
        let para = Paragraph {
            props: ParaProps {
                align: ParaAlign::Left,
                indent_pt: 0.0,
                first_line_indent_pt: 0.0,
                bullet: Some(Bullet {
                    kind: BulletKind::Unordered,
                    ..Default::default()
                }),
                level: Some(1),
                space_before_pt: None,
                line_spacing: None,
            },
            runs: vec![TextRun {
                text: "Nested item".to_string(),
                style: default_text_style(),
                hyperlink: None,
                is_line_break: false,
                math: None,
            }],
        };

        let mut rels = RelationshipManager::new();
        let elem = lower_paragraph_with_defaults(
            &para,
            TextDirection::Ltr,
            &mut rels,
            None,
            false,
        );
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("lvl=\"1\""));
        assert!(xml.contains("<a:buChar char=\"•\""));
        assert!(xml.contains("marL=\"228600\""));
    }

    /// A run whose source set no weight writes no `b` and inherits
    /// the placeholder's level style, while set weights are still written;
    /// unset and regular runs merge wherever they lower to the same `a:rPr`.
    #[test]
    fn test_lower_paragraph_with_defaults_leaves_unset_bold_to_the_template() {
        let run = |text: &str, bold| TextRun {
            text: text.to_string(),
            style: TextStyle { bold, ..default_text_style() },
            hyperlink: None,
            is_line_break: false,
            math: None,
        };
        let para = Paragraph {
            props: ParaProps { level: Some(0), ..Default::default() },
            runs: vec![
                run("Inherited ", None),
                run("regular ", Some(false)),
                run("bold", Some(true)),
            ],
        };
        let lower_with_default = |bold| {
            let template_style = PlaceholderDefaultStyle { bold, ..Default::default() };
            let mut rels = RelationshipManager::new();
            serialize_fragment(&lower_paragraph_with_defaults(
                &para,
                TextDirection::Ltr,
                &mut rels,
                Some(&template_style),
                true,
            ))
        };

        let bold_default = lower_with_default(Some(true));
        assert_eq!(bold_default.matches("<a:r>").count(), 3, "{bold_default}");
        assert_eq!(bold_default.matches(" b=").count(), 2, "{bold_default}");
        assert!(bold_default.contains("b=\"0\""), "{bold_default}");
        assert!(bold_default.contains("b=\"1\""), "{bold_default}");

        let regular_default = lower_with_default(Some(false));
        assert_eq!(regular_default.matches("<a:r>").count(), 2, "{regular_default}");
        assert!(
            regular_default.contains("<a:t>Inherited regular </a:t>"),
            "{regular_default}"
        );
        assert!(!regular_default.contains("b=\"0\""), "{regular_default}");

        let mut rels = RelationshipManager::new();
        let free_text =
            serialize_fragment(&lower_paragraph(&para, TextDirection::Ltr, &mut rels));
        assert_eq!(free_text.matches("<a:r>").count(), 2, "{free_text}");
        assert!(free_text.contains("<a:t>Inherited regular </a:t>"), "{free_text}");
        assert!(free_text.contains("b=\"0\""), "{free_text}");
    }

    #[test]
    fn test_compute_contain_insets_matching_ratio() {
        // 16:9 image in 16:9 frame — no insets needed.
        let (l, t, r, b) = compute_contain_insets(160.0, 90.0, 320.0, 180.0);
        assert_eq!((l, t, r, b), (0, 0, 0, 0));
    }

    #[test]
    fn test_compute_contain_insets_wider_image() {
        // 2:1 image in 1:1 (square) frame → letterbox top/bottom.
        // Scaled height = 100/2 = 50, gap = 1 - 50/100 = 0.5, half = 25000.
        let (l, t, r, b) = compute_contain_insets(200.0, 100.0, 100.0, 100.0);
        assert_eq!(l, 0);
        assert_eq!(r, 0);
        assert_eq!(t, 25000);
        assert_eq!(b, 25000);
    }

    #[test]
    fn test_compute_contain_insets_taller_image() {
        // 1:2 image in 1:1 (square) frame → letterbox left/right.
        // Scaled width = 100*0.5 = 50, gap = 1 - 50/100 = 0.5, half = 25000.
        let (l, t, r, b) = compute_contain_insets(100.0, 200.0, 100.0, 100.0);
        assert_eq!(t, 0);
        assert_eq!(b, 0);
        assert_eq!(l, 25000);
        assert_eq!(r, 25000);
    }

    #[test]
    fn test_compute_contain_insets_square_in_wide_frame() {
        // 1:1 image in 16:9 frame → letterbox left/right.
        // Scaled width = 90*1 = 90, gap = 1 - 90/160 = 0.4375, half = 21875.
        let (l, t, r, b) = compute_contain_insets(100.0, 100.0, 160.0, 90.0);
        assert_eq!(t, 0);
        assert_eq!(b, 0);
        assert_eq!(l, 21875);
        assert_eq!(r, 21875);
    }

    #[test]
    fn test_compute_contain_insets_zero_dimensions() {
        // Degenerate dimensions → fallback to no insets.
        assert_eq!(compute_contain_insets(0.0, 100.0, 100.0, 100.0), (0, 0, 0, 0));
        assert_eq!(compute_contain_insets(100.0, 0.0, 100.0, 100.0), (0, 0, 0, 0));
        assert_eq!(compute_contain_insets(100.0, 100.0, 0.0, 100.0), (0, 0, 0, 0));
    }

    #[test]
    fn lowered_items_keep_their_turn() {
        let frame = Frame { x_pt: 10.0, y_pt: 20.0, w_pt: 100.0, h_pt: 50.0 };
        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let shape = Shape {
            frame,
            kind: ShapeKind::Rect,
            stroke: None,
            fill: None,
            corner_radius_pt: None,
            reversed: true,
            paragraphs: None,
            text_style: None,
            rotation_deg: 30.0,
            link: None,
        };
        let xml = serialize_fragment(&lower_shape(&shape, &mut ids, &mut rels));
        assert!(
            xml.contains(r#"<a:xfrm rot="1800000" flipH="1" flipV="1"><a:off x="127000" y="254000"/>"#),
            "{xml}"
        );
        let pic = Picture {
            frame,
            media_id: 0,
            fit: ImageFit::Stretch,
            natural_w_pt: None,
            natural_h_pt: None,
            alt: None,
            // Counterclockwise is the rest of a clockwise turn.
            rotation_deg: -90.0,
        };
        let xml = serialize_fragment(&lower_picture(&pic, &mut ids, &mut rels, "x.png"));
        assert!(xml.contains(r#"<a:xfrm rot="16200000">"#), "{xml}");
        let tb = TextBox {
            frame,
            rotation_deg: 360.0 + 12.5,
            ..TextBox::default()
        };
        let xml = serialize_fragment(&lower_textbox(&tb, &mut ids, &mut rels, None));
        assert!(xml.contains(r#"<a:xfrm rot="750000">"#), "{xml}");
        // Upright, or a full turn, writes none.
        for upright in [0.0, 360.0, -720.0] {
            let tb = TextBox { frame, rotation_deg: upright, ..TextBox::default() };
            let xml = serialize_fragment(&lower_textbox(&tb, &mut ids, &mut rels, None));
            assert!(xml.contains("<a:xfrm><a:off"), "{xml}");
        }
    }

    #[test]
    fn test_lower_picture_contain_mode() {
        let pic = Picture {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 160.0, h_pt: 90.0 },
            media_id: 0,
            fit: ImageFit::Contain,
            natural_w_pt: Some(100.0), // square image
            natural_h_pt: Some(100.0),
            alt: None,
            rotation_deg: 0.0,
        };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_picture(&pic, &mut ids, &mut rels, "../media/image1.png");
        let xml = serialize_fragment(&elem);

        // Square image in 16:9 frame → left/right insets
        assert!(xml.contains("<a:fillRect"), "should have fillRect with insets");
        assert!(xml.contains("l=\""), "should have left inset attribute");
        assert!(xml.contains("r=\""), "should have right inset attribute");
    }

    #[test]
    fn test_lower_picture_for_placeholder_contain_mode() {
        let pic = Picture {
            frame: Frame::default(),
            media_id: 0,
            fit: ImageFit::Contain,
            natural_w_pt: Some(100.0), // square
            natural_h_pt: Some(100.0),
            alt: None,
            rotation_deg: 0.0,
        };
        let ph_frame = Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 160.0, h_pt: 90.0 };

        let mut ids = ShapeIdAllocator::new();
        let mut rels = RelationshipManager::new();
        let elem = lower_picture_for_placeholder_with_type(
            &pic,
            &mut ids,
            &mut rels,
            "../media/image1.png",
            Some("body"),
            1,
            Some(&ph_frame),
        );
        let xml = serialize_fragment(&elem);

        assert!(xml.contains("l=\""), "should have left inset for contain mode");
        assert!(xml.contains("r=\""), "should have right inset for contain mode");
    }
}
