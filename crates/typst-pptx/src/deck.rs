//! Builds the deck model from the pages read: text boxes, tables
//! ([`table_item`]), charts, shapes and pictures, all in typst's drawing
//! order.
//!
//! Text goes into as few text boxes as typst's layout allows, so that text
//! `PowerPoint` sets longer than typst pushes what follows it down instead
//! of running into another box: a direct text box's text into one box with
//! the geometry and switches its label gives ([`direct_text_box`]); the
//! paragraphs of one frame (box, block), and the items of one list, into one
//! box each ([`group_boxes`]). Each paragraph keeps typst's place: the space
//! before it puts its first line where typst did.
//!
//! `PowerPoint` wraps the lines: a line break (`a:br`) only where typst broke
//! a line by force, and the box ends at the column typst wrapped at, or
//! further right where a line needs it. A bullet is a real `PowerPoint`
//! bullet: the marker's character and font at the list's level, the bullet
//! where typst drew the marker and the text where typst drew the text.
//!
//! An equation is `PowerPoint` math in its paragraph's text; a display
//! equation is a centred paragraph in a box of its own, which readers
//! without Office Math show as a picture of the equation as typst drew it.
//!
//! On a template, the text of a labelled placeholder the slide's layout has
//! goes into that placeholder instead ([`placeholder_fills`]): the layout
//! places it, `PowerPoint` wraps it, and only the formatting that differs
//! from the template's is written. So does a placeholder's picture
//! ([`picture_fills`]) and its table ([`table_fills`]).

use std::collections::{BTreeSet, HashMap};

use pptx_parser_core::output::placeholder_matches_semantic_name;
use typst::introspection::Location;

use crate::direct::DirectBox;
use crate::fit::{self, Fit};
use crate::model::{
    AssetHandle, AssetKind, AssetRef, AssetStore, BaselineShift, BorderSide, Bullet,
    BulletKind, CellBorders, CellMargins, ChartAssetSource, DeckItem, DeckModel,
    DeckSlide, DeckTextBox, EmbeddedMedia, Fill, Hyperlink, ImageFit, ParaAlign,
    ParaProps, Paragraph, PlaceholderContent, PlannedPlaceholderFill, Point, Rgb,
    ShapeKind, Size, Stroke, TableCell, TextRun, TextStyle, VAlign,
};
use crate::number;
use crate::output::pptx::{
    BodyLevelStyle, LayoutSpec, MasterSpec, PlaceholderDefaultStyle, PlaceholderKind,
    PlaceholderSpec,
};
use crate::pagination;
use crate::report::{Issue, IssueKind, RegionReport, Report, SlideReport};
use crate::style::{self, Link, Rect, Script};
use crate::walk::{
    CellRead, ChartRead, Graphic, Marker, PageRead, Para, Region, Run, TableRead, Turn,
    clip_text,
};

/// The text box insets the writer leaves at OOXML's defaults:
/// 0.1 in left and right, 0.05 in top and bottom.
pub const INSET_X: f64 = 7.2;
pub const INSET_Y: f64 = 3.6;
/// `PowerPoint`'s single line spacing, in em.
pub const SINGLE: f64 = 1.2;

/// Builds the deck model and the report from the pages read. `master`: the
/// template's master and layouts, when the document carries its template.
/// `continued`: whether a placeholder's table may continue on further
/// slides ([`pagination`]): not when the slides keep the template's art as
/// typst drew it, which the further slides wouldn't have.
pub(crate) fn build(
    pages: Vec<PageRead>,
    master: Option<&MasterSpec>,
    continued: bool,
) -> (DeckModel, Report) {
    let mut report = Report::default();
    let size = pages.first().map_or(Size { w_pt: 960.0, h_pt: 540.0 }, |p| Size {
        w_pt: p.width,
        h_pt: p.height,
    });
    let mut assets = Assets::default();
    let mut slides: Vec<DeckSlide> = vec![];
    // Each page's first slide, by page number from 1: `None` for a page
    // that isn't exported.
    let mut first_slides: Vec<Option<usize>> = vec![];
    let fitted = crate::output::pptx::templates::slide_size(size);
    let mut size_noted = false;
    for page in pages {
        let mut issues = page.issues;
        if !size_noted && fitted != size {
            size_noted = true;
            let (min, max) = crate::output::pptx::templates::SLIDE_SIDE_PT;
            issues.push(Issue::new(
                page.number,
                IssueKind::PageSize,
                format!(
                    "page is {:.0}×{:.0} pt; PowerPoint's slides are {min:.0} to {max:.0} pt a \
                     side, so the deck's slides are {:.0}×{:.0} pt",
                    size.w_pt, size.h_pt, fitted.w_pt, fitted.h_pt
                ),
            ));
        }
        if (page.width - size.w_pt).abs() > 0.01 || (page.height - size.h_pt).abs() > 0.01
        {
            issues.push(Issue::new(
                page.number,
                IssueKind::PageSize,
                format!(
                    "page is {:.0}×{:.0} pt; the deck's slides are {:.0}×{:.0} pt",
                    page.width, page.height, size.w_pt, size.h_pt
                ),
            ));
        }
        let mut slide_report = SlideReport {
            slide: page.number,
            regions: page
                .regions
                .iter()
                .map(|r| RegionReport {
                    name: r.name.clone(),
                    label: r.label.clone(),
                    bounds: [r.rect.x, r.rect.y, r.rect.w, r.rect.h].map(round2),
                })
                .collect(),
            ..SlideReport::default()
        };

        let (in_cells, mut prepared): (Vec<Prepared>, Vec<Prepared>) = page
            .paragraphs
            .iter()
            .flat_map(|para| prepare(para, page.number, &mut issues))
            .partition(|p| p.table_cell.is_some());
        let layout = master.zip(page.layout.as_ref()).and_then(|(master, name)| {
            Some((master, master.layouts.iter().find(|l| &l.name == name)?))
        });

        // Placeholders that drew shapes or pictures.
        let drawn: BTreeSet<String> = page
            .graphics
            .iter()
            .filter_map(|g| g.placeholder().map(str::to_string))
            .collect();
        let mut fills = vec![];
        let mut graphics = page.graphics;
        if let Some((_, layout)) = layout {
            let with_text: BTreeSet<&str> =
                prepared.iter().filter_map(|p| p.placeholder.as_deref()).collect();
            let (rest, pictures) = picture_fills(
                graphics,
                &with_text,
                layout,
                &mut assets,
                &mut slide_report,
                page.number,
                &mut issues,
            );
            graphics = rest;
            fills.extend(pictures);
        }
        let mut items: Vec<(usize, DeckItem)> = vec![];
        let mut in_placeholders = BTreeSet::new();
        let mut candidates = vec![];
        if let Some((_, layout)) = layout {
            let covered =
                covered_tables(&page.tables, &graphics, &page.charts, &prepared, size);
            for (index, fill, bounds, room) in table_fills(
                &page.tables,
                &prepared,
                &drawn,
                &covered,
                &page.regions,
                layout,
                page.number,
                &mut issues,
            ) {
                let DeckItem::Table {
                    grid,
                    col_widths_pt,
                    row_heights_pt,
                    header_rows,
                    ..
                } = table_item(&page.tables[index], index, &in_cells)
                else {
                    continue;
                };
                in_placeholders.insert(index);
                slide_report.tables += 1;
                candidates.push(pagination::Candidate { fill: fills.len(), room });
                fills.push(PlannedPlaceholderFill {
                    content: Some(PlaceholderContent::Table {
                        grid,
                        col_widths_pt,
                        row_heights_pt,
                        header_rows,
                        bounds: Some(bounds),
                    }),
                    ..fill
                });
            }
        }
        for graphic in graphics {
            items.push((graphic.order(), assets.item(graphic, &mut slide_report)));
        }
        // Link areas go over everything else on the slide, the text box
        // that holds what they link included: a click in a slide show
        // reaches the topmost shape under it.
        for (_, rect, link) in page.links {
            items.push((usize::MAX, link_area(rect, &link)));
        }
        for chart in page.charts {
            slide_report.charts += 1;
            items.push((chart.order, assets.chart(chart)));
        }
        for (index, table) in page.tables.iter().enumerate() {
            if in_placeholders.contains(&index) {
                continue;
            }
            slide_report.tables += 1;
            items.push((table.order, table_item(table, index, &in_cells)));
        }

        if let Some((master, layout)) = layout {
            // Placeholders whose table stays on the slide: their text stays
            // beside it, in text boxes where typst drew it, rather than in
            // the placeholder, which would set it in the template's spacing
            // over the table.
            let with_table: BTreeSet<&str> = page
                .tables
                .iter()
                .enumerate()
                .filter(|(index, _)| !in_placeholders.contains(index))
                .filter_map(|(_, table)| table.placeholder.as_deref())
                .collect();
            let (rest, filled) = placeholder_fills(
                prepared,
                &drawn,
                &with_table,
                &page.regions,
                layout,
                master,
                page.number,
                &mut issues,
            );
            prepared = rest;
            fills.extend(filled);
        }
        slide_report.placeholders = fills.len();
        if let Some(face) = prepared
            .iter()
            .flat_map(|p| p.lines.iter().flat_map(|l| &l.runs))
            .map(|r| r.style.family.as_str())
            .find(|family| style::is_default_face(family))
        {
            issues.push(Issue::new(
                page.number,
                IssueKind::Face,
                format!(
                    "typst drew text in its own default face {face} (the document names no font typst has, or none); the deck names no font for it, so PowerPoint uses the deck's"
                ),
            ));
        }
        // The template's list style, for direct text boxes that take it.
        let template = master.is_some_and(|m| {
            m.body_style_levels.as_ref().is_some_and(|levels| !levels.is_empty())
        });
        let (direct, loose): (Vec<Prepared>, Vec<Prepared>) =
            prepared.into_iter().partition(|p| p.text_box.is_some());
        let mut boxes: Vec<(Vec<Prepared>, Option<&DirectBox>)> = vec![];
        let mut by_box: std::collections::BTreeMap<usize, Vec<Prepared>> =
            std::collections::BTreeMap::new();
        for p in direct {
            by_box.entry(p.text_box.unwrap_or_default()).or_default().push(p);
        }
        for (index, group) in by_box {
            boxes.push((group, page.text_boxes.get(index)));
        }
        boxes.extend(group_boxes(loose).into_iter().map(|g| (g, None)));
        // What a text box mustn't widen into: the tables on the slide and
        // the other boxes' text.
        let mut beside: Vec<Rect> = page
            .tables
            .iter()
            .enumerate()
            .filter(|(index, _)| !in_placeholders.contains(index))
            .map(|(_, table)| table.rect)
            .collect();
        beside.extend(boxes.iter().filter_map(|(group, _)| {
            let rect = lines_rect(group)?;
            Some(group[0].turn.map_or(rect, |turn| turn.bounds(rect)))
        }));
        for (group, direct) in boxes {
            let order = group.iter().map(|p| p.order).max().unwrap_or(0);
            let mut text_box = match (direct, group[0].turn) {
                (Some(spec), _) => {
                    direct_text_box(&group, spec, template, page.number, &mut issues)
                }
                (None, Some(turn)) => {
                    turned_text_box(&group, turn, page.number, &mut issues)
                }
                (None, None) => text_box(&group, page.number, size, &beside, &mut issues),
            };
            // A display equation's box: for readers without Office Math, the
            // equation as typst drew it.
            if let [p] = group.as_slice()
                && let Some(i) =
                    p.lines.iter().flat_map(|l| &l.runs).find_map(|r| r.picture)
                && let Some((rect, png)) = page.equation_pictures.get(i)
            {
                text_box.fallback =
                    Some(Box::new(assets.image("png", png.clone(), *rect)));
            }
            slide_report.text_boxes += 1;
            slide_report.paragraphs += group.len();
            slide_report.lines += group.iter().map(|p| p.lines.len()).sum::<usize>();
            for p in &group {
                match p.bullet.as_ref().map(|b| b.kind) {
                    Some(BulletKind::Unordered) => slide_report.bullets += 1,
                    Some(BulletKind::Decimal) => slide_report.numbered += 1,
                    None => {}
                }
            }
            items.push((order, DeckItem::TextBox(text_box)));
        }
        items.sort_by_key(|(order, _)| *order);

        let slide = DeckSlide {
            name: None,
            layout_name: page.layout,
            notes: page.notes,
            fills,
            items: items.into_iter().map(|(_, item)| item).collect(),
        };
        let more =
            pagination::paginate(slide, &candidates, continued, page.number, &mut issues);
        // The page's first slide, now that pages before it may have
        // continued on more slides than one.
        let first = slides.len() + 1;
        if first_slides.len() < page.number {
            first_slides.resize(page.number, None);
        }
        first_slides[page.number - 1] = Some(first);
        for issue in &mut issues {
            issue.slide = first;
        }
        slide_report.slide = first;
        report.slides.push(slide_report);
        for (k, slide) in more.iter().enumerate().skip(1) {
            report.slides.push(SlideReport {
                slide: first + k,
                tables: slide.fills.iter().filter(|f| is_table(f)).count(),
                placeholders: slide.fills.len(),
                ..SlideReport::default()
            });
        }
        slides.extend(more);
        report.issues.extend(issues);
    }
    link_slides(&mut slides, &first_slides);
    let model = DeckModel {
        size,
        slides,
        assets: AssetStore { assets: assets.store },
        theme: None,
        diagnostics: vec![],
    };
    (model, report)
}

