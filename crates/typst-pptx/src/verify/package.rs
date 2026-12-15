//! Read-only index over an exported PPTX package.
//!
//! Loads every zip entry into memory once so the individual verification
//! checks can walk parts without re-opening the archive. Decks this tool
//! verifies are presentation-sized (megabytes), so whole-package buffering
//! is the simple and adequate choice.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use anyhow::{Context, Result};

/// `DrawingML` main namespace (`<a:t>`, `<a:solidFill>`, ...).
pub const DRAWINGML_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
/// `PresentationML` namespace (`<p:sp>`, `<p:spTree>`, ...).
pub const PRESENTATIONML_NS: &str =
    "http://schemas.openxmlformats.org/presentationml/2006/main";
/// `DrawingML` chart namespace (`<c:v>`, `<c:ser>`, ...).
pub const CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
/// Relationship-reference namespace used by `r:id` / `r:embed` attributes.
pub const RELATIONSHIP_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Package relationships namespace (the `<Relationship>` elements of `.rels` parts).
pub const PACKAGE_RELS_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";

/// In-memory view of a PPTX zip: part name → raw bytes, sorted by name.
pub struct PptxPackage {
    parts: BTreeMap<String, Vec<u8>>,
}

impl PptxPackage {
    /// Index a PPTX package from its raw zip bytes.
    ///
    /// # Errors
    /// Returns an error if the bytes are not a readable zip archive.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .context("PPTX is not a valid zip archive")?;
        let mut parts = BTreeMap::new();
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .with_context(|| format!("zip entry {index} is unreadable"))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_string();
            let mut data = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
            entry
                .read_to_end(&mut data)
                .with_context(|| format!("zip entry {name} is unreadable"))?;
            parts.insert(name, data);
        }
        Ok(Self { parts })
    }

    /// All part names in sorted order.
    pub fn part_names(&self) -> impl Iterator<Item = &str> {
        self.parts.keys().map(String::as_str)
    }

    /// Whether a part with this exact name exists.
    #[must_use]
    pub fn has_part(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }

    /// A part's content decoded as UTF-8 (lossy — OOXML parts are UTF-8, and
    /// verification should keep going even if one part carries stray bytes).
    #[must_use]
    pub fn part_string(&self, name: &str) -> Option<String> {
        self.parts
            .get(name)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// `ppt/slides/slideN.xml` part names sorted by slide number.
    #[must_use]
    pub fn slide_parts(&self) -> Vec<String> {
        let mut slides: Vec<String> = self
            .part_names()
            .filter(|name| is_slide_part(name))
            .map(ToOwned::to_owned)
            .collect();
        slides.sort_by_key(|name| part_index(name));
        slides
    }

    /// The part that `part`'s first internal relationship of type `kind`
    /// points at (`kind` is the last segment of the relationship type, e.g.
    /// `slideLayout`), resolved to a part name.
    #[must_use]
    pub fn related_part(&self, part: &str, kind: &str) -> Option<String> {
        let rels_name = rels_part_of(part);
        let xml = self.part_string(&rels_name)?;
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let base_dir = rels_base_dir(&rels_name)?;
        doc.descendants()
            .filter(|node| is_element(node, PACKAGE_RELS_NS, "Relationship"))
            .filter(|rel| rel.attribute("TargetMode") != Some("External"))
            .find(|rel| {
                rel.attribute("Type").and_then(|kind_uri| kind_uri.rsplit('/').next())
                    == Some(kind)
            })
            .and_then(|rel| rel.attribute("Target"))
            .map(|target| resolve_rel_target(&base_dir, target))
    }

    /// Slide size in EMU from `ppt/presentation.xml` (`<p:sldSz cx= cy=>`).
    #[must_use]
    pub fn slide_size_emu(&self) -> Option<(i64, i64)> {
        let xml = self.part_string("ppt/presentation.xml")?;
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let sld_sz = doc
            .descendants()
            .find(|node| is_element(node, PRESENTATIONML_NS, "sldSz"))?;
        let cx = sld_sz.attribute("cx")?.parse::<i64>().ok()?;
        let cy = sld_sz.attribute("cy")?.parse::<i64>().ok()?;
        Some((cx, cy))
    }
}

