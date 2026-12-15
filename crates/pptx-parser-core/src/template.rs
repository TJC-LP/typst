//! Template parsing for PPTX/POTX files from bytes
//!
//! This module provides functionality to parse `PowerPoint` templates from in-memory bytes
//! and extract theme, master slides, layouts, and media.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use crate::layout::parse_layout_xml;
use crate::master::parse_master_xml;
use crate::theme::parse_theme_xml;
use crate::types::{
    ParsedLayout, ParsedTemplate, ParsedTemplatePassthrough, TemplateMedia,
};
use crate::util::emu_to_pt;

/// Parse a PPTX/POTX template from bytes.
///
/// Returns a `ParsedTemplate` containing theme, masters, layouts, and media.
///
/// # Arguments
/// * `bytes` - Raw bytes of the .pptx or .potx file
///
/// # Errors
/// Returns an error string if the file cannot be parsed.
pub fn parse_template_from_bytes(bytes: &[u8]) -> Result<ParsedTemplate, String> {
    let cursor = Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| format!("Invalid ZIP archive: {e}"))?;

    // Parse theme
    let theme_xml = read_archive_file(&mut archive, "ppt/theme/theme1.xml")?;
    let parsed_theme = parse_theme_xml(&theme_xml)?;

    // Parse master and get layout relationships
    let master_xml =
        read_archive_file(&mut archive, "ppt/slideMasters/slideMaster1.xml")?;
    let (mut parsed_master, layout_rel_ids) = parse_master_xml(&master_xml)?;

    // Get layout targets from master rels file
    let layout_targets =
        parse_master_rels(&mut archive, "ppt/slideMasters/_rels/slideMaster1.xml.rels")?;

    // Get media targets from master rels
    let media_targets =
        parse_media_rels(&mut archive, "ppt/slideMasters/_rels/slideMaster1.xml.rels")?;
    parsed_master.media_rels = media_targets;

    // Parse layouts. Each keeps its part name: the master's order, not the
    // part's number, is the layout's position. A layout that can't be read
    // is left out and said why.
    for rel_id in &layout_rel_ids {
        let Some(target) = layout_targets.get(rel_id) else {
            parsed_master
                .skipped_layouts
                .push(format!("the master's layout {rel_id} has no relationship"));
            continue;
        };
        let layout_path = resolve_rel_path("ppt/slideMasters/", target);
        let layout = read_archive_file(&mut archive, &layout_path)
            .and_then(|layout_xml| parse_layout_xml(&layout_xml));
        match layout {
            Ok(mut layout) => {
                // Get media rels for this layout
                let layout_rels_path = get_rels_path(&layout_path);
                if let Ok(rels) = parse_media_rels(&mut archive, &layout_rels_path) {
                    layout.media_rels = rels;
                }
                layout.part = layout_path
                    .strip_prefix("ppt/slideLayouts/")
                    .unwrap_or(&layout_path)
                    .to_string();
                parsed_master.layouts.push(layout);
            }
            Err(e) => parsed_master
                .skipped_layouts
                .push(format!("layout {layout_path} can't be read: {e}")),
        }
    }

    // Duplicate `<p:cSld name>` values are legal in OOXML, but every
    // name-keyed view of the layouts (the CBOR `layouts` map the Typst
    // package's `pptx()` reads, `--list-layouts`, codegen aliases) would
    // collapse them onto a single entry. Suffix them once, here, so all
    // downstream consumers agree on the same unique key.
    assign_unique_layout_names(&mut parsed_master.layouts);

    // Extract media
    let media_items = extract_media(&mut archive);

    // Parse slide size from presentation.xml
    let slide_size = parse_presentation_size(&mut archive)?;

    // Extract tableStyles.xml for passthrough (preserves template table styles)
    let table_styles_xml = read_archive_file(&mut archive, "ppt/tableStyles.xml").ok();

    // Parse default table style ID from tableStyles.xml
    let default_table_style_id = table_styles_xml
        .as_ref()
        .and_then(|xml| parse_default_table_style_id(xml));

    Ok(ParsedTemplate {
        theme: parsed_theme,
        masters: vec![parsed_master],
        media: media_items,
        slide_size,
        table_styles_xml,
        default_table_style_id,
    })
}

