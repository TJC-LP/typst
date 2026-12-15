//! pptx-parser-core: Shared PPTX parsing for native CLI and WASM plugin
//!
//! This crate provides the core PPTX parsing functionality that can compile
//! to both native (for CLI) and WASM (for Typst plugin) targets.
//!
//! # Design Principles
//!
//! - All functions take `&[u8]` (bytes) and return `Result<T, String>`
//! - No file I/O - work with in-memory bytes only
//! - No `anyhow` - use plain `Result<T, String>` for WASM compatibility
//! - Deterministic output for Typst plugin purity requirements

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod background;
pub mod layout;
pub mod master;
pub mod output;
pub mod table_style;
pub mod template;
pub mod theme;
pub mod types;
pub mod util;

// Re-export commonly used types
pub use types::*;
pub use util::{
    EMU_PER_POINT, capture_color_modifier, emu_to_pt, get_attr, parse_css_hex_color,
    parse_hex_color, parse_hex_color_strict,
};

// Re-export key parsing functions
pub use background::parse_background;
pub use layout::{parse_layout_xml, parse_list_style_content, parse_lst_style};
pub use master::parse_master_xml;
pub use table_style::{
    TableCellPosition, TableCellTextStyle, TableStyle, TableStyleFlags, TableStyleMap,
    effective_cell_text_style, parse_table_styles,
};
pub use template::{
    assign_unique_layout_names, dedupe_layout_names, find_layout_index_by_name,
    normalize_layout_name, parse_default_table_style_id, parse_template_from_bytes,
    parse_template_passthrough_from_bytes, resolve_rel_path,
};
pub use theme::parse_theme_xml;

// Re-export output serialization
pub use output::{to_cbor_bytes, to_typst_data_code};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;

    pub const SAMPLE_THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="TestTheme">
  <a:themeElements>
    <a:clrScheme name="TestColors">
      <a:dk1><a:srgbClr val="000000"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1F1F1F"/></a:dk2>
      <a:lt2><a:srgbClr val="F2F2F2"/></a:lt2>
      <a:accent1><a:srgbClr val="305496"/></a:accent1>
      <a:accent2><a:srgbClr val="76923C"/></a:accent2>
      <a:accent3><a:srgbClr val="C0504D"/></a:accent3>
      <a:accent4><a:srgbClr val="8064A2"/></a:accent4>
      <a:accent5><a:srgbClr val="4BACC6"/></a:accent5>
      <a:accent6><a:srgbClr val="F79646"/></a:accent6>
      <a:hlink><a:srgbClr val="1F4E79"/></a:hlink>
      <a:folHlink><a:srgbClr val="4F81BD"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="TestFonts">
      <a:majorFont>
        <a:latin typeface="Calibri Light"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:majorFont>
      <a:minorFont>
        <a:latin typeface="Calibri"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:minorFont>
    </a:fontScheme>
  </a:themeElements>
</a:theme>"#;

    pub const PRESENTATION_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldSz cx="9144000" cy="6858000"/>