fn is_table(fill: &PlannedPlaceholderFill) -> bool {
    matches!(fill.content, Some(PlaceholderContent::Table { .. }))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Pictures share one asset per distinct image.
#[derive(Default)]
struct Assets {
    store: Vec<AssetRef>,
    handles: HashMap<u128, AssetHandle>,
}

impl Assets {
    /// A native chart where typst drew its preview, its own asset.
    fn chart(&mut self, chart: ChartRead) -> DeckItem {
        let handle = AssetHandle::from(format!("chart-{}", self.store.len() + 1));
        self.store.push(AssetRef {
            handle: handle.clone(),
            kind: AssetKind::Chart,
            source_path: None,
            resolved_source_path: None,
            embedded: None,
            chart_source: Some(ChartAssetSource::Dsl(chart.spec)),
        });
        DeckItem::Chart { asset: handle, bounds: model_rect(chart.rect) }
    }

    fn item(&mut self, graphic: Graphic, report: &mut SlideReport) -> DeckItem {
        match graphic {
            Graphic::Shape {
                rect,
                kind,
                fill,
                stroke,
                corner_radius,
                reversed,
                rotation,
                ..
            } => {
                report.shapes += 1;
                DeckItem::Shape {
                    bounds: model_rect(rect),
                    kind,
                    stroke: stroke.map(|outline| {
                        let (dash, cap) = outline.dash.unzip();
                        Stroke {
                            width_pt: outline.width,
                            color: Some(outline.color),
                            dash,
                            cap,
                            alpha: opacity(outline.alpha),
                        }
                    }),
                    fill: fill.map(|(color, alpha)| Fill {
                        color: Some(color),
                        alpha: opacity(alpha),
                    }),
                    corner_radius_pt: corner_radius,
                    reversed,
                    paragraphs: vec![],
                    text_style: None,
                    rotation_deg: rotation,
                    link: None,
                }
            }
            Graphic::Picture { rect, ext, bytes, rotation, alt, .. } => {
                report.pictures += 1;
                let mut picture = self.image(ext, bytes, rect);
                if let DeckItem::Picture { rotation_deg, alt: description, .. } =
                    &mut picture
                {
                    *rotation_deg = rotation;
                    *description = alt;
                }
                picture
            }
        }
    }

    /// A picture, sharing an asset with the same image drawn before.
    fn image(&mut self, ext: &str, bytes: Vec<u8>, rect: Rect) -> DeckItem {
        let hash = typst::utils::hash128(&bytes);
        let asset = self
            .handles
            .entry(hash)
            .or_insert_with(|| {
                let handle = AssetHandle::from(format!("image-{hash:032x}"));
                self.store.push(AssetRef {
                    handle: handle.clone(),
                    kind: AssetKind::Image,
                    source_path: None,
                    resolved_source_path: None,
                    embedded: Some(EmbeddedMedia { ext: ext.to_string(), bytes }),
                    chart_source: None,
                });
                handle
            })
            .clone();
        DeckItem::Picture {
            asset,
            bounds: model_rect(rect),
            fit: ImageFit::Stretch,
            embedded: None,
            alt: None,
            rotation_deg: 0.0,
        }
    }
}

/// An alpha as the model carries it: `None` for opaque.
fn opacity(alpha: u8) -> Option<u8> {
    (alpha < 255).then_some(alpha)
}

fn model_rect(rect: Rect) -> crate::model::Rect {
    crate::model::Rect::from_origin_size(
        Point { x_pt: rect.x, y_pt: rect.y },
        Size { w_pt: rect.w, h_pt: rect.h },
    )
}

/// One line, ready for export.
#[derive(Clone, Debug)]
struct PLine {
    /// typst's baseline.
    y: f64,
    runs: Vec<Run>,
    /// The largest exported size, and `PowerPoint`'s ascent and descent for
    /// the line in pt.
    size: f64,
    ascent: f64,
    descent: f64,
    /// Where typst drew the line's text, without trailing whitespace.
    left: f64,
    right: f64,
    /// How far its last glyph hangs past the line's end in typst: `right`
    /// less this is where typst ended the line.
    hang: f64,
    /// The line's natural width: the glyphs' own advances, without kerning,
    /// tracking, justification or trailing whitespace. `PowerPoint` needs at
    /// most this, or typst's width if typst kerned wider.
    natural: f64,
}

/// A paragraph, ready for a text box.
#[derive(Clone, Debug)]
struct Prepared {
    order: usize,
    lines: Vec<PLine>,
    bullet: Option<Bullet>,
    level: Option<u32>,
    align: ParaAlign,
    /// The text area's left edge on the slide (the bullet's, for a bullet).
    left: f64,
    mar_l: f64,
    indent: f64,
    /// Width the lines need from `left`, as `PowerPoint` places them.
    needed: f64,
    container: Option<Rect>,
    room_right: f64,
    /// For a justified paragraph: the right edge of the column typst
    /// justified its lines to.
    column: Option<f64>,
    cell: bool,
    /// The table cell it goes in (see [`Para::table_cell`]).
    table_cell: Option<(usize, usize)>,
    /// The list a numbered item belongs to, and its number.
    numbered: Option<(Location, u32)>,
    /// The outermost list it is in.
    list_root: Option<Location>,
    /// The innermost hard frame around it (see [`Para::frame`]).
    frame: Option<usize>,
    /// The direct text box it is drawn in (see [`Para::text_box`]).
    text_box: Option<usize>,
    placeholder: Option<String>,
    snippet: String,
    /// A display equation's paragraph: centred, in a box of its own.
    display: bool,
    /// The turn of the turned group it is in (see [`Para::turn`]).
    turn: Option<Turn>,
}

/// Prepares a paragraph: trims it, sizes sub- and superscripts, finds its
/// bullet, alignment and indents. A marker `PowerPoint` can't number comes
/// back as a paragraph of its own. Empty paragraphs give nothing.
fn prepare(para: &Para, slide: usize, issues: &mut Vec<Issue>) -> Vec<Prepared> {
    let Some(lines) = trimmed_lines(para) else {
        return vec![];
    };
    let snippet = clip_text(
        &lines
            .iter()
            .map(|l| {
                let text: String = l.runs.iter().map(|r| r.text.as_str()).collect();
                text.trim_end().to_string()
            })
            .collect::<Vec<_>>()
            .join(" "),
    );
    let mut out = vec![];

    // The bullet.
    let mut bullet = None;
    let mut numbered = None;
    let mut marker = para.marker.clone();
    if let Some(m) = &marker {
        let first_run = &lines[0].runs[0];
        let numbering = para
            .list
            .as_ref()
            .and_then(|l| Some((l.location, l.numbering.clone()?)))
            .filter(|_| m.label);
        if let Some((list, scheme)) = numbering {
            // The enum's own scheme, so a letter list's "i." is 9, not 1.
            let read = scheme.and_then(|scheme| {
                number::number(&m.text, scheme)
                    .map(|n| (scheme, n))
                    .ok_or_else(|| format!("its label {:?} isn't in {scheme}", m.text))
            });
            match read {
                Ok((scheme, n)) => {
                    bullet = Some(Bullet {
                        kind: BulletKind::Decimal,
                        char_override: None,
                        font: None,
                        auto_num: Some(scheme.to_string()),
                        start_at: None,
                    });
                    numbered = Some((list, n));
                }
                Err(why) => {
                    issues.push(Issue::new(
                        slide,
                        IssueKind::Numbering,
                        format!("{snippet:?}: {why}; the label is its own text box"),
                    ));
                    out.push(marker_paragraph(m, para));
                    marker = None;
                }
            }
        } else {
            let mut chars = m.text.chars();
            let first_char = chars.next().unwrap_or('•');
            if chars.next().is_some() {
                issues.push(Issue::new(
                    slide,
                    IssueKind::Bullet,
                    format!(
                        "{snippet:?}: a PowerPoint bullet is one character; the marker {:?} keeps {first_char:?}",
                        m.text
                    ),
                ));
            }
            // PowerPoint for Mac (16.112) draws no bullet for the small
            // squares, whatever the bullet's font; LibreOffice draws them.
            if matches!(first_char, '\u{25aa}' | '\u{25ab}') {
                issues.push(Issue::new(
                    slide,
                    IssueKind::Bullet,
                    format!(
                        "{snippet:?}: PowerPoint for Mac draws no {first_char:?} bullet (LibreOffice does)"
                    ),
                ));
            }
            bullet = Some(Bullet {
                kind: BulletKind::Unordered,
                char_override: Some(first_char),
                font: (!style::is_default_face(&m.style.family))
                    .then(|| m.style.family.clone()),
                auto_num: None,
                start_at: None,
            });
        }
        if let Some(m) = &marker {
            // PowerPoint draws the bullet in the first run's colour and
            // size; the deck model has neither for the bullet itself.
            let colour_differs = m.style.color != first_run.style.color;
            let size_differs = (m.style.size - lines[0].size).abs() > 0.05;
            if colour_differs || size_differs {
                issues.push(Issue::new(
                    slide,
                    IssueKind::Bullet,
                    format!(
                        "{snippet:?}: typst drew the marker {:?} {}{}; the bullet follows the text",
                        m.text,
                        if colour_differs {
                            format!("in {}", hex(m.style.color))
                        } else {
                            String::new()
                        },
                        if size_differs {
                            format!(" at {:.1} pt", m.style.size)
                        } else {
                            String::new()
                        },
                    ),
                ));
            }
        }
    }
    let level = (marker.is_some() && para.depth >= 1).then(|| (para.depth - 1) as u32);

    // Alignment and indents. typst justified a line if it stretched or
    // shrank the spaces between its words; kerning doesn't move a space.
    let extents: Vec<(f64, f64)> =
        lines.iter().map(|l| (l.left, l.right - l.hang)).collect();
    let size = lines[0].size;
    let stretched = lines[..lines.len() - 1]
        .iter()
        .any(|l| space_stretch(l).is_some_and(|s| s.abs() >= 0.01 * l.size));
    // A display equation is centred on typst's centre line, as `PowerPoint`
    // centres its math paragraph.
    let display = lines
        .iter()
        .flat_map(|l| &l.runs)
        .any(|r| r.omml.as_ref().is_some_and(|m| m.display));
    let align = match (
        &marker,
        alignment(&extents, para.container, para.justify, stretched, size),
    ) {
        _ if display => ParaAlign::Center,
        (Some(_), ParaAlign::Justify) => ParaAlign::Justify,
        (Some(_), _) => ParaAlign::Left,
        (None, align) => align,
    };
    let column = (align == ParaAlign::Justify)
        .then(|| justified_right(&lines))
        .flatten();
    check_runs(&lines, &snippet, slide, align == ParaAlign::Justify, issues);

    // PowerPoint stretches every line of a justified paragraph that ends in
    // a soft line break; typst doesn't stretch a line it broke by force. So
    // such a line ends the paragraph, and the next line starts another.
    let mut segments: Vec<Vec<PLine>> = vec![];
    if align == ParaAlign::Justify {
        let n = lines.len();
        let mut current = vec![];
        for (k, line) in lines.into_iter().enumerate() {
            let forced = k + 1 < n && ends_by_force(&line);
            current.push(line);
            if forced {
                segments.push(std::mem::take(&mut current));
            }
        }
        segments.push(current);
        if segments.len() > 1 {
            issues.push(Issue::new(
                slide,
                IssueKind::ForcedBreak,
                format!(
                    "{snippet:?}: a justified paragraph with a forced line break is split there into {} paragraphs, so PowerPoint doesn't stretch the line before the break",
                    segments.len()
                ),
            ));
        }
    } else {
        segments.push(lines);
    }

    for (i, lines) in segments.into_iter().enumerate() {
        let marker = if i == 0 { marker.as_ref() } else { None };
        let x0 = lines[0].left;
        let (left, mar_l, indent, starts) = match marker {
            Some(m) => {
                let mar_l = (x0 - m.x).max(m.width + 0.5);
                if lines[1..].iter().any(|l| (l.left - x0).abs() > 1.0) {
                    issues.push(Issue::new(
                        slide,
                        IssueKind::HangingIndent,
                        format!(
                            "{snippet:?}: typst starts the wrapped lines at {:.1} pt, PowerPoint at the text, {:.1} pt",
                            lines[1].left, x0
                        ),
                    ));
                }
                (m.x, mar_l, -mar_l, vec![m.x + mar_l; lines.len()])
            }
            // Centred or right-aligned lines (or a single line): no indents,
            // and the text area starts at the leftmost line, so a later line
            // wider than the first is measured from its own left edge.
            None if lines.len() == 1
                || align != ParaAlign::Left && align != ParaAlign::Justify =>
            {
                let left = lines.iter().map(|l| l.left).fold(f64::INFINITY, f64::min);
                (left, 0.0, 0.0, lines.iter().map(|l| l.left).collect())
            }
            None => {
                let rest = lines[1].left;
                let left = x0.min(rest);
                let mut starts = vec![rest; lines.len()];
                starts[0] = x0;
                (left, rest - left, x0 - rest, starts)
            }
        };
        // The width the lines need from `left` in PowerPoint: typst's or
        // their natural width, whichever is wider; for justified lines,
        // their natural width (PowerPoint stretches them back). For centred
        // and right-aligned lines, from the leftmost line's left edge to the
        // rightmost one's right: at least the widest line.
        let needed = lines
            .iter()
            .zip(&starts)
            .map(|(l, start)| {
                let width = if align == ParaAlign::Justify {
                    l.natural
                } else {
                    (l.right - l.left).max(l.natural)
                };
                start + width - left
            })
            .fold(0.0, f64::max);
        let is_first = i == 0;
        out.push(Prepared {
            order: para.order,
            lines,
            bullet: if is_first { bullet.clone() } else { None },
            level: if is_first { level } else { None },
            align,
            left,
            mar_l,
            indent,
            needed,
            container: para.container,
            room_right: para.room_right,
            column,
            cell: para.cell,
            table_cell: para.table_cell,
            numbered: if is_first { numbered } else { None },
            list_root: para.list_root,
            frame: para.frame,
            text_box: para.text_box,
            placeholder: para.placeholder.clone(),
            snippet: snippet.clone(),
            display,
            turn: para.turn,
        });
    }
    out
}

/// Whether a placeholder of this kind takes a table: a table placeholder,
/// a content one, or a body one (a dictionary template's layouts have body
/// placeholders only).
fn takes_table(kind: &PlaceholderKind) -> bool {
    match kind {
        PlaceholderKind::Table | PlaceholderKind::Content | PlaceholderKind::Body => true,
        PlaceholderKind::Custom(kind) => kind == "obj" || kind == "tbl",
        _ => false,
    }
}

/// The tables that something typst drew before them overlaps: a shape, a
/// picture, a chart, another table or text. The deck writes placeholders
/// before the slide's other content, so such a table in its placeholder
/// would go behind what typst drew behind it. A page background (a filled
/// rectangle or, before everything else, a picture covering the page) the
/// deck writes behind the placeholders too.
fn covered_tables(
    tables: &[TableRead],
    graphics: &[Graphic],
    charts: &[ChartRead],
    prepared: &[Prepared],
    size: Size,
) -> BTreeSet<usize> {
    let covers = |rect: Rect| model_rect(rect).covers_page(size);
    let filled_page = |g: &Graphic| {
        matches!(g, Graphic::Shape { kind: ShapeKind::Rect, fill: Some(_), .. })
            && covers(g.rect())
    };
    let page_picture =
        |g: &Graphic| matches!(g, Graphic::Picture { .. }) && covers(g.rect());
    // What's drawn first: a picture covering the page before it is the
    // page's background.
    let first = graphics
        .iter()
        .filter(|g| !filled_page(g) && !page_picture(g))
        .map(Graphic::order)
        .chain(charts.iter().map(|c| c.order))
        .chain(tables.iter().map(|t| t.order))
        .chain(prepared.iter().map(|p| p.order))
        .min()
        .unwrap_or(usize::MAX);
    let text = prepared.iter().filter(|p| p.placeholder.is_none()).filter_map(|p| {
        let (top, bottom) = (p.lines.first()?, p.lines.last()?);
        let left = p.lines.iter().map(|l| l.left).fold(f64::INFINITY, f64::min);
        let right = p.lines.iter().map(|l| l.right).fold(f64::NEG_INFINITY, f64::max);
        let y = top.y - top.ascent;
        Some((p.order, Rect::new(left, y, right - left, bottom.y + bottom.descent - y)))
    });
    let drawn: Vec<(usize, Rect)> = graphics
        .iter()
        .filter(|g| !(filled_page(g) || page_picture(g) && g.order() < first))
        .map(|g| (g.order(), g.rect()))
        .chain(charts.iter().map(|c| (c.order, c.rect)))
        .chain(tables.iter().map(|t| (t.order, t.rect)))
        .chain(text)
        .collect();
    let overlap = |a: Rect, b: Rect| {
        a.right().min(b.right()) - a.x.max(b.x) > 0.5
            && a.bottom().min(b.bottom()) - a.y.max(b.y) > 0.5
    };
    tables
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            drawn
                .iter()
                .any(|&(order, rect)| order < t.order && overlap(rect, t.rect))
        })
        .map(|(i, _)| i)
        .collect()
}

/// The tables that go into the layout's placeholders: each the only thing
/// a labelled placeholder drew, with a table or content placeholder of
/// that name on the layout. Returns each one's index in `tables`, its fill,
/// without content yet, where it goes on the slide
/// ([`placeholder_table_bounds`]), and the height it has there, down to the
/// placeholder's bottom. A placeholder's pagination switches are kept on
/// the fill, for [`pagination`].
#[allow(clippy::too_many_arguments)]
fn table_fills(
    tables: &[TableRead],
    prepared: &[Prepared],
    drawn: &BTreeSet<String>,
    covered: &BTreeSet<usize>,
    regions: &[Region],
    layout: &LayoutSpec,
    slide: usize,
    issues: &mut Vec<Issue>,
) -> Vec<(usize, PlannedPlaceholderFill, crate::model::Rect, f64)> {
    let mut out = vec![];
    for (index, table) in tables.iter().enumerate() {
        let Some(name) = table.placeholder.as_deref() else {
            continue;
        };
        let spec = layout_placeholder(layout, name).filter(|s| takes_table(&s.kind));
        let others = tables
            .iter()
            .filter(|t| t.placeholder.as_deref() == Some(name))
            .count();
        let text = prepared.iter().any(|p| p.placeholder.as_deref() == Some(name));
        let why = match spec {
            None => format!(
                "the layout {:?} has no table or content placeholder {name:?}",
                layout.name
            ),
            Some(_) if others > 1 => {
                format!("the placeholder {name:?} holds {others} tables")
            }
            Some(_) if text || drawn.contains(name) => {
                format!("the placeholder {name:?} holds more than its table")
            }
            Some(_) if table.overlaid => format!(
                "the table in placeholder {name:?} has pictures or shapes over its cells, which stay where typst drew them"
            ),
            Some(_) if covered.contains(&index) => format!(
                "the table in placeholder {name:?} is drawn over something typst drew before it"
            ),
            Some(spec) => {
                let region = regions.iter().find(|r| r.name == name);
                let paginate = region.and_then(|r| r.paginate).unwrap_or(true);
                let rows_per_slide = region.and_then(|r| r.rows_per_slide);
                let bounds = placeholder_table_bounds(table.rect, spec);
                let room = spec.frame.y_pt + spec.frame.h_pt - bounds.origin.y_pt;
                out.push((
                    index,
                    PlannedPlaceholderFill {
                        placeholder: spec.name.clone(),
                        node_ids: vec![],
                        content: None,
                        autostyle: true,
                        autofit: true,
                        paginate,
                        rows_per_slide,
                    },
                    bounds,
                    room,
                ));
                continue;
            }
        };
        issues.push(Issue::new(
            slide,
            IssueKind::Placeholder,
            format!("{why}; the table stays where typst drew it"),
        ));
    }
    out
}

/// Where a table that fills a placeholder goes on the slide. `PowerPoint`
/// sets a placeholder's table at the placeholder's top-left corner: a
/// placeholder's text insets hold its text, not a table. The deck
/// template's preview lays every fill out inside those insets (and a
/// little lower), so a table typst set at the start of the placeholder's
/// text area moves out to the corner, on each side it starts at; a table
/// set further in (centred, or below a gap) stays where typst drew it
/// there.
fn placeholder_table_bounds(rect: Rect, spec: &PlaceholderSpec) -> crate::model::Rect {
    // How far past the insets the preview may set the fill: it lowers it by
    // 1.6 pt, and a little slack for rounding.
    const SLACK: f64 = 2.5;
    let frame = &spec.frame;
    let snap = |at: f64, edge: f64, inset: f64| {
        let into = at - edge;
        if (-0.5..=inset.max(0.0) + SLACK).contains(&into) { edge } else { at }
    };
    model_rect(Rect::new(
        snap(rect.x, frame.x_pt, spec.inset_left_pt),
        snap(rect.y, frame.y_pt, spec.inset_top_pt),
        rect.w,
        rect.h,
    ))
}

/// A table as a `PowerPoint` table: typst's columns and rows, each cell's
/// text (`PowerPoint` wraps it again, in the cell's width), fill, strokes
/// and alignment. A cell that spans others covers them, as `PowerPoint`
/// merges cells. `paras`: the paragraphs in tables on the page.
fn table_item(table: &TableRead, index: usize, paras: &[Prepared]) -> DeckItem {
    let (rows, columns) = (table.rows.len(), table.columns.len());
    let mut grid = vec![vec![TableCell::default(); columns]; rows];
    for (c, cell) in table.cells.iter().enumerate() {
        let mine: Vec<&Prepared> =
            paras.iter().filter(|p| p.table_cell == Some((index, c))).collect();
        let last_row = (cell.row + cell.rowspan).min(rows);
        let last_column = (cell.column + cell.colspan).min(columns);
        for (r, row) in grid.iter_mut().enumerate().take(last_row).skip(cell.row) {
            for (k, slot) in
                row.iter_mut().enumerate().take(last_column).skip(cell.column)
            {
                // An edge typst drew no stroke on has no line (no width).
                let side = |on: bool, b: &Option<BorderSide>| {
                    on.then(|| b.clone().unwrap_or_default())
                };
                // A merged cell is drawn with its first cell's properties
                // (the `gridSpan`/`rowSpan` one): that cell holds all four
                // of the merged cell's edges, its right and bottom ones too,
                // or `LibreOffice` draws those with its default black line.
                // The covered cells keep the edges they lie on.
                let first = k == cell.column && r == cell.row;
                let borders = CellBorders {
                    left: side(k == cell.column, &cell.borders.left),
                    right: side(first || k + 1 == last_column, &cell.borders.right),
                    top: side(r == cell.row, &cell.borders.top),
                    bottom: side(first || r + 1 == last_row, &cell.borders.bottom),
                };
                // A gap row's height is typst's: what a cell spanning it
                // covers there adds no insets.
                let covered = k > cell.column || r > cell.row;
                let thin = covered && table.gap_rows.get(r).copied().unwrap_or(false);
                *slot = TableCell {
                    fill: cell.fill.map(|(rgb, _)| rgb),
                    fill_alpha: cell.fill.and_then(|(_, alpha)| opacity(alpha)),
                    borders: Some(borders),
                    h_merge: k > cell.column,
                    v_merge: r > cell.row,
                    margins: thin.then(CellMargins::default),
                    gap: cell.gap,
                    ..TableCell::default()
                };
            }
        }
        if let Some(origin) =
            grid.get_mut(cell.row).and_then(|row| row.get_mut(cell.column))
        {
            origin.paragraphs = cell_paragraphs(cell, &mine);
            origin.v_align = match cell.v_align {
                VAlign::Top => None,
                v => Some(v),
            };
            origin.grid_span = (last_column - cell.column) as u32;
            origin.row_span = (last_row - cell.row) as u32;
            origin.margins = Some(cell_margins(cell, &mine));
        }
    }
    for cell in grid.iter_mut().flatten() {
        if cell.paragraphs.is_empty() {
            cell.paragraphs.push(Paragraph::default());
        }
    }
    DeckItem::Table {
        bounds: model_rect(table.rect),
        grid,
        col_widths_pt: table.columns.clone(),
        row_heights_pt: table.rows.clone(),
        header_rows: table.header_rows,
    }
}

