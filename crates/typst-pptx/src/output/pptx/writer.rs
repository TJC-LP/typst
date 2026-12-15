//! PPTX file orchestration and ZIP assembly.

use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::io::{Seek, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime};

use super::export_context::ExportContext;
use super::export_package::PreparedPptxExport;
use super::master_layout_writer::{layouts_write_all, master_and_rels, media_names};
use super::notes::{self, NotesPlan};
use super::slide_writer::slide_xml_and_rels_with_notes;
use super::template_types::{TemplatePassthrough, TemplateSource};
use super::templates;
use crate::model::{DeckModel, Size};
use crate::options::ExportOptions;
use crate::output::ooxml::serialize::xml_chars;

/// Strip UTF-8 BOM (EF BB BF) from XML strings sourced from template files.
/// OOXML parsers (including `PowerPoint`) flag BOM-prefixed XML parts as corrupt.
fn strip_bom(s: &str) -> &str {
    s.strip_prefix('\u{FEFF}').unwrap_or(s)
}

/// Strip empty `<p:timing/>` elements from passthrough XML.
///
/// Some POTX templates contain `<p:timing/>` (self-closing, no children) in
/// slide layouts and masters.  `PowerPoint` silently repairs these by removing
/// them, triggering the repair dialog.  We proactively strip them here.
fn strip_empty_timing(xml: &str) -> String {
    // Handle self-closing: <p:timing/>, <p:timing />, <p:timing  />, etc.
    let mut result = String::with_capacity(xml.len());
    let mut remaining = xml;
    while let Some(start) = remaining.find("<p:timing") {
        result.push_str(&remaining[..start]);
        let after_tag = &remaining[start + "<p:timing".len()..];
        // Self-closing variant: optional whitespace then />
        let trimmed = after_tag.trim_start();
        if let Some(stripped) = trimmed.strip_prefix("/>") {
            remaining = stripped;
            continue;
        }
        // Open+close variant: > then optional whitespace then </p:timing>
        if let Some(after_gt) = trimmed.strip_prefix('>')
            && let Some(close) = after_gt.find("</p:timing>")
        {
            let between = &after_gt[..close];
            if between.trim().is_empty() {
                remaining = &after_gt[close + "</p:timing>".len()..];
                continue;
            }
        }
        // Not empty timing — keep the tag start and continue scanning after it
        result.push_str(&remaining[start..start + "<p:timing".len()]);
        remaining = after_tag;
    }
    result.push_str(remaining);
    result
}

/// Ensure `grpSpPr/xfrm` has the required `chOff` and `chExt` child elements.
///
/// The OOXML spec requires the group shape transform (`p:grpSpPr/a:xfrm`) to
/// contain `a:chOff` and `a:chExt` in addition to `a:off` and `a:ext`.  Some
/// template POTX files omit these, causing `PowerPoint`
/// to show a repair dialog on every open.  This function patches the XML if
/// the elements are missing.
fn ensure_grp_sp_pr_ch_elements(xml: &str) -> String {
    // Fast path: already has chOff (most templates are correct).
    if xml.contains("chOff") {
        return xml.to_owned();
    }
    // The off/ext values are always (0,0) for master/layout grpSpPr.
    // Insert chOff + chExt immediately before the closing </a:xfrm></p:grpSpPr>.
    xml.replace(
        "</a:xfrm></p:grpSpPr>",
        r#"<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#,
    )
}

/// Collect unique media file extensions from both deck media and template passthrough.
///
/// Returned sorted: the order feeds `[Content_Types].xml`, so it must be
/// deterministic for reproducible packages.
fn collect_media_extensions(deck: &ExportContext) -> Vec<String> {
    let mut extensions: std::collections::BTreeSet<String> = deck
        .media
        .iter()
        .map(|media| media.extension().to_ascii_lowercase())
        .collect();
    if let Some(TemplateSource::Passthrough(ref pt)) = deck.template_source {
        for (path, _) in &pt.media_files {
            if let Some(ext) = std::path::Path::new(path).extension() {
                extensions.insert(ext.to_string_lossy().to_lowercase());
            }
        }
    }
    extensions.into_iter().collect()
}

/// Where the template's tags parts go in the export.
///
/// `PowerPoint` expects a tags part to belong to one slide, layout or master:
/// a package where several layouts point at the same tags part opens with a
/// repair prompt, though it validates against the schema. Every tags
/// relationship of the master and the layouts therefore gets its own copy of
/// the part it names, numbered from 1: the master's first, then each
/// layout's by layout number, so a template whose tags parts aren't shared
/// keeps its numbering. Tags parts that no relationship names are left out.
/// Every other relationship is kept as the template wrote it.
#[derive(Default)]
struct TagPlan {
    /// The tags parts to write: `(new package path, template package path)`.
    parts: Vec<(String, String)>,
    /// For each owning part (its package path), the new target of each of
    /// its tags relationships, by relationship id.
    targets: HashMap<String, HashMap<String, String>>,
}

