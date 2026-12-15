//! Check (b): asset presence — media parts, relationships, and
//! `[Content_Types].xml` consistency.
//!
//! ERROR-class findings (corruption: `PowerPoint` repairs or drops content):
//! - an XML part that isn't well-formed XML (a slide one names its slide);
//! - a part not covered by a `[Content_Types].xml` Default or Override;
//! - an Override naming a part that does not exist;
//! - a relationship Target resolving to a missing part;
//! - an `r:embed`/`r:id`/`r:link` attribute with no matching relationship;
//! - a chart part drawn by more than one chart frame, on one slide or
//!   several (each part is valid on its own, but `PowerPoint`
//!   repairs a deck whose chart frames share one).
//!
//! WARN-class findings:
//! - `ppt/media/*` parts never referenced by any relationship (orphans —
//!   wasted bytes, possible sign of a dropped reference);
//! - chart parts no chart frame draws.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Serialize;

use super::package::{
    CHART_NS, PACKAGE_RELS_NS, PptxPackage, RELATIONSHIP_NS, has_extension,
    is_chart_part, is_element, is_slide_part, part_index, rels_base_dir,
    resolve_rel_target,
};

const CONTENT_TYPES_PART: &str = "[Content_Types].xml";
const CONTENT_TYPES_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/content-types";

/// Report section for the asset-presence check.
#[derive(Debug, Clone, Serialize)]
pub struct AssetsSection {
    /// Number of `ppt/media/*` parts in the package.
    pub media_parts: usize,
    /// Number of relationship files inspected.
    pub rels_parts: usize,
    /// ERROR-class inconsistencies.
    pub errors: Vec<String>,
    /// WARN-class inconsistencies.
    pub warnings: Vec<String>,
}

/// Run the asset-presence check over an indexed package.
#[must_use]
pub fn check_assets(package: &PptxPackage) -> AssetsSection {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    check_content_types(package, &mut errors);
    check_xml_parts(package, &mut errors);
    let rels = check_relationships(package, &mut errors);
    check_rid_attributes(package, &rels.ids_by_part, &mut errors);
    check_chart_frames(package, &rels.targets_by_part, &mut errors, &mut warnings);
    let media_parts = check_orphan_media(package, &rels.referenced_parts, &mut warnings);

    AssetsSection {
        media_parts,
        rels_parts: rels.rels_part_count,
        errors,
        warnings,
    }
}

/// Every XML part but `[Content_Types].xml` and the rels parts, which their
/// own checks parse, must be well-formed: `PowerPoint` refuses or repairs a
/// package with one that isn't, and the other checks skip a part they
/// can't parse.
fn check_xml_parts(package: &PptxPackage, errors: &mut Vec<String>) {
    let mut names: Vec<&str> = package
        .part_names()
        .filter(|name| has_extension(name, "xml") && *name != CONTENT_TYPES_PART)
        .collect();
    names.sort_by_key(|name| (!is_slide_part(name), part_index(name), *name));
    for name in names {
        let Some(xml) = package.part_string(name) else { continue };
        if let Err(e) = roxmltree::Document::parse(&xml) {
            let what = if is_slide_part(name) {
                format!("slide {} ({name})", part_index(name))
            } else {
                name.to_string()
            };
            errors.push(format!("{what} is not well-formed XML: {e}"));
        }
    }
}

/// Every part must be covered by a `[Content_Types].xml` Default extension
/// or an Override, and every Override must name an existing part.
fn check_content_types(package: &PptxPackage, errors: &mut Vec<String>) {
    let Some((default_extensions, overrides)) = parse_content_types(package, errors)
    else {
        return;
    };
    for name in package.part_names() {
        if name == CONTENT_TYPES_PART {
            continue;
        }
        let extension = name
            .rsplit('/')
            .next()
            .and_then(|leaf| leaf.rsplit_once('.'))
            .map(|(_, ext)| ext.to_ascii_lowercase());
        let covered_by_default =
            extension.is_some_and(|ext| default_extensions.contains(&ext));
        let covered_by_override = overrides.contains(&format!("/{name}"));
        if !covered_by_default && !covered_by_override {
            errors.push(format!(
                "part {name} has no [Content_Types].xml Default or Override entry"
            ));
        }
    }
    for part_name in &overrides {
        let zip_name = part_name.trim_start_matches('/');
        if !package.has_part(zip_name) {
            errors.push(format!(
                "[Content_Types].xml Override names missing part {part_name}"
            ));
        }
    }
}