/// A cell's paragraphs, with typst's line breaks only where typst broke by
/// force, in the cell's horizontal alignment when it has one.
fn cell_paragraphs(cell: &CellRead, paras: &[&Prepared]) -> Vec<Paragraph> {
    // At the size typst drew it: a table in a `scale` has its tracks at the
    // scaled size, and its text goes with them.
    let own = Expected {
        first: None,
        levels: &[],
        own: &[],
        starts: None,
        list_style: false,
        unscale: false,
        base: None,
    };
    let mut out = own.paragraphs(paras);
    if let Some(align) = cell.align {
        for p in &mut out {
            if p.props.align != Some(ParaAlign::Justify) {
                p.props.align = Some(align);
            }
        }
    }
    out
}

/// A cell's insets, so that `PowerPoint` puts its text where typst drew it
/// and the row needs no more height than typst gave it: at the top, the
/// first baseline where typst put it; at the bottom, the last; in the
/// middle, typst's insets, less what `PowerPoint`'s taller lines need.
fn cell_margins(cell: &CellRead, paras: &[&Prepared]) -> CellMargins {
    // `PowerPoint` has no negative margins.
    let [left, top, right, bottom] = cell.inset.map(|v| v.max(0.0));
    let lines: Vec<&PLine> = paras.iter().flat_map(|p| &p.lines).collect();
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return CellMargins {
            left_pt: left,
            top_pt: top,
            right_pt: right,
            bottom_pt: bottom,
        };
    };
    // The lines' height in PowerPoint, at single spacing.
    let mut baseline = first.y;
    for k in 1..lines.len() {
        baseline += (SINGLE * lines[k - 1].size - lines[k - 1].ascent) + lines[k].ascent;
    }
    let needed = (baseline - first.y) + first.ascent + last.descent;
    let room = cell.rect.h;
    let (top, bottom) = match cell.v_align {
        VAlign::Top => {
            let t = (first.y - first.ascent - cell.rect.y).max(0.0);
            (t, (room - t - needed).clamp(0.0, bottom))
        }
        VAlign::Bottom => {
            let b = (cell.rect.bottom() - last.y - last.descent).max(0.0);
            ((room - b - needed).clamp(0.0, top), b)
        }
        VAlign::Middle => {
            let spare = ((room - needed) / 2.0).max(0.0);
            (top.min(spare), bottom.min(spare))
        }
    };
    // Text on one line stays on one line: PowerPoint's widths differ from
    // typst's by a little, so a cell sized to its text (an `auto` column)
    // gives up inset rather than wrap it, on the side its alignment leaves
    // free first.
    let (mut left, mut right) = (left, right);
    if paras.iter().all(|p| p.lines.len() == 1) {
        let needed = paras.iter().map(|p| p.needed).fold(0.0, f64::max);
        let spare = (cell.rect.w - needed - (2.0 + 0.03 * needed)).max(0.0);
        let cut = (left + right - spare).max(0.0);
        let align = cell.align.unwrap_or(paras[0].align);
        let take = |from: &mut f64, cut: f64| {
            let taken = cut.min(*from);
            *from -= taken;
            cut - taken
        };
        match align {
            ParaAlign::Right => {
                let rest = take(&mut left, cut);
                take(&mut right, rest);
            }
            ParaAlign::Center => {
                let rest = take(&mut left, cut / 2.0) + take(&mut right, cut / 2.0);
                let rest = take(&mut left, rest);
                take(&mut right, rest);
            }
            ParaAlign::Left | ParaAlign::Justify => {
                let rest = take(&mut right, cut);
                take(&mut left, rest);
            }
        }
    }
    CellMargins {
        left_pt: left,
        top_pt: top,
        right_pt: right,
        bottom_pt: bottom,
    }
}

/// Whether a placeholder of this kind takes text.
fn takes_text(kind: &PlaceholderKind) -> bool {
    match kind {
        PlaceholderKind::Title
        | PlaceholderKind::Body
        | PlaceholderKind::Subtitle
        | PlaceholderKind::Content => true,
        PlaceholderKind::Custom(kind) => kind == "obj",
        _ => false,
    }
}

/// The layout's placeholder a labelled placeholder names: the one of that
/// name (the deck template names placeholders by the template's keys:
/// `title`, `body_2`, `content_11`), or else the first that matches it by
/// type.
fn layout_placeholder<'a>(
    layout: &'a LayoutSpec,
    name: &str,
) -> Option<&'a PlaceholderSpec> {
    layout.placeholders.iter().find(|spec| spec.name == name).or_else(|| {
        layout.placeholders.iter().find(|spec| {
            placeholder_matches_semantic_name(&spec.name, spec.ph_type.as_deref(), name)
        })
    })
}

/// Whether a placeholder of this kind takes a picture: a picture
/// placeholder, or a content one (`PowerPoint`'s takes text, a picture, a
/// table or a chart).
fn takes_picture(kind: &PlaceholderKind) -> bool {
    match kind {
        PlaceholderKind::Picture | PlaceholderKind::Content => true,
        PlaceholderKind::Custom(kind) => kind == "obj",
        _ => false,
    }
}

/// Moves each labelled placeholder that drew one picture and nothing else
/// into a fill of the layout's placeholder of that name, the picture where
/// typst drew it in the placeholder's frame. A placeholder with text is
/// left to [`placeholder_fills`]; one with shapes or several pictures, or
/// that the layout has no picture or content placeholder for, stays as
/// typst drew it, reported. Returns the graphics left and the fills.
fn picture_fills(
    graphics: Vec<Graphic>,
    with_text: &BTreeSet<&str>,
    layout: &LayoutSpec,
    assets: &mut Assets,
    report: &mut SlideReport,
    slide: usize,
    issues: &mut Vec<Issue>,
) -> (Vec<Graphic>, Vec<PlannedPlaceholderFill>) {
    // Per placeholder without text: its pictures and its shapes.
    let mut drawn: Vec<(String, usize, usize)> = vec![];
    for g in &graphics {
        if let Some(name) = g.placeholder()
            && !with_text.contains(name)
        {
            let picture = usize::from(matches!(g, Graphic::Picture { .. }));
            match drawn.iter_mut().find(|(n, ..)| n == name) {
                Some((_, pictures, shapes)) => {
                    *pictures += picture;
                    *shapes += 1 - picture;
                }
                None => drawn.push((name.to_string(), picture, 1 - picture)),
            }
        }
    }
    let mut targets: HashMap<String, &PlaceholderSpec> = HashMap::new();
    for (name, pictures, shapes) in drawn {
        let spec = layout_placeholder(layout, &name).filter(|s| takes_picture(&s.kind));
        let why = match spec {
            Some(spec) if pictures == 1 && shapes == 0 => {
                targets.insert(name, spec);
                continue;
            }
            None => format!(
                "the layout {:?} has no picture or content placeholder {name:?}",
                layout.name
            ),
            Some(_) => format!(
                "the placeholder {name:?} drew {pictures} pictures and {shapes} shapes, not one picture"
            ),
        };
        issues.push(Issue::new(
            slide,
            IssueKind::Placeholder,
            format!("{why}; its content stays where typst drew it"),
        ));
    }

    let mut rest = vec![];
    let mut fills = vec![];
    for g in graphics {
        let Some(spec) = g.placeholder().and_then(|name| targets.get(name)) else {
            rest.push(g);
            continue;
        };
        let placeholder = spec.name.clone();
        if let DeckItem::Picture { asset, bounds, .. } = assets.item(g, report) {
            fills.push(PlannedPlaceholderFill {
                placeholder,
                node_ids: vec![],
                content: Some(PlaceholderContent::Picture {
                    asset,
                    bounds,
                    fit: ImageFit::Bounds,
                    embedded: None,
                }),
                autostyle: true,
                autofit: true,
                paginate: true,
                rows_per_slide: None,
            });
        }
    }
    (rest, fills)
}

/// Moves the paragraphs of each labelled placeholder into a fill of the
/// layout's placeholder of that name. A placeholder stays as typst drew it,
/// in text boxes, when the layout has no text placeholder of that name, or
/// when it drew shapes, pictures or a table as well as text: a fill holds
/// text only. A fill shrinks on overflow and takes the template's list
/// style unless the placeholder's region turns either off. Returns the
/// paragraphs left and the fills.
#[allow(clippy::too_many_arguments)]
fn placeholder_fills(
    prepared: Vec<Prepared>,
    drawn: &BTreeSet<String>,
    with_table: &BTreeSet<&str>,
    regions: &[Region],
    layout: &LayoutSpec,
    master: &MasterSpec,
    slide: usize,
    issues: &mut Vec<Issue>,
) -> (Vec<Prepared>, Vec<PlannedPlaceholderFill>) {
    let mut names: Vec<&str> = vec![];
    for p in &prepared {
        if let Some(name) = p.placeholder.as_deref()
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut targets: HashMap<String, &PlaceholderSpec> = HashMap::new();
    for name in names {
        let spec = layout_placeholder(layout, name).filter(|spec| takes_text(&spec.kind));
        let why = match spec {
            None => {
                format!("the layout {:?} has no text placeholder {name:?}", layout.name)
            }
            Some(_) if drawn.contains(name) => {
                format!(
                    "the placeholder {name:?} holds shapes or pictures as well as text"
                )
            }
            Some(_)
                if with_table.contains(name)
                    || prepared
                        .iter()
                        .any(|p| p.cell && p.placeholder.as_deref() == Some(name)) =>
            {
                format!("the placeholder {name:?} holds a table")
            }
            Some(spec) => {
                targets.insert(name.to_string(), spec);
                continue;
            }
        };
        issues.push(Issue::new(
            slide,
            IssueKind::Placeholder,
            format!("{why}; its content stays in text boxes where typst drew it"),
        ));
    }

    let mut rest = vec![];
    let mut fills: Vec<(String, &PlaceholderSpec, Vec<&Prepared>)> = vec![];
    let mut moved = vec![];
    for p in prepared {
        match p.placeholder.as_ref().and_then(|name| targets.get(name)) {
            Some(spec) => moved.push((p, *spec)),
            None => rest.push(p),
        }
    }
    for (p, spec) in &moved {
        match fills.iter_mut().find(|(name, ..)| name == &spec.name) {
            Some((.., paras)) => paras.push(p),
            None => fills.push((spec.name.clone(), spec, vec![p])),
        }
    }
    let fills = fills
        .into_iter()
        .map(|(name, spec, paras)| {
            let region = paras[0]
                .placeholder
                .as_deref()
                .and_then(|label| regions.iter().find(|r| r.name == label));
            let autostyle = region.and_then(|r| r.autostyle).unwrap_or(true);
            let asked = region.and_then(|r| r.autofit);
            let autofit = asked.unwrap_or(true);
            if let Some(fit) = Fit::check(text_area(spec), &fit_lines(&paras)) {
                let label = paras[0].placeholder.as_deref().unwrap_or(&name);
                issues.push(fit.issue(slide, label, asked == Some(true)));
            }
            let expect = Expected::new(spec, master, autostyle);
            PlannedPlaceholderFill {
                placeholder: name,
                node_ids: vec![],
                content: Some(PlaceholderContent::Text(expect.paragraphs(&paras))),
                autostyle,
                autofit,
                paginate: true,
                rows_per_slide: None,
            }
        })
        .collect();
    (rest, fills)
}

/// Where `PowerPoint` sets a placeholder's text: its frame less its text
/// insets.
fn text_area(spec: &PlaceholderSpec) -> fit::Area {
    let frame = &spec.frame;
    fit::Area {
        left: frame.x_pt + spec.inset_left_pt,
        top: frame.y_pt + spec.inset_top_pt,
        width: frame.w_pt - spec.inset_left_pt - spec.inset_right_pt,
        height: frame.h_pt - spec.inset_top_pt - spec.inset_bottom_pt,
    }
}

/// A fill's lines as typst laid them out, for [`Fit::check`]: each with
/// its runs' own sizes, before the scale typst drew them at.
fn fit_lines(paras: &[&Prepared]) -> Vec<fit::Line> {
    paras
        .iter()
        .flat_map(|p| &p.lines)
        .map(|line| {
            let scale = line.runs.iter().map(|r| r.scale).fold(1.0, f64::min);
            fit::Line {
                baseline: line.y,
                right: line.right,
                scale,
                sizes: line
                    .runs
                    .iter()
                    .map(|r| {
                        let own = if r.scale > 0.0 {
                            r.style.size / r.scale
                        } else {
                            r.style.size
                        };
                        (own, r.text.chars().filter(|c| !c.is_whitespace()).count())
                    })
                    .collect(),
            }
        })
        .collect()
}

/// The template's text style for a placeholder: its own (first level), and
/// for a body-like placeholder the master's body levels. The deck template
/// draws a placeholder's text in its first level's style; a run in that
/// style, or in its level's, takes the template's in the deck.
#[derive(Clone)]
struct Expected<'a> {
    first: Option<&'a PlaceholderDefaultStyle>,
    levels: &'a [BodyLevelStyle],
    /// The placeholder's own list levels, from its layout: where one sets a
    /// bullet or none, `PowerPoint` takes it over the master's level.
    own: &'a [BodyLevelStyle],
    /// Where each of the fill's lists starts (its leftmost item, by the
    /// outermost list), for a list item that keeps typst's indents: its
    /// margin counts from there, so a nested item stays nested and a list
    /// beside another doesn't. `None` (a table cell's text) counts from
    /// each item.
    starts: Option<Vec<(Location, f64)>>,
    /// Whether the fill takes the template's list style: when not, its
    /// bullets are written as typst drew them.
    list_style: bool,
    /// Whether a run's size is the text's own, before a scale around it
    /// (a placeholder's, which `PowerPoint` shrinks instead), rather than
    /// the size typst drew it at.
    unscale: bool,
    /// The face most of the fill's text is drawn in (`None` for typst's
    /// default faces): the deck template's text, which takes the
    /// template's font where it names one.
    base: Option<String>,
}

impl<'a> Expected<'a> {
    fn new(spec: &'a PlaceholderSpec, master: &'a MasterSpec, list_style: bool) -> Self {
        let levels = match spec.kind {
            PlaceholderKind::Title => &[][..],
            _ => master.body_style_levels.as_deref().unwrap_or_default(),
        };
        Self {
            first: spec.default_style.as_ref(),
            levels,
            own: &spec.levels,
            starts: Some(vec![]),
            list_style,
            unscale: true,
            base: None,
        }
    }

    /// Whether the template draws a marker at list level `index` (0 the
    /// first): the placeholder's own level where it sets a bullet or none,
    /// else the master's body level, else (the first level, with neither)
    /// the placeholder's style.
    fn marks(&self, index: usize) -> bool {
        match self.own_level(index).or_else(|| self.levels.get(index)) {
            Some(l) => {
                !l.bullet_none && (l.bullet_char.is_some() || l.bullet_auto_num.is_some())
            }
            None => {
                index == 0
                    && self.first.is_some_and(|s| {
                        s.bullet_char.is_some() || s.bullet_auto_num.is_some()
                    })
            }
        }
    }