impl TagPlan {
    fn new_paths(&self) -> HashSet<String> {
        self.parts.iter().map(|(path, _)| path.clone()).collect()
    }

    fn targets_of(&self, owner: &str) -> Option<&HashMap<String, String>> {
        self.targets.get(owner)
    }
}

struct PackageScaffoldContext<'a> {
    deck: &'a ExportContext,
    opts: &'a ExportOptions,
    size: Size,
    layout_count: usize,
    tags: &'a TagPlan,
    extra_ext_refs: &'a [&'a str],
    notes: Option<&'a NotesPlan>,
}

const MASTER_PATH: &str = "ppt/slideMasters/slideMaster1.xml";
pub(super) const TAGS_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tags";

/// Plan one tags part per tags relationship for template passthrough mode.
fn plan_tags(deck: &ExportContext) -> TagPlan {
    let Some(TemplateSource::Passthrough(ref pt)) = deck.template_source else {
        return TagPlan::default();
    };
    let sources: HashSet<&str> =
        pt.tags_files.iter().map(|(path, _)| path.as_str()).collect();
    let rels_map: HashMap<&str, &str> = pt
        .layout_rels
        .iter()
        .map(|(filename, content)| (filename.as_str(), content.as_str()))
        .collect();

    // Archive order is whatever the template's writer chose: number by
    // layout number instead.
    let mut layouts: Vec<&str> =
        pt.layout_xmls.iter().map(|(filename, _)| filename.as_str()).collect();
    layouts.sort_by_key(|filename| (part_number(filename), *filename));
    let mut owners: Vec<(String, &str)> =
        vec![(MASTER_PATH.to_string(), &pt.master_rels)];
    for filename in layouts {
        if let Some(rels) = rels_map.get(format!("{filename}.rels").as_str()) {
            owners.push((format!("ppt/slideLayouts/{filename}"), rels));
        }
    }

    let mut plan = TagPlan::default();
    for (owner, rels) in owners {
        let dir = owner.rsplit_once('/').map_or("", |(dir, _)| dir);
        for rel in relationships(strip_bom(rels)) {
            if rel.rel_type != TAGS_REL_TYPE || rel.external {
                continue;
            }
            let source = resolve_part_path(dir, &rel.target);
            if !sources.contains(source.as_str()) {
                continue;
            }
            let name = format!("tag{}.xml", plan.parts.len() + 1);
            plan.parts.push((format!("ppt/tags/{name}"), source));
            plan.targets
                .entry(owner.clone())
                .or_default()
                .insert(rel.id.clone(), format!("../tags/{name}"));
        }
    }
    plan
}

/// The number in a part's file name (`slideLayout12.xml` is 12), if any.
fn part_number(filename: &str) -> Option<u32> {
    let stem = filename.strip_suffix(".xml").unwrap_or(filename);
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    stem[stem.len() - digits..].parse().ok()
}

/// One `<Relationship>` of a relationships part.
pub(super) struct Relationship {
    /// Byte range of the element's opening tag in the part.
    span: std::ops::Range<usize>,
    pub(super) id: String,
    pub(super) rel_type: String,
    pub(super) target: String,
    /// Byte range of the `Target` attribute's value in the part.
    target_span: std::ops::Range<usize>,
    pub(super) external: bool,
}

/// The `<Relationship>` elements of a relationships part, in document order.
pub(super) fn relationships(xml: &str) -> Vec<Relationship> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = xml[from..].find("<Relationship") {
        let start = from + found;
        let after = start + "<Relationship".len();
        let Some(len) = xml[after..].find('>') else { break };
        let end = after + len + 1;
        from = end;
        // `<Relationships ...>` is the root, not a relationship.
        if !xml[after..].starts_with(|c: char| c.is_ascii_whitespace() || c == '/') {
            continue;
        }
        let mut rel = Relationship {
            span: start..end,
            id: String::new(),
            rel_type: String::new(),
            target: String::new(),
            target_span: 0..0,
            external: false,
        };
        for (name, value) in attributes(&xml[after..end], after) {
            let text = xml[value.clone()].to_string();
            match name {
                "Id" => rel.id = text,
                "Type" => rel.rel_type = text,
                "Target" => {
                    rel.target = text;
                    rel.target_span = value;
                }
                "TargetMode" => rel.external = text == "External",
                _ => {}
            }
        }
        out.push(rel);
    }
    out
}