/// Parse `[Content_Types].xml` into (Default extensions, Override part
/// names); `None` when the part is missing, malformed, or empty (already
/// reported into `errors`, and coverage checks would only cascade noise).
fn parse_content_types(
    package: &PptxPackage,
    errors: &mut Vec<String>,
) -> Option<(HashSet<String>, BTreeSet<String>)> {
    let Some(xml) = package.part_string(CONTENT_TYPES_PART) else {
        errors.push("package has no [Content_Types].xml".to_string());
        return None;
    };
    let doc = match roxmltree::Document::parse(&xml) {
        Ok(doc) => doc,
        Err(e) => {
            errors.push(format!("[Content_Types].xml is not well-formed XML: {e}"));
            return None;
        }
    };
    let mut default_extensions: HashSet<String> = HashSet::new();
    let mut overrides: BTreeSet<String> = BTreeSet::new();
    for node in doc.descendants().filter(roxmltree::Node::is_element) {
        if node.tag_name().namespace() != Some(CONTENT_TYPES_NS) {
            continue;
        }
        match node.tag_name().name() {
            "Default" => {
                if let Some(ext) = node.attribute("Extension") {
                    default_extensions.insert(ext.to_ascii_lowercase());
                }
            }
            "Override" => {
                if let Some(part_name) = node.attribute("PartName") {
                    overrides.insert(part_name.to_string());
                }
            }
            _ => {}
        }
    }
    (!default_extensions.is_empty() || !overrides.is_empty())
        .then_some((default_extensions, overrides))
}

/// Relationship ledgers produced by [`check_relationships`].
struct RelationshipLedger {
    /// rels part name → set of relationship Ids (for the `r:id` check).
    ids_by_part: HashMap<String, HashSet<String>>,
    /// Per `.rels` part: relationship Id → resolved target part.
    targets_by_part: HashMap<String, HashMap<String, String>>,
    /// Every internally referenced (resolved) part name, package-wide.
    referenced_parts: HashSet<String>,
    /// Number of `.rels` parts inspected.
    rels_part_count: usize,
}

/// Every internal relationship Target must resolve to an existing part.
fn check_relationships(
    package: &PptxPackage,
    errors: &mut Vec<String>,
) -> RelationshipLedger {
    let mut ledger = RelationshipLedger {
        ids_by_part: HashMap::new(),
        targets_by_part: HashMap::new(),
        referenced_parts: HashSet::new(),
        rels_part_count: 0,
    };
    let rels_parts: Vec<String> = package
        .part_names()
        .filter(|name| has_extension(name, "rels"))
        .map(ToOwned::to_owned)
        .collect();
    ledger.rels_part_count = rels_parts.len();

    for rels_name in &rels_parts {
        let Some(base_dir) = rels_base_dir(rels_name) else {
            continue;
        };
        let Some(xml) = package.part_string(rels_name) else {
            continue;
        };
        let doc = match roxmltree::Document::parse(&xml) {
            Ok(doc) => doc,
            Err(e) => {
                errors.push(format!("{rels_name} is not well-formed XML: {e}"));
                continue;
            }
        };
        let mut ids: HashSet<String> = HashSet::new();
        let mut targets: HashMap<String, String> = HashMap::new();
        for rel in doc.descendants().filter(|node| {
            node.is_element()
                && node.tag_name().name() == "Relationship"
                && node.tag_name().namespace() == Some(PACKAGE_RELS_NS)
        }) {
            if let Some(id) = rel.attribute("Id") {
                ids.insert(id.to_string());
            }
            if rel.attribute("TargetMode") == Some("External") {
                continue;
            }
            let Some(target) = rel.attribute("Target") else {
                errors.push(format!("{rels_name} has a relationship without a Target"));
                continue;
            };
            let resolved = resolve_rel_target(&base_dir, target);
            ledger.referenced_parts.insert(resolved.clone());
            if let Some(id) = rel.attribute("Id") {
                targets.insert(id.to_string(), resolved.clone());
            }
            if !package.has_part(&resolved) {
                errors.push(format!(
                    "{rels_name} references missing part {resolved} (Target=\"{target}\")"
                ));
            }
        }
        ledger.ids_by_part.insert(rels_name.clone(), ids);
        ledger.targets_by_part.insert(rels_name.clone(), targets);
    }
    ledger
}