/// Parse raw passthrough template parts from PPTX/POTX bytes.
///
/// This extracts the OOXML files needed for fidelity-preserving passthrough
/// exports: the theme, the first master and its layouts with their rels,
/// every media and tags part, the table styles, and every other part those
/// rels reach (`extra_parts`). A relationship to a part the export doesn't
/// carry (a slide, another master or its layouts, a chart, or a part the
/// template doesn't have) is taken out of its rels and listed in `dropped`,
/// so the deck has no relationship without its part.
///
/// # Errors
///
/// Returns an error when the PPTX archive is invalid or required template
/// files cannot be read.
pub fn parse_template_passthrough_from_bytes(
    bytes: &[u8],
) -> Result<ParsedTemplatePassthrough, String> {
    let cursor = Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| format!("Invalid ZIP archive: {e}"))?;
    // Archive order is the template writer's; keep it for what we list.
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| Some(archive.by_index(i).ok()?.name().to_string()))
        .collect();
    let mut sorted_names = names.clone();
    sorted_names.sort();
    let exists =
        |path: &str| sorted_names.binary_search_by(|n| n.as_str().cmp(path)).is_ok();

    // Read theme XML
    let theme_xml = read_archive_file(&mut archive, "ppt/theme/theme1.xml")?;

    // Read master XML and rels
    let master_xml = read_archive_file(&mut archive, MASTER_PART)?;
    let master_rels =
        read_archive_file(&mut archive, "ppt/slideMasters/_rels/slideMaster1.xml.rels")?;

    // The first master's layouts: its slideLayout relationships' targets.
    // A template with several masters has other layouts, which belong to
    // masters the export doesn't carry. A master that names none keeps
    // every layout.
    let master_layouts: HashSet<String> = rel_elements(&master_rels)
        .into_iter()
        .filter(|rel| !rel.external && rel.rel_type.ends_with("/slideLayout"))
        .map(|rel| resolve_rel_path("ppt/slideMasters/", &rel.target))
        .collect();
    let layout_paths: Vec<&String> = names
        .iter()
        .filter(|name| {
            name.starts_with("ppt/slideLayouts/")
                && has_extension(name, &["xml"])
                && !name.contains("_rels")
                && (master_layouts.is_empty() || master_layouts.contains(name.as_str()))
        })
        .collect();

    let media_paths: Vec<&String> =
        names.iter().filter(|name| name.starts_with("ppt/media/")).collect();
    let tags_paths: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with("ppt/tags/") && has_extension(name, &["xml"]))
        .collect();

    // The parts the export writes from the template as they are.
    let mut carried: HashSet<String> = ["ppt/theme/theme1.xml", MASTER_PART]
        .iter()
        .map(|p| (*p).to_string())
        .collect();
    carried.extend(layout_paths.iter().map(|p| (*p).clone()));
    carried.extend(media_paths.iter().map(|p| (*p).clone()));
    carried.extend(tags_paths.iter().map(|p| (*p).clone()));

    // Follow the master's and its layouts' relationships to every other
    // part they reach, and take out those to parts the export lacks.
    let mut closure = RelClosure {
        carried,
        exists: &exists,
        queue: Vec::new(),
        dropped: Vec::new(),
    };
    let master_rels = closure.filter(MASTER_PART, &master_rels);
    // The theme's own rels (a picture fill's image), which it needs too.
    let mut extra_parts = Vec::new();
    let theme_rels = "ppt/theme/_rels/theme1.xml.rels";
    if exists(theme_rels) {
        let rels = read_archive_file(&mut archive, theme_rels)?;
        let rels = closure.filter("ppt/theme/theme1.xml", &rels);
        extra_parts.push((theme_rels.to_string(), rels.into_bytes()));
    }

    let mut layout_xmls = Vec::new();
    let mut layout_rels = Vec::new();
    for path in &layout_paths {
        let content = read_archive_file(&mut archive, path)?;
        let filename = path.strip_prefix("ppt/slideLayouts/").unwrap_or(path).to_string();
        layout_xmls.push((filename.clone(), content));
        let rels_path = get_rels_path(path);
        if exists(&rels_path) {
            let rels = read_archive_file(&mut archive, &rels_path)?;
            layout_rels.push((format!("{filename}.rels"), closure.filter(path, &rels)));
        }
    }

    while let Some(path) = closure.queue.pop() {
        let data = read_archive_bytes(&mut archive, &path)?;
        extra_parts.push((path.clone(), data));
        let rels_path = get_rels_path(&path);
        if exists(&rels_path) {
            let rels = read_archive_file(&mut archive, &rels_path)?;
            let rels = closure.filter(&path, &rels);
            extra_parts.push((rels_path, rels.into_bytes()));
        }
    }
    extra_parts.sort_by(|a, b| a.0.cmp(&b.0));

    // The extra parts' content types, as the template declares them.
    let content_types = read_archive_file(&mut archive, "[Content_Types].xml")
        .map(|xml| parse_content_types(&xml))
        .unwrap_or_default();
    let extra_content_types = extra_parts
        .iter()
        .filter(|(path, _)| !path.ends_with(".rels"))
        .map(|(path, _)| (path.clone(), content_types.of(path)))
        .collect();

    // Read media files
    let mut media_files = Vec::new();
    for path in media_paths {
        media_files.push((path.clone(), read_archive_bytes(&mut archive, path)?));
    }

    // Read tags files (referenced by layouts for custom data)
    let mut tags_files = Vec::new();
    for path in tags_paths {
        tags_files.push((path.clone(), read_archive_file(&mut archive, path)?));
    }

    // Read tableStyles.xml for table style inheritance (optional)
    let table_styles_xml = read_archive_file(&mut archive, "ppt/tableStyles.xml").ok();
    let default_table_style_id = table_styles_xml
        .as_ref()
        .and_then(|xml| parse_default_table_style_id(xml));

    Ok(ParsedTemplatePassthrough {
        theme_xml,
        master_xml,
        master_rels,
        layout_xmls,
        layout_rels,
        media_files,
        tags_files,
        table_styles_xml,
        default_table_style_id,
        extra_parts,
        extra_content_types,
        dropped: closure.dropped,
    })
}