/// The attributes of an element's opening tag (`tag` starts after the
/// element name, at byte `offset` of the part): each name with the byte range
/// of its value in the part.
fn attributes(tag: &str, offset: usize) -> Vec<(&str, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut rest = 0;
    while let Some(eq) = tag[rest..].find('=') {
        let eq = rest + eq;
        let name = tag[rest..eq].trim();
        let after = tag[eq + 1..].trim_start();
        let value_start = tag.len() - after.len();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(len) = tag[value_start + 1..].find(quote) else { break };
        let value = value_start + 1..value_start + 1 + len;
        out.push((name, offset + value.start..offset + value.end));
        rest = value.end + 1;
    }
    out
}

/// The package path a relationship target names, from the owning part's
/// folder (`ppt/slideLayouts`).
pub(super) fn resolve_part_path(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let (base, target) = match target.strip_prefix('/') {
        Some(absolute) => ("", absolute),
        None => (dir, target),
    };
    for part in base.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// A relationships part with the targets of the relationships in `targets`
/// (by id) replaced; every other byte is kept.
fn retarget_relationships(
    xml: &str,
    targets: Option<&HashMap<String, String>>,
) -> String {
    let Some(targets) = targets.filter(|targets| !targets.is_empty()) else {
        return xml.to_string();
    };
    let mut out = String::with_capacity(xml.len());
    let mut copied = 0;
    for rel in relationships(xml) {
        let Some(target) = targets.get(&rel.id) else { continue };
        debug_assert!(rel.span.contains(&rel.target_span.start));
        out.push_str(&xml[copied..rel.target_span.start]);
        out.push_str(target);
        copied = rel.target_span.end;
    }
    out.push_str(&xml[copied..]);
    out
}

/// Export an already-lowered export context to a PPTX file.
///
/// # Errors
/// Returns an error if ZIP writing, XML generation, or media embedding fails.
#[allow(clippy::too_many_lines)]
pub(super) fn export_pptx<W: Write + Seek>(
    deck: &ExportContext,
    opts: &ExportOptions,
    out: W,
) -> Result<()> {
    let size = if let Some((w, h)) = opts.slide_size_pt {
        Size { w_pt: w, h_pt: h }
    } else {
        deck.size_pt
    };
    let mut zip = zip::ZipWriter::new(out);
    // A fixed timestamp keeps the output reproducible.
    let base = SimpleFileOptions::default().last_modified_time(DateTime::default());
    let deflated = base.compression_method(CompressionMethod::Deflated);
    let stored = base.compression_method(CompressionMethod::Stored);
    let layout_count = deck.master.as_ref().map_or(1, |m| m.layouts.len());

    let extra_extensions = collect_media_extensions(deck);
    let extra_ext_refs: Vec<&str> =
        extra_extensions.iter().map(std::string::String::as_str).collect();

    let tags = plan_tags(deck);
    let notes = NotesPlan::new(deck);
    let scaffold = PackageScaffoldContext {
        deck,
        opts,
        size,
        layout_count,
        tags: &tags,
        extra_ext_refs: &extra_ext_refs,
        notes: notes.as_ref(),
    };
    write_package_scaffold(&mut zip, &scaffold, deflated)?;

    // Master + Layouts
    let mut global_shape_id: u32 = 2;
    write_master_and_layouts(
        &mut zip,
        deck,
        size,
        stored,
        deflated,
        &tags,
        &mut global_shape_id,
    )?;

    // Media, named clear of the template's media
    write_deck_media(&mut zip, deck, stored)?;

    // Charts
    write_deck_charts(&mut zip, deck, deflated)?;

    // Slides
    write_deck_slides(&mut zip, deck, notes.as_ref(), global_shape_id, deflated)?;

    // Speaker notes
    if let Some(notes) = &notes {
        write_deck_notes(&mut zip, deck, notes, size, deflated)?;
    }

    zip.finish()?;
    Ok(())
}

/// Export a `DeckModel` to a PPTX file.
///
/// This is the forward redesign seam for export. The current implementation
/// still lowers through exporter-local IR slide/item types, so it supports only
/// the subset of model data that can be reconstructed without deeper writer
/// refactoring.
///
/// # Errors
/// Returns an error if the `DeckModel` still depends on export-only artifacts
/// that have not yet moved out of the legacy `DeckIR` path, or if ZIP writing
/// / XML generation fails.
pub fn export_deck_model<W: Write + Seek>(
    model: &DeckModel,
    opts: &ExportOptions,
    out: W,
) -> Result<()> {
    let deck = ExportContext::from_model(model)?;
    export_pptx(&deck, opts, out)
}

/// Export an already-prepared PPTX package to a final `.pptx` file.
///
/// This is the advanced export seam after template artifacts and staged media
/// / chart payloads have already been assembled into `PreparedPptxExport`.
/// During the current transition it still lowers through exporter-local IR
/// slide/item types, but it bypasses model-side reconstruction and is the
/// intended boundary for tests and callers that already own prepared export
/// state.
///
/// # Errors
/// Returns an error if staged payloads or template artifacts are inconsistent,
/// or if ZIP writing / XML generation fails.
pub fn export_prepared_deck_model<W: Write + Seek>(
    package: &PreparedPptxExport,
    opts: &ExportOptions,
    out: W,
) -> Result<()> {
    let deck = ExportContext::from_prepared_export(package)?;
    export_pptx(&deck, opts, out)
}

/// Writes one part of the package. Every part the package holds is written
/// here, so this is where an XML part loses the characters XML 1.0 has no
/// place for ([`xml_chars`]): text from the document may carry control
/// characters, in a run, a table cell, a chart's labels or a layout's name.
fn write_zip_part<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    path: &str,
    data: &[u8],
    options: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(path, options)?;
    if path.ends_with(".xml") || path.ends_with(".rels") {
        zip.write_all(&xml_chars(data))?;
    } else {
        zip.write_all(data)?;
    }
    Ok(())
}

