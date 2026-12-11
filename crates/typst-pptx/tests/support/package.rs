//! Checks an exported deck is a well-formed Open Packaging Conventions
//! package that `PowerPoint` opens without offering to repair it: every
//! part parses and has a content type, every relationship resolves, every
//! relationship id a part uses is declared, no part is unreachable, and the
//! presentation's and slides' ids are unique. The exporter's own checks
//! ([`typst_pptx::output::pptx::validate::validate_pptx`]) run too.
//!
//! The schema itself is checked in CI with the Open XML SDK
//! (`tools/pptx-validate`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Cursor;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// What is wrong with the package; empty when nothing is.
pub fn problems(bytes: &[u8]) -> Vec<String> {
    let mut problems = vec![];
    let parts = super::unzip(bytes);

    // Content types: a default for each extension once, an override for an
    // existing part, and a content type for every part.
    let Some(types) = parts.get("[Content_Types].xml") else {
        return vec!["no [Content_Types].xml".into()];
    };
    let types = String::from_utf8_lossy(types).to_string();
    let mut defaults = HashSet::new();
    let mut overrides = HashSet::new();
    match roxmltree::Document::parse(&types) {
        Ok(doc) => {
            for node in doc.descendants() {
                if node.has_tag_name((CT, "Default")) {
                    let ext =
                        node.attribute("Extension").unwrap_or("").to_ascii_lowercase();
                    if !defaults.insert(ext.clone()) {
                        problems
                            .push(format!("the default for .{ext} is declared twice"));
                    }
                } else if node.has_tag_name((CT, "Override")) {
                    let name = node.attribute("PartName").unwrap_or("");
                    let name = name.trim_start_matches('/').to_string();
                    if !parts.contains_key(&name) {
                        problems
                            .push(format!("a content type for the missing part {name}"));
                    }
                    if !overrides.insert(name.clone()) {
                        problems.push(format!("{name}'s content type is declared twice"));
                    }
                }
            }
        }
        Err(e) => problems.push(format!("[Content_Types].xml doesn't parse: {e}")),
    }
    for name in parts.keys().filter(|n| *n != "[Content_Types].xml") {
        let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
        if !overrides.contains(name) && !defaults.contains(&ext) {
            problems.push(format!("{name} has no content type"));
        }
    }

    // Every XML part parses.
    let mut xml: BTreeMap<&str, String> = BTreeMap::new();
    for (name, data) in &parts {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let text = match String::from_utf8(data.clone()) {
                Ok(text) => text,
                Err(_) => {
                    problems.push(format!("{name} isn't UTF-8"));
                    continue;
                }
            };
            if let Err(e) = roxmltree::Document::parse(&text) {
                problems.push(format!("{name} doesn't parse: {e}"));
                continue;
            }
            xml.insert(name, text);
        }
    }

    // Relationships: unique ids, internal targets that exist; the ids each
    // part uses are its relationships'.
    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    for (name, text) in xml.iter().filter(|(n, _)| n.ends_with(".rels")) {
        let source = source_of(name);
        if !source.is_empty() && !parts.contains_key(&source) {
            problems.push(format!("{name} belongs to the missing part {source}"));
        }
        let doc = roxmltree::Document::parse(text).unwrap();
        let mut ids = HashSet::new();
        for rel in doc
            .descendants()
            .filter(|n| n.has_tag_name((PKG_RELS, "Relationship")))
        {
            let id = rel.attribute("Id").unwrap_or("");
            if !ids.insert(id) {
                problems.push(format!("{name}: the id {id} is used twice"));
            }
            if rel.attribute("TargetMode") == Some("External") {
                continue;
            }
            let target = resolve(&source, rel.attribute("Target").unwrap_or(""));
            if !parts.contains_key(&target) {
                problems
                    .push(format!("{name}: {id} points at the missing part {target}"));
            }
            graph.entry(source.clone()).or_default().push(target);
        }
        if let Some(text) = xml.get(source.as_str()) {
            let doc = roxmltree::Document::parse(text).unwrap();
            for node in doc.descendants() {
                for attr in node.attributes() {
                    if attr.namespace() == Some(R) && !ids.contains(attr.value()) {
                        problems.push(format!(
                            "{source}: r:{} {} isn't one of its relationships",
                            attr.name(),
                            attr.value()
                        ));
                    }
                }
            }
        }
    }
    // A part that uses relationship ids has a relationships part.
    for (name, text) in xml.iter().filter(|(n, _)| !n.ends_with(".rels")) {
        if xml.contains_key(rels_of(name).as_str()) {
            continue;
        }
        let doc = roxmltree::Document::parse(text).unwrap();
        if let Some(attr) = doc
            .descendants()
            .flat_map(|n| n.attributes())
            .find(|a| a.namespace() == Some(R))
        {
            problems
                .push(format!("{name} uses r:{} but has no relationships", attr.name()));
        }
    }

    // Every part is reachable from the package's relationships.
    let mut seen = BTreeSet::new();
    let mut stack = vec![String::new()];
    while let Some(part) = stack.pop() {
        for target in graph.get(&part).into_iter().flatten() {
            if seen.insert(target.clone()) {
                stack.push(target.clone());
            }
        }
    }
    for name in parts.keys() {
        if name != "[Content_Types].xml"
            && !name.ends_with(".rels")
            && !seen.contains(name)
        {
            problems.push(format!("{name} is reachable from no relationship"));
        }
    }

    // The presentation's slide ids, and each slide's shape ids, are unique.
    if let Some(text) = xml.get("ppt/presentation.xml") {
        let doc = roxmltree::Document::parse(text).unwrap();
        let mut ids = HashSet::new();
        for node in doc.descendants().filter(|n| n.has_tag_name((P, "sldId"))) {
            let id: u64 = node.attribute("id").and_then(|v| v.parse().ok()).unwrap_or(0);
            if id < 256 || !ids.insert(id) {
                problems.push(format!("presentation.xml: bad or repeated slide id {id}"));
            }
        }
    } else {
        problems.push("no ppt/presentation.xml".into());
    }
    for (name, text) in &xml {
        if !(name.starts_with("ppt/slides/slide") && name.ends_with(".xml")) {
            continue;
        }
        let doc = roxmltree::Document::parse(text).unwrap();
        let mut ids = HashSet::new();
        // A shape in `mc:AlternateContent` (an equation's) is one shape:
        // its fallback repeats the id its choice has, as `PowerPoint` writes
        // it, and only that one.

        let choice_ids = |fallback: roxmltree::Node| -> Vec<String> {
            fallback
                .parent()
                .into_iter()
                .flat_map(|alternate| alternate.children())
                .filter(|c| c.has_tag_name((MC, "Choice")))
                .flat_map(|choice| choice.descendants())
                .filter(|n| n.has_tag_name((P, "cNvPr")))
                .filter_map(|n| n.attribute("id").map(str::to_string))
                .collect()
        };
        for node in doc.descendants().filter(|n| n.has_tag_name((P, "cNvPr"))) {
            let id = node.attribute("id").unwrap_or("");
            if let Some(fallback) =
                node.ancestors().find(|a| a.has_tag_name((MC, "Fallback")))
                && choice_ids(fallback).iter().any(|c| c == id)
            {
                continue;
            }
            if !ids.insert(id) {
                problems.push(format!("{name}: the shape id {id} is used twice"));
            }
        }
    }

    for issue in typst_pptx::output::pptx::validate::validate_pptx(Cursor::new(bytes)) {
        problems.push(format!("validate_pptx: {issue}"));
    }
    problems
}

/// Panics with the package's problems, if it has any.
pub fn assert_valid(bytes: &[u8], context: &str) {
    let problems = problems(bytes);
    assert!(
        problems.is_empty(),
        "{context}: the package has problems:\n{}",
        problems.join("\n")
    );
}

/// The part a relationships part belongs to: `ppt/_rels/presentation.xml.rels`
/// is `ppt/presentation.xml`'s, `_rels/.rels` the package's (`""`).
fn source_of(rels: &str) -> String {
    let (dir, file) = rels.rsplit_once("_rels/").unwrap_or(("", rels));
    format!("{dir}{}", file.trim_end_matches(".rels"))
}

fn rels_of(part: &str) -> String {
    let (dir, file) = part.rsplit_once('/').map_or(("", part), |(d, f)| (d, f));
    if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    }
}

/// A relationship's target, relative to its source part, as a part name.
fn resolve(source: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_string();
    }
    let mut segments: Vec<&str> = source.split('/').collect();
    segments.pop();
    for segment in target.split('/') {
        match segment {
            ".." => {
                segments.pop();
            }
            "." | "" => {}
            other => segments.push(other),
        }
    }
    segments.join("/")
}