const MASTER_PART: &str = "ppt/slideMasters/slideMaster1.xml";

/// Parts a passthrough export never copies from the template: it writes its
/// own slides, presentation, properties and charts, and carries one master.
const NOT_CARRIED: &[&str] = &[
    "ppt/slides/",
    "ppt/slideMasters/",
    "ppt/slideLayouts/",
    "ppt/notesMasters/",
    "ppt/notesSlides/",
    "ppt/handoutMasters/",
    "ppt/charts/",
    "ppt/presentation.xml",
    "ppt/presProps.xml",
    "ppt/viewProps.xml",
    "ppt/tableStyles.xml",
    "docProps/",
    "_rels/",
    "[Content_Types].xml",
];

/// The relationships of the template parts a passthrough export writes, and
/// the parts they reach.
struct RelClosure<'a> {
    /// Parts the export writes: carried as they are, or reached.
    carried: HashSet<String>,
    exists: &'a dyn Fn(&str) -> bool,
    /// Reached parts not read yet.
    queue: Vec<String>,
    /// What was taken out, one line each.
    dropped: Vec<String>,
}

impl RelClosure<'_> {
    /// `rels`, the relationships of the part at `owner`, without those whose
    /// target the export doesn't write; the targets it can copy are queued.
    fn filter(&mut self, owner: &str, rels: &str) -> String {
        let dir = owner.rfind('/').map_or("", |i| &owner[..=i]);
        let mut out = String::with_capacity(rels.len());
        let mut copied = 0;
        for rel in rel_elements(rels) {
            if rel.external {
                continue;
            }
            let path = resolve_rel_path(dir, &rel.target);
            if self.carried.contains(&path) {
                continue;
            }
            if (self.exists)(&path) && !NOT_CARRIED.iter().any(|p| path.starts_with(p)) {
                self.carried.insert(path.clone());
                self.queue.push(path);
                continue;
            }
            self.dropped.push(format!(
                "{owner}'s relationship {} to {path} was left out: {}",
                rel.id,
                if (self.exists)(&path) {
                    "the deck doesn't carry that part"
                } else {
                    "the template has no such part"
                }
            ));
            out.push_str(&rels[copied..rel.span.start]);
            copied = rel.span.end;
        }
        out.push_str(&rels[copied..]);
        out
    }
}

/// One `<Relationship>` element of a relationships part.
struct RelElement {
    /// Byte range of the whole element in the part.
    span: std::ops::Range<usize>,
    id: String,
    rel_type: String,
    target: String,
    external: bool,
}

/// The `<Relationship>` elements of a relationships part, in order.
fn rel_elements(xml: &str) -> Vec<RelElement> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = xml[from..].find("<Relationship") {
        let start = from + found;
        let after = start + "<Relationship".len();
        let Some(len) = xml[after..].find('>') else { break };
        let mut end = after + len + 1;
        from = end;
        // `<Relationships ...>` is the root, not a relationship.
        if !xml[after..].starts_with(|c: char| c.is_ascii_whitespace() || c == '/') {
            continue;
        }
        let tag = &xml[after..end - 1];
        if !tag.ends_with('/')
            && let Some(close) = xml[end..].find("</Relationship>")
        {
            end += close + "</Relationship>".len();
            from = end;
        }
        let attr = |name: &str| {
            let at = tag
                .find(&format!(" {name}="))
                .or_else(|| tag.find(&format!("\t{name}=")))
                .or_else(|| tag.find(&format!("\n{name}=")))?;
            let rest = &tag[at + name.len() + 2..];
            let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let value = &rest[1..=rest[1..].find(quote)?];
            Some(
                quick_xml::escape::unescape(value)
                    .map_or_else(|_| value.to_string(), std::borrow::Cow::into_owned),
            )
        };
        out.push(RelElement {
            span: start..end,
            id: attr("Id").unwrap_or_default(),
            rel_type: attr("Type").unwrap_or_default(),
            target: attr("Target").unwrap_or_default(),
            external: attr("TargetMode").is_some_and(|mode| mode == "External"),
        });
    }
    out
}