fn write_package_scaffold<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    scaffold: &PackageScaffoldContext<'_>,
    deflated: SimpleFileOptions,
) -> Result<()> {
    let (layout_files, template_types): (Vec<String>, &[(String, String)]) =
        match &scaffold.deck.template_source {
            Some(TemplateSource::Passthrough(pt)) => (
                pt.layout_xmls.iter().map(|(file, _)| file.clone()).collect(),
                pt.extra_content_types.as_slice(),
            ),
            _ => (
                (1..=scaffold.layout_count)
                    .map(|i| format!("slideLayout{i}.xml"))
                    .collect(),
                &[][..],
            ),
        };
    let mut extra_types = template_types.to_vec();
    if let Some(notes) = scaffold.notes {
        extra_types.extend(notes.content_types());
    }
    let content_types = templates::content_types_xml_parts(
        scaffold.deck.slides.len(),
        &layout_files,
        scaffold.deck.charts.len(),
        &scaffold.tags.new_paths(),
        scaffold.extra_ext_refs,
        &extra_types,
    );
    write_zip_part(zip, "[Content_Types].xml", content_types.as_bytes(), deflated)?;
    write_zip_part(zip, "_rels/.rels", templates::root_rels().as_bytes(), deflated)?;

    let core_xml = templates::core_xml(&core_timestamp_iso(scaffold.opts), "", "Typst");
    write_zip_part(zip, "docProps/core.xml", core_xml.as_bytes(), deflated)?;

    let app_xml = templates::app_xml(scaffold.deck.slides.len());
    write_zip_part(zip, "docProps/app.xml", app_xml.as_bytes(), deflated)?;

    let notes_master = scaffold.notes.is_some();
    let presentation_rels =
        templates::presentation_rels(1, scaffold.deck.slides.len(), notes_master);
    write_zip_part(
        zip,
        "ppt/_rels/presentation.xml.rels",
        presentation_rels.as_bytes(),
        deflated,
    )?;

    let presentation_xml = templates::presentation_xml(
        scaffold.size,
        scaffold.deck.slides.len(),
        notes_master,
    );
    write_zip_part(zip, "ppt/presentation.xml", presentation_xml.as_bytes(), deflated)?;
    write_theme_and_props(zip, scaffold.deck, deflated)?;
    Ok(())
}

fn core_timestamp_iso(opts: &ExportOptions) -> String {
    opts.core_timestamp_iso.clone().unwrap_or_else(|| {
        crate::support::build_time::iso8601_utc(
            crate::support::build_time::build_timestamp(),
        )
    })
}

fn write_theme_and_props<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    deflated: SimpleFileOptions,
) -> Result<()> {
    let theme_xml = deck.theme.raw_theme_xml.as_ref().map_or_else(
        || templates::generate_theme_xml(&deck.theme),
        |raw_xml| strip_bom(raw_xml).to_string(),
    );
    write_zip_part(zip, "ppt/theme/theme1.xml", theme_xml.as_bytes(), deflated)?;

    let table_styles =
        if let Some(TemplateSource::Passthrough(pt)) = &deck.template_source {
            pt.table_styles_xml.as_deref().map_or_else(
                || templates::table_styles_xml().to_string(),
                |table_styles| strip_bom(table_styles).to_string(),
            )
        } else {
            templates::table_styles_xml().to_string()
        };
    write_zip_part(zip, "ppt/tableStyles.xml", table_styles.as_bytes(), deflated)?;
    write_zip_part(
        zip,
        "ppt/viewProps.xml",
        templates::view_props_xml().as_bytes(),
        deflated,
    )?;
    write_zip_part(
        zip,
        "ppt/presProps.xml",
        templates::pres_props_xml().as_bytes(),
        deflated,
    )?;
    Ok(())
}

