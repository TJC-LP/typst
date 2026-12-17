//! Slide generation using OOXML AST layer.
//!
//! This module generates slide XML using the OOXML AST layer for typed
//! XML composition with automatic ID management.

use std::collections::HashMap;

use super::export_context::ExportContext;
use crate::model::{Hyperlink, ShapeKind};
use crate::output::ir::{
    Frame, Item, Paragraph, Picture, PlaceholderFill, Slide, TextRun,
};
use crate::output::ooxml::drawing_ml as a;
use crate::output::ooxml::ids::{RelType, RelationshipManager, ShapeIdAllocator};
use crate::output::ooxml::lower::{
    PlaceholderTextStyleContext, TextBodyInsets, has_math, lower_item,
    lower_picture_for_placeholder_with_type, lower_table_for_placeholder_with_type,
    lower_textbox_for_placeholder_with_style, slide_target,
};
use crate::output::ooxml::namespaces::uri;
use crate::output::ooxml::presentation_ml as p;
use crate::output::ooxml::{Element, pt_to_emu, serialize};

use super::master_layout_writer::media_targets;
use super::template_types::{
    BodyLevelStyle, PlaceholderDefaultStyle, PlaceholderKind, PlaceholderSpec,
    TemplateSource,
};

/// Extract txBody XML content for footer placeholders from template XML.
///
/// Returns raw `txBody` XML entries for footer placeholders so slide generation
/// can preserve the template's exact footer field/text styling without
/// synthesizing it in Rust.
#[allow(clippy::cognitive_complexity)] // XML event parsing stays local and explicit for template txBody preservation.
#[allow(clippy::too_many_lines)]
fn extract_footer_txbody_entries_from_xml(xml: &str) -> Vec<FooterTxBody> {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut result = Vec::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut in_sp = false;
    let mut current_ph_type: Option<String> = None;
    let mut current_ph_idx: Option<u32> = None;
    let mut in_txbody = false;
    let mut txbody_depth = 0_usize;
    let mut txbody_content = String::new();

    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");

                if name == "sp" && !in_sp {
                    in_sp = true;
                    current_ph_type = None;
                    current_ph_idx = None;
                } else if in_sp && name == "ph" {
                    for attr in e.attributes().flatten() {
                        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let val = std::str::from_utf8(&attr.value).unwrap_or("");
                        if key == "type" {
                            current_ph_type = Some(val.to_string());
                        } else if key == "idx" {
                            current_ph_idx = val.parse().ok();
                        }
                    }
                } else if in_sp && name == "txBody" && !in_txbody {
                    let is_footer = matches!(
                        current_ph_type.as_deref(),
                        Some("sldNum" | "ftr" | "dt")
                    );
                    if is_footer {
                        in_txbody = true;
                        txbody_depth = 1;
                        txbody_content.clear();
                        // Coerce the outer txBody to the `p:` prefix regardless
                        // of the source's PresentationML prefix. The captured
                        // XML is later pasted into a slide whose root only
                        // declares `xmlns:p` (see `p::sld()` in
                        // `presentation_ml.rs`); preserving a non-`p:`
                        // PresentationML prefix here would yield an undeclared
                        // namespace in the emitted slide. Per the OOXML schema
                        // `txBody`'s children are exclusively drawingml (a:*),
                        // so the inner-tag prefix passthrough below is safe.
                        txbody_content.push_str("<p:txBody");
                        for attr in e.attributes().flatten() {
                            let key =
                                std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                            // The source value is escaped: unescape it so it is escaped once.
                            let val = attr.unescape_value().unwrap_or_default();
                            // Keep all namespace declarations scoped on the
                            // txBody. Descendants are copied with their source
                            // prefixes intact, so dropping an unfamiliar
                            // namespace here can leave those descendants with
                            // undeclared prefixes.
                            txbody_content.push(' ');
                            txbody_content.push_str(key);
                            txbody_content.push_str("=\"");
                            txbody_content.push_str(&escape_xml(&val));
                            txbody_content.push('"');
                        }
                        txbody_content.push('>');
                    }
                } else if in_txbody {
                    txbody_depth += 1;
                    let prefix = event_prefix_string(e.name());
                    push_start_tag(&mut txbody_content, &prefix, name);
                    for attr in e.attributes().flatten() {
                        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        // The source value is escaped: unescape it so it is escaped once.
                        let val = attr.unescape_value().unwrap_or_default();
                        txbody_content.push(' ');
                        txbody_content.push_str(key);
                        txbody_content.push_str("=\"");
                        txbody_content.push_str(&escape_xml(&val));
                        txbody_content.push('"');
                    }
                    txbody_content.push('>');
                }
            }
            Ok(Event::Empty(ref e)) => {
                if in_txbody {
                    let local_name = e.local_name();
                    let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                    let prefix = event_prefix_string(e.name());
                    push_start_tag(&mut txbody_content, &prefix, name);
                    for attr in e.attributes().flatten() {
                        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        // The source value is escaped: unescape it so it is escaped once.
                        let val = attr.unescape_value().unwrap_or_default();
                        txbody_content.push(' ');
                        txbody_content.push_str(key);
                        txbody_content.push_str("=\"");
                        txbody_content.push_str(&escape_xml(&val));
                        txbody_content.push('"');
                    }
                    txbody_content.push_str("/>");
                } else if in_sp {
                    let local_name = e.local_name();
                    let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                    if name == "ph" {
                        for attr in e.attributes().flatten() {
                            let key =
                                std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                            let val = std::str::from_utf8(&attr.value).unwrap_or("");
                            if key == "type" {
                                current_ph_type = Some(val.to_string());
                            } else if key == "idx" {
                                current_ph_idx = val.parse().ok();
                            }
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");

                if in_txbody {
                    // Match the prefix coercion done on the open tag for the
                    // outer `txBody` close (`txbody_depth == 1` means this
                    // end tag will drop depth to 0). All other inner closes
                    // are drawingml in well-formed input; preserve their
                    // source prefix via `event_prefix_string`.
                    let prefix = if txbody_depth == 1 && name == "txBody" {
                        "p".to_string()
                    } else {
                        event_prefix_string(e.name())
                    };
                    push_end_tag(&mut txbody_content, &prefix, name);
                    // Saturating decrement so malformed XML with an unmatched
                    // end tag inside txBody doesn't wrap to usize::MAX and
                    // hang the walker. Matches field_depth's defensive
                    // pattern (see footer_txbody_has_literal_text_outside_fields).
                    txbody_depth = txbody_depth.saturating_sub(1);
                    if txbody_depth == 0 {
                        if let Some(ph_type) = current_ph_type.clone() {
                            result.push(FooterTxBody {
                                ph_type,
                                idx: current_ph_idx,
                                txbody_xml: txbody_content.clone(),
                            });
                        }
                        in_txbody = false;
                    }
                } else if name == "sp" && in_sp {
                    in_sp = false;
                    current_ph_type = None;
                    current_ph_idx = None;
                }
            }
            Ok(Event::Text(ref e)) => {
                if in_txbody && let Ok(text) = e.decode() {
                    txbody_content.push_str(&escape_xml(&text));
                }
            }
            Ok(Event::GeneralRef(ref e)) => {
                if in_txbody && let Some(text) = resolve_reference(e) {
                    txbody_content.push_str(&escape_xml(&text));
                }
            }
            Ok(Event::CData(ref e)) => {
                if in_txbody && let Ok(text) = std::str::from_utf8(e) {
                    txbody_content.push_str("<![CDATA[");
                    txbody_content.push_str(text);
                    txbody_content.push_str("]]>");
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    result
}

/// The text a `&...;` reference stands for: a character reference or one of
/// XML's predefined entities. `None` for anything else.
fn resolve_reference(reference: &quick_xml::events::BytesRef<'_>) -> Option<String> {
    if let Ok(Some(ch)) = reference.resolve_char_ref() {
        return Some(ch.to_string());
    }
    let name = reference.decode().ok()?;
    quick_xml::escape::resolve_predefined_entity(&name).map(str::to_string)
}

#[derive(Clone, Debug)]
struct FooterTxBody {
    ph_type: String,
    idx: Option<u32>,
    txbody_xml: String,
}

fn extract_footer_txbody_from_layout_xml(layout_xml: &str) -> HashMap<u32, String> {
    extract_footer_txbody_entries_from_xml(layout_xml)
        .into_iter()
        .filter_map(|entry| entry.idx.map(|idx| (idx, entry.txbody_xml)))
        .collect()
}

fn extract_footer_txbody_by_type_from_xml(xml: &str, ph_type: &str) -> Option<String> {
    extract_footer_txbody_entries_from_xml(xml)
        .into_iter()
        .find(|entry| {
            entry.ph_type == ph_type
                && footer_txbody_has_literal_text_outside_fields(&entry.txbody_xml)
        })
        .map(|entry| entry.txbody_xml)
}

fn footer_txbody_has_visible_content(txbody_xml: &str) -> bool {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_str(txbody_xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                if matches!(name, "fld" | "br" | "tab") {
                    return true;
                }
            }
            Ok(Event::Text(ref e)) => {
                if let Ok(text) = e.decode()
                    && !text.trim().is_empty()
                {
                    return true;
                }
            }
            Ok(Event::GeneralRef(ref e))
                if resolve_reference(e).is_some_and(|text| !text.trim().is_empty()) =>
            {
                return true;
            }
            Ok(Event::CData(ref e)) => {
                if let Ok(text) = std::str::from_utf8(e)
                    && !text.trim().is_empty()
                {
                    return true;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    false
}

fn footer_txbody_has_literal_text_outside_fields(txbody_xml: &str) -> bool {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_str(txbody_xml);
    reader.config_mut().trim_text(false);
    let mut field_depth = 0_usize;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                if name == "fld" {
                    field_depth += 1;
                }
            }
            Ok(Event::End(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                if name == "fld" && field_depth > 0 {
                    field_depth -= 1;
                }
            }
            Ok(Event::Text(ref e)) => {
                if field_depth == 0
                    && let Ok(text) = e.decode()
                    && !text.trim().is_empty()
                {
                    return true;
                }
            }
            Ok(Event::GeneralRef(ref e))
                if field_depth == 0
                    && resolve_reference(e)
                        .is_some_and(|text| !text.trim().is_empty()) =>
            {
                return true;
            }
            Ok(Event::CData(ref e)) => {
                if field_depth == 0
                    && let Ok(text) = std::str::from_utf8(e)
                    && !text.trim().is_empty()
                {
                    return true;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    false
}

fn footer_txbody_has_datetime_field(txbody_xml: &str) -> bool {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_str(txbody_xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) => {
                let local_name = e.local_name();
                let name = std::str::from_utf8(local_name.as_ref()).unwrap_or("");
                if name == "fld" {
                    for attr in e.attributes().flatten() {
                        let key = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
                        let val = std::str::from_utf8(&attr.value).unwrap_or("");
                        if key == "type" && val.to_ascii_lowercase().contains("datetime")
                        {
                            return true;
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    false
}

fn footer_txbody_is_auto_date_only(txbody_xml: &str) -> bool {
    footer_txbody_has_datetime_field(txbody_xml)
        && !footer_txbody_has_literal_text_outside_fields(txbody_xml)
}

fn event_prefix_string(name: quick_xml::name::QName<'_>) -> String {
    name.prefix().map_or_else(String::new, |prefix| {
        std::str::from_utf8(prefix.as_ref())
            .map_or_else(|_| String::new(), ToOwned::to_owned)
    })
}

fn push_start_tag(out: &mut String, prefix: &str, name: &str) {
    out.push('<');
    if !prefix.is_empty() {
        out.push_str(prefix);
        out.push(':');
    }
    out.push_str(name);
}

fn push_end_tag(out: &mut String, prefix: &str, name: &str) {
    out.push_str("</");
    if !prefix.is_empty() {
        out.push_str(prefix);
        out.push(':');
    }
    out.push_str(name);
    out.push('>');
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Build a presentation-unique `<a:fld id>` GUID from the owning shape's id.
///
/// Shape ids come from one allocator that runs across every slide of the deck
/// (see the slide loop in `writer.rs`), so `(shape_id, ordinal)` is unique
/// presentation-wide and — unlike a process-global counter — identical on every
/// export of the same deck. That determinism is what lets snapshot tests and
/// reproducible builds compare packages byte for byte.
fn field_id(shape_id: u32, ordinal: u32) -> String {
    format!("{{00000001-0000-4000-8000-{shape_id:08X}{ordinal:04X}}}")
}

/// Re-key every `<a:fld id="{…}">` in a template-derived txBody onto the shape
/// that now owns it, numbering the fields in document order.
fn replace_field_guids(txbody_xml: &str, shape_id: u32) -> String {
    let mut result = String::with_capacity(txbody_xml.len());
    let mut remaining = txbody_xml;
    let mut ordinal = 0_u32;

    while let Some(pos) = remaining.find("id=\"{") {
        result.push_str(&remaining[..pos]);
        remaining = &remaining[pos + 4..];
        result.push_str("id=\"");
        if let Some(end) = remaining.find("}\"") {
            result.push_str(&field_id(shape_id, ordinal));
            ordinal += 1;
            result.push('"');
            remaining = &remaining[end + 2..];
        } else {
            break;
        }
    }
    result.push_str(remaining);
    result
}

/// Generate slide XML and relationships using OOXML AST.
#[cfg(test)]
pub(super) fn slide_xml_and_rels(
    slide: &Slide,
    deck: &ExportContext,
    shape_id_start: u32,
) -> (String, String, u32) {
    slide_xml_and_rels_with_notes(slide, deck, shape_id_start, None)
}

/// Generate slide XML and relationships using OOXML AST, with a
/// relationship to the slide's notes slide, `notes` (a part name in
/// `ppt/notesSlides/`), when it has one.
#[allow(clippy::too_many_lines)]
pub(super) fn slide_xml_and_rels_with_notes(
    slide: &Slide,
    deck: &ExportContext,
    shape_id_start: u32,
    notes: Option<&str>,
) -> (String, String, u32) {
    let layout_file = slide_layout_file(slide, deck);

    // Set up ID allocators
    let mut shape_ids = ShapeIdAllocator::starting_at(shape_id_start);
    let mut rels = RelationshipManager::new();

    // Add layout relationship (always rId1)
    rels.add_with_id(
        1,
        RelType::SlideLayout,
        format!("../slideLayouts/{layout_file}"),
        false,
    );

    // Media targets, by media id, clear of the template's media.
    let media_targets = media_targets(deck);

    // Build chart targets
    let chart_targets: Vec<String> = deck
        .charts
        .iter()
        .enumerate()
        .map(|(i, _)| format!("../charts/chart{}.xml", i + 1))
        .collect();

    pre_register_image_rels(slide, &media_targets, &mut rels);
    pre_register_hyperlink_rels(slide, &mut rels);

    // Build slide content
    let cx = pt_to_emu(deck.size_pt.w_pt);
    let cy = pt_to_emu(deck.size_pt.h_pt);

    // Tables are written as typst draws them, every cell with its own fill
    // and borders: no table style, not even the template's default one,
    // which would band the cells typst leaves unfilled.
    let table_style_id: Option<&str> = None;

    // Build shape tree
    let mut sp_tree = p::sp_tree()
        .with_child(p::nv_grp_sp_pr())
        .with_child(p::grp_sp_pr(0, 0, cx, cy));

    // Page backgrounds go first: a filled, textless shape covering the slide
    // is written below the placeholders, whatever its position in `items`,
    // so it never paints over the fills. The verifier reports
    // such a shape when it is ordered after content. A picture covering the
    // slide (a background image, or a gradient drawn as a picture) is one
    // too when only backgrounds are drawn before it.
    let body_style_levels: Option<&[BodyLevelStyle]> =
        deck.master.as_ref().and_then(|m| m.body_style_levels.as_deref());
    let mut leading = true;
    let (backgrounds, foreground_items): (Vec<&Item>, Vec<&Item>) =
        slide.items.iter().partition(|item| {
            let background = item_is_page_background(item, deck.size_pt)
                || (leading && item_is_page_picture(item, deck.size_pt));
            leading &= background;
            background
        });
    for item in backgrounds {
        let elem = with_math_fallback(&mut shape_ids, item, |item, ids| {
            lower_item(
                item,
                ids,
                &mut rels,
                &media_targets,
                &chart_targets,
                table_style_id,
                body_style_levels,
            )
        });
        sp_tree = sp_tree.with_child(elem);
    }

    // Add placeholder fills - sorted by layout placeholder order (y-position, then x-position)
    // to match PowerPoint's expectation that shapes appear in layout-defined order.
    // Field-element fills (e.g. slide number) are rendered as OOXML field elements
    // directly; all other fills go through the normal content rendering path.
    let sorted_fills = sort_fills_by_layout_order(&slide.fills, slide, deck);
    for fill in &sorted_fills {
        if matches!(fill.content, Item::FieldElement { .. }) {
            continue;
        }
        let before = shape_ids.clone();
        let elem = render_ph_fill_ooxml(
            fill,
            &mut shape_ids,
            &mut rels,
            deck,
            slide,
            &media_targets,
            table_style_id,
        );
        if let Some(e) = elem {
            let e = if has_math(&e) {
                let plain = PlaceholderFill {
                    ph_name: fill.ph_name.clone(),
                    content: without_math(&fill.content),
                };
                let mut ids = before;
                render_ph_fill_ooxml(
                    &plain,
                    &mut ids,
                    &mut rels,
                    deck,
                    slide,
                    &media_targets,
                    table_style_id,
                )
                .map_or(e.clone(), |fallback| alternate(e, fallback))
            } else {
                e
            };
            sp_tree = sp_tree.with_child(e);
        }
    }

    sp_tree = inject_layout_footer_placeholders(sp_tree, slide, deck, &mut shape_ids);

    // Add regular items
    for item in foreground_items {
        let elem = with_math_fallback(&mut shape_ids, item, |item, ids| {
            lower_item(
                item,
                ids,
                &mut rels,
                &media_targets,
                &chart_targets,
                table_style_id,
                body_style_levels,
            )
        });
        sp_tree = sp_tree.with_child(elem);
    }

    // Build slide structure
    let sld = p::sld()
        .with_child(p::c_sld().with_child(sp_tree))
        .with_child(p::clr_map_ovr());

    if let Some(part) = notes {
        let file = part.trim_start_matches("ppt/notesSlides/");
        rels.add(RelType::NotesSlide, format!("../notesSlides/{file}"), false);
    }

    // Serialize
    let xml = serialize(&sld);
    let rels_xml = serialize(&rels.to_rels_element());

    (xml, rels_xml, shape_ids.current())
}

/// Lowers an item with `lower`. One that holds an equation goes in
/// `mc:AlternateContent`, as `PowerPoint` writes it: the shape with its
/// Office Math for readers that have Office 2010's (`a14`), and for others,
/// with the same id, the box's picture of its equation if it has one, else
/// the same shape with each equation's plain text.
fn with_math_fallback(
    ids: &mut ShapeIdAllocator,
    item: &Item,
    mut lower: impl FnMut(&Item, &mut ShapeIdAllocator) -> Element,
) -> Element {
    let before = ids.clone();
    let elem = lower(item, ids);
    if !has_math(&elem) {
        return elem;
    }
    let mut again = before;
    let picture = match item {
        Item::TextBox(text_box) => text_box.fallback.as_deref(),
        _ => None,
    };
    let fallback = match picture {
        Some(picture) => lower(picture, &mut again),
        None => lower(&without_math(item), &mut again),
    };
    alternate(elem, fallback)
}

/// `choice` for readers with Office 2010's math, `fallback` for others.
fn alternate(choice: Element, fallback: Element) -> Element {
    Element::new(Some("mc"), "AlternateContent")
        .with_ns_attr("xmlns", "mc", uri::MARKUP_COMPATIBILITY)
        .with_child(
            Element::new(Some("mc"), "Choice")
                .with_ns_attr("xmlns", "a14", uri::DRAWING_ML_2010)
                .with_attr("Requires", "a14")
                .with_child(choice),
        )
        .with_child(Element::new(Some("mc"), "Fallback").with_child(fallback))
}

/// The item with its equations as their plain text: each one's linear
/// form, its scripts raised or lowered.
fn without_math(item: &Item) -> Item {
    fn strip(paragraphs: &mut [Paragraph]) {
        for paragraph in paragraphs {
            let runs = std::mem::take(&mut paragraph.runs);
            paragraph.runs = runs.into_iter().flat_map(plain).collect();
        }
    }
    fn plain(mut run: TextRun) -> Vec<TextRun> {
        let Some(math) = run.math.take() else {
            return vec![run];
        };
        if math.plain.is_empty() {
            return vec![run];
        }
        math.plain
            .into_iter()
            .map(|piece| {
                let mut out = run.clone();
                out.text = piece.text;
                out.style.baseline = piece.baseline;
                out
            })
            .collect()
    }
    let mut item = item.clone();
    match &mut item {
        Item::TextBox(tb) => strip(&mut tb.paragraphs),
        Item::Shape(shape) => {
            if let Some(paragraphs) = &mut shape.paragraphs {
                strip(paragraphs);
            }
        }
        Item::Table(table) => {
            for cell in table.grid.iter_mut().flatten() {
                strip(&mut cell.paragraphs);
            }
        }
        Item::Group(group) => {
            group.items = group.items.iter().map(without_math).collect();
        }
        Item::Picture(_) | Item::Chart(_) | Item::FieldElement { .. } => {}
    }
    item
}

/// The file of the master's layout `index`: on a template, the part the
/// master's relationship names, whatever its number.
fn layout_file(deck: &ExportContext, index: usize) -> String {
    match &deck.template_source {
        Some(TemplateSource::Passthrough(pt)) => pt.layout_file(index),
        _ => format!("slideLayout{}.xml", index + 1),
    }
}

/// The layout part a slide's relationship points at: its own layout, else
/// the template's default (blank) layout, else the first layout.
fn slide_layout_file(slide: &Slide, deck: &ExportContext) -> String {
    if let Some((_, l_idx)) = slide.layout {
        return layout_file(deck, l_idx);
    }
    if let Some(TemplateSource::Passthrough(pt)) = &deck.template_source
        && let Some(file) = &pt.default_layout
    {
        return file.clone();
    }
    "slideLayout1.xml".to_string()
}

fn inject_layout_footer_placeholders(
    mut sp_tree: Element,
    slide: &Slide,
    deck: &ExportContext,
    shape_ids: &mut ShapeIdAllocator,
) -> Element {
    let Some((_, l_idx)) = slide.layout else {
        return sp_tree;
    };
    let Some(master) = deck.master.as_ref() else {
        return sp_tree;
    };
    let Some(layout) = master.layouts.get(l_idx) else {
        return sp_tree;
    };

    let (footer_content, master_sldnum_footer) =
        if let Some(TemplateSource::Passthrough(pt)) = &deck.template_source {
            let layout_filename = pt.layout_file(l_idx);
            let layout_footer_content = pt
                .layout_xmls
                .iter()
                .find(|(name, _)| {
                    // The layout's own part: `slideLayout1.xml` isn't
                    // `slideLayout11.xml`.
                    name.rsplit('/').next() == Some(layout_filename.as_str())
                })
                .map(|(_, xml)| extract_footer_txbody_from_layout_xml(xml))
                .unwrap_or_default();
            let master_sldnum_footer = extract_footer_txbody_by_type_from_xml(
                &pt.master_xml,
                p::ph_type_attr(&PlaceholderKind::SldNum).unwrap_or("sldNum"),
            );
            (layout_footer_content, master_sldnum_footer)
        } else {
            (HashMap::new(), None)
        };

    let layout_has_sldnum_placeholder = layout
        .placeholders
        .iter()
        .any(|ph| matches!(ph.kind, PlaceholderKind::SldNum));
    let layout_has_combined_sldnum_footer = layout
        .placeholders
        .iter()
        .filter(|ph| matches!(ph.kind, PlaceholderKind::SldNum))
        .filter_map(|ph| footer_content.get(&ph.idx))
        .any(|txbody_xml| footer_txbody_has_literal_text_outside_fields(txbody_xml));
    // Use the same visibility predicate as the emission path: anything that
    // would render as a footer (literal text OR visible field content) should
    // block master-sldNum substitution to avoid duplicated footer composition.
    let layout_has_visible_ftr_footer = layout
        .placeholders
        .iter()
        .filter(|ph| matches!(ph.kind, PlaceholderKind::Ftr))
        .filter_map(|ph| footer_content.get(&ph.idx))
        .any(|txbody_xml| footer_txbody_has_visible_content(txbody_xml));
    let use_master_sldnum_footer = layout_has_sldnum_placeholder
        && !layout_has_combined_sldnum_footer
        && !layout_has_visible_ftr_footer
        && master_sldnum_footer
            .as_deref()
            .is_some_and(footer_txbody_has_literal_text_outside_fields);

    for ph in &layout.placeholders {
        if !matches!(
            ph.kind,
            PlaceholderKind::SldNum | PlaceholderKind::Ftr | PlaceholderKind::Dt
        ) {
            continue;
        }

        // Never inherit a rendered date from the layout. An
        // auto-date placeholder (`<a:fld type="datetimeFigureOut">`) resolves
        // to a literal date the slide author never asked for, drawn
        // bottom-right on cover, section and title slides. Suppress it on all
        // layouts, not just divider-style ones. Author-authored literal text in a date
        // placeholder still renders through the visible-content path below,
        // and slide numbers/footers are unaffected.
        if matches!(ph.kind, PlaceholderKind::Dt)
            && footer_content
                .get(&ph.idx)
                .is_some_and(|txbody_xml| footer_txbody_is_auto_date_only(txbody_xml))
        {
            continue;
        }

        if use_master_sldnum_footer && matches!(ph.kind, PlaceholderKind::SldNum) {
            sp_tree = sp_tree.with_child(create_footer_placeholder_with_content(
                ph,
                shape_ids,
                master_sldnum_footer.as_deref(),
            ));
            continue;
        }

        if let Some(txbody_xml) = footer_content.get(&ph.idx).map(String::as_str) {
            if footer_txbody_has_visible_content(txbody_xml) {
                sp_tree = sp_tree.with_child(create_footer_placeholder_with_content(
                    ph,
                    shape_ids,
                    Some(txbody_xml),
                ));
            }
        } else if matches!(ph.kind, PlaceholderKind::SldNum) {
            sp_tree = sp_tree.with_child(create_slide_number_placeholder(ph, shape_ids));
        }
    }

    sp_tree
}

/// A filled, textless rectangle covering at least
/// [`crate::model::PAGE_BACKGROUND_COVERAGE`] of the slide.
fn item_is_page_background(item: &Item, slide_size: crate::model::Size) -> bool {
    let Item::Shape(shape) = item else {
        return false;
    };
    shape.kind == ShapeKind::Rect
        && shape.fill.is_some_and(|fill| fill.color.is_some())
        && shape.paragraphs.as_ref().is_none_or(Vec::is_empty)
        && rect_from_frame(&shape.frame).covers_page(slide_size)
}

/// A picture covering at least [`crate::model::PAGE_BACKGROUND_COVERAGE`]
/// of the slide.
fn item_is_page_picture(item: &Item, slide_size: crate::model::Size) -> bool {
    matches!(item, Item::Picture(pic) if rect_from_frame(&pic.frame).covers_page(slide_size))
}

const fn rect_from_frame(frame: &Frame) -> crate::model::Rect {
    crate::model::Rect::from_origin_size(
        crate::model::Point { x_pt: frame.x_pt, y_pt: frame.y_pt },
        crate::model::Size { w_pt: frame.w_pt, h_pt: frame.h_pt },
    )
}

/// Sort placeholder fills by their position in the layout's placeholder list.
///
/// `PowerPoint` expects shapes to appear in the same order as their corresponding
/// Registers each picture's image relationship, at the same target the
/// picture is lowered with ([`media_targets`]), so the relationship is the
/// one the picture uses.
fn pre_register_image_rels(
    slide: &Slide,
    media_targets: &[String],
    rels: &mut RelationshipManager,
) {
    let mut add = |pic: &Picture| {
        let target = media_targets
            .get(pic.media_id)
            .map_or("../media/image1.png", String::as_str);
        rels.add(RelType::Image, target.to_string(), false);
    };
    for fill in &slide.fills {
        if let Item::Picture(pic) = &fill.content {
            add(pic);
        }
    }
    for item in &slide.items {
        match item {
            Item::Picture(pic) => add(pic),
            Item::TextBox(text_box) => {
                if let Some(Item::Picture(pic)) = text_box.fallback.as_deref() {
                    add(pic);
                }
            }
            Item::Group(group) => {
                for child in &group.items {
                    if let Item::Picture(pic) = child {
                        add(pic);
                    }
                }
            }
            _ => {}
        }
    }
}

fn pre_register_hyperlink_rels(slide: &Slide, rels: &mut RelationshipManager) {
    let register_from_item = |item: &Item, rels: &mut RelationshipManager| {
        if let Item::TextBox(tb) = item {
            for para in &tb.paragraphs {
                for run in &para.runs {
                    match &run.hyperlink {
                        Some(Hyperlink::Url(url)) => {
                            rels.add(RelType::Hyperlink, url.clone(), true);
                        }
                        Some(Hyperlink::Slide { slide }) => {
                            rels.add(RelType::Slide, slide_target(*slide), false);
                        }
                        None => {}
                    }
                }
            }
        }
    };
    for item in &slide.items {
        register_from_item(item, rels);
    }
    for fill in &slide.fills {
        register_from_item(&fill.content, rels);
    }
}

/// placeholders are defined in the layout. This function sorts fills by the
/// y-position (then x-position) of their target placeholders.
fn sort_fills_by_layout_order<'a>(
    fills: &'a [PlaceholderFill],
    slide: &Slide,
    deck: &ExportContext,
) -> Vec<&'a PlaceholderFill> {
    // Get layout placeholders if available
    let placeholders: Option<&[PlaceholderSpec]> = slide
        .layout
        .and_then(|(_, l_idx)| deck.master.as_ref().map(|m| (m, l_idx)))
        .and_then(|(m, l_idx)| m.layouts.get(l_idx))
        .map(|layout| layout.placeholders.as_slice());

    // Create sortable list with position keys
    let mut with_keys: Vec<(&PlaceholderFill, (f64, f64))> = fills
        .iter()
        .map(|fill| {
            let pos = placeholders
                .and_then(|phs| phs.iter().find(|p| p.name == fill.ph_name))
                .map_or((f64::MAX, f64::MAX), |ph| (ph.frame.y_pt, ph.frame.x_pt)); // Unknown placeholders go last
            (fill, pos)
        })
        .collect();

    // Sort by y-position, then x-position
    with_keys.sort_by(|a, b| {
        a.1.0
            .partial_cmp(&b.1.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.1.partial_cmp(&b.1.1).unwrap_or(std::cmp::Ordering::Equal))
    });

    with_keys.into_iter().map(|(fill, _)| fill).collect()
}

/// Render a placeholder fill using OOXML AST.
fn render_ph_fill_ooxml(
    fill: &PlaceholderFill,
    shape_ids: &mut ShapeIdAllocator,
    rels: &mut RelationshipManager,
    deck: &ExportContext,
    slide: &Slide,
    media_targets: &[String],
    table_style_id: Option<&str>,
) -> Option<Element> {
    // Look up placeholder by name to get type, idx, default styling, insets, and frame
    // ph.ph_type stores the actual OOXML type attribute (None = content placeholder with no type)
    let (ph_type, ph_idx, default_style, insets, ph_frame): (
        Option<String>,
        u32,
        Option<&PlaceholderDefaultStyle>,
        Option<TextBodyInsets>,
        Option<&Frame>,
    ) = slide
        .layout
        .and_then(|(_, l_idx)| deck.master.as_ref().map(|m| (m, l_idx)))
        .and_then(|(m, l_idx)| m.layouts.get(l_idx))
        .and_then(|layout| layout.placeholders.iter().find(|p| p.name == fill.ph_name))
        .map_or((None, 0, None, None, None), |ph| {
            // Use the actual placeholder type, styling, insets, and frame from the layout
            let insets = TextBodyInsets {
                left_pt: ph.inset_left_pt,
                top_pt: ph.inset_top_pt,
                right_pt: ph.inset_right_pt,
                bottom_pt: ph.inset_bottom_pt,
            };
            (
                ph.ph_type.clone(),
                ph.idx,
                ph.default_style.as_ref(),
                Some(insets),
                Some(&ph.frame),
            )
        });
    let inherit_body_list_style = deck
        .master
        .as_ref()
        .and_then(|master| master.body_style_levels.as_deref())
        .is_some_and(|levels: &[BodyLevelStyle]| !levels.is_empty());

    match &fill.content {
        Item::TextBox(tb) => Some(lower_textbox_for_placeholder_with_style(
            tb,
            shape_ids,
            rels,
            ph_type.as_deref(),
            ph_idx,
            PlaceholderTextStyleContext {
                template_style: default_style,
                insets,
                inherit_body_list_style,
            },
        )),
        Item::Picture(pic) => {
            let target = media_targets
                .get(pic.media_id)
                .map_or("../media/image1.png", std::string::String::as_str);
            Some(lower_picture_for_placeholder_with_type(
                pic,
                shape_ids,
                rels,
                target,
                ph_type.as_deref(),
                ph_idx,
                ph_frame,
            ))
        }
        Item::Table(tbl) => {
            // Where the table is drawn, else the placeholder's frame.
            let frame = if tbl.frame.w_pt > 0.0 {
                &tbl.frame
            } else {
                ph_frame.unwrap_or(&tbl.frame)
            };
            Some(lower_table_for_placeholder_with_type(
                tbl,
                shape_ids,
                rels,
                ph_type.as_deref(),
                ph_idx,
                table_style_id,
                frame,
            ))
        }
        _ => None,
    }
}

/// Create a slide-number placeholder using a minimal `slidenum` field override.
///
/// The surrounding footer chrome and styling belong to the template's own
/// master/layout XML. Emitting only the field here preserves that template
/// behavior instead of synthesizing new footer text in slide XML.
fn create_slide_number_placeholder(
    ph: &PlaceholderSpec,
    shape_ids: &mut ShapeIdAllocator,
) -> Element {
    let shape_id = shape_ids.allocate();
    Element::new(Some("p"), "sp")
        .with_child(
            p::nv_sp_pr(shape_id, &format!("Slide Number Placeholder {shape_id}"))
                .with_sp_locks(true)
                .with_ph_optional_type(p::ph_type_attr(&ph.kind), ph.idx)
                .build(),
        )
        .with_child(Element::empty(Some("p"), "spPr"))
        .with_child(slide_number_tx_body(shape_id))
}

fn slide_number_tx_body(shape_id: u32) -> Element {
    p::tx_body()
        .with_child(a::body_pr().build())
        .with_child(a::lst_style())
        .with_child(slide_number_paragraph(shape_id))
}

fn slide_number_paragraph(shape_id: u32) -> Element {
    a::p()
        .with_child(slide_number_field(shape_id))
        .with_child(a::end_para_r_pr("en-US"))
}

fn slide_number_field(shape_id: u32) -> Element {
    Element::new(Some("a"), "fld")
        .with_attr("id", field_id(shape_id, 0))
        .with_attr("type", "slidenum")
        .with_child(a::r_pr().lang("en-US").build())
        .with_child(a::t("1"))
}

fn create_footer_placeholder_with_content(
    ph: &PlaceholderSpec,
    shape_ids: &mut ShapeIdAllocator,
    txbody_xml: Option<&str>,
) -> Element {
    let shape_id = shape_ids.allocate();
    let ph_type_attr = p::ph_type_attr(&ph.kind);

    let mut nv_pr = Element::new(Some("p"), "nvPr");
    let mut ph_elem = Element::empty(Some("p"), "ph");
    if let Some(typ) = ph_type_attr {
        ph_elem = ph_elem.with_attr("type", typ);
    }
    if ph.idx > 0 {
        ph_elem = ph_elem.with_attr("idx", ph.idx.to_string());
    }
    nv_pr = nv_pr.with_child(ph_elem);

    let sp = Element::new(Some("p"), "sp")
        .with_child(
            Element::new(Some("p"), "nvSpPr")
                .with_child(
                    Element::empty(Some("p"), "cNvPr")
                        .with_attr("id", shape_id.to_string())
                        .with_attr("name", format!("Footer Placeholder {shape_id}")),
                )
                .with_child(Element::empty(Some("p"), "cNvSpPr").with_child(
                    Element::empty(Some("a"), "spLocks").with_attr("noGrp", "1"),
                ))
                .with_child(nv_pr),
        )
        .with_child(Element::empty(Some("p"), "spPr"));

    if let Some(txbody) = txbody_xml {
        sp.with_raw_xml(replace_field_guids(txbody, shape_id))
    } else {
        sp.with_child(
            Element::new(Some("p"), "txBody")
                .with_child(Element::empty(Some("a"), "bodyPr"))
                .with_child(Element::empty(Some("a"), "lstStyle"))
                .with_child(Element::new(Some("a"), "p").with_child(
                    Element::empty(Some("a"), "endParaRPr").with_attr("lang", "en-US"),
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::default_trait_access)]

    /// Field GUIDs derive from the owning shape id, so re-exporting the same
    /// deck yields identical XML and distinct shapes never collide.
    #[test]
    fn field_ids_are_deterministic_and_unique_per_shape() {
        let txbody = concat!(
            r#"<p:txBody><a:p>"#,
            r#"<a:fld id="{AAAA}" type="slidenum"><a:t>1</a:t></a:fld>"#,
            r#"<a:fld id="{BBBB}" type="datetime1"><a:t>x</a:t></a:fld>"#,
            r#"</a:p></p:txBody>"#,
        );
        let first = replace_field_guids(txbody, 7);
        assert_eq!(first, replace_field_guids(txbody, 7));
        assert!(first.contains(r#"id="{00000001-0000-4000-8000-000000070000}""#));
        assert!(first.contains(r#"id="{00000001-0000-4000-8000-000000070001}""#));
        assert!(!first.contains("AAAA") && !first.contains("BBBB"));
        assert_ne!(first, replace_field_guids(txbody, 8));
        assert_eq!(field_id(0x1234, 2), "{00000001-0000-4000-8000-000012340002}");
    }

    use super::*;
    use crate::model::{ImageFit, ParaAlign, Rgb, Size};
    use crate::output::ir::{
        Frame, Paragraph, Picture, TextBox, TextDirection, TextRun, TextStyle,
    };
    use crate::output::pptx::{
        LayoutSpec, MasterSpec, Media, PlaceholderDefaultStyle, PlaceholderKind,
        PlaceholderSpec, TemplatePassthrough, ThemeSpec,
    };

    fn create_test_deck() -> ExportContext {
        ExportContext {
            size_pt: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![],
            media: vec![],
            charts: vec![],
            theme: ThemeSpec::default(),
            master: None,
            template_source: None,
        }
    }

    fn footer_placeholder_spec(
        name: &str,
        kind: PlaceholderKind,
        idx: u32,
    ) -> PlaceholderSpec {
        let ph_type = match &kind {
            PlaceholderKind::SldNum => "sldNum",
            PlaceholderKind::Ftr => "ftr",
            PlaceholderKind::Dt => "dt",
            _ => "body",
        };

        PlaceholderSpec {
            name: name.to_string(),
            ph_type: Some(ph_type.to_string()),
            kind,
            idx,
            frame: Frame {
                x_pt: 40.0 + f64::from(idx),
                y_pt: 510.0,
                w_pt: 360.0,
                h_pt: 20.0,
            },
            default_style: None,
            levels: vec![],
            inset_left_pt: 0.0,
            inset_top_pt: 0.0,
            inset_right_pt: 0.0,
            inset_bottom_pt: 0.0,
        }
    }

    fn deck_with_footer_fixture(
        placeholders: Vec<PlaceholderSpec>,
        master_xml: &str,
        layout_xml: &str,
    ) -> ExportContext {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Footer Fixture".to_string(),
                placeholders,
            }],
            body_style_levels: None,
        });
        deck.template_source =
            Some(TemplateSource::Passthrough(Box::new(TemplatePassthrough {
                theme_xml: String::new(),
                master_xml: master_xml.to_string(),
                master_rels: String::new(),
                layout_xmls: vec![(
                    "ppt/slideLayouts/slideLayout1.xml".to_string(),
                    layout_xml.to_string(),
                )],
                layout_rels: Vec::new(),
                media_files: Vec::new(),
                tags_files: Vec::new(),
                table_styles_xml: None,
                default_table_style_id: None,
                default_layout: None,
                layout_files: Vec::new(),
                extra_parts: Vec::new(),
                extra_content_types: Vec::new(),
            })));
        deck
    }

    fn render_footer_fixture(deck: &ExportContext) -> String {
        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: Vec::new(),
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, deck, 2);
        xml
    }

    #[test]
    fn test_slide_xml_generation() {
        let deck = create_test_deck();
        let slide = Slide {
            name: None,
            notes: None,
            items: vec![Item::TextBox(TextBox {
                frame: Frame { x_pt: 100.0, y_pt: 100.0, w_pt: 200.0, h_pt: 50.0 },
                paragraphs: vec![Paragraph {
                    props: Default::default(),
                    runs: vec![TextRun {
                        text: "Hello".to_string(),
                        style: TextStyle::default(),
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
            })],
            layout: None,
            fills: vec![],
        };

        let (xml, rels, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("<p:sld"));
        assert!(xml.contains("<p:spTree>"));
        assert!(xml.contains("<a:t>Hello</a:t>"));
        assert!(rels.contains("<Relationships"));
        assert!(rels.contains("slideLayout1.xml"));
    }

    #[test]
    fn test_slide_with_hyperlink() {
        let deck = create_test_deck();
        let slide = Slide {
            name: None,
            notes: None,
            items: vec![Item::TextBox(TextBox {
                frame: Frame::default(),
                paragraphs: vec![Paragraph {
                    props: Default::default(),
                    runs: vec![TextRun {
                        text: "Link".to_string(),
                        style: TextStyle::default(),
                        hyperlink: Some(Hyperlink::Url(
                            "https://example.com".to_string(),
                        )),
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
            })],
            layout: None,
            fills: vec![],
        };

        let (xml, rels, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("<a:hlinkClick"));
        assert!(rels.contains("https://example.com"));
        assert!(rels.contains("TargetMode=\"External\""));
    }

    #[test]
    fn test_slide_number_placeholder_uses_generated_field_without_template_xml() {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Title and Content".to_string(),
                placeholders: vec![PlaceholderSpec {
                    name: "slide-number".to_string(),
                    ph_type: Some("sldNum".to_string()),
                    kind: PlaceholderKind::SldNum,
                    idx: 7,
                    frame: Frame { x_pt: 720.0, y_pt: 500.0, w_pt: 120.0, h_pt: 18.0 },
                    default_style: Some(PlaceholderDefaultStyle {
                        font: Some("Arial".to_string()),
                        size_pt: Some(10.0),
                        bold: Some(true),
                        italic: Some(false),
                        color: Some(Rgb { r: 12, g: 34, b: 56 }),
                        align: Some(ParaAlign::Right),
                        bullet_char: None,
                        bullet_font: None,
                        bullet_auto_num: None,
                    }),
                    levels: vec![],
                    inset_left_pt: 9.0,
                    inset_top_pt: 4.0,
                    inset_right_pt: 9.5,
                    inset_bottom_pt: 4.5,
                }],
            }],
            body_style_levels: None,
        });

        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: vec![PlaceholderFill {
                ph_name: "slide-number".to_string(),
                content: Item::FieldElement { field_type: "slidenum".to_string() },
            }],
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("<a:fld"));
        assert!(xml.contains("type=\"slidenum\""));
        assert!(!xml.contains("Arial"));
        assert!(!xml.contains("Page "));
        assert!(!xml.contains("Terms"));
        assert!(!xml.contains("algn=\"r\""));
        assert!(!xml.contains("lIns=\"114300\""));
    }

    #[test]
    fn test_slide_number_placeholder_copies_layout_footer_txbody_when_available() {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Title and Content".to_string(),
                placeholders: vec![PlaceholderSpec {
                    name: "slide-number".to_string(),
                    ph_type: Some("sldNum".to_string()),
                    kind: PlaceholderKind::SldNum,
                    idx: 12,
                    frame: Frame { x_pt: 720.0, y_pt: 500.0, w_pt: 120.0, h_pt: 18.0 },
                    default_style: None,
                    levels: vec![],
                    inset_left_pt: 0.0,
                    inset_top_pt: 0.0,
                    inset_right_pt: 0.0,
                    inset_bottom_pt: 0.0,
                }],
            }],
            body_style_levels: None,
        });
        deck.template_source = Some(TemplateSource::Passthrough(Box::new(TemplatePassthrough {
            theme_xml: String::new(),
            master_xml: String::new(),
            master_rels: String::new(),
            layout_xmls: vec![(
                "ppt/slideLayouts/slideLayout1.xml".to_string(),
                r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="6" name="Slide Number Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p>
            <a:r><a:rPr lang="en-US"/><a:t>Page </a:t></a:r>
            <a:fld id="{00000000-0000-4000-8000-000000000031}" type="slidenum">
              <a:rPr lang="en-US" smtClean="0"/>
              <a:t>‹#›</a:t>
            </a:fld>
            <a:r><a:rPr lang="en-US"/><a:t>  |  Terms &amp; Conditions</a:t></a:r>
          </a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#
                    .to_string(),
            )],
            layout_rels: Vec::new(),
            media_files: Vec::new(),
            tags_files: Vec::new(),
            table_styles_xml: None,
            default_table_style_id: None,
            default_layout: None,
            layout_files: Vec::new(),
            extra_parts: Vec::new(),
            extra_content_types: Vec::new(),
        })));

        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: vec![PlaceholderFill {
                ph_name: "slide-number".to_string(),
                content: Item::FieldElement { field_type: "slidenum".to_string() },
            }],
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("<a:fld"));
        assert!(xml.contains("type=\"slidenum\""));
        assert!(xml.contains("Page "));
        assert!(xml.contains("Terms &amp; Conditions"));
        assert_eq!(xml.matches("<a:fld").count(), 1);
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Regression fixture embeds master/layout OOXML for footer semantics.
    fn test_divider_layout_uses_master_footer_when_layout_sldnum_is_bare() {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Section Header".to_string(),
                placeholders: vec![
                    PlaceholderSpec {
                        name: "title".to_string(),
                        ph_type: Some("title".to_string()),
                        kind: PlaceholderKind::Title,
                        idx: 0,
                        frame: Frame { x_pt: 50.0, y_pt: 200.0, w_pt: 700.0, h_pt: 80.0 },
                        default_style: None,
                        levels: vec![],
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                    },
                    PlaceholderSpec {
                        name: "date".to_string(),
                        ph_type: Some("dt".to_string()),
                        kind: PlaceholderKind::Dt,
                        idx: 10,
                        frame: Frame {
                            x_pt: 560.0,
                            y_pt: 510.0,
                            w_pt: 180.0,
                            h_pt: 20.0,
                        },
                        default_style: None,
                        levels: vec![],
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                    },
                    PlaceholderSpec {
                        name: "footer".to_string(),
                        ph_type: Some("ftr".to_string()),
                        kind: PlaceholderKind::Ftr,
                        idx: 11,
                        frame: Frame {
                            x_pt: 260.0,
                            y_pt: 510.0,
                            w_pt: 220.0,
                            h_pt: 20.0,
                        },
                        default_style: None,
                        levels: vec![],
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                    },
                    PlaceholderSpec {
                        name: "slide-number".to_string(),
                        ph_type: Some("sldNum".to_string()),
                        kind: PlaceholderKind::SldNum,
                        idx: 12,
                        frame: Frame { x_pt: 40.0, y_pt: 510.0, w_pt: 360.0, h_pt: 20.0 },
                        default_style: None,
                        levels: vec![],
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                    },
                ],
            }],
            body_style_levels: None,
        });
        deck.template_source = Some(TemplateSource::Passthrough(Box::new(TemplatePassthrough {
            theme_xml: String::new(),
            master_xml:
                r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="6" name="Master Slide Number Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="sldNum"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p>
            <a:r><a:rPr lang="en-US"/><a:t>Page </a:t></a:r>
            <a:fld id="{00000000-0000-4000-8000-000000000031}" type="slidenum">
              <a:rPr lang="en-US" smtClean="0"/>
              <a:t>1</a:t>
            </a:fld>
            <a:r><a:rPr lang="en-US"/><a:t>  |  TERMS &amp; CONDITIONS</a:t></a:r>
          </a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldMaster>"#
                    .to_string(),
            master_rels: String::new(),
            layout_xmls: vec![(
                "ppt/slideLayouts/slideLayout1.xml".to_string(),
                r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
                              type="secHead">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="4" name="Date Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="dt" idx="10"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p>
            <a:fld id="{00000000-0000-4000-8000-000000000032}" type="datetimeFigureOut">
              <a:rPr lang="en-US"/>
              <a:t>12/31/99</a:t>
            </a:fld>
            <a:endParaRPr lang="en-US"/>
          </a:p>
        </p:txBody>
      </p:sp>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="5" name="Footer Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody>
      </p:sp>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="6" name="Slide Number Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p>
            <a:fld id="{00000000-0000-4000-8000-000000000033}" type="slidenum">
              <a:rPr lang="en-US"/>
              <a:t>1</a:t>
            </a:fld>
            <a:endParaRPr lang="en-US"/>
          </a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#
                    .to_string(),
            )],
            layout_rels: Vec::new(),
            media_files: Vec::new(),
            tags_files: Vec::new(),
            table_styles_xml: None,
            default_table_style_id: None,
            default_layout: None,
            layout_files: Vec::new(),
            extra_parts: Vec::new(),
            extra_content_types: Vec::new(),
        })));

        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: Vec::new(),
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("Page "));
        assert!(xml.contains("TERMS &amp; CONDITIONS"));
        assert!(xml.contains("type=\"sldNum\" idx=\"12\""));
        assert!(!xml.contains("datetimeFigureOut"));
        assert!(!xml.contains("12/31/99"));
        assert!(!xml.contains("type=\"dt\""));
        assert_eq!(xml.matches("type=\"slidenum\"").count(), 1);
        assert_eq!(xml.matches("TERMS &amp; CONDITIONS").count(), 1);
    }

    #[test]
    fn test_layout_visible_ftr_prevents_master_sldnum_footer_substitution() {
        let deck = deck_with_footer_fixture(
            vec![
                footer_placeholder_spec("footer", PlaceholderKind::Ftr, 11),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>MASTER COMBINED </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-000000000001}" type="slidenum"><a:t>1</a:t></a:fld>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>LAYOUT FOOTER</a:t></a:r></a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000002}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(xml.contains("LAYOUT FOOTER"));
        assert!(!xml.contains("MASTER COMBINED"));
        assert_eq!(xml.matches("type=\"slidenum\"").count(), 1);
    }

    #[test]
    fn test_empty_layout_sldnum_uses_master_sldnum_footer_substitution() {
        let deck = deck_with_footer_fixture(
            vec![footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12)],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>Page </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-000000000010}" type="slidenum"><a:t>1</a:t></a:fld>
      <a:r><a:t> | MASTER EMPTY-FALLBACK</a:t></a:r>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(xml.contains("MASTER EMPTY-FALLBACK"));
        assert!(xml.contains("type=\"sldNum\" idx=\"12\""));
        assert_eq!(xml.matches("type=\"slidenum\"").count(), 1);
    }

    #[test]
    fn test_visible_date_text_is_preserved_during_master_sldnum_footer_substitution() {
        let deck = deck_with_footer_fixture(
            vec![
                footer_placeholder_spec("date", PlaceholderKind::Dt, 10),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>Page </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-000000000003}" type="slidenum"><a:t>1</a:t></a:fld>
      <a:r><a:t> | MASTER FOOTER</a:t></a:r>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Date"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="dt" idx="10"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Q1 2026</a:t></a:r></a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000004}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(xml.contains("Q1 2026"));
        assert!(xml.contains("MASTER FOOTER"));
        assert!(xml.contains("type=\"dt\""));
        assert_eq!(xml.matches("type=\"slidenum\"").count(), 1);
    }

    /// Regression: a layout's auto-date placeholder must never be
    /// inherited onto a slide, even on a content layout (has a body
    /// placeholder) that satisfies the master-sldNum-footer trigger. The
    /// converter previously scoped date suppression to divider-style layouts,
    /// which leaked a rendered date onto content pages. The master footer
    /// substitution and slide number are unaffected.
    #[test]
    fn test_auto_date_is_suppressed_on_content_layouts() {
        let body_spec = PlaceholderSpec {
            name: "body".to_string(),
            ph_type: Some("body".to_string()),
            kind: PlaceholderKind::Body,
            idx: 1,
            frame: Frame { x_pt: 50.0, y_pt: 100.0, w_pt: 700.0, h_pt: 350.0 },
            default_style: None,
            levels: vec![],
            inset_left_pt: 0.0,
            inset_top_pt: 0.0,
            inset_right_pt: 0.0,
            inset_bottom_pt: 0.0,
        };
        let deck = deck_with_footer_fixture(
            vec![
                body_spec,
                footer_placeholder_spec("date", PlaceholderKind::Dt, 10),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>Page </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-000000000005}" type="slidenum"><a:t>1</a:t></a:fld>
      <a:r><a:t> | MASTER FOOTER</a:t></a:r>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Date"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="dt" idx="10"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000006}" type="datetimeFigureOut"><a:t>3/12/2026</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000007}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(
            xml.contains("MASTER FOOTER"),
            "master sldNum footer should still substitute on the bare sldNum"
        );
        assert!(
            !xml.contains("type=\"dt\""),
            "auto-date placeholder must be suppressed on every layout"
        );
        assert!(
            !xml.contains("datetimeFigureOut"),
            "the layout's auto-date field must not leak onto the slide"
        );
        assert!(
            !xml.contains("3/12/2026"),
            "the rendered date must not leak onto the slide"
        );
    }

    /// Regression: the auto-date leak. A cover/section
    /// page whose master sldNum is bare (no combined footer, so the
    /// master-sldNum substitution trigger never fires) used to copy the
    /// layout's auto-date onto the slide via the general visible-content path,
    /// rendering "12/31/99" bottom-right. The date must be dropped while the
    /// page-number line (`Page ` + slidenum field) keeps rendering.
    #[test]
    fn test_auto_date_dropped_but_page_number_kept_without_master_trigger() {
        let deck = deck_with_footer_fixture(
            vec![
                footer_placeholder_spec("title", PlaceholderKind::Title, 0),
                footer_placeholder_spec("date", PlaceholderKind::Dt, 10),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            // Bare master sldNum (field only, no literal): the substitution
            // trigger stays off, so this is the unguarded path.
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:fld id="{00000000-0000-4000-8000-000000000020}" type="slidenum"><a:t>1</a:t></a:fld>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Date"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="dt" idx="10"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000021}" type="datetimeFigureOut"><a:t>12/31/99</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:r><a:t>Page </a:t></a:r>
        <a:fld id="{00000000-0000-4000-8000-000000000022}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(!xml.contains("12/31/99"), "the rendered date must not leak");
        assert!(!xml.contains("datetimeFigureOut"), "no auto-date field on the slide");
        assert!(!xml.contains("type=\"dt\""), "no date placeholder on the slide");
        // Page numbers must survive.
        assert!(xml.contains("Page "), "the page-number line must keep rendering");
        assert!(
            xml.contains("type=\"sldNum\""),
            "the slide-number placeholder must survive"
        );
        assert_eq!(xml.matches("type=\"slidenum\"").count(), 1, "one slide-number field");
    }

    /// Regression: a ftr placeholder whose only visible content is a field
    /// (e.g. a manual slidenum embedded in ftr) is "visible" to the user and
    /// must block master-sldNum-footer substitution, even though it has no
    /// literal text outside fields.
    #[test]
    fn test_field_only_ftr_prevents_master_sldnum_footer_substitution() {
        let deck = deck_with_footer_fixture(
            vec![
                footer_placeholder_spec("footer", PlaceholderKind::Ftr, 11),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>Page </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-000000000008}" type="slidenum"><a:t>1</a:t></a:fld>
      <a:r><a:t> | MASTER COMBINED</a:t></a:r>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-000000000009}" type="datetimeFigureOut"><a:t>3/12/2026</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-00000000000A}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(
            !xml.contains("MASTER COMBINED"),
            "field-only ftr is still visible — master sldNum footer must not substitute"
        );
        assert!(
            xml.contains("type=\"ftr\""),
            "field-only ftr placeholder must still render"
        );
    }

    /// Regression: auto-date suppression no longer depends on
    /// layout classification, so a layout carrying an exotic placeholder type
    /// (`PlaceholderKind::Custom(_)` — media, chart, diagram, clipArt, obj,
    /// etc.) still drops its inherited auto-date. The master-sldNum
    /// substitution is unaffected.
    #[test]
    fn test_auto_date_is_suppressed_on_custom_placeholder_layouts() {
        let custom_spec = PlaceholderSpec {
            name: "media".to_string(),
            ph_type: Some("media".to_string()),
            kind: PlaceholderKind::Custom("media".to_string()),
            idx: 1,
            frame: Frame { x_pt: 50.0, y_pt: 100.0, w_pt: 700.0, h_pt: 350.0 },
            default_style: None,
            levels: vec![],
            inset_left_pt: 0.0,
            inset_top_pt: 0.0,
            inset_right_pt: 0.0,
            inset_bottom_pt: 0.0,
        };
        let deck = deck_with_footer_fixture(
            vec![
                custom_spec,
                footer_placeholder_spec("date", PlaceholderKind::Dt, 10),
                footer_placeholder_spec("slide-number", PlaceholderKind::SldNum, 12),
            ],
            r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree><p:sp>
    <p:nvSpPr><p:cNvPr id="1" name="Master Slide Number"/><p:cNvSpPr/>
      <p:nvPr><p:ph type="sldNum"/></p:nvPr>
    </p:nvSpPr>
    <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
      <a:r><a:t>Page </a:t></a:r>
      <a:fld id="{00000000-0000-4000-8000-00000000000B}" type="slidenum"><a:t>1</a:t></a:fld>
      <a:r><a:t> | MASTER FOOTER</a:t></a:r>
    </a:p></p:txBody>
  </p:sp></p:spTree></p:cSld>
</p:sldMaster>"#,
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Date"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="dt" idx="10"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-00000000000C}" type="datetimeFigureOut"><a:t>3/12/2026</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="3" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum" idx="12"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p>
        <a:fld id="{00000000-0000-4000-8000-00000000000D}" type="slidenum"><a:t>1</a:t></a:fld>
      </a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#,
        );

        let xml = render_footer_fixture(&deck);

        assert!(
            xml.contains("MASTER FOOTER"),
            "master sldNum footer should still substitute on the bare sldNum"
        );
        assert!(
            !xml.contains("type=\"dt\""),
            "auto-date must be suppressed even when the layout has a Custom(_) placeholder"
        );
        assert!(
            !xml.contains("datetimeFigureOut"),
            "the layout's auto-date field must not leak onto the slide"
        );
        assert!(
            !xml.contains("3/12/2026"),
            "the rendered date must not leak onto the slide"
        );
    }

    #[test]
    fn test_empty_footer_placeholder_is_omitted_when_layout_txbody_is_empty() {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Title and Content".to_string(),
                placeholders: vec![PlaceholderSpec {
                    name: "footer".to_string(),
                    ph_type: Some("ftr".to_string()),
                    kind: PlaceholderKind::Ftr,
                    idx: 11,
                    frame: Frame { x_pt: 10.0, y_pt: 500.0, w_pt: 120.0, h_pt: 18.0 },
                    default_style: None,
                    levels: vec![],
                    inset_left_pt: 0.0,
                    inset_top_pt: 0.0,
                    inset_right_pt: 0.0,
                    inset_bottom_pt: 0.0,
                }],
            }],
            body_style_levels: None,
        });
        deck.template_source = Some(TemplateSource::Passthrough(Box::new(TemplatePassthrough {
            theme_xml: String::new(),
            master_xml: String::new(),
            master_rels: String::new(),
            layout_xmls: vec![(
                "ppt/slideLayouts/slideLayout1.xml".to_string(),
                r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="6" name="Footer Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p><a:endParaRPr lang="en-US"/></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#
                    .to_string(),
            )],
            layout_rels: Vec::new(),
            media_files: Vec::new(),
            tags_files: Vec::new(),
            table_styles_xml: None,
            default_table_style_id: None,
            default_layout: None,
            layout_files: Vec::new(),
            extra_parts: Vec::new(),
            extra_content_types: Vec::new(),
        })));

        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: Vec::new(),
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(!xml.contains("type=\"ftr\""));
        assert!(!xml.contains("Footer Placeholder"));
    }

    #[test]
    fn test_nonempty_footer_placeholder_is_preserved_from_layout_xml() {
        let mut deck = create_test_deck();
        deck.master = Some(MasterSpec {
            name: "Master".to_string(),
            background: None,
            fixed: Vec::new(),
            layouts: vec![LayoutSpec {
                name: "Title and Content".to_string(),
                placeholders: vec![PlaceholderSpec {
                    name: "footer".to_string(),
                    ph_type: Some("ftr".to_string()),
                    kind: PlaceholderKind::Ftr,
                    idx: 11,
                    frame: Frame { x_pt: 10.0, y_pt: 500.0, w_pt: 120.0, h_pt: 18.0 },
                    default_style: None,
                    levels: vec![],
                    inset_left_pt: 0.0,
                    inset_top_pt: 0.0,
                    inset_right_pt: 0.0,
                    inset_bottom_pt: 0.0,
                }],
            }],
            body_style_levels: None,
        });
        deck.template_source = Some(TemplateSource::Passthrough(Box::new(TemplatePassthrough {
            theme_xml: String::new(),
            master_xml: String::new(),
            master_rels: String::new(),
            layout_xmls: vec![(
                "ppt/slideLayouts/slideLayout1.xml".to_string(),
                r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="6" name="Footer Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p><a:r><a:rPr lang="en-US"/><a:t>Terms &amp; Conditions</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#
                    .to_string(),
            )],
            layout_rels: Vec::new(),
            media_files: Vec::new(),
            tags_files: Vec::new(),
            table_styles_xml: None,
            default_table_style_id: None,
            default_layout: None,
            layout_files: Vec::new(),
            extra_parts: Vec::new(),
            extra_content_types: Vec::new(),
        })));

        let slide = Slide {
            name: None,
            notes: None,
            items: Vec::new(),
            layout: Some((0, 0)),
            fills: Vec::new(),
        };

        let (xml, _, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("type=\"ftr\""));
        assert!(xml.contains("Terms &amp; Conditions"));
    }

    #[test]
    fn test_slide_with_image() {
        let png_data = vec![0x89, 0x50, 0x4E, 0x47]; // PNG magic bytes
        let deck = ExportContext {
            size_pt: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![],
            media: vec![Media::Png(png_data)],
            charts: vec![],
            theme: ThemeSpec::default(),
            master: None,
            template_source: None,
        };

        let slide = Slide {
            name: None,
            notes: None,
            items: vec![Item::Picture(Picture {
                frame: Frame { x_pt: 100.0, y_pt: 100.0, w_pt: 200.0, h_pt: 150.0 },
                media_id: 0,
                fit: ImageFit::Stretch,
                natural_w_pt: None,
                natural_h_pt: None,
                alt: Some("Test image".to_string()),
                rotation_deg: 0.0,
            })],
            layout: None,
            fills: vec![],
        };

        let (xml, rels, _) = slide_xml_and_rels(&slide, &deck, 2);

        assert!(xml.contains("<p:pic>"));
        assert!(xml.contains("<p:blipFill>"));
        assert!(xml.contains("r:embed="));
        assert!(rels.contains("image1.png"));
    }

    /// Regression: the walker must not panic on malformed XML. The
    /// `saturating_sub` defense on `txbody_depth` (in `slide_writer.rs`)
    /// keeps the depth counter from wrapping to `usize::MAX` if our walker
    /// logic ever miscounts. In practice `quick_xml`'s strict end-tag
    /// pairing typically aborts the parse before our defense activates,
    /// so an unmatched end tag like `</a:r></a:r>` just produces zero
    /// entries — but the walker must terminate cleanly rather than panic
    /// or hang. This is a smoke test; the `saturating_sub` branch itself
    /// is not directly exercised here because `quick_xml` errors out first.
    /// The defense is true insurance against internal walker miscounting
    /// bugs, not external malformed input.
    #[test]
    fn extract_footer_txbody_does_not_panic_on_unmatched_end_tag() {
        let xml = r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                                  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="1" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody>
        <a:bodyPr/>
        <a:lstStyle/>
        <a:p><a:r><a:t>Confidential</a:t></a:r></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#;

        // Should return cleanly — no panic, no hang, no wrap-induced
        // infinite loop. Number of entries depends on how `quick_xml`
        // tolerates the malformed input; we only assert termination.
        let _entries = extract_footer_txbody_entries_from_xml(xml);
    }

    /// Regression: even if a template uses a non-`p:` `PresentationML`
    /// prefix on its `txBody`, the extractor must coerce the outer tag back
    /// to `p:` because the slide root emitted by `p::sld()` only declares
    /// `xmlns:p`. Preserving the source prefix faithfully would yield an
    /// undeclared-namespace error when the captured `txBody` is pasted into
    /// the slide. Inner drawingml (`a:*`) tags pass through unchanged — the
    /// schema doesn't allow `PresentationML` children inside `txBody`, so
    /// the only element needing coercion is the outer `txBody` itself.
    #[test]
    fn extract_footer_txbody_coerces_non_p_namespace_prefix_to_p() {
        let xml = r#"<pml:sldLayout xmlns:pml="http://schemas.openxmlformats.org/presentationml/2006/main"
                                    xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <pml:cSld><pml:spTree>
    <pml:sp>
      <pml:nvSpPr><pml:cNvPr id="1" name="Footer"/><pml:cNvSpPr/>
        <pml:nvPr><pml:ph type="ftr" idx="11"/></pml:nvPr>
      </pml:nvSpPr>
      <pml:txBody>
        <a:bodyPr/>
        <a:lstStyle/>
        <a:p><a:r><a:t>Confidential</a:t></a:r></a:p>
      </pml:txBody>
    </pml:sp>
  </pml:spTree></pml:cSld>
</pml:sldLayout>"#;

        let entries = extract_footer_txbody_entries_from_xml(xml);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].ph_type, "ftr");
        assert!(
            entries[0].txbody_xml.starts_with("<p:txBody"),
            "outer txBody open tag must be coerced to <p:txBody> to match the slide root's xmlns:p declaration; got: {}",
            entries[0].txbody_xml
        );
        assert!(
            entries[0].txbody_xml.contains("</p:txBody>"),
            "outer txBody close tag must also use the <p:> prefix to match the open; got: {}",
            entries[0].txbody_xml
        );
        assert!(
            !entries[0].txbody_xml.contains("pml:"),
            "no stray <pml:> prefix should leak into the captured txBody; got: {}",
            entries[0].txbody_xml
        );
        // Inner drawingml tags pass through with their `a:` prefix — they
        // are correctly namespaced for the slide root's xmlns:a declaration.
        assert!(
            entries[0].txbody_xml.contains("<a:p>")
                && entries[0].txbody_xml.contains("<a:r>"),
            "inner drawingml tags must keep their `a:` prefix; got: {}",
            entries[0].txbody_xml
        );
        assert!(
            entries[0].txbody_xml.contains("Confidential"),
            "captured txBody must still contain the inner text"
        );
    }

    #[test]
    fn extract_footer_txbody_preserves_custom_namespace_used_by_descendant() {
        let xml = r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                                  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="1" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody xmlns:cust="urn:typst-pptx:test-extension">
        <a:bodyPr/>
        <a:lstStyle/>
        <a:p>
          <a:r><a:t>Confidential</a:t></a:r>
          <a:extLst><a:ext uri="{CUSTOM}"><cust:stamp cust:kind="footer"/></a:ext></a:extLst>
        </a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#;

        let entries = extract_footer_txbody_entries_from_xml(xml);

        assert_eq!(entries.len(), 1);
        assert!(
            entries[0]
                .txbody_xml
                .contains("xmlns:cust=\"urn:typst-pptx:test-extension\""),
            "custom namespace declaration must stay with copied txBody; got: {}",
            entries[0].txbody_xml
        );
        assert!(
            entries[0].txbody_xml.contains("<cust:stamp")
                && entries[0].txbody_xml.contains("cust:kind=\"footer\""),
            "custom-prefixed descendant must remain unchanged; got: {}",
            entries[0].txbody_xml
        );
    }

    #[test]
    fn extract_footer_txbody_keeps_references() {
        let xml = r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                                  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="1" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody>
        <a:bodyPr/>
        <a:p><a:r><a:t>R &amp; D &#8211; draft</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#;

        let entries = extract_footer_txbody_entries_from_xml(xml);

        assert_eq!(entries.len(), 1);
        assert!(
            entries[0].txbody_xml.contains("<a:t>R &amp; D \u{2013} draft</a:t>"),
            "text around references must survive; got: {}",
            entries[0].txbody_xml
        );
        assert!(footer_txbody_has_literal_text_outside_fields("<a:t>&amp;</a:t>"));
        assert!(footer_txbody_has_visible_content("<a:t>&#8211;</a:t>"));
    }

    #[test]
    fn extract_footer_txbody_escapes_attributes_once() {
        let xml = r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                                  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="1" name="Footer"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="ftr" idx="11"/></p:nvPr>
      </p:nvSpPr>
      <p:txBody>
        <a:bodyPr/>
        <a:p><a:r><a:rPr lang="en-US"><a:latin typeface="R&amp;D &quot;Sans&quot;"/></a:rPr><a:t>x</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldLayout>"#;

        let entries = extract_footer_txbody_entries_from_xml(xml);

        assert_eq!(entries.len(), 1);
        let txbody = &entries[0].txbody_xml;
        assert!(
            txbody.contains(r#"typeface="R&amp;D &quot;Sans&quot;""#),
            "attributes must be escaped once; got: {txbody}"
        );
        assert!(!txbody.contains("&amp;amp;"), "{txbody}");
    }
}