    /// The placeholder's own list level `index` where it sets a bullet or
    /// none.
    fn own_level(&self, index: usize) -> Option<&'a BodyLevelStyle> {
        self.own.get(index).filter(|l| {
            l.bullet_none || l.bullet_char.is_some() || l.bullet_auto_num.is_some()
        })
    }

    fn paragraphs(&self, paras: &[&Prepared]) -> Vec<Paragraph> {
        let starts = self.starts.as_ref().map(|_| {
            let mut starts: Vec<(Location, f64)> = vec![];
            for p in paras.iter().filter(|p| p.bullet.is_some()) {
                let Some(root) = p.list_root else { continue };
                match starts.iter_mut().find(|(r, _)| *r == root) {
                    Some((_, left)) => *left = left.min(p.left),
                    None => starts.push((root, p.left)),
                }
            }
            starts
        });
        let this = Expected { base: base_face(paras), starts, ..self.clone() };
        let mut out: Vec<Paragraph> = paras.iter().map(|p| this.paragraph(p)).collect();
        number_from(&mut out, paras.iter().copied());
        out
    }

    fn paragraph(&self, p: &Prepared) -> Paragraph {
        let index = p.level.unwrap_or(0) as usize;
        let runs = flowing_runs(p, |run| self.run(run, index));
        let level = self.levels.get(index);
        // Whether the template draws a marker at the item's level: where it
        // doesn't (its layout says `a:buNone`), the item keeps typst's
        // marker and indents, as `PowerPoint` would otherwise show none.
        let marks = self.marks(index);
        let bullet = p.bullet.clone().map(|mut bullet| {
            let inherited = self.list_style
                && marks
                && bullet.kind == BulletKind::Unordered
                && bullet.char_override.is_some_and(|c| match self.own_level(index) {
                    Some(own) => own.bullet_char == Some(c),
                    None => {
                        (index == 0 && self.first.and_then(|s| s.bullet_char) == Some(c))
                            || level.and_then(|l| l.bullet_char) == Some(c)
                    }
                });
            if inherited {
                bullet.char_override = None;
                bullet.font = None;
            }
            bullet
        });
        // The template's indents, or without its list style, typst's; and
        // typst's for an item at a level the template draws no marker at.
        let typst = !self.list_style || (p.bullet.is_some() && !marks);
        let own = |v: f64| (typst && v != 0.0).then_some(v);
        let shift = p
            .bullet
            .as_ref()
            .and(p.list_root)
            .and_then(|root| self.starts.as_ref()?.iter().find(|(r, _)| *r == root))
            .map_or(0.0, |(_, left)| (p.left - left).max(0.0));
        Paragraph {
            props: ParaProps {
                align: Some(p.align),
                indent_pt: own(p.mar_l + shift),
                first_line_indent_pt: own(p.indent),
                bullet,
                level: p.level,
                space_before_pt: None,
                line_spacing: None,
            },
            runs,
        }
    }

    /// A run with only what differs from the template: the writer writes a
    /// size equal to the placeholder's own, and a colour, weight or style
    /// left unset, as nothing. The size is the text's own, before the deck
    /// template scaled overflowing text down to fit its preview: in the
    /// deck, `PowerPoint` shrinks it.
    ///
    /// A weight or style is the template's when it is the paragraph's
    /// level's; the placeholder's own counts only on the first level, as
    /// `PowerPoint` gives a nested paragraph its level's.
    fn run(&self, run: &Run, level: usize) -> TextRun {
        let nested = level > 0;
        let level = self.levels.get(level);
        let mut out = text_run(run);
        let size = if self.unscale { run.style.size / run.scale } else { run.style.size };
        out.style.size_pt = Some((size * 100.0).round() / 100.0);
        if self.unscale {
            out.style.spacing_pt = letter_spacing(run.tracking / run.scale);
        }
        let Some(first) = self.first else {
            // Nothing to inherit from: the writer writes the run in full.
            return out;
        };
        let style = &mut out.style;
        let same = |a: f64, b: Option<f64>| b.is_some_and(|b| (a - b).abs() <= 0.05);
        if let Some(own) = first.size_pt
            && (same(size, Some(own)) || same(size, level.and_then(|l| l.size_pt)))
        {
            style.size_pt = Some(own);
        }
        let colour = |c: Option<Rgb>| c.is_some() && c == run.style.color;
        // A see-through colour is written: the template's is opaque.
        if (colour(first.color) || colour(level.and_then(|l| l.color)))
            && style.alpha.is_none()
        {
            style.color = None;
        }
        let flag = |value: bool, own: Option<bool>, level: Option<bool>| {
            let inherited = if nested {
                value == level.unwrap_or(false)
            } else {
                value == own.unwrap_or(false) || Some(value) == level
            };
            (!inherited).then_some(value)
        };
        style.bold = flag(run.style.bold, first.bold, level.and_then(|l| l.bold));
        style.italic = flag(run.style.italic, first.italic, level.and_then(|l| l.italic));
        // Where the template names a font, the fill's text takes it: a run
        // in the face the rest of the fill is drawn in, or in the
        // template's. A face of the run's own (raw text's monospace, say)
        // is written, and so is the one typst drew where the template names
        // none, which the placeholder would otherwise take from the theme.
        let template_font = first.font.as_ref().or(level.and_then(|l| l.font.as_ref()));
        if let Some(font) = template_font
            && (style.font == self.base
                || style.font.as_ref().is_some_and(|own| own.eq_ignore_ascii_case(font)))
        {
            style.font = None;
        }
        out
    }
}

/// Whether typst broke this line by force: it ends neither in the space a
/// break uses up nor in a hyphen, dash or slash.
fn ends_by_force(line: &PLine) -> bool {
    line.runs.last().is_some_and(|run| {
        !run.text.ends_with(char::is_whitespace)
            && !run.text.ends_with(['-', '\u{ad}', '\u{2013}', '\u{2014}', '/'])
    })
}

/// A marker exported as text where typst drew it. The marker keeps no font
/// metrics, so its line takes Arial-like ones (0.9 em up, 0.2 em down).
fn marker_paragraph(m: &Marker, para: &Para) -> Prepared {
    let run = Run {
        text: m.text.clone(),
        x: m.x,
        y: m.y,
        width: m.width,
        lead_ws: 0.0,
        trail_ws: 0.0,
        spaces: vec![],
        trail_spaces: 0,
        space: 0.25 * m.style.size,
        hang: 0.0,
        natural: m.width,
        style: m.style.clone(),
        weight: if m.style.bold { 700 } else { 400 },
        ascent: 0.9,
        descent: 0.2,
        tracking: 0.0,
        scale: 1.0,
        face: m.style.family.clone(),
        exact: true,
        math: false,
        omml: None,
        picture: None,
    };
    let line = PLine {
        y: m.y,
        size: m.style.size,
        ascent: 0.9 * m.style.size,
        descent: 0.2 * m.style.size,
        left: m.x,
        right: m.x + m.width,
        hang: 0.0,
        natural: m.width,
        runs: vec![run],
    };
    Prepared {
        order: para.order,
        lines: vec![line],
        bullet: None,
        level: None,
        align: ParaAlign::Left,
        left: m.x,
        mar_l: 0.0,
        indent: 0.0,
        needed: m.width,
        container: None,
        room_right: m.x + m.width,
        column: None,
        cell: true,
        table_cell: para.table_cell,
        numbered: None,
        list_root: None,
        frame: None,
        text_box: None,
        placeholder: para.placeholder.clone(),
        snippet: m.text.clone(),
        display: false,
        turn: para.turn,
    }
}

/// The paragraph's lines without its leading and trailing whitespace, with
/// sub- and superscripts at their line's size; `None` if nothing visible is
/// left.
fn trimmed_lines(para: &Para) -> Option<Vec<PLine>> {
    let mut lines: Vec<Vec<Run>> = para
        .lines
        .iter()
        .map(|l| l.runs.clone())
        .filter(|runs| runs.iter().any(|r| !r.text.trim().is_empty()))
        .collect();
    let ys: Vec<f64> = para
        .lines
        .iter()
        .filter(|l| l.runs.iter().any(|r| !r.text.trim().is_empty()))
        .map(|l| l.y)
        .collect();
    let first = lines.first_mut()?;
    while first.first().is_some_and(|r| r.text.trim().is_empty()) {
        first.remove(0);
    }
    let run = first.first_mut()?;
    let trimmed = run.text.trim_start().to_string();
    run.x += run.lead_ws;
    run.width -= run.lead_ws;
    run.natural -= run.lead_ws;
    run.lead_ws = 0.0;
    run.text = trimmed;
    let last = lines.last_mut()?;
    while last.last().is_some_and(|r| r.text.trim().is_empty()) {
        last.pop();
    }
    let run = last.last_mut()?;
    run.text = run.text.trim_end().to_string();
    run.width -= run.trail_ws;
    run.natural -= run.trail_ws;
    run.trail_ws = 0.0;

    Some(
        lines
            .into_iter()
            .zip(ys)
            .map(|(mut runs, y)| {
                // A sub- or superscript takes its line's size; PowerPoint
                // shrinks and shifts it itself.
                let base = runs
                    .iter()
                    .filter(|r| r.style.script.is_none())
                    .map(|r| r.style.size)
                    .fold(0.0, f64::max);
                for run in &mut runs {
                    if run.style.script.is_some() && base > 0.0 {
                        run.style.size = base;
                    }
                }
                // PowerPoint and LibreOffice set a line in its first run's
                // font metrics, at its largest size: a line of Arial Bold
                // with "180 bps" in Arial Black (Windows ascent 1.1 em, not
                // 0.905) sits where an all-Arial line does.
                let size = runs.iter().map(|r| r.style.size).fold(0.0, f64::max);
                // An equation's math is set in its own heights: the line is
                // its text's, and at least as tall as its equations.
                let visible = |r: &&Run| !r.text.trim().is_empty();
                let first = runs
                    .iter()
                    .filter(visible)
                    .find(|r| r.omml.is_none())
                    .or_else(|| runs.iter().find(visible))
                    .unwrap_or(&runs[0]);
                let (mut ascent, mut descent) =
                    (first.ascent * size, first.descent * size);
                for math in runs.iter().filter(|r| r.omml.is_some()) {
                    ascent = ascent.max(math.ascent * math.style.size);
                    descent = descent.max(math.descent * math.style.size);
                }
                let left = runs[0].x;
                let last = runs.last().expect("a line has runs");
                let right = last.x + last.width - last.trail_ws;
                let hang = last.hang;
                let natural = runs.iter().map(|r| r.natural).sum::<f64>() - last.trail_ws;
                PLine {
                    y,
                    runs,
                    size,
                    ascent,
                    descent,
                    left,
                    right,
                    hang,
                    natural,
                }
            })
            .collect(),
    )
}

/// Reports what the runs can't carry: space typst left inside a line,
/// letter and word spacing, text raised or lowered off its line, and faces
/// the deck can't name. In a paragraph exported `justified`, `PowerPoint`
/// stretches the spaces itself.
fn check_runs(
    lines: &[PLine],
    snippet: &str,
    slide: usize,
    justified: bool,
    issues: &mut Vec<Issue>,
) {
    let mut faces = BTreeSet::new();
    let mut tracking: f64 = 0.0;
    let mut shifted: Option<(String, f64)> = None;
    let mut spacing: Option<(String, f64)> = None;
    for line in lines {
        for pair in line.runs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let gap = b.x - (a.x + a.width);
            if gap > (0.25 * a.style.size).max(1.0) {
                issues.push(Issue::new(
                    slide,
                    IssueKind::Gap,
                    format!(
                        "{snippet:?}: {gap:.1} pt of space after {:?} that PowerPoint closes up",
                        clip_text(a.text.trim_end())
                    ),
                ));
            }
        }
        for run in &line.runs {
            if run.tracking.abs() > tracking.abs() {
                tracking = run.tracking;
            }
            if !run.exact {
                faces.insert((
                    run.face.clone(),
                    run.style.family.clone(),
                    run.weight,
                    run.style.bold,
                ));
            }
            let visible = !run.text.trim().is_empty();
            // Text typst set off its line's baseline (`text(baseline: ..)`);
            // not a sub- or superscript, which PowerPoint shifts itself, nor
            // an equation's glyphs.
            let shift = line.y - run.y;
            if shifted.is_none()
                && visible
                && run.style.script.is_none()
                && !run.math
                && shift.abs() > 0.3
            {
                shifted = Some((run.text.trim().to_string(), shift));
            }
            // Spaces typst set wider or narrower than the font's
            // (`text(spacing: ..)`), outside justification.
            let inner =
                &run.spaces[..run.spaces.len() - run.trail_spaces.min(run.spaces.len())];
            if !justified
                && spacing.is_none()
                && let Some(delta) = style::median(inner)
                && delta.abs() > 0.05 * run.style.size
            {
                spacing = Some((run.text.trim().to_string(), delta));
            }
        }
    }
    let hyphenated = lines[..lines.len().saturating_sub(1)]
        .iter()
        .filter(|l| l.runs.last().is_some_and(|r| r.text.ends_with('\u{ad}')))
        .count();
    if hyphenated > 0 {
        issues.push(Issue::new(
            slide,
            IssueKind::Hyphenation,
            format!(
                "{snippet:?}: typst hyphenated {hyphenated} line end{}; the text keeps its soft hyphen, which LibreOffice doesn't draw before a line break",
                if hyphenated == 1 { "" } else { "s" }
            ),
        ));
    }
    if tracking.abs() > 0.05 {
        issues.push(Issue::new(
            slide,
            IssueKind::Tracking,
            format!("{snippet:?}: typst spaced the letters {tracking:+.2} pt apart"),
        ));
    }
    if let Some((text, shift)) = shifted {
        issues.push(Issue::new(
            slide,
            IssueKind::Baseline,
            format!(
                "{snippet:?}: typst {} {:?} {:.1} pt off its line's baseline; the deck sets it on the baseline",
                if shift > 0.0 { "raised" } else { "lowered" },
                clip_text(&text),
                shift.abs()
            ),
        ));
    }
    if let Some((text, delta)) = spacing {
        issues.push(Issue::new(
            slide,
            IssueKind::WordSpacing,
            format!(
                "{snippet:?}: typst set the spaces in {:?} {delta:+.1} pt from the font's; PowerPoint uses the font's",
                clip_text(&text)
            ),
        ));
    }
    for (face, family, weight, bold) in faces {
        issues.push(Issue::new(
            slide,
            IssueKind::Face,
            format!(
                "{snippet:?}: typst drew {face} (weight {weight}), which a deck can't name; it says {family} {}",
                if bold { "bold" } else { "regular" }
            ),
        ));
    }
}

/// What typst added to the spaces between a line's words, in pt: their
/// median, leaving out the line's trailing whitespace. Justification
/// stretches or shrinks them all alike; kerning seldom moves a space. `None`
/// for a line without such spaces.
fn space_stretch(line: &PLine) -> Option<f64> {
    let n = line.runs.len();
    let deltas: Vec<f64> = line
        .runs
        .iter()
        .enumerate()
        .flat_map(|(k, r)| {
            let trailing =
                if k + 1 == n { r.trail_spaces.min(r.spaces.len()) } else { 0 };
            r.spaces[..r.spaces.len() - trailing].iter().copied()
        })
        .collect();
    style::median(&deltas)
}

/// How far past its column typst may let a line's last glyph hang (a
/// hyphen, a comma), in pt.
fn overhang(size: f64) -> f64 {
    (0.3 * size).max(1.0)
}

/// The right edge of the column typst justified a paragraph's lines to:
/// where its full lines (all but the last) end, not counting a hyphen or
/// punctuation typst let hang past it. The upper median, as a line typst
/// couldn't stretch (one word) ends short of it. `None` for a single line.
fn justified_right(lines: &[PLine]) -> Option<f64> {
    let full = &lines[..lines.len().saturating_sub(1)];
    let ends: Vec<f64> = full.iter().map(|l| l.right - l.hang).collect();
    style::median(&ends)
}

/// How a paragraph is aligned. Lines that start together are left aligned,
/// or justified when the `par` says so, or when typst `stretched` the spaces
/// of a line and every line but the last ends together (give or take what
/// typst lets a hyphen or punctuation hang past the column, at `size`);
/// lines that share a centre or a right edge, and don't start together, are
/// centred or right aligned. A single line goes by where it sits in its
/// container: at the right edge (and not the left), right; as far from
/// both, centred; else left, which draws it in the same place.
fn alignment(
    extents: &[(f64, f64)],
    container: Option<Rect>,
    justify: Option<bool>,
    stretched: bool,
    size: f64,
) -> ParaAlign {
    const TOLERANCE: f64 = 1.0;
    let agree =
        |values: &[f64]| values.iter().all(|v| (v - values[0]).abs() <= TOLERANCE);
    if extents.len() >= 2 {
        let lefts: Vec<f64> = extents.iter().map(|e| e.0).collect();
        let rights: Vec<f64> = extents.iter().map(|e| e.1).collect();
        let centres: Vec<f64> = extents.iter().map(|e| (e.0 + e.1) / 2.0).collect();
        let n = extents.len();
        let ends = &rights[..n - 1];
        let spread = ends.iter().fold(f64::NEG_INFINITY, |a, &b| a.max(b))
            - ends.iter().fold(f64::INFINITY, |a, &b| a.min(b));
        let full = spread <= overhang(size);
        let geometric = justify.is_none() && full && stretched;
        if agree(&lefts[1..]) && (justify == Some(true) || geometric) {
            return ParaAlign::Justify;
        }
        return if agree(&lefts) {
            ParaAlign::Left
        } else if agree(&centres) {
            ParaAlign::Center
        } else if agree(&rights) {
            ParaAlign::Right
        } else {
            ParaAlign::Left
        };
    }
    let (Some(container), Some(&(left, right))) = (container, extents.first()) else {
        return ParaAlign::Left;
    };
    let (l, r) = (left - container.x, container.right() - right);
    if r <= TOLERANCE && l > TOLERANCE {
        ParaAlign::Right
    } else if (l - r).abs() <= TOLERANCE && l > TOLERANCE {
        ParaAlign::Center
    } else {
        ParaAlign::Left
    }
}

/// Splits the page's loose paragraphs into text boxes: consecutive
/// paragraphs of one frame (box, block), or items of one list, share a box,
/// so that text `PowerPoint` sets longer pushes what follows it down instead
/// of running into it (see [`joins`]).
fn group_boxes(prepared: Vec<Prepared>) -> Vec<Vec<Prepared>> {
    let mut groups: Vec<Vec<Prepared>> = vec![];
    for p in prepared {
        if let Some(last) = groups.last_mut()
            && joins(last, &p)
        {
            last.push(p);
        } else {
            groups.push(vec![p]);
        }
    }
    groups
}

/// Whether a paragraph goes into the text box of the paragraphs before it:
/// both in the same frame (box, block), or items of the same list; aligned
/// alike; below them, no further than a few lines down (the space before it
/// keeps typst's gap); and, for an item of a numbered list, where
/// `PowerPoint` numbers it on from its list's items in the box.
fn joins(group: &[Prepared], p: &Prepared) -> bool {
    let (first, prev) = (&group[0], &group[group.len() - 1]);
    if p.cell || first.cell || p.placeholder != first.placeholder || p.turn != first.turn
    {
        return false;
    }
    // `PowerPoint` sets a display equation's lines in heights of its own.
    if p.display || prev.display {
        return false;
    }
    let same_frame = p.frame.is_some() && p.frame == first.frame;
    let same_list = p.list_root.is_some() && p.list_root == first.list_root;
    if !same_frame && !same_list {
        return false;
    }
    let flush = |a: ParaAlign| matches!(a, ParaAlign::Left | ParaAlign::Justify);
    let aligned = match (first.align, p.align) {
        (a, b) if flush(a) && flush(b) => true,
        (ParaAlign::Center, ParaAlign::Center) => {
            let centre = |l: &PLine| (l.left + l.right) / 2.0;
            (centre(&first.lines[0]) - centre(&p.lines[0])).abs() <= 1.0
        }
        (ParaAlign::Right, ParaAlign::Right) => {
            (first.lines[0].right - p.lines[0].right).abs() <= 1.0
        }
        _ => false,
    };
    if !aligned {
        return false;
    }
    let (above, below) = (&prev.lines[prev.lines.len() - 1], &p.lines[0]);
    let gap = below.y - (above.y + SINGLE * above.size - above.ascent + below.ascent);
    if gap < -0.5 * below.size || gap > 3.0 * below.size.max(above.size) {
        return false;
    }
    // PowerPoint numbers an item on from the last item of its list in the
    // box, unless a paragraph at its level or above came between; another
    // numbered list in the box would number it on from that one.
    if let Some((list, _)) = p.numbered {
        let level = p.level.unwrap_or(0);
        let mut between = false;
        for q in group.iter().rev() {
            match q.numbered {
                Some((other, _)) if other == list => return !between,
                Some(_) => return false,
                None if q.level.unwrap_or(0) <= level => between = true,
                None => {}
            }
        }
    }
    true
}