fn write_master_and_layouts<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    size: Size,
    stored: SimpleFileOptions,
    deflated: SimpleFileOptions,
    tags: &TagPlan,
    global_shape_id: &mut u32,
) -> Result<()> {
    if let Some(TemplateSource::Passthrough(pt)) = &deck.template_source {
        write_passthrough_master_and_layouts(zip, pt, stored, deflated, tags)?;
    } else {
        write_generated_master_and_layouts(zip, deck, size, deflated, global_shape_id)?;
    }
    Ok(())
}

fn write_passthrough_master_and_layouts<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    template: &TemplatePassthrough,
    stored: SimpleFileOptions,
    deflated: SimpleFileOptions,
    tags: &TagPlan,
) -> Result<()> {
    let master_xml = strip_empty_timing(&ensure_grp_sp_pr_ch_elements(strip_bom(
        &template.master_xml,
    )));
    write_zip_part(
        zip,
        "ppt/slideMasters/slideMaster1.xml",
        master_xml.as_bytes(),
        deflated,
    )?;
    let master_rels = retarget_relationships(
        strip_bom(&template.master_rels),
        tags.targets_of(MASTER_PATH),
    );
    write_zip_part(
        zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        master_rels.as_bytes(),
        deflated,
    )?;
    write_passthrough_layouts(zip, template, deflated, tags)?;
    write_passthrough_media_and_tags(zip, template, stored, deflated, tags)?;
    Ok(())
}

fn write_passthrough_layouts<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    template: &TemplatePassthrough,
    deflated: SimpleFileOptions,
    tags: &TagPlan,
) -> Result<()> {
    let rels_map: std::collections::HashMap<_, _> = template
        .layout_rels
        .iter()
        .map(|(filename, content)| (filename.as_str(), content))
        .collect();

    for (filename, content) in &template.layout_xmls {
        let layout_path = format!("ppt/slideLayouts/{filename}");
        let layout_xml =
            strip_empty_timing(&ensure_grp_sp_pr_ch_elements(strip_bom(content)));
        write_zip_part(zip, &layout_path, layout_xml.as_bytes(), deflated)?;

        let rels_key = format!("{filename}.rels");
        let layout_rels_raw: &str = rels_map
            .get(rels_key.as_str())
            .map_or_else(|| default_layout_rels(), |content| content.as_str());
        let relpath = format!("ppt/slideLayouts/_rels/{filename}.rels");
        let layout_rels = retarget_relationships(
            strip_bom(layout_rels_raw),
            tags.targets_of(&layout_path),
        );
        write_zip_part(zip, &relpath, layout_rels.as_bytes(), deflated)?;
    }

    Ok(())
}

const fn default_layout_rels() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#
}

fn write_passthrough_media_and_tags<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    template: &TemplatePassthrough,
    stored: SimpleFileOptions,
    deflated: SimpleFileOptions,
    tags: &TagPlan,
) -> Result<()> {
    for (path, bytes) in &template.media_files {
        write_zip_part(zip, path, bytes, stored)?;
    }
    let sources: HashMap<&str, &str> = template
        .tags_files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    for (path, source) in &tags.parts {
        if let Some(content) = sources.get(source.as_str()) {
            write_zip_part(zip, path, strip_bom(content).as_bytes(), deflated)?;
        }
    }
    for (path, bytes) in &template.extra_parts {
        write_zip_part(zip, path, bytes, deflated)?;
    }
    Ok(())
}

fn write_generated_master_and_layouts<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    size: Size,
    deflated: SimpleFileOptions,
    global_shape_id: &mut u32,
) -> Result<()> {
    let (master_xml, master_rels) = master_and_rels(deck, size, global_shape_id);
    write_zip_part(
        zip,
        "ppt/slideMasters/slideMaster1.xml",
        master_xml.as_bytes(),
        deflated,
    )?;
    write_zip_part(
        zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        master_rels.as_bytes(),
        deflated,
    )?;

    for (path, xml, rels) in layouts_write_all(deck, size) {
        write_zip_part(zip, &path, xml.as_bytes(), deflated)?;
        let relpath =
            path.replace("ppt/slideLayouts/", "ppt/slideLayouts/_rels/") + ".rels";
        write_zip_part(zip, &relpath, rels.as_bytes(), deflated)?;
    }
    Ok(())
}

fn write_deck_media<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    stored: SimpleFileOptions,
) -> Result<()> {
    for (media, name) in deck.media.iter().zip(media_names(deck)) {
        write_zip_part(zip, &format!("ppt/media/{name}"), media.bytes(), stored)?;
    }
    Ok(())
}

