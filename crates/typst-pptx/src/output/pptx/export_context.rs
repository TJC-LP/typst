use anyhow::{Context, Result};
use pptx_parser_core::output::placeholder_matches_semantic_name;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::export_package::PreparedPptxExport;
use super::payload_types::{ChartData, Media};
use super::template_types::{
    BodyLevelStyle, ColorSchemeSpec, LayoutSpec, MasterSpec, PlaceholderSpec,
    TemplateSource, ThemeSpec,
};
use crate::model::{
    AssetHandle, DeckItem, DeckModel, DeckSlide, DeckTextBox, FontFace, Hyperlink,
    NamedColor, PlaceholderContent, PlannedPlaceholderFill, Rgb, ShapeKind, Size,
    TableCell as ModelTableCell, ThemeModel,
};
use crate::output::ir::{
    Chart, Frame, Group, Item, Paragraph, Picture, PlaceholderFill, Shape, Slide, Table,
    TableCell, TableHAlign, TableVAlign, TextBox, TextDirection, TextRun,
};

pub(super) struct ExportContext {
    pub(super) size_pt: Size,
    pub(super) slides: Vec<Slide>,
    pub(super) media: Vec<Media>,
    pub(super) charts: Vec<ChartData>,
    pub(super) theme: ThemeSpec,
    pub(super) master: Option<MasterSpec>,
    pub(super) template_source: Option<TemplateSource>,
}

impl ExportContext {
    pub(super) fn from_model(model: &DeckModel) -> Result<Self> {
        let package = PreparedPptxExport::from_model(model)?;
        Self::from_prepared_export(&package)
    }

    pub(super) fn from_prepared_export(package: &PreparedPptxExport) -> Result<Self> {
        let payloads = AssetPayloads::from_prepared_export(package)?;
        let (master, layout_lookup) = master_and_layout_lookup(package);
        let mut slides = package
            .model
            .slides
            .iter()
            .map(|slide| {
                slide_from_model(slide, master.as_ref(), &layout_lookup, &payloads)
            })
            .collect::<Result<Vec<_>>>()?;
        let (media, mut charts) = payloads.into_payload_vectors();
        unshare_charts(&mut slides, &mut charts);
        drop_missing_slide_links(&mut slides);

        Ok(Self {
            size_pt: deck_size(package),
            slides,
            media,
            charts,
            theme: package
                .template
                .theme
                .clone()
                .unwrap_or_else(|| theme_spec_from_model(package.model.theme.as_ref())),
            master,
            template_source: package.template.template_source.clone(),
        })
    }
}

struct AssetPayloads {
    media: Vec<Media>,
    media_ids: HashMap<String, usize>,
    charts: Vec<ChartData>,
    chart_ids: HashMap<String, usize>,
}

impl AssetPayloads {
    fn from_prepared_export(package: &PreparedPptxExport) -> Result<Self> {
        let mut payloads = Self {
            media: Vec::new(),
            media_ids: HashMap::new(),
            charts: Vec::new(),
            chart_ids: HashMap::new(),
        };

        for slide in &package.model.slides {
            collect_slide_assets(slide, package, &mut payloads)?;
        }

        Ok(payloads)
    }

    fn into_payload_vectors(self) -> (Vec<Media>, Vec<ChartData>) {
        (self.media, self.charts)
    }
}

/// Give every chart graphic frame its own chart part.
///
/// Chart payloads are staged once per asset handle, so the same chart on two
/// slides would point both at one part, and `PowerPoint` repairs a deck whose
/// slides share a chart part (media parts may be shared; chart parts may
/// not). The first use keeps its payload and each later use gets a copy,
/// appended in deck order, so a deck without a repeated chart is unchanged.
fn unshare_charts(slides: &mut [Slide], charts: &mut Vec<ChartData>) {
    let mut used = vec![false; charts.len()];
    for slide in slides {
        let fills = slide.fills.iter_mut().map(|fill| &mut fill.content);
        for item in slide.items.iter_mut().chain(fills) {
            unshare_item_charts(item, &mut used, charts);
        }
    }
}

fn unshare_item_charts(
    item: &mut Item,
    used: &mut Vec<bool>,
    charts: &mut Vec<ChartData>,
) {
    match item {
        Item::Chart(chart) => match used.get_mut(chart.chart_id) {
            Some(seen) if *seen => {
                charts.push(charts[chart.chart_id].clone());
                used.push(true);
                chart.chart_id = charts.len() - 1;
            }
            Some(seen) => *seen = true,
            None => {}
        },
        Item::Group(group) => {
            for child in &mut group.items {
                unshare_item_charts(child, used, charts);
            }
        }
        Item::TextBox(_)
        | Item::Picture(_)
        | Item::Shape(_)
        | Item::Table(_)
        | Item::FieldElement { .. } => {}
    }
}