/// Case-insensitive file-extension test on a part name.
#[must_use]
pub fn has_extension(name: &str, extension: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

/// True for `ppt/slides/slideN.xml` (not its `.rels`).
#[must_use]
pub fn is_slide_part(name: &str) -> bool {
    name.starts_with("ppt/slides/slide") && has_extension(name, "xml")
}

/// True for `ppt/charts/chartN.xml`.
#[must_use]
pub fn is_chart_part(name: &str) -> bool {
    name.starts_with("ppt/charts/chart") && has_extension(name, "xml")
}

/// Numeric suffix of a part name like `ppt/slides/slide12.xml`; malformed
/// names sort last (deterministically) rather than failing the whole check.
#[must_use]
pub fn part_index(name: &str) -> usize {
    name.rsplit('/')
        .next()
        .and_then(|leaf| leaf.strip_suffix(".xml"))
        .map(|stem| stem.trim_start_matches(|c: char| c.is_ascii_alphabetic()))
        .and_then(|digits| digits.parse::<usize>().ok())
        .unwrap_or(usize::MAX)
}

/// Element test by namespace + local name.
#[must_use]
pub fn is_element(node: &roxmltree::Node<'_, '_>, namespace: &str, local: &str) -> bool {
    node.is_element()
        && node.tag_name().name() == local
        && node.tag_name().namespace() == Some(namespace)
}

/// The `.rels` part that describes `part` (`X/leaf` → `X/_rels/leaf.rels`).
#[must_use]
pub fn rels_part_of(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, leaf)) => format!("{dir}/_rels/{leaf}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// Resolve a relationship `Target` against the directory of the part that
/// owns the `.rels` file. Handles `../` traversal and treats a leading `/`
/// as a package-root part name.
#[must_use]
pub fn resolve_rel_target(base_dir: &str, target: &str) -> String {
    let mut segments: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for piece in target.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

/// For a `.rels` part (`X/_rels/leaf.rels`), the directory whose parts it
/// describes (`X`); `_rels/.rels` at the package root yields `""`.
#[must_use]
pub fn rels_base_dir(rels_part: &str) -> Option<String> {
    let (prefix, _leaf) = rels_part.rsplit_once("_rels/")?;
    Some(prefix.trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_target_resolution_handles_parents_and_absolute() {
        assert_eq!(
            resolve_rel_target("ppt/slides", "../media/image1.png"),
            "ppt/media/image1.png"
        );
        assert_eq!(
            resolve_rel_target("ppt/slides", "/ppt/media/image1.png"),
            "ppt/media/image1.png"
        );
        assert_eq!(
            resolve_rel_target("", "ppt/presentation.xml"),
            "ppt/presentation.xml"
        );
    }

    #[test]
    fn rels_base_dir_strips_rels_component() {
        assert_eq!(
            rels_base_dir("ppt/slides/_rels/slide1.xml.rels").as_deref(),
            Some("ppt/slides")
        );
        assert_eq!(rels_base_dir("_rels/.rels").as_deref(), Some(""));
        assert_eq!(rels_base_dir("ppt/slides/slide1.xml"), None);
    }

    #[test]
    fn rels_part_of_inserts_rels_component() {
        assert_eq!(
            rels_part_of("ppt/slides/slide1.xml"),
            "ppt/slides/_rels/slide1.xml.rels"
        );
        assert_eq!(rels_part_of("x.xml"), "_rels/x.xml.rels");
    }

    #[test]
    fn part_index_sorts_numerically() {
        assert_eq!(part_index("ppt/slides/slide2.xml"), 2);
        assert_eq!(part_index("ppt/charts/chart10.xml"), 10);
        assert!(part_index("ppt/slides/slideX.xml") > 1000);
    }
}