fn write_deck_charts<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    deflated: SimpleFileOptions,
) -> Result<()> {
    for (i, chart_data) in deck.charts.iter().enumerate() {
        let idx = i + 1;
        let path = format!("ppt/charts/chart{idx}.xml");
        let xml = chart_data.to_xml_bytes().map_err(|err| {
            anyhow::anyhow!("failed to serialize chart{idx}.xml: {err}")
        })?;
        write_zip_part(zip, &path, &xml, deflated)?;
    }
    Ok(())
}

fn write_deck_slides<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    notes: Option<&NotesPlan>,
    global_shape_id: u32,
    deflated: SimpleFileOptions,
) -> Result<()> {
    let mut next_shape_id = global_shape_id;
    for (i, slide) in deck.slides.iter().enumerate() {
        let notes_part = notes.and_then(|plan| plan.parts[i].as_deref());
        let (xml, rels, new_shape_id) =
            slide_xml_and_rels_with_notes(slide, deck, next_shape_id, notes_part);
        next_shape_id = new_shape_id;
        let slide_path = format!("ppt/slides/slide{}.xml", i + 1);
        let rels_path = format!("ppt/slides/_rels/slide{}.xml.rels", i + 1);
        write_zip_part(zip, &slide_path, xml.as_bytes(), deflated)?;
        write_zip_part(zip, &rels_path, rels.as_bytes(), deflated)?;
    }
    Ok(())
}