/// Leaves off each link to a slide the deck doesn't have, which would point
/// at no part; the run keeps its text, and a see-through link area goes.
fn drop_missing_slide_links(slides: &mut [Slide]) {
    let count = slides.len();
    for slide in slides {
        let drop = |link: &mut Option<Hyperlink>| {
            if let Some(Hyperlink::Slide { slide }) = *link
                && !(1..=count).contains(&slide)
            {
                *link = None;
            }
        };
        let fills = slide.fills.iter_mut().map(|fill| &mut fill.content);
        for item in slide.items.iter_mut().chain(fills) {
            item_runs(item, &mut |run| drop(&mut run.hyperlink));
        }
        relink_shapes(&mut slide.items, &mut |link| drop(link));
        for fill in &mut slide.fills {
            item_links(&mut fill.content, &mut |link| drop(link));
        }
    }
}

/// Calls `f` on the click action of each shape in `items`, and leaves off
/// each see-through link area (a rectangle with no outline, a clear fill
/// and no text) whose link `f` left off: with nowhere to go, it would only
/// take the clicks meant for what it covers while the slide is edited. A
/// group left empty goes too.
fn relink_shapes(items: &mut Vec<Item>, f: &mut impl FnMut(&mut Option<Hyperlink>)) {
    items.retain_mut(|item| match item {
        Item::Shape(shape) => {
            let linked = shape.link.is_some();
            f(&mut shape.link);
            let link_area = shape.kind == ShapeKind::Rect
                && shape.stroke.is_none()
                && shape.fill.as_ref().is_some_and(|fill| fill.alpha == Some(0))
                && shape.paragraphs.as_ref().is_none_or(Vec::is_empty);
            !(linked && shape.link.is_none() && link_area)
        }
        Item::Group(group) => {
            let had_items = !group.items.is_empty();
            relink_shapes(&mut group.items, f);
            !had_items || !group.items.is_empty()
        }
        _ => true,
    });
}

/// Calls `f` on the click action of each shape in `item`.
fn item_links(item: &mut Item, f: &mut impl FnMut(&mut Option<Hyperlink>)) {
    match item {
        Item::Shape(shape) => f(&mut shape.link),
        Item::Group(group) => {
            for child in &mut group.items {
                item_links(child, f);
            }
        }
        _ => {}
    }
}

/// Calls `f` on each text run in `item`.
fn item_runs(item: &mut Item, f: &mut impl FnMut(&mut TextRun)) {
    let mut paragraphs = |paragraphs: &mut [Paragraph]| {
        paragraphs.iter_mut().flat_map(|p| &mut p.runs).for_each(&mut *f);
    };
    match item {
        Item::TextBox(text_box) => paragraphs(&mut text_box.paragraphs),
        Item::Shape(shape) => {
            if let Some(text) = &mut shape.paragraphs {
                paragraphs(text);
            }
        }
        Item::Table(table) => {
            for cell in table.grid.iter_mut().flatten() {
                paragraphs(&mut cell.paragraphs);
            }
        }
        Item::Group(group) => {
            for child in &mut group.items {
                item_runs(child, f);
            }
        }
        Item::Picture(_) | Item::Chart(_) | Item::FieldElement { .. } => {}
    }
}

fn collect_slide_assets(
    slide: &DeckSlide,
    package: &PreparedPptxExport,
    payloads: &mut AssetPayloads,
) -> Result<()> {
    for fill in &slide.fills {
        collect_fill_assets(fill, package, payloads)?;
    }

    for item in &slide.items {
        collect_item_assets(item, package, payloads)?;
    }

    Ok(())
}

fn collect_item_assets(
    item: &DeckItem,
    package: &PreparedPptxExport,
    payloads: &mut AssetPayloads,
) -> Result<()> {
    match item {
        DeckItem::TextBox(textbox) => textbox
            .fallback
            .as_deref()
            .map_or(Ok(()), |fallback| collect_item_assets(fallback, package, payloads)),
        DeckItem::Shape { .. } | DeckItem::Table { .. } => Ok(()),
        DeckItem::Picture { asset, .. } => ensure_media_payload(asset, package, payloads),
        DeckItem::Chart { asset, .. } => ensure_chart_payload(asset, package, payloads),
        DeckItem::Group { items } => {
            for child in items {
                collect_item_assets(child, package, payloads)?;
            }
            Ok(())
        }
    }
}

fn collect_fill_assets(
    fill: &PlannedPlaceholderFill,
    package: &PreparedPptxExport,
    payloads: &mut AssetPayloads,
) -> Result<()> {
    let Some(PlaceholderContent::Picture { asset, .. }) = fill.content.as_ref() else {
        return Ok(());
    };
    ensure_media_payload(asset, package, payloads)
}

fn ensure_media_payload(
    asset: &AssetHandle,
    package: &PreparedPptxExport,
    payloads: &mut AssetPayloads,
) -> Result<()> {
    if payloads.media_ids.contains_key(asset.as_str()) {
        return Ok(());
    }

    let media = package
        .media_payloads
        .get(asset)
        .cloned()
        .with_context(|| missing_media_payload_message(package, asset))?;
    let media_id = payloads.media.len();
    payloads.media.push(media);
    payloads.media_ids.insert(asset.as_str().to_string(), media_id);
    Ok(())
}

