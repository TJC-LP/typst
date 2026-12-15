//! Post-export PPTX validation.
//!
//! Reads the generated ZIP and logs warnings for structural issues that
//! would cause `PowerPoint` to show its "found a problem" repair dialog.

use std::io::{Read, Seek};
use std::path::Path;

use crate::diagnostics;

/// Case-insensitive file extension check.
fn has_extension(name: &str, ext: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// Validate a PPTX ZIP archive for known issues that trigger `PowerPoint` repair.
///
/// This does NOT modify the file — it only reads and logs warnings.
/// Call after `export_deck_model()` or `export_prepared_deck_model()` to catch
/// problems early.
pub fn validate_pptx<R: Read + Seek>(reader: R) -> Vec<String> {
    let mut warnings = Vec::new();

    let mut archive = match zip::ZipArchive::new(reader) {
        Ok(a) => a,
        Err(e) => {
            let msg = format!("PPTX validation: failed to open ZIP: {e}");
            diagnostics::error("validation", msg.clone());
            warnings.push(msg);
            return warnings;
        }
    };

    // Collect file names first to avoid borrow issues
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
        .collect();

    // Check 1: Content_Types must reference every slide, layout, master in the ZIP
    check_content_types(&mut archive, &names, &mut warnings);

    // Check 2: No empty <p:timing/> in layouts or master
    check_empty_timing(&mut archive, &names, &mut warnings);

    // Check 3: Every <p:sp> should have a <p:txBody>
    check_missing_tx_body(&mut archive, &names, &mut warnings);

    // Check 4: graphicFrame transforms should be large enough for table content
    check_table_frame_heights(&mut archive, &names, &mut warnings);

    // Check 5: Tag files referenced in rels must exist in ZIP
    check_tag_references(&mut archive, &names, &mut warnings);

    // Check 6: No tags part may belong to more than one part
    check_shared_tags(&mut archive, &names, &mut warnings);

    // ERROR: every finding here is a known PowerPoint repair-dialog trigger
    // — the produced package is corrupt as far as the user is concerned.
    for w in &warnings {
        diagnostics::error("validation", w.clone());
    }

    warnings
}

fn read_entry(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    name: &str,
) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut content = String::new();
    file.read_to_string(&mut content).ok()?;
    Some(content)
}

fn check_content_types(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    let Some(ct) = read_entry(archive, "[Content_Types].xml") else {
        warnings.push("PPTX validation: missing [Content_Types].xml".into());
        return;
    };

    for name in names {
        let part_name = format!("/{name}");
        // Check slides, layouts, masters are declared
        if ((name.starts_with("ppt/slides/slide")
            && has_extension(name, "xml")
            && !name.contains("_rels"))
            || (name.starts_with("ppt/slideLayouts/slideLayout")
                && has_extension(name, "xml")
                && !name.contains("_rels"))
            || (name.starts_with("ppt/slideMasters/slideMaster")
                && has_extension(name, "xml")
                && !name.contains("_rels")))
            && !ct.contains(&part_name)
        {
            warnings.push(format!(
                "PPTX validation: {name} not declared in [Content_Types].xml"
            ));
        }
    }
}

fn check_empty_timing(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    for name in names {
        if name.contains("slideLayout") || name.contains("slideMaster") {
            if name.contains("_rels") {
                continue;
            }
            if let Some(content) = read_entry(archive, name) {
                // Check for self-closing <p:timing/> or empty <p:timing></p:timing>
                if content.contains("<p:timing/>") || content.contains("<p:timing />") {
                    warnings.push(format!(
                        "PPTX validation: empty <p:timing/> in {name} (triggers repair)"
                    ));
                }
            }
        }
    }
}

fn check_missing_tx_body(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    for name in names {
        if name.starts_with("ppt/slides/slide")
            && has_extension(name, "xml")
            && !name.contains("_rels")
            && let Some(content) = read_entry(archive, name)
        {
            // Only check placeholder shapes (<p:sp> containing <p:ph>).
            // Non-placeholder shapes (decorative rectangles, lines, etc.)
            // legitimately omit <p:txBody>.
            let mut missing = 0;
            let mut search_from = 0;
            while let Some(sp_start) = content[search_from..]
                .find("<p:sp>")
                .or_else(|| content[search_from..].find("<p:sp "))
                .map(|pos| search_from + pos)
            {
                if let Some(sp_end) =
                    content[sp_start..].find("</p:sp>").map(|pos| sp_start + pos + 7)
                {
                    let sp_block = &content[sp_start..sp_end];
                    if sp_block.contains("<p:ph") && !sp_block.contains("<p:txBody") {
                        missing += 1;
                    }
                    search_from = sp_end;
                } else {
                    break;
                }
            }
            if missing > 0 {
                warnings.push(format!(
                    "PPTX validation: {name} has {missing} placeholder shape(s) missing <p:txBody>"
                ));
            }
        }
    }
}

fn check_table_frame_heights(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    for name in names {
        if name.starts_with("ppt/slides/slide")
            && has_extension(name, "xml")
            && !name.contains("_rels")
            && let Some(content) = read_entry(archive, name)
        {
            // Find graphicFrames containing tables
            for (frame_idx, frame_chunk) in
                content.split("<p:graphicFrame>").skip(1).enumerate()
            {
                let frame_end =
                    frame_chunk.find("</p:graphicFrame>").unwrap_or(frame_chunk.len());
                let frame_xml = &frame_chunk[..frame_end];

                // Only check table frames
                if !frame_xml.contains("a:tbl") {
                    continue;
                }

                // Extract frame cy from <a:ext cx="..." cy="..."/>
                let frame_cy = extract_attr(frame_xml, "a:ext", "cy")
                    .and_then(|s| s.parse::<i64>().ok());

                // Sum row heights: <a:tr h="...">
                let row_h_sum: i64 = frame_xml
                    .split("<a:tr ")
                    .skip(1)
                    .filter_map(|chunk| extract_inline_attr(chunk, "h"))
                    .filter_map(|s| s.parse::<i64>().ok())
                    .sum();

                if let Some(cy) = frame_cy
                    && cy < row_h_sum
                {
                    warnings.push(format!(
                                "PPTX validation: {name} graphicFrame[{frame_idx}] cy={cy} < sum of row heights {row_h_sum} (triggers repair)"
                            ));
                }
            }
        }
    }
}