/// Where `PowerPoint` puts the lines of a text box's paragraphs, from the
/// first baseline: single spacing between lines, and before each paragraph
/// after the first the space that puts its first line where typst put it
/// (none when typst put it higher).
struct Spacing {
    /// The space before each paragraph, in pt.
    before: Vec<f64>,
    /// The last line's baseline.
    last: f64,
    /// The line, counted through the box, that lands furthest from typst's,
    /// and how far.
    worst: Option<(usize, f64)>,
    /// The line spacing, as a multiple of single spacing.
    multiple: f64,
}

fn spacing(group: &[Prepared], multiple: f64) -> Spacing {
    let mut before = vec![0.0; group.len()];
    let first = &group[0].lines[0];
    let (mut baseline, mut prev) = (first.y, first);
    let mut worst: Option<(usize, f64)> = None;
    let mut k = 0;
    for (i, p) in group.iter().enumerate() {
        for (j, line) in p.lines.iter().enumerate() {
            if i == 0 && j == 0 {
                continue;
            }
            k += 1;
            baseline += pitch(prev, line, multiple);
            if j == 0 && line.y - baseline > 0.5 {
                before[i] = line.y - baseline;
                baseline = line.y;
            }
            let drift = baseline - line.y;
            if worst.is_none_or(|(_, w)| drift.abs() > w.abs()) {
                worst = Some((k, drift));
            }
            prev = line;
        }
    }
    Spacing { before, last: baseline, worst, multiple }
}

/// How far below `above`'s baseline `PowerPoint` puts the next line's,
/// `below`'s, at line spacing `multiple` (1.0 is single): the rest of
/// `above`'s single-spaced line below its baseline, then `below`'s ascent,
/// less what a multiple under 1 takes off the top of `below`'s line (or
/// plus what one over 1 adds there).
fn pitch(above: &PLine, below: &PLine, multiple: f64) -> f64 {
    (SINGLE * above.size - above.ascent) + below.ascent - top_cut(below, multiple)
}

/// What line spacing `multiple` takes off the top of `line`'s line in
/// `PowerPoint`, which scales a line's height above its text (negative for
/// a multiple over 1).
fn top_cut(line: &PLine, multiple: f64) -> f64 {
    (1.0 - multiple) * SINGLE * line.size
}

/// The line spacing, as a multiple of `PowerPoint`'s single spacing, that
/// puts a group's lines as far apart as typst did: from the lines within
/// its paragraphs, or, with none, from paragraphs closer than single
/// spacing (a tight list's items). The median of what each pair needs, to
/// the nearest per mille, between 0.5 and 3; `None` when that is single
/// spacing, or there is nothing to measure.
fn line_spacing(group: &[Prepared]) -> Option<f64> {
    // The multiple that puts `below` `gap` under `above`.
    let needed = |above: &PLine, below: &PLine| {
        let single = pitch(above, below, 1.0);
        1.0 - (single - (below.y - above.y)) / (SINGLE * below.size)
    };
    let mut within: Vec<f64> = vec![];
    let mut between: Vec<f64> = vec![];
    for (i, p) in group.iter().enumerate() {
        for pair in p.lines.windows(2) {
            within.push(needed(&pair[0], &pair[1]));
        }
        if i > 0 {
            let above = &group[i - 1].lines[group[i - 1].lines.len() - 1];
            let m = needed(above, &p.lines[0]);
            if m < 1.0 {
                between.push(m);
            }
        }
    }
    let mut multiples = if within.is_empty() { between } else { within };
    multiples.retain(|m| m.is_finite());
    if multiples.is_empty() {
        return None;
    }
    multiples.sort_by(f64::total_cmp);
    let median = multiples[multiples.len() / 2];
    let multiple = (median.clamp(0.5, 3.0) * 1000.0).round() / 1000.0;
    ((multiple - 1.0).abs() >= 0.01).then_some(multiple)
}

/// Where a group's lines are, as typst drew them.
fn lines_rect(group: &[Prepared]) -> Option<Rect> {
    let lines = group.iter().flat_map(|p| &p.lines);
    let (mut left, mut top) = (f64::INFINITY, f64::INFINITY);
    let (mut right, mut bottom) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for line in lines {
        left = left.min(line.left);
        right = right.max(line.right);
        top = top.min(line.y - line.ascent);
        bottom = bottom.max(line.y + line.descent);
    }
    (right > left && bottom > top)
        .then(|| Rect::new(left, top, right - left, bottom - top))
}

/// The text box for a group of paragraphs (see [`group_boxes`]) on a slide
/// of `slide_size`. A left-aligned or justified box widens to the column
/// typst wrapped at, but not into what is `beside` it on the slide (a table,
/// another box's text) to the right of its lines: typst's column can be
/// wider than the space its text has (a grid cell's text gets the page's).
fn text_box(
    group: &[Prepared],
    slide: usize,
    slide_size: Size,
    beside: &[Rect],
    issues: &mut Vec<Issue>,
) -> DeckTextBox {
    let first = &group[0];
    // The text area starts at the leftmost paragraph's left edge: each
    // paragraph keeps its own bullet and text where typst drew them,
    // measured from there (typst right-aligns the numbers).
    let left = group.iter().map(|p| p.left).fold(f64::INFINITY, f64::min);
    let needed = group.iter().map(|p| p.needed + p.left - left).fold(0.0, f64::max);
    // PowerPoint's widths differ from typst's by a little (it rounds every
    // advance to 1/576 in, kerns only from 12 pt, has no tracking here), so
    // the box leaves room for that and never sets a typst line on two.
    let slack = |needed: f64| 4.0 + 0.03 * needed;
    let line_right = group
        .iter()
        .flat_map(|p| p.lines.iter().map(|l| l.right))
        .fold(f64::NEG_INFINITY, f64::max);
    let (text_left, text_width, least) = match first.align {
        ParaAlign::Left | ParaAlign::Justify => {
            let (mut width, mut least): (f64, f64) = (0.0, 0.0);
            for p in group {
                let needed = p.needed + p.left - left;
                if p.align == ParaAlign::Justify {
                    // PowerPoint stretches the lines to the box's right
                    // edge, so the box ends at the column typst justified
                    // them to (not at the frame around them, which can be
                    // wider: a block's inset), unless a line needs more room
                    // in PowerPoint than typst gave it (typst tightened its
                    // spaces, or a bullet hangs its lines further right):
                    // then the lines end further right, rather than wrap
                    // again.
                    let own_right =
                        p.lines.iter().map(|l| l.right).fold(f64::NEG_INFINITY, f64::max);
                    let right =
                        p.column.or(p.container.map(Rect::right)).unwrap_or(own_right);
                    let room = right - left;
                    let at_least = needed * 1.01 + 1.0;
                    let own = room.max(at_least);
                    if own > room + 1.0 {
                        issues.push(Issue::new(
                            slide,
                            IssueKind::Justify,
                            format!(
                                "{:?}: a justified line needs {:.1} pt more than typst's column in PowerPoint, so the justified lines end that much further right",
                                p.snippet,
                                own - room
                            ),
                        ));
                    }
                    width = width.max(own);
                    least = least.max(at_least);
                } else {
                    // To the column typst wrapped at.
                    let room = if p.cell { 0.0 } else { p.room_right - left };
                    width = width.max(room.max(needed + slack(needed)));
                    least = least.max(needed + slack(needed));
                }
            }
            (left, width, least)
        }
        ParaAlign::Right => {
            // At typst's right edge; as wide as the container when it ends
            // there too.
            let width = first
                .container
                .filter(|c| (c.right() - line_right).abs() <= 1.0)
                .map_or(0.0, |c| c.w)
                .max(needed + slack(needed));
            (line_right - width, width, needed + slack(needed))
        }
        ParaAlign::Center => {
            // On typst's centre line; as wide as the container when it is
            // centred there too.
            let lines: Vec<&PLine> = group.iter().flat_map(|p| &p.lines).collect();
            let center = lines.iter().map(|l| (l.left + l.right) / 2.0).sum::<f64>()
                / lines.len() as f64;
            // The box is centred there, so it reaches as far each side as
            // the lines do on the farther one (typst's centres agree to
            // within a point).
            let needed = 2.0 * (center - left).max(left + needed - center);
            let width = first
                .container
                .filter(|c| (c.x + c.w / 2.0 - center).abs() <= 1.0)
                .map_or(0.0, |c| c.w)
                .max(needed + slack(needed));
            (center - width / 2.0, width, needed + slack(needed))
        }
    };
    let (text_left, mut text_width) =
        on_slide(text_left, text_width, least, first.align, slide_size.w_pt);
    if matches!(first.align, ParaAlign::Left | ParaAlign::Justify)
        && let Some(own) = lines_rect(group)
    {
        let room = beside
            .iter()
            .filter(|r| {
                r.x >= line_right - 0.5
                    && r.y < own.bottom() - 1.0
                    && r.bottom() > own.y + 1.0
            })
            .map(|r| r.x - INSET_X - text_left)
            .fold(f64::INFINITY, f64::min);
        if room.is_finite() {
            text_width = text_width.min(room).max(least);
        }
    }

    // Vertically, the first baseline goes where typst put it: PowerPoint
    // puts it the line's ascent (the fonts' Windows ascent) below the text
    // area's top, less what the line spacing takes off the line's top.
    // Later lines follow typst's line pitch (the line spacing), and each
    // paragraph's first line where typst put it.
    let multiple = line_spacing(group);
    let m = multiple.unwrap_or(1.0);
    let first_line = &first.lines[0];
    let above_baseline = first_line.ascent - top_cut(first_line, m);
    let top = first_line.y - above_baseline - INSET_Y;
    let spacing = spacing(group, m);
    let lines: Vec<&PLine> = group.iter().flat_map(|p| &p.lines).collect();
    let last = lines[lines.len() - 1];
    let height = (spacing.last - first_line.y) + above_baseline + last.descent;
    report_spacing(&spacing, &lines, &first.snippet, slide, issues);

    let mut paragraphs: Vec<Paragraph> = group
        .iter()
        .zip(&spacing.before)
        .map(|(p, &before)| {
            let mut para = paragraph(p, p.left - left);
            para.props.space_before_pt = (before > 0.0).then_some(round2(before));
            para.props.line_spacing = multiple;
            para
        })
        .collect();
    number_from(&mut paragraphs, group);
    // What is below the last line, across the box: its bottom inset stops
    // at it.
    let (frame_left, frame_right) =
        (text_left - INSET_X, text_left + text_width + INSET_X);
    let floor = beside
        .iter()
        .filter(|r| r.y > spacing.last && r.x < frame_right && r.right() > frame_left)
        .map(|r| r.y)
        .fold(slide_size.h_pt, f64::min);
    let (frame, insets) = inside_slide(
        crate::model::Rect::from_origin_size(
            Point { x_pt: frame_left, y_pt: top },
            Size {
                w_pt: text_width + 2.0 * INSET_X,
                h_pt: height + 2.0 * INSET_Y,
            },
        ),
        Size { w_pt: slide_size.w_pt, h_pt: floor },
    );
    let mut text_box =
        DeckTextBox::new(frame, vec![], paragraphs, Some(true), None, false, false);
    text_box.insets = insets;
    text_box
}

/// The text box for paragraphs typst turned: laid out upright where the
/// walk put them, then turned into place about the box's centre. Its
/// lines stay as typst set them, past the slide's edges too: what a box
/// beside it upright would be in its way is not, turned. Its frame hugs
/// its lines, with no insets: turned, an inset reaches sideways past
/// where typst set the text, over what typst set beside it (a table
/// beside a label turned up its side).
fn turned_text_box(
    group: &[Prepared],
    turn: Turn,
    slide: usize,
    issues: &mut Vec<Issue>,
) -> DeckTextBox {
    const ANYWHERE: Size = Size { w_pt: 1e6, h_pt: 1e6 };
    let mut text_box = text_box(group, slide, ANYWHERE, &[], issues);
    let insets = text_box.insets.unwrap_or(crate::model::CellMargins {
        left_pt: INSET_X,
        top_pt: INSET_Y,
        right_pt: INSET_X,
        bottom_pt: INSET_Y,
    });
    let frame = text_box.bounds;
    text_box.bounds = crate::model::Rect::from_origin_size(
        Point {
            x_pt: frame.origin.x_pt + insets.left_pt,
            y_pt: frame.origin.y_pt + insets.top_pt,
        },
        Size {
            w_pt: frame.size.w_pt - insets.left_pt - insets.right_pt,
            h_pt: frame.size.h_pt - insets.top_pt - insets.bottom_pt,
        },
    );
    text_box.insets = Some(crate::model::CellMargins::default());
    let bounds = text_box.bounds;
    let placed = turn.place(Rect::new(
        bounds.origin.x_pt,
        bounds.origin.y_pt,
        bounds.size.w_pt,
        bounds.size.h_pt,
    ));
    text_box.bounds = model_rect(placed);
    text_box.rotation_deg = turn.degrees();
    text_box
}

/// A text box frame, with the default insets, kept on a slide
/// `slide_size` big (its height: down to what is below the box, if that is
/// higher): where the frame reaches past an edge only by that side's inset
/// (text typst set at the page's edge, or right above a table), the frame
/// stops at the edge and the inset shrinks by as much, so the text stays
/// where typst put it. `None` when no side changes.
fn inside_slide(
    frame: crate::model::Rect,
    slide_size: Size,
) -> (crate::model::Rect, Option<crate::model::CellMargins>) {
    let (x, y) = (frame.origin.x_pt, frame.origin.y_pt);
    let (right, bottom) = (x + frame.size.w_pt, y + frame.size.h_pt);
    // How far each side reaches past the slide, at most its inset.
    let cut = |past: f64, inset: f64| past.clamp(0.0, inset);
    let left = cut(-x, INSET_X);
    let top = cut(-y, INSET_Y);
    let right_cut = cut(right - slide_size.w_pt, INSET_X);
    let bottom_cut = cut(bottom - slide_size.h_pt, INSET_Y);
    if left + top + right_cut + bottom_cut <= 0.0 {
        return (frame, None);
    }
    let frame = crate::model::Rect::from_origin_size(
        Point { x_pt: x + left, y_pt: y + top },
        Size {
            w_pt: frame.size.w_pt - left - right_cut,
            h_pt: frame.size.h_pt - top - bottom_cut,
        },
    );
    let insets = crate::model::CellMargins {
        left_pt: INSET_X - left,
        top_pt: INSET_Y - top,
        right_pt: INSET_X - right_cut,
        bottom_pt: INSET_Y - bottom_cut,
    };
    (frame, Some(insets))
}

/// Reports the line that lands furthest from typst's, when that is more
/// than a point.
fn report_spacing(
    spacing: &Spacing,
    lines: &[&PLine],
    snippet: &str,
    slide: usize,
    issues: &mut Vec<Issue>,
) {
    if let Some((k, drift)) = spacing.worst
        && drift.abs() > 1.0
    {
        let typst_pitch = (lines[k].y - lines[0].y) / k as f64;
        issues.push(Issue::new(
            slide,
            IssueKind::LineSpacing,
            format!(
                "{snippet:?}: line {} lands {drift:+.1} pt from typst's (typst's line pitch {typst_pitch:.1} pt, PowerPoint's {:.1} pt)",
                k + 1,
                spacing.multiple * SINGLE * lines[k].size
            ),
        ));
    }
}

/// The face most of `paras`' text is drawn in, by characters, as a run
/// names it (`None` for typst's default faces).
fn base_face(paras: &[&Prepared]) -> Option<String> {
    let mut counts: Vec<(Option<String>, usize)> = vec![];
    for run in paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.runs) {
        let face = text_run(run).style.font;
        let chars = run.text.chars().filter(|c| !c.is_whitespace()).count();
        match counts.iter_mut().find(|(f, _)| *f == face) {
            Some((_, n)) => *n += chars,
            None => counts.push((face, chars)),
        }
    }
    counts.into_iter().max_by_key(|(_, n)| *n)?.0
}

/// Starts the auto-numbering of a text body's numbered paragraphs at the
/// numbers typst gave them. `PowerPoint` numbers a run of items 1, 2, 3,
/// ...; where typst's numbers don't follow on from the item before in the
/// same list (an enum that starts at 3, or numbers it skips), the item
/// starts a run at its own number (`startAt`), and the items that follow on
/// from it carry the same start.
fn number_from<'a>(
    paragraphs: &mut [Paragraph],
    prepared: impl IntoIterator<Item = &'a Prepared>,
) {
    // Each list's last number and the start of its run.
    let mut lists: Vec<(Location, u32, u32)> = vec![];
    for (para, p) in paragraphs.iter_mut().zip(prepared) {
        let Some((list, n)) = p.numbered else { continue };
        let start = match lists.iter_mut().find(|(l, ..)| *l == list) {
            Some((_, last, start)) => {
                if n != *last + 1 {
                    *start = n;
                }
                *last = n;
                *start
            }
            None => {
                lists.push((list, n, n));
                n
            }
        };
        if let Some(bullet) = &mut para.props.bullet
            && bullet.kind == BulletKind::Decimal
        {
            bullet.start_at = (start != 1).then_some(start);
        }
    }
}