fn ensure_chart_payload(
    asset: &AssetHandle,
    package: &PreparedPptxExport,
    payloads: &mut AssetPayloads,
) -> Result<()> {
    if payloads.chart_ids.contains_key(asset.as_str()) {
        return Ok(());
    }

    let chart = package
        .chart_payloads
        .get(asset)
        .cloned()
        .with_context(|| missing_chart_payload_message(package, asset))?;
    let chart_id = payloads.charts.len();
    payloads.charts.push(chart);
    payloads.chart_ids.insert(asset.as_str().to_string(), chart_id);
    Ok(())
}

fn missing_media_payload_message(
    package: &PreparedPptxExport,
    asset: &AssetHandle,
) -> String {
    if package
        .model
        .assets
        .assets
        .iter()
        .any(|asset_ref| asset_ref.handle == *asset)
    {
        format!(
            "export_deck_model cannot materialize image asset '{}' without staged bytes or source_path",
            asset.as_str()
        )
    } else {
        format!("export_deck_model references missing asset handle '{}'", asset.as_str())
    }
}

fn missing_chart_payload_message(
    package: &PreparedPptxExport,
    asset: &AssetHandle,
) -> String {
    if package
        .model
        .assets
        .assets
        .iter()
        .any(|asset_ref| asset_ref.handle == *asset)
    {
        format!(
            "export_deck_model cannot materialize chart asset '{}' without staged payloads or source_path",
            asset.as_str()
        )
    } else {
        format!("export_deck_model references missing asset handle '{}'", asset.as_str())
    }
}

fn deck_size(package: &PreparedPptxExport) -> Size {
    package.template.template_size.unwrap_or(Size {
        w_pt: package.model.size.w_pt,
        h_pt: package.model.size.h_pt,
    })
}

fn master_and_layout_lookup(
    package: &PreparedPptxExport,
) -> (Option<MasterSpec>, HashMap<String, usize>) {
    package.template.master.as_ref().map_or_else(
        || synthesize_master_from_model(&package.model),
        |master| {
            let augmented = augment_master_with_model_layouts(master, &package.model);
            let lookup = layout_lookup_from_master(&augmented);
            (Some(augmented), lookup)
        },
    )
}

fn layout_lookup_from_master(master: &MasterSpec) -> HashMap<String, usize> {
    let mut lookup = HashMap::new();
    for (idx, layout) in master.layouts.iter().enumerate() {
        lookup.entry(layout.name.clone()).or_insert(idx);
    }
    lookup
}

fn augment_master_with_model_layouts(
    master: &MasterSpec,
    model: &DeckModel,
) -> MasterSpec {
    let mut augmented = master.clone();
    let mut known = augmented
        .layouts
        .iter()
        .map(|layout| layout.name.clone())
        .collect::<HashSet<_>>();

    for slide in &model.slides {
        let Some(layout_name) = slide.layout_name.as_ref() else {
            continue;
        };
        if known.contains(layout_name) {
            continue;
        }
        known.insert(layout_name.clone());
        augmented.layouts.push(LayoutSpec {
            name: layout_name.clone(),
            placeholders: Vec::new(),
        });
    }

    augmented
}

fn synthesize_master_from_model(
    model: &DeckModel,
) -> (Option<MasterSpec>, HashMap<String, usize>) {
    let mut layout_lookup = HashMap::new();
    let mut layouts = Vec::new();

    for slide in &model.slides {
        let Some(layout_name) = slide.layout_name.as_ref() else {
            continue;
        };
        if layout_lookup.contains_key(layout_name.as_str()) {
            continue;
        }

        let idx = layouts.len();
        layout_lookup.insert(layout_name.clone(), idx);
        layouts.push(LayoutSpec {
            name: layout_name.clone(),
            placeholders: Vec::<PlaceholderSpec>::new(),
        });
    }

    let master = if layouts.is_empty() {
        None
    } else {
        Some(MasterSpec {
            name: model
                .theme
                .as_ref()
                .and_then(|theme| theme.name.clone())
                .unwrap_or_else(|| "typst-pptx".to_string()),
            background: None,
            fixed: Vec::new(),
            layouts,
            body_style_levels: None,
        })
    };

    (master, layout_lookup)
}

fn slide_from_model(
    slide: &DeckSlide,
    master: Option<&MasterSpec>,
    layout_lookup: &HashMap<String, usize>,
    payloads: &AssetPayloads,
) -> Result<Slide> {
    let layout = slide
        .layout_name
        .as_ref()
        .map(|name| {
            layout_lookup
                .get(name)
                .copied()
                .map(|idx| (0, idx))
                .with_context(|| format!("missing synthesized layout '{name}'"))
        })
        .transpose()?;
    let layout_placeholders = layout
        .and_then(|(_, layout_idx)| {
            let master = master?;
            master.layouts.get(layout_idx)
        })
        .map(|layout| layout.placeholders.as_slice());
    let body_style_levels = master.and_then(|master| master.body_style_levels.as_deref());

    let items = slide
        .items
        .iter()
        .map(|item| item_from_model(item, payloads, body_style_levels))
        .collect::<Result<Vec<_>>>()?;

    Ok(Slide {
        name: slide.name.clone(),
        notes: slide.notes.clone(),
        items,
        layout,
        fills: slide
            .fills
            .iter()
            .filter_map(|fill| {
                placeholder_fill_from_model(fill, layout_placeholders, payloads)
                    .transpose()
            })
            .collect::<Result<Vec<_>>>()?,
    })
}