</p:presentation>"#;

    fn build_template_archive(
        master_xml: &str,
        master_rels: &str,
        media_files: &[(&str, &[u8])],
    ) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default();

            zip.start_file("ppt/theme/theme1.xml", options).unwrap();
            zip.write_all(SAMPLE_THEME.as_bytes()).unwrap();

            zip.start_file("ppt/presentation.xml", options).unwrap();
            zip.write_all(PRESENTATION_XML.as_bytes()).unwrap();

            zip.start_file("ppt/slideMasters/slideMaster1.xml", options).unwrap();
            zip.write_all(master_xml.as_bytes()).unwrap();

            zip.start_file("ppt/slideMasters/_rels/slideMaster1.xml.rels", options)
                .unwrap();
            zip.write_all(master_rels.as_bytes()).unwrap();

            for (path, bytes) in media_files {
                zip.start_file(*path, options).unwrap();
                zip.write_all(bytes).unwrap();
            }

            zip.finish().unwrap();
        }

        cursor.into_inner()
    }

    #[test]
    fn parse_template_extracts_body_bullet_styles() {
        let master_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld name="Master"/>
  <p:txStyles>
    <p:bodyStyle>
      <a:lvl1pPr marL="342900" indent="-171450">
        <a:buFont typeface="Wingdings"/>
        <a:buChar char="§"/>
      </a:lvl1pPr>
      <a:lvl2pPr marL="685800" indent="-171450">
        <a:buChar char="•"/>
      </a:lvl2pPr>
      <a:lvl3pPr marL="1028700" indent="-171450"/>
      <a:lvl4pPr marL="1371600" indent="-171450"/>
      <a:lvl5pPr marL="1714500" indent="-171450"/>
    </p:bodyStyle>
  </p:txStyles>
</p:sldMaster>"#;
        let bytes = build_template_archive(
            master_xml,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#,
            &[],
        );
        let template = parse_template_from_bytes(&bytes).unwrap();

        let master = template.masters.first().expect("expected parsed master");
        let text_styles = master.text_styles.as_ref().expect("expected text styles");
        let body_style = text_styles.body_style.as_ref().expect("expected body style");

        assert_eq!(body_style.levels.len(), 5);
        let lvl1 = &body_style.levels[0];
        assert_eq!(lvl1.bullet_char, Some('§'));
        assert_eq!(lvl1.bullet_font.as_deref(), Some("Wingdings"));
        assert_eq!(lvl1.mar_l_emu, Some(342_900));
        assert_eq!(lvl1.indent_emu, Some(-171_450));
    }

    #[test]
    fn parse_template_extracts_master_media_relationships_and_fixed_picture_shapes() {
        fn assert_pt_eq(actual: f64, expected: f64) {
            assert!(
                (actual - expected).abs() < 0.001,
                "expected {expected}, got {actual}"
            );
        }

        let master_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:cSld name="Master">
    <p:spTree>
      <p:pic>
        <p:nvPicPr>
          <p:cNvPr id="7" name="Logo"/>
          <p:nvPr userDrawn="1"/>
        </p:nvPicPr>
        <p:blipFill>
          <a:blip r:embed="rIdMedia1"/>
        </p:blipFill>
        <p:spPr>
          <a:xfrm>
            <a:off x="914400" y="1828800"/>
            <a:ext cx="2743200" cy="914400"/>
          </a:xfrm>
        </p:spPr>
      </p:pic>
    </p:spTree>
  </p:cSld>
</p:sldMaster>"#;
        let master_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship
    Id="rIdMedia1"
    Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
    Target="../media/image1.png"/>
</Relationships>"#;
        let bytes = build_template_archive(
            master_xml,
            master_rels,
            &[("ppt/media/image1.png", &[0x89, b'P', b'N', b'G'])],
        );
        let template = parse_template_from_bytes(&bytes).unwrap();

        assert_eq!(template.media.len(), 1);
        let media = &template.media[0];
        assert_eq!(media.path, "ppt/media/image1.png");
        assert_eq!(media.content_type, "image/png");

        let master = template.masters.first().expect("expected parsed master");
        assert_eq!(
            master.media_rels.get("rIdMedia1").map(String::as_str),
            Some("../media/image1.png")
        );
        assert_eq!(master.fixed_shapes.len(), 1);
        let shape = &master.fixed_shapes[0];
        assert_eq!(shape.id, 7);
        assert_eq!(shape.name, "Logo");
        assert_pt_eq(shape.frame.x_pt, 72.0);
        assert_pt_eq(shape.frame.y_pt, 144.0);
        assert_pt_eq(shape.frame.w_pt, 216.0);
        assert_pt_eq(shape.frame.h_pt, 72.0);
        match &shape.shape_type {
            MasterShapeType::Picture { rel_id } => assert_eq!(rel_id, "rIdMedia1"),
            other => panic!("expected picture shape, got {other:?}"),
        }
    }
}