/// Every `r:embed` / `r:id` / `r:link` attribute in slide XML must name a
/// relationship Id present in that slide's `.rels` part.
fn check_rid_attributes(
    package: &PptxPackage,
    rel_ids_by_part: &HashMap<String, HashSet<String>>,
    errors: &mut Vec<String>,
) {
    for slide in package.slide_parts() {
        let rels_name = slide_rels_part(&slide);
        let ids = rel_ids_by_part.get(&rels_name);
        let Some(xml) = package.part_string(&slide) else {
            continue;
        };
        let Ok(doc) = roxmltree::Document::parse(&xml) else {
            // Malformed slide XML is reported once, by `check_xml_parts`.
            continue;
        };
        for node in doc.descendants().filter(roxmltree::Node::is_element) {
            for attr in node.attributes() {
                if attr.namespace() != Some(RELATIONSHIP_NS)
                    || !matches!(attr.name(), "embed" | "id" | "link")
                {
                    continue;
                }
                let known = ids.is_some_and(|ids| ids.contains(attr.value()));
                if !known {
                    errors.push(format!(
                        "{slide} <{}> r:{}=\"{}\" has no relationship in {rels_name}",
                        node.tag_name().name(),
                        attr.name(),
                        attr.value()
                    ));
                }
            }
        }
    }
}

/// Every chart part must be drawn by exactly one chart frame.
/// Frames are the slides' `<c:chart r:id>` references, resolved through each
/// slide's relationships, so two frames sharing one relationship count twice:
/// `PowerPoint` repairs a deck whose frames share a chart part, on one slide or
/// several. A chart part no frame draws is a WARN.
fn check_chart_frames(
    package: &PptxPackage,
    targets_by_part: &HashMap<String, HashMap<String, String>>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let mut frames: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for slide in package.slide_parts() {
        let targets = targets_by_part.get(&slide_rels_part(&slide));
        let Some(xml) = package.part_string(&slide) else {
            continue;
        };
        let Ok(doc) = roxmltree::Document::parse(&xml) else {
            continue;
        };
        for node in doc.descendants().filter(|node| is_element(node, CHART_NS, "chart")) {
            let Some(rid) = node.attribute((RELATIONSHIP_NS, "id")) else {
                continue;
            };
            if let Some(part) = targets.and_then(|targets| targets.get(rid)) {
                frames
                    .entry(part.clone())
                    .or_default()
                    .push(format!("{slide} r:id=\"{rid}\""));
            }
        }
    }
    for name in package.part_names().filter(|name| is_chart_part(name)) {
        match frames.get(name) {
            None => warnings.push(format!(
                "{name} is drawn by no chart frame (orphaned chart)"
            )),
            Some(users) if users.len() > 1 => errors.push(format!(
                "{name} is drawn by {} chart frames ({}); PowerPoint repairs a deck whose chart \
                 frames share a chart part",
                users.len(),
                users.join(", ")
            )),
            Some(_) => {}
        }
    }
}

/// WARN for `ppt/media/*` parts never referenced by any relationship;
/// returns the media part count for the report.
fn check_orphan_media(
    package: &PptxPackage,
    referenced_parts: &HashSet<String>,
    warnings: &mut Vec<String>,
) -> usize {
    let media_parts: Vec<&str> = package
        .part_names()
        .filter(|name| name.starts_with("ppt/media/"))
        .collect();
    for media in &media_parts {
        if !referenced_parts.contains(*media) {
            warnings.push(format!(
                "{media} is not referenced by any relationship (orphaned media)"
            ));
        }
    }
    media_parts.len()
}