fn item_from_model(
    item: &DeckItem,
    payloads: &AssetPayloads,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> Result<Item> {
    match item {
        DeckItem::TextBox(textbox) => {
            let mut text_box = textbox_from_model(textbox, body_style_levels);
            text_box.fallback = textbox
                .fallback
                .as_deref()
                .map(|fallback| item_from_model(fallback, payloads, body_style_levels))
                .transpose()?
                .map(Box::new);
            Ok(Item::TextBox(text_box))
        }
        DeckItem::Picture { asset, bounds, fit, rotation_deg, alt, .. } => {
            let media_id =
                payloads.media_ids.get(asset.as_str()).copied().with_context(|| {
                    format!(
                        "missing staged media payload for image asset '{}'",
                        asset.as_str()
                    )
                })?;
            Ok(Item::Picture(Picture {
                frame: frame_from_rect(*bounds),
                media_id,
                fit: *fit,
                natural_w_pt: None,
                natural_h_pt: None,
                alt: alt.clone(),
                rotation_deg: *rotation_deg,
            }))
        }
        DeckItem::Shape {
            bounds,
            kind,
            stroke,
            fill,
            corner_radius_pt,
            reversed,
            paragraphs,
            text_style,
            rotation_deg,
            link,
        } => Ok(Item::Shape(Shape {
            frame: frame_from_rect(*bounds),
            kind: *kind,
            stroke: stroke.clone(),
            fill: *fill,
            corner_radius_pt: *corner_radius_pt,
            reversed: *reversed,
            paragraphs: (!paragraphs.is_empty())
                .then(|| paragraphs.iter().map(Paragraph::from).collect()),
            text_style: *text_style,
            rotation_deg: *rotation_deg,
            link: link.clone(),
        })),
        DeckItem::Chart { asset, bounds } => {
            let chart_id =
                payloads.chart_ids.get(asset.as_str()).copied().with_context(|| {
                    format!(
                        "missing staged chart payload for chart asset '{}'",
                        asset.as_str()
                    )
                })?;
            Ok(Item::Chart(Chart { frame: frame_from_rect(*bounds), chart_id }))
        }
        DeckItem::Table {
            bounds,
            grid,
            col_widths_pt,
            row_heights_pt,
            header_rows,
        } => Ok(Item::Table(Table {
            frame: frame_from_rect(*bounds),
            grid: grid.iter().map(|row| table_row_from_model(row)).collect(),
            col_widths_pt: col_widths_pt.clone(),
            row_heights_pt: row_heights_pt.clone(),
            h_align: TableHAlign::Left,
            v_align: TableVAlign::Top,
            header_rows: *header_rows,
        })),
        DeckItem::Group { items } => Ok(Item::Group(Group {
            items: items
                .iter()
                .map(|child| item_from_model(child, payloads, body_style_levels))
                .collect::<Result<Vec<_>>>()?,
        })),
    }
}

fn placeholder_fill_from_model(
    fill: &PlannedPlaceholderFill,
    layout_placeholders: Option<&[PlaceholderSpec]>,
    payloads: &AssetPayloads,
) -> Result<Option<PlaceholderFill>> {
    let Some(content) = fill.content.as_ref() else {
        return Ok(None);
    };
    let Some(ph_name) = resolved_placeholder_name(fill, layout_placeholders) else {
        return Ok(None);
    };

    Ok(Some(PlaceholderFill {
        ph_name,
        content: placeholder_content_item_from_model(
            content,
            fill.autostyle,
            fill.autofit,
            payloads,
        )?,
    }))
}

fn resolved_placeholder_name(
    fill: &PlannedPlaceholderFill,
    layout_placeholders: Option<&[PlaceholderSpec]>,
) -> Option<String> {
    layout_placeholders.map_or_else(
        || Some(fill.placeholder.clone()),
        |placeholders| {
            if placeholders.is_empty() {
                return Some(fill.placeholder.clone());
            }
            // The placeholder of that exact name first: a semantic match
            // takes the first of a type, and `body_2` names the second.
            placeholders
                .iter()
                .find(|placeholder| placeholder.name == fill.placeholder)
                .or_else(|| {
                    placeholders.iter().find(|placeholder| {
                        placeholder_matches_semantic_name(
                            &placeholder.name,
                            placeholder.ph_type.as_deref(),
                            &fill.placeholder,
                        )
                    })
                })
                .map(|placeholder| placeholder.name.clone())
        },
    )
}

fn placeholder_content_item_from_model(
    content: &PlaceholderContent,
    autostyle: bool,
    autofit: bool,
    payloads: &AssetPayloads,
) -> Result<Item> {
    match content {
        PlaceholderContent::Text(paragraphs) => Ok(Item::TextBox(TextBox {
            frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 0.0, h_pt: 0.0 },
            paragraphs: paragraphs.iter().map(Paragraph::from).collect(),
            wrap: true,
            text_dir: TextDirection::Ltr,
            v_align: None,
            autostyle,
            autofit,
            insets: None,
            fallback: None,
            rotation_deg: 0.0,
        })),
        PlaceholderContent::Table {
            grid,
            col_widths_pt,
            row_heights_pt,
            header_rows,
            bounds,
        } => Ok(Item::Table(Table {
            frame: bounds.map_or(
                Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 0.0, h_pt: 0.0 },
                frame_from_rect,
            ),
            grid: grid.iter().map(|row| table_row_from_model(row)).collect(),
            col_widths_pt: col_widths_pt.clone(),
            row_heights_pt: row_heights_pt.clone(),
            h_align: TableHAlign::Left,
            v_align: TableVAlign::Top,
            header_rows: *header_rows,
        })),
        PlaceholderContent::Picture { asset, bounds, fit, .. } => {
            let media_id =
                payloads.media_ids.get(asset.as_str()).copied().with_context(|| {
                    format!(
                        "missing staged media payload for placeholder image asset '{}'",
                        asset.as_str()
                    )
                })?;
            Ok(Item::Picture(Picture {
                frame: frame_from_rect(*bounds),
                media_id,
                fit: *fit,
                natural_w_pt: None,
                natural_h_pt: None,
                alt: None,
                rotation_deg: 0.0,
            }))
        }
        PlaceholderContent::FieldElement { field_type } => {
            Ok(Item::FieldElement { field_type: field_type.clone() })
        }
    }
}