/// A package's `[Content_Types].xml`: Defaults by extension and Overrides
/// by part.
#[derive(Default)]
struct ContentTypes {
    defaults: HashMap<String, String>,
    overrides: HashMap<String, String>,
}

impl ContentTypes {
    /// The content type of the part at `path`: its Override, else the
    /// Default for its extension, else `application/octet-stream`.
    fn of(&self, path: &str) -> String {
        if let Some(ty) = self.overrides.get(&format!("/{path}")) {
            return ty.clone();
        }
        Path::new(path)
            .extension()
            .and_then(|ext| {
                self.defaults.get(&ext.to_string_lossy().to_ascii_lowercase())
            })
            .cloned()
            .unwrap_or_else(|| "application/octet-stream".to_string())
    }
}

fn parse_content_types(xml: &str) -> ContentTypes {
    let mut out = ContentTypes::default();
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e) | Event::Start(e)) => {
                let mut key = None;
                let mut ty = None;
                for attr in e.attributes().flatten() {
                    let value = attr
                        .unescape_value()
                        .map_or_else(|_| String::new(), std::borrow::Cow::into_owned);
                    match attr.key.local_name().as_ref() {
                        b"Extension" | b"PartName" => key = Some(value),
                        b"ContentType" => ty = Some(value),
                        _ => {}
                    }
                }
                let (Some(key), Some(ty)) = (key, ty) else { continue };
                match e.local_name().as_ref() {
                    b"Default" => {
                        out.defaults.insert(key.to_ascii_lowercase(), ty);
                    }
                    b"Override" => {
                        out.overrides.insert(key, ty);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// Read a file from the ZIP archive as bytes.
fn read_archive_bytes<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
) -> Result<Vec<u8>, String> {
    let mut file = archive
        .by_name(path)
        .map_err(|e| format!("Missing file in archive: {path} ({e})"))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|e| format!("Failed to read {path}: {e}"))?;
    Ok(data)
}

/// Read a file from the ZIP archive as a string.
fn read_archive_file<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
) -> Result<String, String> {
    let mut file = archive
        .by_name(path)
        .map_err(|_| format!("Missing file in archive: {path}"))?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)
        .map_err(|e| format!("Failed to read {path}: {e}"))?;
    Ok(contents)
}