/// The text box for a direct text box's paragraphs: where its label puts
/// it, with its switches; `PowerPoint` wraps the text. With `template` (the
/// deck's template has a list style) and the box's `autostyle`, its lists
/// take the template's bullets, indents and spacing, as its placeholders'
/// do; otherwise they keep typst's.
fn direct_text_box(
    group: &[Prepared],
    spec: &DirectBox,
    template: bool,
    slide: usize,
    issues: &mut Vec<Issue>,
) -> DeckTextBox {
    let list_style = template && spec.autostyle;
    let left = spec.rect.x + INSET_X;
    let spacing = spacing(group, 1.0);
    if !spec.autofit {
        let lines: Vec<&PLine> = group.iter().flat_map(|p| &p.lines).collect();
        report_spacing(&spacing, &lines, &group[0].snippet, slide, issues);
    }
    let mut paragraphs = group
        .iter()
        .zip(&spacing.before)
        .map(|(p, &before)| {
            let mut para = paragraph(p, (p.left - left).max(0.0));
            let props = &mut para.props;
            if list_style {
                match &mut props.bullet {
                    Some(bullet) => {
                        // The template's bullet at the item's level, and its
                        // indents.
                        if bullet.kind == BulletKind::Unordered {
                            bullet.char_override = None;
                            bullet.font = None;
                        }
                        props.indent_pt = None;
                        props.first_line_indent_pt = None;
                    }
                    // Text without a bullet keeps typst's indents.
                    None => props.level = None,
                }
            } else {
                props.space_before_pt = (before > 0.0).then_some(round2(before));
            }
            para
        })
        .collect::<Vec<_>>();
    number_from(&mut paragraphs, group);
    DeckTextBox::new(
        model_rect(spec.rect),
        vec![],
        paragraphs,
        Some(true),
        Some(spec.v_align),
        list_style,
        spec.autofit,
    )
}

/// A text box `PowerPoint` wraps would otherwise draw a hyphen where typst
/// hyphenated, and break a line where typst wrapped it: a paragraph's runs,
/// with a line break (`a:br`) only where typst broke a line by force.
fn flowing_runs(p: &Prepared, mut convert: impl FnMut(&Run) -> TextRun) -> Vec<TextRun> {
    let mut runs = vec![];
    let n = p.lines.len();
    for (k, line) in p.lines.iter().enumerate() {
        if k > 0 && ends_by_force(&p.lines[k - 1]) {
            // A line break in the style of the run before it; the writer
            // writes a bare `a:br` whatever its style.
            let style =
                runs.last().map(|r: &TextRun| r.style.clone()).unwrap_or_default();
            runs.push(TextRun {
                text: String::new(),
                style,
                hyperlink: None,
                is_line_break: true,
                math: None,
            });
        }
        let last = line.runs.len().saturating_sub(1);
        for (i, run) in line.runs.iter().enumerate() {
            let mut out = convert(run);
            // No hyphen where typst hyphenated.
            if k + 1 < n && i == last {
                out.text = out.text.trim_end_matches('\u{ad}').to_string();
            }
            runs.push(out);
        }
    }
    runs
}

/// A text area moved or narrowed to stay on a slide `slide_w` wide, as far
/// as the `least` width its lines need lets it: a left-aligned or justified
/// one ends at the slide's right edge, a right-aligned one starts at its
/// left edge, a centred one stays on its centre line.
fn on_slide(
    left: f64,
    width: f64,
    least: f64,
    align: ParaAlign,
    slide_w: f64,
) -> (f64, f64) {
    let (first, last) = (INSET_X, slide_w - INSET_X);
    match align {
        ParaAlign::Left | ParaAlign::Justify => (left, width.min(last - left).max(least)),
        ParaAlign::Right => {
            let right = left + width;
            let width = width.min(right - first).max(least);
            (right - width, width)
        }
        ParaAlign::Center => {
            let center = left + width / 2.0;
            let width = width.min(2.0 * (center - first).min(last - center)).max(least);
            (center - width / 2.0, width)
        }
    }
}

/// The deck model's paragraph: typst's lines as runs `PowerPoint` wraps
/// (see [`flowing_runs`]). `shift` moves its indents right, for a paragraph
/// whose text box starts left of its own left edge.
fn paragraph(p: &Prepared, shift: f64) -> Paragraph {
    let runs = flowing_runs(p, text_run);
    let mar_l = p.mar_l + shift;
    Paragraph {
        props: ParaProps {
            align: Some(p.align),
            indent_pt: (mar_l != 0.0).then_some(mar_l),
            first_line_indent_pt: (p.indent != 0.0).then_some(p.indent),
            bullet: p.bullet.clone(),
            level: p.level,
            space_before_pt: None,
            line_spacing: None,
        },
        runs,
    }
}

/// A link's target as the package can hold it: XML 1.0 has no place for
/// control characters, which a URL may carry, so they are percent-encoded.
fn link_target(url: &str) -> String {
    let mut target = String::with_capacity(url.len());
    for c in url.chars() {
        if c.is_ascii_control() {
            target.push_str(&format!("%{:02X}", u32::from(c)));
        } else {
            target.push(c);
        }
    }
    target
}

/// Points each link to a page, which names the page's number while the
/// pages are read, at the page's first slide (`first_slides`, by page): a
/// page may continue on more slides than one. A link to a page without a
/// slide (one the document doesn't have, or one not exported) is left off,
/// and so is one to the slide the link is on: a jump there goes nowhere,
/// and the text looks the same without it.
fn link_slides(slides: &mut [DeckSlide], first_slides: &[Option<usize>]) {
    for (index, slide) in slides.iter_mut().enumerate() {
        let relink_to = |link: &mut Option<Hyperlink>| {
            if let Some(Hyperlink::Slide { slide: target }) = link {
                match target.checked_sub(1).and_then(|page| first_slides.get(page)) {
                    Some(&Some(first)) if first != index + 1 => *target = first,
                    _ => *link = None,
                }
            }
        };
        let mut relink = |run: &mut TextRun| relink_to(&mut run.hyperlink);
        for fill in &mut slide.fills {
            match &mut fill.content {
                Some(PlaceholderContent::Text(paragraphs)) => {
                    paragraph_runs(paragraphs, &mut relink);
                }
                Some(PlaceholderContent::Table { grid, .. }) => {
                    for cell in grid.iter_mut().flatten() {
                        paragraph_runs(&mut cell.paragraphs, &mut relink);
                    }
                }
                Some(
                    PlaceholderContent::Picture { .. }
                    | PlaceholderContent::FieldElement { .. },
                )
                | None => {}
            }
        }
        for item in &mut slide.items {
            item_runs(item, &mut relink);
        }
        relink_shapes(&mut slide.items, &mut |link| relink_to(link));
    }
}

/// Calls `f` on the click action of each shape in `items`, and leaves off
/// each see-through link area (see [`link_area`]) whose link `f` left off:
/// with nowhere to go, it would only take the clicks meant for what it
/// covers while the slide is edited. A group left empty goes too.
fn relink_shapes(items: &mut Vec<DeckItem>, f: &mut impl FnMut(&mut Option<Hyperlink>)) {
    items.retain_mut(|item| match item {
        DeckItem::Shape { link, .. } => {
            let linked = link.is_some();
            f(link);
            let dropped = linked && link.is_none();
            !(dropped && is_link_area(item))
        }
        DeckItem::Group { items } => {
            let had_items = !items.is_empty();
            relink_shapes(items, f);
            !had_items || !items.is_empty()
        }
        _ => true,
    });
}

/// Whether `item` looks like a [`link_area`]: a rectangle with no outline,
/// a clear fill and no text.
fn is_link_area(item: &DeckItem) -> bool {
    matches!(
        item,
        DeckItem::Shape {
            kind: ShapeKind::Rect,
            stroke: None,
            fill: Some(Fill { alpha: Some(0), .. }),
            paragraphs,
            ..
        } if paragraphs.is_empty()
    )
}

/// Calls `f` on each text run in `item`.
fn item_runs(item: &mut DeckItem, f: &mut impl FnMut(&mut TextRun)) {
    match item {
        DeckItem::TextBox(text_box) => paragraph_runs(&mut text_box.paragraphs, f),
        DeckItem::Shape { paragraphs, .. } => paragraph_runs(paragraphs, f),
        DeckItem::Table { grid, .. } => {
            for cell in grid.iter_mut().flatten() {
                paragraph_runs(&mut cell.paragraphs, f);
            }
        }
        DeckItem::Group { items } => {
            for child in items {
                item_runs(child, f);
            }
        }
        DeckItem::Picture { .. } | DeckItem::Chart { .. } => {}
    }
}

/// Calls `f` on each text run in `paragraphs`.
fn paragraph_runs(paragraphs: &mut [Paragraph], f: &mut impl FnMut(&mut TextRun)) {
    paragraphs.iter_mut().flat_map(|p| &mut p.runs).for_each(f);
}

fn text_run(run: &Run) -> TextRun {
    let style = &run.style;
    TextRun {
        text: run.text.clone(),
        style: TextStyle {
            font: (!style::is_default_face(&style.family)).then(|| style.family.clone()),
            size_pt: Some((style.size * 100.0).round() / 100.0),
            bold: Some(style.bold),
            italic: Some(style.italic),
            underline: style.underline,
            strikethrough: style.strike,
            color: style.color,
            alpha: (style.alpha < 255).then_some(style.alpha),
            baseline: style.script.map(|s| match s {
                Script::Sub => BaselineShift::Subscript,
                Script::Super => BaselineShift::Superscript,
            }),
            spacing_pt: letter_spacing(run.tracking),
        },
        hyperlink: style.link.as_ref().map(hyperlink),
        is_line_break: false,
        math: run.omml.clone(),
    }
}

/// Where a link goes, as the deck holds it.
fn hyperlink(link: &Link) -> Hyperlink {
    match link {
        Link::Url(url) => Hyperlink::Url(link_target(url)),
        // The page's number, until every page has its slides (see
        // `link_slides`).
        Link::Page(page) => Hyperlink::Slide { slide: *page },
    }
}

/// A see-through rectangle over what typst links at `rect` that goes
/// where the link goes (see [`crate::walk::PageRead::links`]): a click
/// on it in a slide show follows the link. Its fill is there but clear,
/// as `PowerPoint` takes a click only on a shape's fill or outline.
fn link_area(rect: Rect, link: &Link) -> DeckItem {
    DeckItem::Shape {
        bounds: model_rect(rect),
        kind: ShapeKind::Rect,
        stroke: None,
        fill: Some(Fill {
            color: Some(crate::model::Rgb { r: 0xFF, g: 0xFF, b: 0xFF }),
            alpha: Some(0),
        }),
        corner_radius_pt: None,
        reversed: false,
        paragraphs: vec![],
        text_style: None,
        rotation_deg: 0.0,
        link: Some(hyperlink(link)),
    }
}

/// The letter spacing typst added, to the hundredth of a point
/// `PowerPoint` keeps; none when that rounds to nothing.
fn letter_spacing(tracking: f64) -> Option<f64> {
    let spacing = (tracking * 100.0).round() / 100.0;
    (spacing != 0.0).then_some(spacing)
}