fn textbox_from_model(
    textbox: &DeckTextBox,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> TextBox {
    TextBox {
        frame: frame_from_rect(textbox.bounds),
        paragraphs: textbox_paragraphs_from_model(textbox, body_style_levels),
        wrap: textbox.wrap.unwrap_or(true),
        text_dir: TextDirection::Ltr,
        v_align: textbox.v_align,
        autostyle: textbox.autostyle,
        autofit: textbox.autofit,
        insets: textbox.insets,
        fallback: None,
        rotation_deg: textbox.rotation_deg,
    }
}

fn textbox_paragraphs_from_model(
    textbox: &DeckTextBox,
    body_style_levels: Option<&[BodyLevelStyle]>,
) -> Vec<Paragraph> {
    let inherit_body_styles =
        textbox.autostyle && body_style_levels.is_some_and(|levels| !levels.is_empty());

    textbox
        .paragraphs
        .iter()
        .cloned()
        .map(|mut paragraph| {
            if inherit_body_styles && paragraph.props.bullet.is_some() {
                if paragraph.props.level.is_none() {
                    paragraph.props.level = Some(0);
                }
                paragraph.props.indent_pt = Some(0.0);
            }
            Paragraph::from(&paragraph)
        })
        .collect()
}

const fn frame_from_rect(bounds: crate::model::Rect) -> Frame {
    Frame {
        x_pt: bounds.origin.x_pt,
        y_pt: bounds.origin.y_pt,
        w_pt: bounds.size.w_pt,
        h_pt: bounds.size.h_pt,
    }
}

fn table_row_from_model(row: &[ModelTableCell]) -> Vec<TableCell> {
    row.iter().map(table_cell_from_model).collect()
}

fn table_cell_from_model(cell: &ModelTableCell) -> TableCell {
    TableCell {
        paragraphs: cell.paragraphs.iter().map(Paragraph::from).collect(),
        fill: cell.fill,
        fill_alpha: cell.fill_alpha,
        v_align: cell.v_align,
        borders: cell.borders.clone(),
        grid_span: cell.grid_span,
        row_span: cell.row_span,
        h_merge: cell.h_merge,
        v_merge: cell.v_merge,
        margins: cell.margins,
        gap: cell.gap,
    }
}

fn theme_spec_from_model(theme: Option<&ThemeModel>) -> ThemeSpec {
    let Some(theme) = theme else {
        return ThemeSpec::default();
    };

    ThemeSpec {
        name: theme.name.clone().unwrap_or_else(|| "typst-pptx".to_string()),
        major_font: theme_font_for_role(&theme.fonts, "major")
            .unwrap_or_else(|| "Calibri".to_string()),
        minor_font: theme_font_for_role(&theme.fonts, "minor")
            .unwrap_or_else(|| "Calibri".to_string()),
        color_scheme: theme_color_scheme(&theme.colors),
        raw_theme_xml: None,
    }
}

fn theme_font_for_role(fonts: &[FontFace], role: &str) -> Option<String> {
    fonts
        .iter()
        .find(|font| font.role.eq_ignore_ascii_case(role))
        .map(|font| font.family.clone())
}

fn theme_color_scheme(colors: &[NamedColor]) -> Option<ColorSchemeSpec> {
    let color_map = colors
        .iter()
        .filter_map(|color| parse_theme_rgb(color).map(|rgb| (color.name.as_str(), rgb)))
        .collect::<BTreeMap<_, _>>();

    Some(ColorSchemeSpec {
        dk1: *color_map.get("dk1")?,
        lt1: *color_map.get("lt1")?,
        dk2: *color_map.get("dk2")?,
        lt2: *color_map.get("lt2")?,
        accent1: *color_map.get("accent1")?,
        accent2: *color_map.get("accent2")?,
        accent3: *color_map.get("accent3")?,
        accent4: *color_map.get("accent4")?,
        accent5: *color_map.get("accent5")?,
        accent6: *color_map.get("accent6")?,
        hlink: *color_map.get("hlink")?,
        fol_hlink: *color_map.get("fol_hlink")?,
    })
}

fn parse_theme_rgb(color: &NamedColor) -> Option<Rgb> {
    let hex = color.rgb_hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }

    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgb { r, g, b })
}