/// Parse master slide relationships to get layout targets.
fn parse_master_rels<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    rels_path: &str,
) -> Result<HashMap<String, String>, String> {
    let mut rels = HashMap::new();

    let Ok(file) = archive.by_name(rels_path) else {
        return Ok(rels);
    };

    let mut reader = Reader::from_reader(std::io::BufReader::new(file));
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"Relationship" => {
                let mut id = None;
                let mut target = None;
                let mut rel_type = None;

                for attr in e.attributes().filter_map(std::result::Result::ok) {
                    match attr.key.local_name().as_ref() {
                        b"Id" => {
                            id = Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        b"Target" => {
                            target =
                                Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        b"Type" => {
                            rel_type =
                                Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        _ => {}
                    }
                }

                if let (Some(id), Some(target)) = (id, target)
                    && rel_type.is_some_and(|t| t.contains("slideLayout"))
                {
                    rels.insert(id, target);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in rels: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(rels)
}

/// Parse relationships to get media targets (image -> file).
fn parse_media_rels<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    rels_path: &str,
) -> Result<HashMap<String, String>, String> {
    let mut rels = HashMap::new();

    let Ok(file) = archive.by_name(rels_path) else {
        return Ok(rels);
    };

    let mut reader = Reader::from_reader(std::io::BufReader::new(file));
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"Relationship" => {
                let mut id = None;
                let mut target = None;
                let mut rel_type = None;

                for attr in e.attributes().filter_map(std::result::Result::ok) {
                    match attr.key.local_name().as_ref() {
                        b"Id" => {
                            id = Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        b"Target" => {
                            target =
                                Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        b"Type" => {
                            rel_type =
                                Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                        _ => {}
                    }
                }

                // Include image relationships
                if let (Some(id), Some(target)) = (id, target)
                    && rel_type.is_some_and(|t| t.contains("image"))
                {
                    rels.insert(id, target);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in rels: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(rels)
}

/// Get the .rels file path for a given content file.
fn get_rels_path(content_path: &str) -> String {
    content_path.rfind('/').map_or_else(
        || format!("_rels/{content_path}.rels"),
        |pos| {
            let dir = &content_path[..=pos];
            let file = &content_path[pos + 1..];
            format!("{dir}_rels/{file}.rels")
        },
    )
}

/// Resolve a relative path from a base directory.
///
/// # Example
/// ```
/// use pptx_parser_core::template::resolve_rel_path;
/// let result = resolve_rel_path("ppt/slideMasters/", "../media/image.png");
/// assert_eq!(result, "ppt/media/image.png");
/// ```
#[must_use]
pub fn resolve_rel_path(base: &str, rel: &str) -> String {
    rel.strip_prefix("../").map_or_else(
        || {
            rel.strip_prefix('/')
                .map_or_else(|| format!("{base}{rel}"), std::string::ToString::to_string)
        },
        |stripped| {
            let parent = base.trim_end_matches('/').rsplit_once('/');
            if let Some((parent_dir, _)) = parent {
                resolve_rel_path(&format!("{parent_dir}/"), stripped)
            } else {
                stripped.to_string()
            }
        },
    )
}

/// Make layout names unique while preserving document order.
///
/// `PowerPoint` allows several layouts to share one `<p:cSld name>`. Any
/// name-keyed view — the CBOR `layouts` map consumed by the Typst package's
/// `pptx()`, its `layouts-raw` dictionary, codegen aliases — would otherwise
/// keep only one of them. Repeated names receive ` (2)`, ` (3)`, … suffixes in
/// document order; the first occurrence keeps its raw name. A suffix is never
/// chosen if another layout already carries that exact raw name, so an
/// authored `"Layout (2)"` is never displaced. The transform is idempotent.
///
/// ```
/// use pptx_parser_core::dedupe_layout_names;
///
/// assert_eq!(
///     dedupe_layout_names(["Layout", "Layout", "Layout"]),
///     vec!["Layout", "Layout (2)", "Layout (3)"]
/// );
/// ```
#[must_use]
pub fn dedupe_layout_names<'a, I>(names: I) -> Vec<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let raw: Vec<&str> = names.into_iter().collect();
    let authored: HashSet<&str> = raw.iter().copied().collect();
    let mut used: HashSet<String> = HashSet::with_capacity(raw.len());
    let mut unique = Vec::with_capacity(raw.len());

    for name in raw {
        let mut candidate = name.to_string();
        let mut suffix = 2_usize;
        while used.contains(&candidate)
            || (candidate != name && authored.contains(candidate.as_str()))
        {
            candidate = format!("{name} ({suffix})");
            suffix += 1;
        }
        used.insert(candidate.clone());
        unique.push(candidate);
    }

    unique
}

/// Rename parsed layouts in place so their names are unique.
///
/// Applied by [`parse_template_from_bytes`]; see [`dedupe_layout_names`] for
/// the suffix scheme.
pub fn assign_unique_layout_names(layouts: &mut [ParsedLayout]) {
    let unique = dedupe_layout_names(layouts.iter().map(|layout| layout.name.as_str()));
    for (layout, name) in layouts.iter_mut().zip(unique) {
        layout.name = name;
    }
}

/// Normalize a layout name preserving the numeric prefix.
///
/// Lowercases and normalizes separators (hyphens, underscores, parentheses,
/// spaces → single spaces) but keeps the leading numeric prefix intact for
/// exact matching.
///
/// Examples:
/// - `"2_Title and Content"` -> `"2 title and content"`
/// - `"1_Two Content-Wide"` -> `"1 two content wide"`
/// - `"Layout (2)"` and its kebab alias `"layout-2"` -> `"layout 2"`
fn normalize_layout_name_preserve_prefix(name: &str) -> String {
    name.to_lowercase()
        .replace(['-', '_', '(', ')'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalize a layout name for resilient matching across naming conventions.
///
/// Strips a leading numeric prefix (e.g., `"1_"`, `"2_"`) for fuzzy fallback matching.
///
/// Examples:
/// - `"two-content-wide"` -> `"two content wide"`
/// - `"Two Content Wide"` -> `"two content wide"`
/// - `"1_Two Content-Wide"` -> `"two content wide"`
/// - `"Layout (2)"` -> `"layout 2"` (the suffix [`dedupe_layout_names`] assigns)
#[must_use]
pub fn normalize_layout_name(name: &str) -> String {
    // Strip a leading numeric prefix like "1_" or "2_"
    let stripped = name.strip_prefix(|c: char| c.is_ascii_digit()).map_or(name, |rest| {
        rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_')
    });

    stripped
        .to_lowercase()
        .replace(['-', '_', '(', ')'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Find a layout index by name using normalized matching.
///
/// Uses two-phase matching:
/// 1. First try prefix-preserving normalization (only case + punctuation normalization)
/// 2. Fall back to prefix-stripped normalization for fuzzy matching
///
/// This ensures `"2_Title and Content"` matches the second such layout (not the
/// first), while bare `"Title and Content"` still matches via fallback.
///
/// Parsed layout names are unique (see [`dedupe_layout_names`]), so for a
/// template whose layouts are all named `Layout`, `"Layout"` resolves to index
/// 0 and `"Layout (2)"` (or its kebab alias `"layout-2"`) to index 1.
pub fn find_layout_index_by_name<'a, I>(layouts: I, name: &str) -> Option<usize>
where
    I: IntoIterator<Item = &'a str>,
{
    let layouts_vec: Vec<&str> = layouts.into_iter().collect();

    // Phase 1: Try matching with numeric prefix preserved
    let search_with_prefix = normalize_layout_name_preserve_prefix(name);
    if let Some(pos) = layouts_vec.iter().position(|layout_name| {
        normalize_layout_name_preserve_prefix(layout_name) == search_with_prefix
    }) {
        return Some(pos);
    }

    // Phase 2: Fall back to prefix-stripped matching
    let normalized_search = normalize_layout_name(name);
    layouts_vec
        .iter()
        .position(|layout_name| normalize_layout_name(layout_name) == normalized_search)
}

/// Parse presentation.xml to get slide size.
fn parse_presentation_size<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<Option<(f64, f64)>, String> {
    let Ok(xml) = read_archive_file(archive, "ppt/presentation.xml") else {
        return Ok(None);
    };

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"sldSz" => {
                let mut cx: Option<i64> = None;
                let mut cy: Option<i64> = None;

                for attr in e.attributes().filter_map(std::result::Result::ok) {
                    match attr.key.local_name().as_ref() {
                        b"cx" => {
                            cx = String::from_utf8_lossy(&attr.value).parse().ok();
                        }
                        b"cy" => {
                            cy = String::from_utf8_lossy(&attr.value).parse().ok();
                        }
                        _ => {}
                    }
                }

                if let (Some(cx), Some(cy)) = (cx, cy) {
                    return Ok(Some((emu_to_pt(cx), emu_to_pt(cy))));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in presentation.xml: {e}")),
            _ => {}
        }
    }

    Ok(None)
}

/// Extract media files from the archive.
fn extract_media<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Vec<TemplateMedia> {
    let mut media = Vec::new();

    // Find all media files
    let media_paths: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            let file = archive.by_index(i).ok()?;
            let name = file.name().to_string();
            if name.starts_with("ppt/media/") { Some(name) } else { None }
        })
        .collect();

    for path in media_paths {
        if let Ok(mut file) = archive.by_name(&path) {
            let mut data = Vec::new();
            if file.read_to_end(&mut data).is_ok() {
                // Determine content type from extension
                let content_type = if has_extension(&path, &["png"]) {
                    "image/png"
                } else if has_extension(&path, &["jpg", "jpeg"]) {
                    "image/jpeg"
                } else if has_extension(&path, &["gif"]) {
                    "image/gif"
                } else if has_extension(&path, &["svg"]) {
                    "image/svg+xml"
                } else {
                    "application/octet-stream"
                };

                media.push(TemplateMedia {
                    rel_id: String::new(), // Will be matched by caller
                    content_type: content_type.to_string(),
                    data,
                    path: path.clone(),
                });
            }
        }
    }

    media
}

/// Parse default table style ID from tableStyles.xml.
///
/// Extracts the `def` attribute from `<a:tblStyleLst def="{GUID}">`.
#[must_use]
pub fn parse_default_table_style_id(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e))
                if e.local_name().as_ref() == b"tblStyleLst" =>
            {
                for attr in e.attributes().filter_map(std::result::Result::ok) {
                    if attr.key.local_name().as_ref() == b"def" {
                        return Some(String::from_utf8_lossy(&attr.value).to_string());
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    None
}

fn has_extension(path: &str, exts: &[&str]) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            exts.iter().any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_normalize_layout_name() {
        assert_eq!(normalize_layout_name("1_Two Content-Wide"), "two content wide");
        assert_eq!(normalize_layout_name("Two_Content_Wide"), "two content wide");
    }

    #[test]
    fn test_find_layout_index_by_name() {
        let layouts = ["Title Slide", "Title and Content", "Section Header"];
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "title-and-content"),
            Some(1)
        );
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "SECTION_HEADER"),
            Some(2)
        );
        assert_eq!(find_layout_index_by_name(layouts.iter().copied(), "missing"), None);
    }

    #[test]
    fn test_find_layout_index_by_name_numeric_prefix() {
        // Layouts with numeric prefixes that share the same base name
        let layouts = [
            "1_Title and Content",
            "2_Title and Content",
            "3_Title and Content",
            "4_Title and Content",
            "5_Title and Content",
        ];
        // Exact prefix match should find the correct layout
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "2_Title and Content"),
            Some(1)
        );
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "3_Title and Content"),
            Some(2)
        );
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "5_Title and Content"),
            Some(4)
        );
        // Bare name without prefix falls back to first match
        assert_eq!(
            find_layout_index_by_name(layouts.iter().copied(), "Title and Content"),
            Some(0)
        );
    }

    #[test]
    fn test_parse_default_table_style_id() {
        let xml = r#"<a:tblStyleLst def="{ABC-123}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#;
        assert_eq!(
            super::parse_default_table_style_id(xml),
            Some("{ABC-123}".to_string())
        );
    }

    #[test]
    fn test_parse_template_passthrough_from_bytes() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default();

            zip.start_file("ppt/theme/theme1.xml", options).unwrap();
            zip.write_all(b"<a:theme/>").unwrap();

            zip.start_file("ppt/slideMasters/slideMaster1.xml", options).unwrap();
            zip.write_all(b"<p:sldMaster/>").unwrap();

            zip.start_file("ppt/slideMasters/_rels/slideMaster1.xml.rels", options)
                .unwrap();
            zip.write_all(b"<Relationships/>").unwrap();

            zip.start_file("ppt/slideLayouts/slideLayout1.xml", options).unwrap();
            zip.write_all(b"<p:sldLayout/>").unwrap();

            zip.start_file("ppt/slideLayouts/_rels/slideLayout1.xml.rels", options)
                .unwrap();
            zip.write_all(b"<Relationships/>").unwrap();

            zip.start_file("ppt/media/image1.png", options).unwrap();
            zip.write_all(&[0x89, b'P', b'N', b'G']).unwrap();

            zip.start_file("ppt/tags/tag1.xml", options).unwrap();
            zip.write_all(b"<tag/>").unwrap();

            zip.start_file("ppt/tableStyles.xml", options).unwrap();
            zip.write_all(
                br#"<a:tblStyleLst def="{00000000-0000-0000-0000-000000000000}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#,
            )
            .unwrap();

            zip.finish().unwrap();
        }

        let bytes = cursor.into_inner();
        let passthrough = parse_template_passthrough_from_bytes(&bytes).unwrap();

        assert_eq!(passthrough.theme_xml, "<a:theme/>");
        assert_eq!(passthrough.master_xml, "<p:sldMaster/>");
        assert_eq!(passthrough.layout_xmls.len(), 1);
        assert_eq!(passthrough.layout_xmls[0].0, "slideLayout1.xml");
        assert_eq!(passthrough.layout_rels.len(), 1);
        assert_eq!(passthrough.media_files.len(), 1);
        assert_eq!(passthrough.tags_files.len(), 1);
        assert_eq!(
            passthrough.default_table_style_id,
            Some("{00000000-0000-0000-0000-000000000000}".to_string())
        );
    }

    #[test]
    fn dedupe_layout_names_suffixes_duplicates_in_document_order() {
        assert_eq!(
            dedupe_layout_names(["Layout", "Layout", "Layout"]),
            vec!["Layout", "Layout (2)", "Layout (3)"]
        );
        assert_eq!(
            dedupe_layout_names(["Title Slide", "Title and Content"]),
            vec!["Title Slide", "Title and Content"]
        );
    }

    #[test]
    fn dedupe_layout_names_never_displaces_an_authored_name_and_is_idempotent() {
        let once = dedupe_layout_names(["Layout", "Layout", "Layout (2)"]);
        assert_eq!(once, vec!["Layout", "Layout (3)", "Layout (2)"]);
        let twice = dedupe_layout_names(once.iter().map(String::as_str));
        assert_eq!(twice, once);
    }

    #[test]
    fn find_layout_index_by_name_resolves_deduped_duplicates() {
        let layouts = dedupe_layout_names(["Layout", "Layout", "Layout"]);
        let names = || layouts.iter().map(String::as_str);
        assert_eq!(find_layout_index_by_name(names(), "Layout"), Some(0));
        assert_eq!(find_layout_index_by_name(names(), "Layout (2)"), Some(1));
        assert_eq!(find_layout_index_by_name(names(), "layout-2"), Some(1));
        assert_eq!(find_layout_index_by_name(names(), "Layout (3)"), Some(2));
        assert_eq!(find_layout_index_by_name(names(), "layout-3"), Some(2));
        assert_eq!(find_layout_index_by_name(names(), "Layout (4)"), None);
    }

    const DUPLICATE_LAYOUT_MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld name="Master"/>
  <p:sldLayoutIdLst>
    <p:sldLayoutId id="2147483649" r:id="rId1"/>
    <p:sldLayoutId id="2147483650" r:id="rId2"/>
    <p:sldLayoutId id="2147483651" r:id="rId3"/>
  </p:sldLayoutIdLst>
</p:sldMaster>"#;

    const DUPLICATE_LAYOUT_MASTER_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout3.xml"/>
</Relationships>"#;

    /// `title` + `body` placeholders, as in the first layout of a typical
    /// template.
    const TITLE_AND_BODY_SHAPES: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Placeholder 2"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="762000"/><a:ext cx="10363200" cy="1016000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr/></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Placeholder 3"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="2032000"/><a:ext cx="10363200" cy="3911600"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr/></a:p></p:txBody></p:sp>"#;

    fn layout_xml(name: &str, shapes: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout type="obj"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld name="{name}"><p:spTree>{shapes}</p:spTree></p:cSld>
</p:sldLayout>"#
        )
    }

    /// Three layouts all named `Layout`, only the first with placeholders.
    fn duplicate_layout_template_bytes() -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default();
            let mut put = |path: &str, content: &str| {
                zip.start_file(path, options).unwrap();
                zip.write_all(content.as_bytes()).unwrap();
            };
            put("ppt/theme/theme1.xml", crate::tests::SAMPLE_THEME);
            put("ppt/presentation.xml", crate::tests::PRESENTATION_XML);
            put("ppt/slideMasters/slideMaster1.xml", DUPLICATE_LAYOUT_MASTER_XML);
            put(
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                DUPLICATE_LAYOUT_MASTER_RELS,
            );
            put(
                "ppt/slideLayouts/slideLayout1.xml",
                &layout_xml("Layout", TITLE_AND_BODY_SHAPES),
            );
            put("ppt/slideLayouts/slideLayout2.xml", &layout_xml("Layout", ""));
            put("ppt/slideLayouts/slideLayout3.xml", &layout_xml("Layout", ""));
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn parse_template_from_bytes_makes_duplicate_layout_names_unique() {
        let template =
            parse_template_from_bytes(&duplicate_layout_template_bytes()).unwrap();
        let master = template.masters.first().expect("expected parsed master");
        let names: Vec<&str> = master.layouts.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["Layout", "Layout (2)", "Layout (3)"]);
        assert_eq!(master.layouts[0].placeholders.len(), 2);
        assert!(master.layouts[1].placeholders.is_empty());
        assert!(master.layouts[2].placeholders.is_empty());

        // `slide("Layout")` is layout 0; `slide("Layout (2)")` is layout 1.
        assert_eq!(find_layout_index_by_name(names.iter().copied(), "Layout"), Some(0));
        assert_eq!(
            find_layout_index_by_name(names.iter().copied(), "Layout (2)"),
            Some(1)
        );
        assert_eq!(
            find_layout_index_by_name(names.iter().copied(), "Layout (3)"),
            Some(2)
        );
    }

    #[test]
    fn cbor_output_keys_duplicate_layouts_by_their_unique_names() {
        let template =
            parse_template_from_bytes(&duplicate_layout_template_bytes()).unwrap();
        let bytes = crate::output::to_cbor_bytes(&template).unwrap();
        let value: ciborium::Value = ciborium::from_reader(bytes.as_slice()).unwrap();

        let layouts = cbor_field(&value, "layouts");
        assert_eq!(cbor_keys(layouts), vec!["Layout", "Layout (2)", "Layout (3)"]);
        assert_eq!(
            cbor_keys(cbor_field(cbor_field(layouts, "Layout"), "placeholders")),
            vec!["title", "body"]
        );
        assert!(
            cbor_keys(cbor_field(cbor_field(layouts, "Layout (2)"), "placeholders"))
                .is_empty()
        );
    }

    fn cbor_field<'a>(value: &'a ciborium::Value, key: &str) -> &'a ciborium::Value {
        let ciborium::Value::Map(entries) = value else {
            panic!("expected a CBOR map holding {key}");
        };
        entries
            .iter()
            .find(|(candidate, _)| matches!(candidate, ciborium::Value::Text(text) if text == key))
            .map_or_else(|| panic!("missing CBOR key {key}"), |(_, field)| field)
    }

    fn cbor_keys(value: &ciborium::Value) -> Vec<String> {
        let ciborium::Value::Map(entries) = value else {
            panic!("expected a CBOR map");
        };
        entries
            .iter()
            .filter_map(|(key, _)| match key {
                ciborium::Value::Text(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
}