fn hex(color: Option<crate::model::Rgb>) -> String {
    color.map_or("the default colour".into(), |c| {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Rgb;
    use crate::style::RunStyle;
    use crate::walk::{Line, ListRef};

    const INK: Rgb = Rgb { r: 0x26, g: 0x26, b: 0x26 };
    const SLIDE: Size = Size { w_pt: 792.0, h_pt: 612.0 };

    #[test]
    fn links_to_pages_go_to_their_first_slides() {
        // Page 2 continued on slides 2 and 3: a link on slide 2 to page 3
        // goes to slide 4, one to page 1 stays on slide 1, and one to a
        // page without a slide is left off, as is one to page 2, which
        // starts on the slide the link is on.
        let linked = |page: usize| TextRun {
            text: format!("page {page}"),
            hyperlink: Some(Hyperlink::Slide { slide: page }),
            ..TextRun::default()
        };
        let url = TextRun {
            hyperlink: Some(Hyperlink::Url("https://example.com".into())),
            ..TextRun::default()
        };
        let paragraph = Paragraph {
            props: ParaProps::default(),
            runs: vec![linked(3), linked(1), linked(7), linked(2), url.clone()],
        };
        let mut slides = vec![
            DeckSlide::default(),
            DeckSlide {
                fills: vec![PlannedPlaceholderFill {
                    placeholder: "body".into(),
                    node_ids: vec![],
                    content: Some(PlaceholderContent::Text(vec![paragraph.clone()])),
                    autostyle: true,
                    autofit: true,
                    paginate: true,
                    rows_per_slide: None,
                }],
                items: vec![DeckItem::Group {
                    items: vec![DeckItem::TextBox(DeckTextBox::new(
                        crate::model::Rect::from_origin_size(
                            Point { x_pt: 0.0, y_pt: 0.0 },
                            Size { w_pt: 10.0, h_pt: 10.0 },
                        ),
                        vec![],
                        vec![paragraph],
                        None,
                        None,
                        false,
                        false,
                    ))],
                }],
                ..DeckSlide::default()
            },
        ];
        link_slides(&mut slides, &[Some(1), Some(2), Some(4)]);
        let expected = [
            Some(Hyperlink::Slide { slide: 4 }),
            Some(Hyperlink::Slide { slide: 1 }),
            None,
            None,
            url.hyperlink,
        ];
        let Some(PlaceholderContent::Text(filled)) = &slides[1].fills[0].content else {
            panic!("a text fill");
        };
        let DeckItem::Group { items } = &slides[1].items[0] else { panic!("a group") };
        let DeckItem::TextBox(text_box) = &items[0] else { panic!("a text box") };
        for paragraphs in [filled, &text_box.paragraphs] {
            let links: Vec<_> =
                paragraphs[0].runs.iter().map(|r| r.hyperlink.clone()).collect();
            assert_eq!(links, expected);
        }
    }

    #[test]
    fn shapes_that_link_to_pages_go_to_their_first_slides() {
        // As a run's link: to page 3, on slide 4; to page 2, which starts
        // on the slide the shape is on, left off.
        let shape = |page: usize| DeckItem::Shape {
            bounds: crate::model::Rect::from_origin_size(
                Point { x_pt: 0.0, y_pt: 0.0 },
                Size { w_pt: 10.0, h_pt: 10.0 },
            ),
            kind: ShapeKind::Rect,
            stroke: None,
            fill: None,
            corner_radius_pt: None,
            reversed: false,
            paragraphs: vec![],
            text_style: None,
            rotation_deg: 0.0,
            link: Some(Hyperlink::Slide { slide: page }),
        };
        let mut slides = vec![
            DeckSlide::default(),
            DeckSlide {
                items: vec![shape(3), DeckItem::Group { items: vec![shape(2)] }],
                ..DeckSlide::default()
            },
        ];
        link_slides(&mut slides, &[Some(1), Some(2), Some(4)]);
        let link = |item: &DeckItem| match item {
            DeckItem::Shape { link, .. } => link.clone(),
            DeckItem::Group { items } => match &items[0] {
                DeckItem::Shape { link, .. } => link.clone(),
                _ => panic!("a shape"),
            },
            _ => panic!("a shape"),
        };
        assert_eq!(link(&slides[1].items[0]), Some(Hyperlink::Slide { slide: 4 }));
        assert_eq!(link(&slides[1].items[1]), None);

        // A clear link area whose link is left off goes, and a group it
        // leaves empty with it; one that still links stays.
        let rect = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let mut slides = vec![
            DeckSlide::default(),
            DeckSlide {
                items: vec![
                    link_area(rect, &Link::Page(3)),
                    link_area(rect, &Link::Page(2)),
                    DeckItem::Group { items: vec![link_area(rect, &Link::Page(2))] },
                    DeckItem::Group {
                        items: vec![shape(2), link_area(rect, &Link::Page(9))],
                    },
                ],
                ..DeckSlide::default()
            },
        ];
        link_slides(&mut slides, &[Some(1), Some(2), Some(4)]);
        let items = &slides[1].items;
        assert_eq!(items.len(), 2, "{items:?}");
        assert_eq!(link(&items[0]), Some(Hyperlink::Slide { slide: 4 }));
        // Only areas go: a shape with no fill keeps its place.
        let DeckItem::Group { items: group } = &items[1] else { panic!("{items:?}") };
        assert_eq!(group.len(), 1, "{group:?}");
        assert_eq!(link(&group[0]), None);

        // Pages 1 and 3 exported, page 2 not: a link to page 3 goes to its
        // slide, the second; one to page 2 is left off, its area with it.
        let mut slides = vec![
            DeckSlide {
                items: vec![
                    shape(3),
                    shape(2),
                    link_area(rect, &Link::Page(2)),
                    link_area(rect, &Link::Page(3)),
                ],
                ..DeckSlide::default()
            },
            DeckSlide::default(),
        ];
        link_slides(&mut slides, &[Some(1), None, Some(2)]);
        let items = &slides[0].items;
        assert_eq!(items.len(), 3, "{items:?}");
        assert_eq!(link(&items[0]), Some(Hyperlink::Slide { slide: 2 }));
        assert_eq!(link(&items[1]), None);
        assert_eq!(link(&items[2]), Some(Hyperlink::Slide { slide: 2 }));
    }

    fn style(size: f64, bold: bool) -> RunStyle {
        RunStyle {
            family: "Arial".into(),
            size,
            bold,
            italic: false,
            color: Some(INK),
            alpha: 255,
            underline: false,
            strike: false,
            script: None,
            link: None,
        }
    }

    fn run(text: &str, x: f64, width: f64, style: RunStyle) -> Run {
        let lead = if text.starts_with(' ') { 4.72 } else { 0.0 };
        let trail = if text.ends_with(' ') && text.trim() != "" { 4.72 } else { 0.0 };
        let spaces = text.chars().filter(|c| *c == ' ').count();
        Run {
            text: text.into(),
            x,
            y: 0.0,
            width,
            natural: width,
            lead_ws: lead,
            trail_ws: trail,
            spaces: vec![0.0; spaces],
            trail_spaces: text.len() - text.trim_end().len(),
            space: 0.278 * style.size,
            hang: 0.0,
            weight: if style.bold { 700 } else { 400 },
            ascent: 0.905,
            descent: 0.212,
            tracking: 0.0,
            scale: 1.0,
            face: style.family.clone(),
            exact: true,
            math: false,
            style,
            omml: None,
            picture: None,
        }
    }

    /// A line of runs on one baseline.
    fn line(y: f64, runs: Vec<Run>) -> Line {
        Line {
            y,
            runs: runs.into_iter().map(|r| Run { y, ..r }).collect(),
        }
    }

    /// A level-1 bullet drawn as a glyph: ■ in Arial right-aligned in a 19.8 pt
    /// slot, a space, then two lines of bold text, the second wrapped back
    /// under the slot.
    fn bullet_para() -> Para {
        Para {
            order: 7,
            depth: 1,
            list: None,
            lines: vec![
                line(
                    126.31,
                    vec![
                        run(" ", 62.75, 4.72, style(17.0, true)),
                        run(
                            "Sales grew in every region ",
                            67.47,
                            300.0,
                            style(17.0, true),
                        ),
                    ],
                ),
                line(
                    149.53,
                    vec![run("over the last year", 42.95, 200.0, style(17.0, true))],
                ),
            ],
            marker: Some(Marker {
                text: "■".into(),
                x: 54.97,
                width: 7.78,
                style: RunStyle {
                    family: "Arial".into(),
                    bold: false,
                    ..style(17.0, false)
                },
                y: 126.31,
                label: false,
            }),
            container: Some(Rect::new(42.95, 113.2, 675.53, 78.16)),
            room_right: 748.78,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: Some(false),
            placeholder: Some("content_1".into()),
        }
    }

    /// An item of a letter enum as typst draws it: the label right-aligned
    /// in its slot, the text at 65.77.
    fn enum_item(label: &str, label_x: f64, label_w: f64, y: f64, text: &str) -> Para {
        Para {
            order: 1,
            depth: 1,
            list: Some(ListRef {
                location: typst::introspection::Location::new(7),
                numbering: Some(Ok("alphaLcPeriod")),
            }),
            list_root: Some(typst::introspection::Location::new(7)),
            lines: vec![line(y, vec![run(text, 65.77, 60.0, style(16.0, false))])],
            marker: Some(Marker {
                text: label.into(),
                x: label_x,
                width: label_w,
                style: style(16.0, false),
                y,
                label: true,
            }),
            container: None,
            room_right: 920.0,
            cell: false,
            table_cell: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: None,
            placeholder: None,
        }
    }

    #[test]
    fn bullets_become_real_bullets_where_typst_drew_them() {
        let mut issues = vec![];
        let prepared = prepare(&bullet_para(), 1, &mut issues);
        assert_eq!(prepared.len(), 1);
        let p = &prepared[0];
        let bullet = p.bullet.as_ref().expect("a bullet");
        assert_eq!(bullet.kind, BulletKind::Unordered);
        assert_eq!(bullet.char_override, Some('■'));
        assert_eq!(bullet.font.as_deref(), Some("Arial"));
        assert_eq!(p.level, Some(0));
        // The bullet at the text area's left edge, the text where typst
        // drew it.
        assert!((p.left - 54.97).abs() < 1e-9);
        assert!((p.mar_l - 12.5).abs() < 1e-9);
        assert!((p.indent + 12.5).abs() < 1e-9);
        // The leading space after the marker is gone.
        assert_eq!(p.lines[0].runs.len(), 1);
        assert_eq!(p.lines[0].runs[0].text, "Sales grew in every region ");
        // typst wrapped the second line under the marker: reported.
        assert!(issues.iter().any(|i| i.kind == IssueKind::HangingIndent));
        // The line after the bullet needs 12.5 pt more than typst gave it.
        assert!((p.needed - (12.5 + 300.0 - 4.72)).abs() < 1e-6);
    }

    #[test]
    fn powerpoint_wraps_the_lines_and_breaks_where_typst_forced_it() {
        let mut issues = vec![];
        let prepared = prepare(&bullet_para(), 1, &mut issues);
        let para = paragraph(&prepared[0], 0.0);
        let shape: Vec<(&str, bool)> =
            para.runs.iter().map(|r| (r.text.as_str(), r.is_line_break)).collect();
        assert_eq!(
            shape,
            vec![("Sales grew in every region ", false), ("over the last year", false)]
        );
        assert_eq!(para.props.indent_pt, Some(12.5));
        assert_eq!(para.props.first_line_indent_pt, Some(-12.5));
        assert_eq!(para.props.level, Some(0));
        let first = &para.runs[0].style;
        assert_eq!(first.bold, Some(true));
        assert_eq!(first.font.as_deref(), Some("Arial"));
        assert_eq!(first.size_pt, Some(17.0));
        assert_eq!(first.color, Some(INK));

        // A line typst broke by force (no space at its end) keeps the break,
        // in the style of the run before it; a hyphen typst added goes.
        let mut para = bullet_para();
        para.lines[0].runs[1].text = "Sales grew in every re\u{ad}".into();
        para.lines[0].runs[1].trail_ws = 0.0;
        let split = paragraph(&prepare(&para, 1, &mut issues)[0], 0.0);
        let texts: Vec<&str> = split.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, vec!["Sales grew in every re", "over the last year"]);
        para.lines[0].runs[1].text = "Sales grew in every region".into();
        let forced = paragraph(&prepare(&para, 1, &mut issues)[0], 0.0);
        assert!(forced.runs[1].is_line_break);
        assert_eq!(&forced.runs[1].style, &forced.runs[0].style);
    }

    #[test]
    fn typsts_default_faces_are_not_named() {
        let mut para = bullet_para();
        for line in &mut para.lines {
            for run in &mut line.runs {
                run.style.family = "Libertinus Serif".into();
            }
        }
        if let Some(marker) = para.marker.as_mut() {
            marker.style.family = "Libertinus Serif".into();
        }
        let mut issues = vec![];
        let prepared = prepare(&para, 1, &mut issues);
        assert_eq!(prepared[0].bullet.as_ref().unwrap().font, None);
        let para = paragraph(&prepared[0], 0.0);
        assert!(para.runs.iter().all(|r| r.style.font.is_none()));
    }

    #[test]
    fn the_box_keeps_the_first_baseline_and_room_for_every_line() {
        let mut issues = vec![];
        let prepared = prepare(&bullet_para(), 1, &mut issues);
        let tb = text_box(&prepared, 1, SLIDE, &[], &mut issues);
        // typst's pitch is 23.2 pt, PowerPoint's single 20.4 pt: the box's
        // line spacing is typst's.
        let m = tb.paragraphs[0].props.line_spacing.expect("line spacing");
        assert!((m - 23.2 / 20.4).abs() < 0.001, "{m}");
        assert!(tb.paragraphs.iter().all(|p| p.props.line_spacing == Some(m)));
        // Text area left at the bullet; top so that the first baseline lands
        // at typst's: top + inset + ascent + what the spacing adds above the
        // line = 126.31.
        assert!((tb.bounds.origin.x_pt - (54.97 - INSET_X)).abs() < 1e-9);
        let baseline =
            tb.bounds.origin.y_pt + INSET_Y + 0.905 * 17.0 + (m - 1.0) * SINGLE * 17.0;
        assert!((baseline - 126.31).abs() < 1e-9);
        // Wide enough to the placeholder's right edge, and for the lines.
        assert!(tb.bounds.origin.x_pt + tb.bounds.size.w_pt >= 748.78 + INSET_X - 1e-9);
        assert_eq!(tb.wrap, Some(true));
        assert!(!tb.autofit && !tb.autostyle);
        // Its lines land where typst's do: nothing to report.
        assert!(issues.iter().all(|i| i.kind != IssueKind::LineSpacing), "{issues:?}");
    }

    #[test]
    fn boxes_stay_on_the_slide() {
        // A left-aligned box whose column runs to the slide's edge ends
        // inside it; one whose lines need more keeps that.
        let (left, width) = on_slide(43.2, 760.0, 170.0, ParaAlign::Left, 792.0);
        assert!(
            (left - 43.2).abs() < 1e-9 && (left + width - (792.0 - INSET_X)).abs() < 1e-9
        );
        assert_eq!(on_slide(700.0, 120.0, 110.0, ParaAlign::Left, 792.0), (700.0, 110.0));
        // A centred one stays on its centre line.
        let (left, width) = on_slide(-7.2, 974.4, 300.0, ParaAlign::Center, 960.0);
        assert!((left + width / 2.0 - 480.0).abs() < 1e-9);
        assert!(left >= INSET_X - 1e-9 && left + width <= 960.0 - INSET_X + 1e-9);
        // A right-aligned one keeps its right edge.
        let (left, width) = on_slide(-20.0, 400.0, 100.0, ParaAlign::Right, 960.0);
        assert!((left + width - 380.0).abs() < 1e-9 && (left - INSET_X).abs() < 1e-9);
    }

    #[test]
    fn a_box_doesnt_widen_into_what_is_beside_it() {
        let mut issues = vec![];
        let prepared = prepare(&bullet_para(), 1, &mut issues);
        let own = lines_rect(&prepared).unwrap();
        let alone = text_box(&prepared, 1, SLIDE, &[], &mut issues);
        let right = |tb: &DeckTextBox| tb.bounds.origin.x_pt + tb.bounds.size.w_pt;
        // A table 60 pt right of its lines (more than the room PowerPoint's
        // wider text needs), beside them: the box stops at it.
        let table = Rect::new(own.right() + 60.0, own.y + 5.0, 100.0, 40.0);
        assert!(right(&alone) > table.x);
        let tb = text_box(&prepared, 1, SLIDE, &[table], &mut issues);
        assert!((right(&tb) - table.x).abs() < 1e-9, "{}", right(&tb));
        // One below the lines, or left of where they end, changes nothing.
        let below = Rect::new(own.right() + 20.0, own.bottom() + 5.0, 100.0, 40.0);
        let under = Rect::new(own.x, own.y, 50.0, 40.0);
        let tb = text_box(&prepared, 1, SLIDE, &[below, under], &mut issues);
        assert!((right(&tb) - right(&alone)).abs() < 1e-9);
        // A table right under the last line, 2 pt into the bottom inset: the
        // frame stops at it, with that much less inset; the text stays put.
        let bottom = alone.bounds.origin.y_pt + alone.bounds.size.h_pt;
        let table = Rect::new(own.x, bottom - 2.0, 200.0, 40.0);
        let tb = text_box(&prepared, 1, SLIDE, &[table], &mut issues);
        assert_eq!(tb.bounds.origin.y_pt, alone.bounds.origin.y_pt);
        assert!((tb.bounds.origin.y_pt + tb.bounds.size.h_pt - table.y).abs() < 1e-9);
        let insets = tb.insets.expect("insets");
        assert!((insets.bottom_pt - (INSET_Y - 2.0)).abs() < 1e-9);
        assert_eq!((insets.top_pt, insets.left_pt), (INSET_Y, INSET_X));
    }

    #[test]
    fn a_box_at_the_slide_edge_keeps_its_frame_on_the_slide() {
        let rect = |x, y, w, h| {
            crate::model::Rect::from_origin_size(
                Point { x_pt: x, y_pt: y },
                Size { w_pt: w, h_pt: h },
            )
        };
        let slide = Size { w_pt: 960.0, h_pt: 540.0 };
        // Text typst set at the page's top-left corner: the frame stops at
        // the slide's edges and those insets shrink, so the text area (frame
        // less insets) stays where it was.
        let (frame, insets) = inside_slide(rect(-7.2, -2.0, 300.0, 40.0), slide);
        let insets = insets.expect("insets change");
        assert_eq!((frame.origin.x_pt, frame.origin.y_pt), (0.0, 0.0));
        assert!(
            (frame.size.w_pt - 292.8).abs() < 1e-9
                && (frame.size.h_pt - 38.0).abs() < 1e-9
        );
        assert!(insets.left_pt.abs() < 1e-9 && (insets.top_pt - 1.6).abs() < 1e-9);
        assert_eq!((insets.right_pt, insets.bottom_pt), (INSET_X, INSET_Y));
        // At the bottom-right corner, the same on those sides.
        let (frame, insets) = inside_slide(rect(700.0, 500.0, 264.0, 42.0), slide);
        let insets = insets.expect("insets change");
        assert!((frame.origin.x_pt + frame.size.w_pt - 960.0).abs() < 1e-9);
        assert!((frame.origin.y_pt + frame.size.h_pt - 540.0).abs() < 1e-9);
        assert!(
            (insets.right_pt - 3.2).abs() < 1e-9 && (insets.bottom_pt - 1.6).abs() < 1e-9
        );
        // A side past the edge by more than its inset: only the inset goes
        // (the text itself runs past; nothing moves it).
        let (frame, insets) = inside_slide(rect(-20.0, 10.0, 300.0, 40.0), slide);
        assert!((frame.origin.x_pt + 12.8).abs() < 1e-9);
        assert!(insets.unwrap().left_pt.abs() < 1e-9);
        // On the slide: unchanged, default insets.
        let inside = rect(10.0, 10.0, 300.0, 40.0);
        assert_eq!(inside_slide(inside, slide), (inside, None));
    }

    #[test]
    fn runs_keep_typst_styles_and_scripts_take_their_line_size() {
        let mut sup = style(11.0, true);
        sup.script = Some(Script::Super);
        let para = Para {
            order: 1,
            depth: 0,
            list: None,
            lines: vec![line(
                100.0,
                vec![
                    run("x", 10.0, 9.0, style(17.0, true)),
                    Run { y: 94.0, ..run("2", 19.0, 6.0, sup) },
                ],
            )],
            marker: None,
            container: Some(Rect::new(10.0, 80.0, 500.0, 30.0)),
            room_right: 510.0,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: None,
            placeholder: None,
        };
        let mut issues = vec![];
        let p = prepare(&para, 1, &mut issues).remove(0);
        let runs = paragraph(&p, 0.0).runs;
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[1].style.size_pt, Some(17.0));
        assert_eq!(runs[1].style.baseline, Some(BaselineShift::Superscript));
        assert!(p.bullet.is_none() && p.level.is_none());
        // A superscript is PowerPoint's to shift: no baseline issue.
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn gaps_tracking_faces_shifts_and_spacing_are_reported() {
        let mut black = run("180 bps", 172.32, 72.0, style(17.0, true));
        black.weight = 900;
        black.exact = false;
        black.face = "Arial-Black".into();
        let mut tracked = run(" word", 303.66, 40.0, style(17.0, true));
        tracked.tracking = 1.2;
        let raised = Run {
            y: 92.0,
            ..run("(1)", 343.66, 20.0, style(17.0, true))
        };
        let mut spaced = run("wide word spacing", 363.66, 200.0, style(17.0, true));
        spaced.spaces = vec![11.1, 11.1];
        let para = Para {
            order: 1,
            depth: 0,
            list: None,
            lines: vec![line(
                100.0,
                vec![run("and a", 67.47, 40.0, style(17.0, true)), black, tracked],
            )],
            marker: None,
            container: None,
            room_right: 700.0,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: None,
            placeholder: None,
        };
        let mut para = para;
        para.lines[0].runs.push(raised);
        para.lines[0].runs.push(Run { y: 100.0, ..spaced });
        let mut issues = vec![];
        prepare(&para, 3, &mut issues);
        let kinds: BTreeSet<IssueKind> = issues.iter().map(|i| i.kind).collect();
        for kind in [
            IssueKind::Gap,
            IssueKind::Tracking,
            IssueKind::Face,
            IssueKind::Baseline,
            IssueKind::WordSpacing,
        ] {
            assert!(kinds.contains(&kind), "{kind:?} not in {issues:?}");
        }
        assert!(issues.iter().all(|i| i.slide == 3));
    }

    #[test]
    fn alignment_from_line_positions() {
        let c = Some(Rect::new(0.0, 0.0, 100.0, 50.0));
        let a = |e: &[(f64, f64)], c: Option<Rect>, j: Option<bool>, s: bool| {
            alignment(e, c, j, s, 14.0)
        };
        assert_eq!(a(&[(0.0, 60.0)], c, None, false), ParaAlign::Left);
        assert_eq!(a(&[(40.0, 100.0)], c, None, false), ParaAlign::Right);
        assert_eq!(a(&[(20.0, 80.0)], c, None, false), ParaAlign::Center);
        // Ragged lines that start together: left, even when one fills the width.
        assert_eq!(a(&[(0.0, 100.0), (0.0, 70.0)], c, None, false), ParaAlign::Left);
        // A first-line indent is still left.
        assert_eq!(
            a(&[(20.0, 100.0), (0.0, 70.0), (0.0, 60.0)], c, Some(false), false),
            ParaAlign::Left
        );
        // Centred lines of different lengths, in any container or none.
        assert_eq!(a(&[(10.0, 90.0), (30.0, 70.0)], c, None, false), ParaAlign::Center);
        assert_eq!(
            a(&[(310.0, 390.0), (330.0, 370.0)], None, None, false),
            ParaAlign::Center
        );
        // Right-aligned lines of different lengths.
        assert_eq!(a(&[(10.0, 100.0), (50.0, 100.0)], c, None, false), ParaAlign::Right);
        // Justified: the par says so, or typst stretched the spaces and the
        // lines but the last end together.
        assert_eq!(
            a(&[(0.0, 100.0), (0.0, 40.0)], c, Some(true), false),
            ParaAlign::Justify
        );
        assert_eq!(
            a(&[(0.0, 100.0), (0.0, 99.5), (0.0, 40.0)], c, None, true),
            ParaAlign::Justify
        );
        // A hyphen typst let hang 2.6 pt past the column at 14 pt.
        assert_eq!(
            a(&[(0.0, 416.0), (0.0, 416.0), (0.0, 418.56), (0.0, 300.0)], c, None, true),
            ParaAlign::Justify
        );
        // Lines that happen to end together, unstretched, are left aligned.
        assert_eq!(
            a(&[(0.0, 100.0), (0.0, 99.5), (0.0, 40.0)], c, None, false),
            ParaAlign::Left
        );
        // No container: left.
        assert_eq!(a(&[(40.0, 100.0)], None, None, false), ParaAlign::Left);
    }

    #[test]
    fn a_justified_box_ends_at_typsts_column() {
        // A block with a 24 pt inset: typst justified the lines to 416, a
        // hyphen hangs to 418.56, the block's frame ends at 440.
        let stretched = |text: &str, y: f64, width: f64| {
            let mut r = run(text, 64.0, width, style(14.0, false));
            r.spaces = vec![1.0; r.spaces.len()];
            r.natural = width - r.spaces.len() as f64;
            line(y, vec![r])
        };
        let para = Para {
            order: 1,
            depth: 0,
            list: None,
            lines: vec![
                stretched(
                    "Revenue grew twelve percent year over year on ",
                    74.03,
                    356.72,
                ),
                stretched("pricing across the industrial segment, while ", 93.16, 356.72),
                stretched(
                    "expanded by one hundred eighty basis points as the com\u{ad}",
                    112.28,
                    354.56,
                ),
                line(
                    131.41,
                    vec![run("pany absorbed it.", 64.0, 120.0, style(14.0, false))],
                ),
            ],
            marker: None,
            container: Some(Rect::new(40.0, 40.0, 400.0, 115.41)),
            room_right: 440.0,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: None,
            placeholder: None,
        };
        let mut issues = vec![];
        let prepared = prepare(&para, 1, &mut issues);
        assert_eq!(prepared[0].align, ParaAlign::Justify);
        let tb = text_box(&prepared, 1, SLIDE, &[], &mut issues);
        let text_right = tb.bounds.origin.x_pt + tb.bounds.size.w_pt - INSET_X;
        assert!((text_right - 416.0).abs() < 1e-6, "{text_right}");
    }

    #[test]
    fn a_wider_later_line_fits_a_centred_or_right_aligned_box() {
        // A 140 pt first line over a 506 pt second one, centred on 396 or
        // ending at 752, with no container to borrow a width from: the box
        // is sized from the second line, where typst drew it.
        let para = |first: f64, second: f64| Para {
            order: 1,
            depth: 0,
            list: None,
            lines: vec![
                line(70.0, vec![run("Short line", first, 140.0, style(24.0, false))]),
                line(
                    102.0,
                    vec![run(
                        "A much much longer second line of text",
                        second,
                        506.0,
                        style(24.0, false),
                    )],
                ),
            ],
            marker: None,
            container: None,
            room_right: 752.0,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: None,
            placeholder: None,
        };
        for (align, first, second) in
            [(ParaAlign::Center, 326.0, 143.0), (ParaAlign::Right, 612.0, 246.0)]
        {
            let mut issues = vec![];
            let prepared = prepare(&para(first, second), 1, &mut issues);
            assert_eq!(prepared[0].align, align);
            assert!((prepared[0].left - second).abs() < 1e-9);
            assert!(prepared[0].needed >= 506.0 - 1e-9, "{}", prepared[0].needed);
            let tb = text_box(&prepared, 1, SLIDE, &[], &mut issues);
            let text_left = tb.bounds.origin.x_pt + INSET_X;
            let text_right = tb.bounds.origin.x_pt + tb.bounds.size.w_pt - INSET_X;
            // Room for the long line, plus PowerPoint's slack, on both sides
            // of where typst drew it.
            assert!(text_left < second - 1.0, "{align:?}: text from {text_left}");
            assert!(text_right >= 649.0 + 1.0, "{align:?}: text to {text_right}");
            match align {
                ParaAlign::Center => {
                    assert!(((text_left + text_right) / 2.0 - 396.0).abs() < 1e-9);
                }
                _ => assert!((text_right - 752.0).abs() < 1e-9, "{text_right}"),
            }
        }
    }

    #[test]
    fn numbered_items_keep_typsts_bullet_and_text_positions() {
        // "a." to "c." right-aligned: "c." drawn 0.9 pt further right. Each
        // number stays where typst drew it and each text at 65.77.
        let mut issues = vec![];
        let items: Vec<Prepared> = [
            enum_item("a.", 44.43, 12.9, 51.46, "alpha"),
            enum_item("i.", 48.88, 8.4, 73.32, "india"),
            enum_item("m.", 40.0, 17.3, 95.18, "mike"),
        ]
        .iter()
        .flat_map(|p| prepare(p, 1, &mut issues))
        .collect();
        let numbers: Vec<Option<(typst::introspection::Location, u32)>> =
            items.iter().map(|p| p.numbered).collect();
        assert_eq!(
            numbers.iter().map(|n| n.map(|n| n.1)).collect::<Vec<_>>(),
            vec![Some(1), Some(9), Some(13)]
        );
        assert!(
            items
                .iter()
                .all(|p| p.bullet.as_ref().and_then(|b| b.auto_num.as_deref())
                    == Some("alphaLcPeriod"))
        );
        let groups = group_boxes(items);
        assert_eq!(groups.len(), 1);
        let tb = text_box(&groups[0], 1, SLIDE, &[], &mut issues);
        let text_left = tb.bounds.origin.x_pt + INSET_X;
        assert!((text_left - 40.0).abs() < 1e-9);
        for (p, label_x) in tb.paragraphs.iter().zip([44.43, 48.88, 40.0]) {
            let mar_l = p.props.indent_pt.unwrap_or(0.0);
            let indent = p.props.first_line_indent_pt.unwrap_or(0.0);
            assert!(
                (text_left + mar_l - 65.77).abs() < 1e-9,
                "text at {}",
                text_left + mar_l
            );
            assert!((text_left + mar_l + indent - label_x).abs() < 1e-9);
        }
        // typst numbered them 1, 9, 13: the second and third start runs of
        // their own, so PowerPoint numbers them as typst did.
        let starts: Vec<Option<u32>> = tb
            .paragraphs
            .iter()
            .map(|p| p.props.bullet.as_ref()?.start_at)
            .collect();
        assert_eq!(starts, [None, Some(9), Some(13)]);
        assert!(issues.iter().all(|i| i.kind != IssueKind::Numbering));
    }

    /// `p` moved down by `dy`.
    fn lowered(p: &Prepared, dy: f64) -> Prepared {
        let mut p = p.clone();
        for line in &mut p.lines {
            line.y += dy;
        }
        p
    }

    #[test]
    fn numbered_items_of_one_list_share_a_box() {
        let mut issues = vec![];
        let base = prepare(&bullet_para(), 1, &mut issues).remove(0);
        let plain = Prepared {
            bullet: None,
            level: None,
            list_root: None,
            ..base.clone()
        };
        let (one, two) = (Location::new(1), Location::new(2));
        let item = |list: Location, n: u32, at: f64| Prepared {
            numbered: Some((list, n)),
            bullet: Some(Bullet::decimal()),
            list_root: Some(list),
            ..lowered(&base, at)
        };
        // A paragraph, two items of a list, a paragraph, an item of another.
        let groups = group_boxes(vec![
            plain.clone(),
            item(one, 1, 60.0),
            item(one, 2, 120.0),
            lowered(&plain, 180.0),
            item(two, 1, 240.0),
        ]);
        let sizes: Vec<usize> = groups.iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![1, 2, 1, 1]);
        // In one frame: the items of two lists don't share a box, and an
        // item after a bullet at its level starts one of its own.
        let framed = |p: Prepared| Prepared { frame: Some(4), ..p };
        let bullet = framed(Prepared { list_root: Some(one), ..lowered(&base, 60.0) });
        let groups = group_boxes(vec![
            framed(item(one, 1, 0.0)),
            bullet.clone(),
            framed(item(one, 2, 120.0)),
            framed(item(two, 1, 180.0)),
        ]);
        let sizes: Vec<usize> = groups.iter().map(Vec::len).collect();
        assert_eq!(sizes, vec![2, 1, 1]);
        // A nested bullet in between doesn't stop the numbers.
        let nested = Prepared { level: Some(1), ..bullet };
        let groups = group_boxes(vec![
            framed(item(one, 1, 0.0)),
            nested,
            framed(item(one, 2, 120.0)),
        ]);
        assert_eq!(groups.len(), 1);
        // A list that starts at 3 starts its numbers there.
        let mut issues = vec![];
        let tb = text_box(
            &[item(one, 3, 0.0), item(one, 4, 60.0)],
            2,
            SLIDE,
            &[],
            &mut issues,
        );
        let starts: Vec<Option<u32>> = tb
            .paragraphs
            .iter()
            .map(|p| p.props.bullet.as_ref()?.start_at)
            .collect();
        assert_eq!(starts, [Some(3), Some(3)]);
        assert!(issues.iter().all(|i| i.kind != IssueKind::Numbering));
    }

    #[test]
    fn a_frames_paragraphs_share_a_box_and_keep_typsts_gaps() {
        let mut issues = vec![];
        let base = Prepared {
            frame: Some(3),
            ..prepare(&bullet_para(), 1, &mut issues).remove(0)
        };
        // The next paragraph 30 pt below where PowerPoint would put its
        // first line after this one's last.
        let gap = 30.0;
        let last = base.lines.last().unwrap();
        let next = lowered(&base, last.y + SINGLE * last.size - base.lines[0].y + gap);
        let groups = group_boxes(vec![base.clone(), next.clone()]);
        assert_eq!(groups.len(), 1);
        let mut issues = vec![];
        let tb = text_box(&groups[0], 1, SLIDE, &[], &mut issues);
        assert_eq!(tb.paragraphs.len(), 2);
        assert_eq!(tb.paragraphs[0].props.space_before_pt, None);
        // It puts the next paragraph's first line where typst did: after
        // the first paragraph's two lines at the box's line spacing (typst's
        // pitch).
        let m = tb.paragraphs[0].props.line_spacing.unwrap_or(1.0);
        let before = tb.paragraphs[1].props.space_before_pt.unwrap();
        let powerpoint = base.lines[0].y + 2.0 * m * SINGLE * 17.0;
        assert!((before - (next.lines[0].y - powerpoint)).abs() < 0.01, "{before}");
        // The box reaches the second paragraph's last line, a line below its
        // first.
        let last = next.lines[0].y + m * SINGLE * 17.0 + next.lines[1].descent;
        let bottom = tb.bounds.origin.y_pt + tb.bounds.size.h_pt;
        assert!((bottom - (last + INSET_Y)).abs() < 0.01, "{bottom}");
        // Far below, beside (higher up), in another frame, or on the page
        // outside a list: a box of its own.
        for other in [
            lowered(&base, 400.0),
            lowered(&base, -50.0),
            Prepared { frame: Some(5), ..next.clone() },
            Prepared { frame: None, ..next.clone() },
        ] {
            assert_eq!(group_boxes(vec![base.clone(), other]).len(), 2);
        }
    }

    #[test]
    fn a_label_outside_its_scheme_is_its_own_box() {
        let mut issues = vec![];
        let mut item = enum_item("1.1.", 40.0, 20.0, 51.46, "nested");
        if let Some(list) = item.list.as_mut() {
            list.numbering = Some(Ok("arabicPeriod"));
        }
        let prepared = prepare(&item, 1, &mut issues);
        assert_eq!(prepared.len(), 2);
        assert!(prepared.iter().all(|p| p.bullet.is_none()));
        assert!(issues.iter().any(|i| i.kind == IssueKind::Numbering));
    }

    #[test]
    fn a_justified_paragraph_splits_at_a_forced_break() {
        let full = |y: f64, text: &str| {
            line(y, vec![run(text, 36.0, 600.0, style(14.0, false))])
        };
        let para = Para {
            order: 1,
            depth: 0,
            list: None,
            lines: vec![
                full(70.0, "a soft-wrapped line "),
                full(89.0, "a line broken by force"),
                full(108.0, "the last line"),
            ],
            marker: None,
            container: Some(Rect::new(36.0, 60.0, 600.0, 60.0)),
            room_right: 636.0,
            cell: false,
            table_cell: None,
            list_root: None,
            frame: None,
            text_box: None,
            turn: None,
            justify: Some(true),
            placeholder: None,
        };
        let mut issues = vec![];
        let prepared = prepare(&para, 1, &mut issues);
        let lines: Vec<usize> = prepared.iter().map(|p| p.lines.len()).collect();
        assert_eq!(lines, vec![2, 1]);
        assert!(prepared.iter().all(|p| p.align == ParaAlign::Justify));
        assert!(issues.iter().any(|i| i.kind == IssueKind::ForcedBreak));
        // Without a forced break, one box.
        let mut soft = para;
        soft.lines[1] = full(89.0, "a line broken at a space ");
        assert_eq!(prepare(&soft, 1, &mut vec![]).len(), 1);
    }

    #[test]
    fn a_differently_coloured_marker_is_reported() {
        let mut para = bullet_para();
        if let Some(m) = para.marker.as_mut() {
            m.style.color = Some(Rgb { r: 255, g: 0, b: 0 });
        }
        let mut issues = vec![];
        prepare(&para, 1, &mut issues);
        assert!(issues.iter().any(|i| i.kind == IssueKind::Bullet));
    }

    #[test]
    fn a_nested_run_keeps_a_weight_only_the_first_level_has() {
        // The placeholder's text is bold, its second level regular: bold is
        // the template's on the first level, regular on the second.
        let first = PlaceholderDefaultStyle { bold: Some(true), ..Default::default() };
        let levels = [
            BodyLevelStyle { bold: Some(true), ..Default::default() },
            BodyLevelStyle::default(),
        ];
        let expect = Expected {
            first: Some(&first),
            levels: &levels,
            own: &[],
            starts: None,
            list_style: true,
            unscale: false,
            base: None,
        };
        let bold = run("Lead:", 0.0, 40.0, style(14.0, true));
        let plain = run(" the rest", 40.0, 60.0, style(14.0, false));
        assert_eq!(expect.run(&bold, 0).style.bold, None);
        assert_eq!(expect.run(&plain, 0).style.bold, Some(false));
        assert_eq!(expect.run(&bold, 1).style.bold, Some(true));
        assert_eq!(expect.run(&plain, 1).style.bold, None);
    }

    /// A level's bullet is the placeholder's own where its layout sets one
    /// or none, else the master's, as in `PowerPoint`. Where the template
    /// draws none, an item keeps its marker and typst's indents; where it
    /// draws the item's marker, the item takes the template's.
    #[test]
    fn a_layout_level_without_a_bullet_keeps_the_items_marker() {
        let mut para = bullet_para();
        para.marker.as_mut().unwrap().text = "•".into();
        let mut issues = vec![];
        let p = prepare(&para, 1, &mut issues).remove(0);
        let first =
            PlaceholderDefaultStyle { bullet_char: Some('•'), ..Default::default() };
        let master = [BodyLevelStyle {
            bullet_char: Some('•'),
            mar_l_emu: Some(228_600),
            indent_emu: Some(-228_600),
            ..Default::default()
        }];
        let fill = |own: &[BodyLevelStyle], list_style: bool| {
            Expected {
                first: Some(&first),
                levels: &master,
                own,
                starts: None,
                list_style,
                unscale: false,
                base: None,
            }
            .paragraph(&p)
            .props
        };
        let char_of = |props: &ParaProps| props.bullet.as_ref().unwrap().char_override;

        // The layout sets nothing: the master's bullet and indents.
        let props = fill(&[], true);
        assert_eq!(char_of(&props), None);
        assert_eq!((props.indent_pt, props.first_line_indent_pt), (None, None));

        // The layout says none: the item's own bullet and typst's indents.
        let none = [BodyLevelStyle { bullet_none: true, ..Default::default() }];
        let props = fill(&none, true);
        assert_eq!(char_of(&props), Some('•'));
        assert_eq!(props.indent_pt, Some(12.5));
        assert_eq!(props.first_line_indent_pt, Some(-12.5));

        // The layout draws another bullet: the item's own, at the
        // template's indents.
        let dash = [BodyLevelStyle { bullet_char: Some('–'), ..Default::default() }];
        let props = fill(&dash, true);
        assert_eq!(char_of(&props), Some('•'));
        assert_eq!((props.indent_pt, props.first_line_indent_pt), (None, None));

        // The layout draws the item's bullet: the template's.
        let same = [BodyLevelStyle { bullet_char: Some('•'), ..Default::default() }];
        assert_eq!(char_of(&fill(&same, true)), None);

        // The list style off: typst's bullet and indents, as before.
        let props = fill(&[], false);
        assert_eq!(char_of(&props), Some('•'));
        assert_eq!(props.indent_pt, Some(12.5));
    }

    /// The placeholder's first-level bullet is that level's only: a deeper
    /// item with the same marker, at a level whose bullet is the master's
    /// other one, keeps its own.
    #[test]
    fn a_first_level_bullet_is_not_a_deeper_levels() {
        let mut para = bullet_para();
        para.marker.as_mut().unwrap().text = "–".into();
        let mut issues = vec![];
        let mut p = prepare(&para, 1, &mut issues).remove(0);
        p.level = Some(2);
        let first =
            PlaceholderDefaultStyle { bullet_char: Some('–'), ..Default::default() };
        let own = [BodyLevelStyle { bullet_char: Some('–'), ..Default::default() }];
        let bullet = BodyLevelStyle { bullet_char: Some('•'), ..Default::default() };
        let master = [bullet.clone(), bullet.clone(), bullet];
        let props = Expected {
            first: Some(&first),
            levels: &master,
            own: &own,
            starts: None,
            list_style: true,
            unscale: false,
            base: None,
        }
        .paragraph(&p)
        .props;
        assert_eq!(props.bullet.unwrap().char_override, Some('–'));
    }

    /// A numbered item at a level the template draws no bullet at keeps
    /// typst's hanging indent, so its number doesn't run into its text.
    #[test]
    fn a_numbered_item_where_the_layout_has_no_bullet_hangs() {
        let mut issues = vec![];
        let p = prepare(&enum_item("a.", 44.43, 12.9, 51.46, "alpha"), 1, &mut issues)
            .remove(0);
        let master = [BodyLevelStyle { bullet_char: Some('•'), ..Default::default() }];
        let none = [BodyLevelStyle { bullet_none: true, ..Default::default() }];
        let fill = |own: &[BodyLevelStyle]| {
            Expected {
                first: None,
                levels: &master,
                own,
                starts: None,
                list_style: true,
                unscale: false,
                base: None,
            }
            .paragraph(&p)
            .props
        };
        let props = fill(&none);
        assert!(props.bullet.as_ref().is_some_and(|b| b.kind == BulletKind::Decimal));
        assert!(props.indent_pt.is_some_and(|v| v > 0.0), "{props:?}");
        assert!(props.first_line_indent_pt.is_some_and(|v| v < 0.0), "{props:?}");
        // Where the template draws a bullet, its indents, as before.
        let props = fill(&[]);
        assert_eq!((props.indent_pt, props.first_line_indent_pt), (None, None));
    }

    #[test]
    fn link_targets_percent_encode_control_characters() {
        assert_eq!(
            link_target("https://example.com/a?b=1&c"),
            "https://example.com/a?b=1&c"
        );
        assert_eq!(
            link_target("https://example.com/a\u{1}b\u{7f}"),
            "https://example.com/a%01b%7F"
        );
        assert_eq!(
            link_target("https://example.com/\u{e9}"),
            "https://example.com/\u{e9}"
        );
    }
}