/// The notes master, its theme, and a notes slide for each slide with notes.
fn write_deck_notes<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    deck: &ExportContext,
    plan: &NotesPlan,
    size: Size,
    deflated: SimpleFileOptions,
) -> Result<()> {
    write_zip_part(
        zip,
        notes::NOTES_MASTER,
        notes::notes_master_xml(size).as_bytes(),
        deflated,
    )?;
    write_zip_part(
        zip,
        "ppt/notesMasters/_rels/notesMaster1.xml.rels",
        notes::notes_master_rels(&plan.theme).as_bytes(),
        deflated,
    )?;
    write_zip_part(zip, &plan.theme, templates::theme_xml().as_bytes(), deflated)?;
    for (i, (slide, part)) in deck.slides.iter().zip(&plan.parts).enumerate() {
        let (Some(text), Some(part)) = (&slide.notes, part) else { continue };
        write_zip_part(zip, part, notes::notes_slide_xml(text).as_bytes(), deflated)?;
        let rels = part.replace("ppt/notesSlides/", "ppt/notesSlides/_rels/") + ".rels";
        write_zip_part(zip, &rels, notes::notes_slide_rels(i + 1).as_bytes(), deflated)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use super::*;
    use crate::output::pptx::{LayoutSpec, MasterSpec, ThemeSpec};

    const REL_NS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

    fn rels(items: &[(&str, &str, &str)]) -> String {
        let mut xml = String::from(
            "\u{FEFF}<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );
        for (id, kind, target) in items {
            xml.push_str(&format!(
                "<Relationship Id=\"{id}\" Type=\"{REL_NS}/{kind}\" Target=\"{target}\" />"
            ));
        }
        xml.push_str("</Relationships>");
        xml
    }

    fn layout_xml(name: &str) -> String {
        format!(
            r#"<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld name="{name}"><p:spTree/></p:cSld></p:sldLayout>"#
        )
    }

    fn tag_xml(val: u32) -> String {
        format!(
            "\u{FEFF}<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><p:tagLst xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:tag name=\"SLIDE_TYPE\" val=\"{val}\" /></p:tagLst>"
        )
    }

    /// A template whose layouts 2, 3 and 4 share one tags part (as some
    /// templates ship them), with a tags part on the master too and one that
    /// nothing names.
    fn shared_tags_template() -> TemplatePassthrough {
        let master = "../slideMasters/slideMaster1.xml";
        let mut master_rels = (1..=4)
            .map(|i| {
                (
                    format!("rId{i}"),
                    "slideLayout",
                    format!("../slideLayouts/slideLayout{i}.xml"),
                )
            })
            .collect::<Vec<_>>();
        master_rels.push(("rId5".into(), "theme", "../theme/theme1.xml".into()));
        master_rels.push(("rId6".into(), "tags", "../tags/tag5.xml".into()));
        let master_rels: Vec<(&str, &str, &str)> = master_rels
            .iter()
            .map(|(a, b, c)| (a.as_str(), *b, c.as_str()))
            .collect();
        TemplatePassthrough {
            theme_xml: String::new(),
            master_xml: r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree/></p:cSld></p:sldMaster>"#.into(),
            master_rels: rels(&master_rels),
            // Archive order, as some templates store them.
            layout_xmls: [3, 2, 1, 4]
                .into_iter()
                .map(|i| (format!("slideLayout{i}.xml"), layout_xml(&format!("Layout {i}"))))
                .collect(),
            layout_rels: vec![
                (
                    "slideLayout1.xml.rels".into(),
                    rels(&[
                        ("rId1", "tags", "../tags/tag1.xml"),
                        ("rId2", "image", "../media/image1.png"),
                        ("rId3", "slideMaster", master),
                    ]),
                ),
                (
                    "slideLayout2.xml.rels".into(),
                    rels(&[
                        ("rId1", "tags", "../tags/tag2.xml"),
                        ("rId2", "image", "../media/image1.png"),
                        ("rId3", "slideMaster", master),
                    ]),
                ),
                (
                    "slideLayout3.xml.rels".into(),
                    rels(&[
                        ("rId1", "tags", "../tags/tag2.xml"),
                        ("rId2", "image", "../media/image1.png"),
                        ("rId3", "slideMaster", master),
                    ]),
                ),
                (
                    "slideLayout4.xml.rels".into(),
                    rels(&[
                        ("rId1", "slideMaster", master),
                        ("rId2", "tags", "/ppt/tags/tag2.xml"),
                    ]),
                ),
            ],
            media_files: vec![("ppt/media/image1.png".into(), vec![0x89, b'P', b'N', b'G'])],
            tags_files: [1, 2, 3, 5]
                .into_iter()
                .map(|i| (format!("ppt/tags/tag{i}.xml"), tag_xml(i)))
                .collect(),
            table_styles_xml: None,
            default_table_style_id: None,
            default_layout: None,
            layout_files: Vec::new(),
            extra_parts: Vec::new(),
            extra_content_types: Vec::new(),
        }
    }

    fn export_template(
        template: TemplatePassthrough,
    ) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        let layouts = template
            .layout_xmls
            .iter()
            .map(|(name, _)| LayoutSpec { name: name.clone(), placeholders: Vec::new() })
            .collect();
        let deck = ExportContext {
            size_pt: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: Vec::new(),
            media: Vec::new(),
            charts: Vec::new(),
            theme: ThemeSpec::default(),
            master: Some(MasterSpec {
                name: "Master".into(),
                background: None,
                fixed: Vec::new(),
                layouts,
                body_style_levels: None,
            }),
            template_source: Some(TemplateSource::Passthrough(Box::new(template))),
        };
        let opts = ExportOptions {
            core_timestamp_iso: Some("2026-01-01T00:00:00Z".into()),
            ..ExportOptions::default()
        };
        let mut out = Cursor::new(Vec::new());
        export_pptx(&deck, &opts, &mut out).unwrap();
        zip::ZipArchive::new(Cursor::new(out.into_inner())).unwrap()
    }

    fn read(zip: &mut zip::ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap_or_else(|_| panic!("{name} is missing"))
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    /// Every tags relationship of the master and the layouts: (owner, id,
    /// resolved target).
    fn tags_relationships(
        zip: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    ) -> Vec<(String, String, String)> {
        let names: Vec<String> = zip.file_names().map(str::to_string).collect();
        let mut out = Vec::new();
        for name in names.iter().filter(|n| n.ends_with(".rels")) {
            let (dir, file) = name.rsplit_once("/_rels/").unwrap_or(("", name));
            let owner = format!("{dir}/{}", file.trim_end_matches(".rels"));
            for rel in relationships(&read(zip, name)) {
                if rel.rel_type == TAGS_REL_TYPE {
                    out.push((
                        owner.clone(),
                        rel.id,
                        resolve_part_path(dir, &rel.target),
                    ));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn each_tags_relationship_gets_its_own_part() {
        let mut zip = export_template(shared_tags_template());
        let rels = tags_relationships(&mut zip);
        assert_eq!(rels.len(), 5, "{rels:?}");

        // No tags part is named twice, and each one exists with its source's
        // content and a content type.
        let targets: std::collections::BTreeSet<&str> =
            rels.iter().map(|(_, _, t)| t.as_str()).collect();
        assert_eq!(targets.len(), rels.len(), "a tags part is shared: {rels:?}");
        let content_types = read(&mut zip, "[Content_Types].xml");
        for target in &targets {
            assert!(zip.by_name(target).is_ok(), "{target} is missing");
            assert!(
                content_types.contains(&format!("PartName=\"/{target}\"")),
                "{target} has no content type"
            );
        }
        let tags: Vec<String> = zip
            .file_names()
            .filter(|n| n.starts_with("ppt/tags/"))
            .map(str::to_string)
            .collect();
        assert_eq!(tags.len(), 5, "unnamed tags parts are left out: {tags:?}");

        // Numbered from 1: the master's first, then the layouts by number
        // whatever the archive order. The shared part's copies keep its
        // content; the BOM goes.
        let expect = [
            ("ppt/slideMasters/slideMaster1.xml", "rId6", 1, 5),
            ("ppt/slideLayouts/slideLayout1.xml", "rId1", 2, 1),
            ("ppt/slideLayouts/slideLayout2.xml", "rId1", 3, 2),
            ("ppt/slideLayouts/slideLayout3.xml", "rId1", 4, 2),
            ("ppt/slideLayouts/slideLayout4.xml", "rId2", 5, 2),
        ];
        for (owner, id, new, old) in expect {
            let path = format!("ppt/tags/tag{new}.xml");
            assert!(
                rels.contains(&(owner.to_string(), id.to_string(), path.clone())),
                "{owner} {id} should name {path}: {rels:?}"
            );
            assert_eq!(
                read(&mut zip, &path),
                tag_xml(old).trim_start_matches('\u{FEFF}')
            );
        }
    }

    #[test]
    fn only_tags_targets_change_in_template_rels() {
        let template = shared_tags_template();
        let mut zip = export_template(template.clone());
        let original: HashMap<String, String> =
            template.layout_rels.into_iter().collect();
        for (layout, from, to) in [
            (1, "../tags/tag1.xml", "../tags/tag2.xml"),
            (2, "../tags/tag2.xml", "../tags/tag3.xml"),
            (3, "../tags/tag2.xml", "../tags/tag4.xml"),
            (4, "/ppt/tags/tag2.xml", "../tags/tag5.xml"),
        ] {
            let file = format!("slideLayout{layout}.xml.rels");
            let written = read(&mut zip, &format!("ppt/slideLayouts/_rels/{file}"));
            let want = strip_bom(&original[&file]).replace(from, to);
            assert_eq!(written, want, "{file}");
        }
        let master = read(&mut zip, "ppt/slideMasters/_rels/slideMaster1.xml.rels");
        assert_eq!(
            master,
            strip_bom(&template.master_rels)
                .replace("../tags/tag5.xml", "../tags/tag1.xml")
        );
    }

    #[test]
    fn tags_plan_is_empty_without_a_template() {
        let deck = ExportContext {
            size_pt: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: Vec::new(),
            media: Vec::new(),
            charts: Vec::new(),
            theme: ThemeSpec::default(),
            master: None,
            template_source: None,
        };
        let plan = plan_tags(&deck);
        assert!(plan.parts.is_empty() && plan.targets.is_empty());
    }

    #[test]
    fn relationships_parse_both_quote_styles_and_skip_the_root() {
        let xml = r#"<Relationships xmlns="x"><Relationship Id='rId1' Type="t/tags" Target='../tags/tag1.xml'/><Relationship
            Id="rId2" TargetMode="External" Type="t/hyperlink" Target="https://example.com/?a=1"/></Relationships>"#;
        let rels = relationships(xml);
        assert_eq!(rels.len(), 2);
        assert_eq!(
            (rels[0].id.as_str(), rels[0].target.as_str()),
            ("rId1", "../tags/tag1.xml")
        );
        assert_eq!(&xml[rels[0].target_span.clone()], "../tags/tag1.xml");
        assert!(!rels[0].external && rels[1].external);
        assert_eq!(rels[1].target, "https://example.com/?a=1");
    }

    #[test]
    fn retargeting_keeps_every_other_byte() {
        let xml = r#"<Relationships><Relationship Id="rId1" Type="t" Target="../tags/tag2.xml" /><Relationship Id="rId2" Type="t" Target="../tags/tag2.xml" /></Relationships>"#;
        let targets =
            HashMap::from([("rId2".to_string(), "../tags/tag9.xml".to_string())]);
        assert_eq!(
            retarget_relationships(xml, Some(&targets)),
            xml.replacen(
                r#"rId2" Type="t" Target="../tags/tag2.xml""#,
                r#"rId2" Type="t" Target="../tags/tag9.xml""#,
                1
            )
        );
        assert_eq!(retarget_relationships(xml, None), xml);
    }

    #[test]
    fn part_paths_resolve_from_the_owner() {
        assert_eq!(
            resolve_part_path("ppt/slideLayouts", "../tags/tag2.xml"),
            "ppt/tags/tag2.xml"
        );
        assert_eq!(
            resolve_part_path("ppt/slideLayouts", "/ppt/tags/tag2.xml"),
            "ppt/tags/tag2.xml"
        );
        assert_eq!(
            resolve_part_path("ppt/slideLayouts", "./x/../tag.xml"),
            "ppt/slideLayouts/tag.xml"
        );
        assert_eq!(part_number("slideLayout12.xml"), Some(12));
        assert_eq!(part_number("slideLayout.xml"), None);
    }
}