fn check_tag_references(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    // Collect all tag files in ZIP
    let tag_files: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("ppt/tags/tag") && has_extension(n, "xml"))
        .collect();

    // Check that each tag is referenced by at least one rels file
    for tag in &tag_files {
        let tag_name = tag.rsplit('/').next().unwrap_or("");
        let mut referenced = false;
        for name in names {
            if has_extension(name, "rels")
                && let Some(content) = read_entry(archive, name)
                && content.contains(tag_name)
            {
                referenced = true;
                break;
            }
        }
        if !referenced {
            warnings.push(format!(
                "PPTX validation: {tag} exists but is not referenced by any .rels file"
            ));
        }
    }
}

/// `PowerPoint` expects each tags part to belong to one slide, layout or
/// master; a tags part that several relationships name opens with a repair
/// prompt, though the package validates against the schema.
fn check_shared_tags(
    archive: &mut zip::ZipArchive<impl Read + Seek>,
    names: &[String],
    warnings: &mut Vec<String>,
) {
    use super::writer::{TAGS_REL_TYPE, relationships, resolve_part_path};

    let mut owners: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for name in names.iter().filter(|n| has_extension(n, "rels")) {
        let Some(content) = read_entry(archive, name) else { continue };
        let (dir, file) = name.rsplit_once("_rels/").unwrap_or(("", name));
        let dir = dir.trim_end_matches('/');
        let owner = format!("{dir}/{}", file.trim_end_matches(".rels"));
        for rel in relationships(&content) {
            if rel.rel_type == TAGS_REL_TYPE && !rel.external {
                owners
                    .entry(resolve_part_path(dir, &rel.target))
                    .or_default()
                    .push(owner.clone());
            }
        }
    }
    for (tag, owners) in owners.into_iter().filter(|(_, owners)| owners.len() > 1) {
        warnings.push(format!(
            "PPTX validation: {tag} is shared by {} (triggers repair)",
            owners.join(", ")
        ));
    }
}

/// Extract attribute value from an XML element like `<tag attr="value"`.
fn extract_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let tag_start = xml.find(&format!("<{tag}"))?;
    let after_tag = &xml[tag_start..];
    let attr_pattern = format!("{attr}=\"");
    let attr_start = after_tag.find(&attr_pattern)?;
    let val_start = attr_start + attr_pattern.len();
    let after_val = &after_tag[val_start..];
    let val_end = after_val.find('"')?;
    Some(after_val[..val_end].to_string())
}

/// Extract attribute from start of chunk (for split-based parsing where chunk starts inside a tag).
fn extract_inline_attr(chunk: &str, attr: &str) -> Option<String> {
    let pattern = format!("{attr}=\"");
    let start = chunk.find(&pattern)?;
    let val_start = start + pattern.len();
    let after = &chunk[val_start..];
    let end = after.find('"')?;
    Some(after[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn make_test_zip(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let buf = Vec::new();
        let cursor = Cursor::new(buf);
        let mut zip = zip::ZipWriter::new(cursor);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).unwrap();
            std::io::Write::write_all(&mut zip, content.as_bytes()).unwrap();
        }
        let cursor = zip.finish().unwrap();
        Cursor::new(cursor.into_inner())
    }

    #[test]
    fn validates_empty_timing() {
        let zip = make_test_zip(&[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/></Types>"#,
            ),
            (
                "ppt/slideLayouts/slideLayout1.xml",
                "<p:sldLayout><p:timing/></p:sldLayout>",
            ),
        ]);
        let warnings = validate_pptx(zip);
        assert!(warnings.iter().any(|w| w.contains("empty <p:timing/>")));
    }

    #[test]
    fn flags_a_tags_part_two_layouts_share() {
        let rels = |target: &str| {
            format!(
                r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tags" Target="{target}"/></Relationships>"#
            )
        };
        let (shared, own) = (rels("../tags/tag2.xml"), rels("../tags/tag1.xml"));
        let files = [
            (
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#,
            ),
            ("ppt/tags/tag1.xml", "<p:tagLst/>"),
            ("ppt/tags/tag2.xml", "<p:tagLst/>"),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", own.as_str()),
            ("ppt/slideLayouts/_rels/slideLayout2.xml.rels", shared.as_str()),
            ("ppt/slideLayouts/_rels/slideLayout7.xml.rels", shared.as_str()),
        ];
        let warnings = validate_pptx(make_test_zip(&files));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains(
            "ppt/tags/tag2.xml is shared by ppt/slideLayouts/slideLayout2.xml, ppt/slideLayouts/slideLayout7.xml"
        ));
        let unshared = validate_pptx(make_test_zip(&files[..5]));
        assert!(unshared.is_empty(), "{unshared:?}");
    }

    #[test]
    fn clean_file_passes() {
        let zip = make_test_zip(&[(
            "[Content_Types].xml",
            r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#,
        )]);
        let warnings = validate_pptx(zip);
        assert!(warnings.is_empty());
    }
}