#[cfg(test)]
mod tests {
    use super::ExportContext;
    use crate::model::Size as IrSize;

    use super::super::template_types::{
        BodyLevelStyle, LayoutSpec, MasterSpec, ThemeSpec,
    };
    use crate::model::{
        AssetStore, Bullet, BulletKind, DeckItem, DeckModel, DeckSlide, DeckTextBox,
        Hyperlink, ParaProps, Paragraph, Point, Rect, Size, TextRun, TextStyle,
    };
    use crate::output::ir::Item;
    use crate::output::pptx::export_package::{
        PreparedPptxExport, PreparedTemplateArtifacts,
    };
    use std::io::{Cursor, Read};
    use zip::ZipArchive;

    #[test]
    fn export_context_from_model_materializes_placeholder_fills_with_resolved_content() {
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Title and Content".to_string()),
                notes: None,
                fills: vec![crate::model::PlannedPlaceholderFill {
                    placeholder: "title".to_string(),
                    node_ids: Vec::new(),
                    content: Some(crate::model::PlaceholderContent::Text(vec![
                        Paragraph {
                            props: ParaProps::default(),
                            runs: vec![TextRun {
                                text: "Hello".to_string(),
                                style: TextStyle::default(),
                                hyperlink: None,
                                is_line_break: false,
                                math: None,
                            }],
                        },
                    ])),
                    autostyle: true,
                    autofit: true,
                    paginate: true,
                    rows_per_slide: None,
                }],
                items: Vec::new(),
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };

        let context =
            ExportContext::from_model(&model).expect("placeholder fills should convert");
        assert_eq!(context.slides[0].fills.len(), 1);
        assert_eq!(context.slides[0].fills[0].ph_name, "title");
    }

    #[test]
    fn export_context_from_model_skips_placeholder_fills_without_resolved_content() {
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Title and Content".to_string()),
                notes: None,
                fills: vec![crate::model::PlannedPlaceholderFill {
                    placeholder: "title".to_string(),
                    node_ids: vec!["node-1".into()],
                    content: None,
                    autostyle: true,
                    autofit: true,
                    paginate: true,
                    rows_per_slide: None,
                }],
                items: Vec::new(),
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };

        let context = ExportContext::from_model(&model)
            .expect("placeholder fills without resolved content skip");
        assert!(context.slides[0].fills.is_empty());
    }

    #[test]
    fn export_context_from_model_exports_absolute_textbox_decks() {
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: None,
                notes: None,
                fills: Vec::new(),
                items: vec![DeckItem::TextBox(DeckTextBox {
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 72.0, y_pt: 96.0 },
                        Size { w_pt: 240.0, h_pt: 60.0 },
                    ),
                    node_ids: Vec::new(),
                    paragraphs: vec![Paragraph {
                        props: ParaProps::default(),
                        runs: vec![TextRun {
                            text: "Hello from DeckModel".to_string(),
                            style: TextStyle::default(),
                            hyperlink: None,
                            is_line_break: false,
                            math: None,
                        }],
                    }],
                    wrap: Some(true),
                    v_align: None,
                    autostyle: false,
                    autofit: false,
                    insets: None,
                    fallback: None,
                    rotation_deg: 0.0,
                })],
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };

        let context = ExportContext::from_model(&model)
            .expect("absolute textbox model should convert");
        let mut cursor = Cursor::new(Vec::new());
        crate::output::pptx::writer::export_pptx(
            &context,
            &crate::options::ExportOptions::default(),
            &mut cursor,
        )
        .expect("converted deck should export");
        cursor.set_position(0);

        let mut zip = ZipArchive::new(cursor).expect("export should be a zip archive");
        let mut slide_xml = String::new();
        zip.by_name("ppt/slides/slide1.xml")
            .expect("slide xml should exist")
            .read_to_string(&mut slide_xml)
            .expect("slide xml should be readable");
        assert!(slide_xml.contains("Hello from DeckModel"));
    }

    #[test]
    fn export_context_leaves_off_links_to_missing_slides() {
        // Slide links as a model can carry them, written as JSON: to the
        // deck's second slide, kept; to a fifth, which it doesn't have,
        // left off with the run's text kept.
        let run = |text: &str, slide: usize| -> TextRun {
            serde_json::from_value(serde_json::json!({
                "text": text,
                "hyperlink": { "slide": slide },
            }))
            .unwrap()
        };
        let slide = |runs: Vec<TextRun>| DeckSlide {
            items: vec![DeckItem::TextBox(DeckTextBox::new(
                Rect::from_origin_size(
                    Point { x_pt: 72.0, y_pt: 96.0 },
                    Size { w_pt: 240.0, h_pt: 60.0 },
                ),
                Vec::new(),
                vec![Paragraph { props: ParaProps::default(), runs }],
                Some(true),
                None,
                false,
                false,
            ))],
            ..DeckSlide::default()
        };
        // A clear area that links over what it covers: to the second slide,
        // kept; to the fifth, left off, in a group too, which goes with it.
        let area = |slide: usize| DeckItem::Shape {
            bounds: Rect::from_origin_size(
                Point { x_pt: 72.0, y_pt: 200.0 },
                Size { w_pt: 40.0, h_pt: 20.0 },
            ),
            kind: crate::model::ShapeKind::Rect,
            stroke: None,
            fill: Some(crate::model::Fill {
                color: Some(crate::model::Rgb { r: 0xFF, g: 0xFF, b: 0xFF }),
                alpha: Some(0),
            }),
            corner_radius_pt: None,
            reversed: false,
            paragraphs: vec![],
            text_style: None,
            rotation_deg: 0.0,
            link: Some(Hyperlink::Slide { slide }),
        };
        let mut first = slide(vec![run("Next", 2), run("Gone", 5)]);
        first
            .items
            .extend([area(2), area(5), DeckItem::Group { items: vec![area(5)] }]);
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![first, slide(vec![])],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };
        let context = ExportContext::from_model(&model).unwrap();
        let items = &context.slides[0].items;
        assert_eq!(items.len(), 2, "{items:?}");
        let Item::Shape(shape) = &items[1] else { panic!("a shape: {items:?}") };
        assert_eq!(shape.link, Some(Hyperlink::Slide { slide: 2 }));
        let Item::TextBox(text_box) = &context.slides[0].items[0] else {
            panic!("a text box");
        };
        let links: Vec<_> = text_box.paragraphs[0]
            .runs
            .iter()
            .map(|r| (r.text.as_str(), r.hyperlink.clone()))
            .collect();
        assert_eq!(
            links,
            [("Next", Some(Hyperlink::Slide { slide: 2 })), ("Gone", None)]
        );
    }

    #[test]
    fn export_context_from_prepared_export_uses_template_artifacts() {
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Title Slide".to_string()),
                notes: None,
                fills: Vec::new(),
                items: Vec::new(),
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };
        let prepared = PreparedPptxExport::from_parts(
            model,
            PreparedTemplateArtifacts {
                master: Some(MasterSpec {
                    name: "Template Master".to_string(),
                    background: None,
                    fixed: Vec::new(),
                    layouts: vec![LayoutSpec {
                        name: "Title Slide".to_string(),
                        placeholders: Vec::new(),
                    }],
                    body_style_levels: None,
                }),
                template_source: None,
                theme: Some(ThemeSpec {
                    name: "Template Theme".to_string(),
                    ..ThemeSpec::default()
                }),
                template_size: Some(IrSize { w_pt: 1280.0, h_pt: 720.0 }),
            },
        )
        .expect("prepared export should build");

        let context = ExportContext::from_prepared_export(&prepared)
            .expect("prepared export should convert");
        assert_eq!(context.size_pt, IrSize { w_pt: 1280.0, h_pt: 720.0 });
        assert_eq!(context.theme.name, "Template Theme");
        assert_eq!(
            context.master.as_ref().map(|master| master.name.as_str()),
            Some("Template Master")
        );
        assert_eq!(context.slides[0].layout, Some((0, 0)));
    }

    #[test]
    fn export_context_from_prepared_export_augments_missing_template_layouts() {
        let model = DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Title Slide".to_string()),
                notes: None,
                fills: Vec::new(),
                items: Vec::new(),
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };
        let prepared = PreparedPptxExport::from_parts(
            model,
            PreparedTemplateArtifacts {
                master: Some(MasterSpec {
                    name: "Template Master".to_string(),
                    background: None,
                    fixed: Vec::new(),
                    layouts: vec![LayoutSpec {
                        name: "Title and Content".to_string(),
                        placeholders: Vec::new(),
                    }],
                    body_style_levels: None,
                }),
                template_source: None,
                theme: None,
                template_size: None,
            },
        )
        .expect("prepared export should build");

        let context = ExportContext::from_prepared_export(&prepared)
            .expect("prepared export should convert");
        assert_eq!(context.slides[0].layout, Some((0, 1)));
        assert_eq!(
            context
                .master
                .as_ref()
                .expect("master should be present")
                .layouts
                .iter()
                .map(|layout| layout.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Title and Content", "Title Slide"]
        );
    }

    fn autostyled_decimal_textbox_model() -> DeckModel {
        DeckModel {
            size: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Section Header".to_string()),
                notes: None,
                fills: Vec::new(),
                items: vec![DeckItem::TextBox(DeckTextBox {
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 54.0, y_pt: 340.0 },
                        Size { w_pt: 683.0, h_pt: 100.0 },
                    ),
                    node_ids: Vec::new(),
                    paragraphs: vec![
                        Paragraph {
                            props: ParaProps {
                                bullet: Some(Bullet {
                                    kind: BulletKind::Decimal,
                                    ..Bullet::default()
                                }),
                                level: Some(0),
                                ..ParaProps::default()
                            },
                            runs: vec![TextRun {
                                text: "Alpha".to_string(),
                                style: TextStyle {
                                    size_pt: Some(12.0),
                                    bold: Some(true),
                                    ..TextStyle::default()
                                },
                                hyperlink: None,
                                is_line_break: false,
                                math: None,
                            }],
                        },
                        Paragraph {
                            props: ParaProps {
                                bullet: Some(Bullet {
                                    kind: BulletKind::Decimal,
                                    ..Bullet::default()
                                }),
                                level: Some(0),
                                ..ParaProps::default()
                            },
                            runs: vec![TextRun {
                                text: "Bravo".to_string(),
                                style: TextStyle {
                                    size_pt: Some(12.0),
                                    ..TextStyle::default()
                                },
                                hyperlink: None,
                                is_line_break: false,
                                math: None,
                            }],
                        },
                    ],
                    wrap: Some(true),
                    v_align: None,
                    autostyle: true,
                    autofit: true,
                    insets: None,
                    fallback: None,
                    rotation_deg: 0.0,
                })],
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        }
    }

    fn prepared_export_with_body_style(model: DeckModel) -> PreparedPptxExport {
        PreparedPptxExport::from_parts(
            model,
            PreparedTemplateArtifacts {
                master: Some(MasterSpec {
                    name: "Template Master".to_string(),
                    background: None,
                    fixed: Vec::new(),
                    layouts: vec![LayoutSpec {
                        name: "Section Header".to_string(),
                        placeholders: Vec::new(),
                    }],
                    body_style_levels: Some(vec![BodyLevelStyle {
                        bullet_char: Some('•'),
                        bullet_font: Some("Arial".to_string()),
                        ..BodyLevelStyle::default()
                    }]),
                }),
                template_source: None,
                theme: None,
                template_size: None,
            },
        )
        .expect("prepared export should build")
    }

    #[test]
    fn export_context_preserves_decimal_bullets_for_autostyled_textboxes() {
        let prepared =
            prepared_export_with_body_style(autostyled_decimal_textbox_model());

        let context = ExportContext::from_prepared_export(&prepared)
            .expect("prepared export should convert");
        let mut cursor = Cursor::new(Vec::new());
        crate::output::pptx::writer::export_pptx(
            &context,
            &crate::options::ExportOptions::default(),
            &mut cursor,
        )
        .expect("converted deck should export");
        cursor.set_position(0);

        let mut zip = ZipArchive::new(cursor).expect("export should be a zip archive");
        let mut slide_xml = String::new();
        zip.by_name("ppt/slides/slide1.xml")
            .expect("slide xml should exist")
            .read_to_string(&mut slide_xml)
            .expect("slide xml should be readable");

        assert!(
            slide_xml.contains("<a:buAutoNum type=\"arabicPeriod\""),
            "autostyled decimal textbox paragraphs must preserve explicit numbering under template body styles:\n{slide_xml}"
        );
        assert!(
            !slide_xml.contains("<a:pPr algn=\"l\" lvl=\"0\"/>"),
            "autostyled decimal textbox paragraphs must not degrade to level-only paragraphs under template body styles:\n{slide_xml}"
        );
    }

    /// A chart repeated inside a group, or nested groups, gets its
    /// own part like one at the top level; first uses keep their ids, in deck
    /// order.
    #[test]
    fn unshare_charts_reaches_charts_inside_groups() {
        use super::super::payload_types::ChartData;
        use crate::output::ir::{Chart, Group, Item, Slide};

        fn ids(items: &[Item], out: &mut Vec<usize>) {
            for item in items {
                match item {
                    Item::Chart(chart) => out.push(chart.chart_id),
                    Item::Group(group) => ids(&group.items, out),
                    _ => {}
                }
            }
        }

        let chart = |chart_id| {
            Item::Chart(Chart {
                frame: crate::output::ir::Frame::default(),
                chart_id,
            })
        };
        let group = |items| Item::Group(Group { items });
        let mut slides = vec![
            Slide {
                items: vec![chart(0), group(vec![chart(0), chart(1)])],
                ..Slide::default()
            },
            Slide {
                items: vec![group(vec![group(vec![chart(1)])])],
                ..Slide::default()
            },
        ];
        let mut charts = vec![
            ChartData::DrawingMl(Box::default()),
            ChartData::DrawingMl(Box::default()),
        ];

        super::unshare_charts(&mut slides, &mut charts);

        let mut seen = Vec::new();
        for slide in &slides {
            ids(&slide.items, &mut seen);
        }
        assert_eq!(
            seen,
            vec![0, 2, 1, 3],
            "each repeated use takes a new part, in deck order"
        );
        assert_eq!(charts.len(), 4);
    }
}