fn slide_rels_part(slide_part: &str) -> String {
    let leaf = slide_part.rsplit('/').next().unwrap_or(slide_part);
    format!("ppt/slides/_rels/{leaf}.rels")
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use super::check_assets;
    use crate::verify::package::PptxPackage;

    /// A package of these parts, zipped in memory.
    fn package(parts: &[(&str, String)]) -> PptxPackage {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .expect("zip entry");
            zip.write_all(body.as_bytes()).expect("zip write");
        }
        let bytes = zip.finish().expect("zip").into_inner();
        PptxPackage::from_bytes(&bytes).expect("package")
    }

    /// A slide whose graphic frames point at these relationship Ids.
    fn slide(rids: &[&str]) -> String {
        let frames = rids
            .iter()
            .map(|rid| {
                format!(
                    "<p:graphicFrame><a:graphic><a:graphicData \
                     uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
                     <c:chart r:id=\"{rid}\"/></a:graphicData></a:graphic></p:graphicFrame>"
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(
            "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" \
             xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <p:cSld><p:spTree>{frames}</p:spTree></p:cSld></p:sld>"
        )
    }

    /// Slide relationships from Id to chart part number.
    fn rels(charts: &[(&str, usize)]) -> String {
        let rels = charts
            .iter()
            .map(|(rid, n)| {
                format!(
                    "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/\
                     officeDocument/2006/relationships/chart\" Target=\"../charts/chart{n}.xml\"/>"
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             {rels}</Relationships>"
        )
    }

    fn chart() -> String {
        "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>"
            .to_string()
    }

    fn chart_findings(package: &PptxPackage) -> (Vec<String>, Vec<String>) {
        let section = check_assets(package);
        let chart = |messages: Vec<String>| {
            messages
                .into_iter()
                .filter(|m| m.contains("chart frame"))
                .collect::<Vec<_>>()
        };
        (chart(section.errors), chart(section.warnings))
    }

    /// A chart part two slides point at, or two frames on one slide
    /// share through one relationship, is an ERROR.
    #[test]
    fn a_chart_part_drawn_by_two_frames_is_an_error() {
        let across_slides = package(&[
            ("ppt/slides/slide1.xml", slide(&["rId2"])),
            ("ppt/slides/_rels/slide1.xml.rels", rels(&[("rId2", 1)])),
            ("ppt/slides/slide2.xml", slide(&["rId2"])),
            ("ppt/slides/_rels/slide2.xml.rels", rels(&[("rId2", 1)])),
            ("ppt/charts/chart1.xml", chart()),
        ]);
        let (errors, warnings) = chart_findings(&across_slides);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].starts_with("ppt/charts/chart1.xml is drawn by 2 chart frames"),
            "{errors:?}"
        );
        assert!(warnings.is_empty(), "{warnings:?}");

        let one_slide = package(&[
            ("ppt/slides/slide1.xml", slide(&["rId2", "rId2"])),
            ("ppt/slides/_rels/slide1.xml.rels", rels(&[("rId2", 1)])),
            ("ppt/charts/chart1.xml", chart()),
        ]);
        let (errors, _) = chart_findings(&one_slide);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("drawn by 2 chart frames"), "{errors:?}");
    }

    /// One frame a part passes; a part no frame draws is a WARN.
    #[test]
    fn each_chart_part_drawn_once_passes_and_an_orphan_warns() {
        let deck = package(&[
            ("ppt/slides/slide1.xml", slide(&["rId2", "rId3"])),
            ("ppt/slides/_rels/slide1.xml.rels", rels(&[("rId2", 1), ("rId3", 2)])),
            ("ppt/slides/slide2.xml", slide(&["rId2"])),
            ("ppt/slides/_rels/slide2.xml.rels", rels(&[("rId2", 3)])),
            ("ppt/charts/chart1.xml", chart()),
            ("ppt/charts/chart2.xml", chart()),
            ("ppt/charts/chart3.xml", chart()),
            ("ppt/charts/chart4.xml", chart()),
        ]);
        let (errors, warnings) = chart_findings(&deck);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            warnings,
            vec![
                "ppt/charts/chart4.xml is drawn by no chart frame (orphaned chart)"
                    .to_string()
            ]
        );
    }
}
