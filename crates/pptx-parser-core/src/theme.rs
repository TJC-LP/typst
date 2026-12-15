//! Theme XML parsing for PPTX templates
//!
//! Parses `ppt/theme/theme1.xml` to extract color scheme and font scheme.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::types::{ColorScheme, FontScheme, ParsedTheme, Rgb};
use crate::util::get_attr;

/// Parse theme XML content into a `ParsedTheme`.
///
/// Extracts:
/// - Theme name from `<a:theme name="...">`
/// - Color scheme (12 colors) from `<a:clrScheme>`
/// - Font scheme (major/minor) from `<a:fontScheme>`
///
/// # Errors
///
/// Returns an error when the theme XML is malformed or missing required nested
/// theme structures.
pub fn parse_theme_xml(xml: &str) -> Result<ParsedTheme, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut theme_name = String::new();
    let mut color_scheme = ColorScheme::default();
    let mut font_scheme = FontScheme::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"theme" => {
                        theme_name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"clrScheme" => {
                        color_scheme = parse_color_scheme(&mut reader)?;
                    }
                    b"fontScheme" => {
                        font_scheme = parse_font_scheme(&mut reader)?;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in theme: {e}")),
            _ => {}
        }
    }

    Ok(ParsedTheme {
        name: theme_name,
        color_scheme,
        font_scheme,
        raw_xml: Some(xml.to_string()),
    })
}

/// Parse `<a:clrScheme>` element containing 12 theme colors.
fn parse_color_scheme(reader: &mut Reader<&[u8]>) -> Result<ColorScheme, String> {
    let mut scheme = ColorScheme::default();
    let mut current_color_name: Option<String> = None;
    let mut depth = 1;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let name = e.local_name();
                match name.as_ref() {
                    b"dk1" | b"lt1" | b"dk2" | b"lt2" | b"accent1" | b"accent2"
                    | b"accent3" | b"accent4" | b"accent5" | b"accent6" | b"hlink"
                    | b"folHlink" => {
                        current_color_name =
                            Some(String::from_utf8_lossy(name.as_ref()).to_string());
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name();
                if let Some(ref color_name) = current_color_name
                    && let Some(rgb) = parse_color_element(&e, name.as_ref())?
                {
                    set_color(&mut scheme, color_name, rgb);
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                let name = e.local_name();
                match name.as_ref() {
                    b"dk1" | b"lt1" | b"dk2" | b"lt2" | b"accent1" | b"accent2"
                    | b"accent3" | b"accent4" | b"accent5" | b"accent6" | b"hlink"
                    | b"folHlink" => {
                        current_color_name = None;
                    }
                    b"clrScheme" => break,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in clrScheme".to_string()),
            Err(e) => return Err(format!("XML error in clrScheme: {e}")),
            _ => {}
        }
    }

    Ok(scheme)
}

/// Parse color value from `<a:srgbClr val="RRGGBB"/>` or `<a:sysClr lastClr="RRGGBB"/>`.
fn parse_color_element(
    e: &quick_xml::events::BytesStart<'_>,
    name: &[u8],
) -> Result<Option<Rgb>, String> {
    match name {
        b"srgbClr" => {
            if let Some(val) = get_attr(e, b"val") {
                return Ok(Some(parse_hex_color(&val)?));
            }
        }
        b"sysClr" => {
            if let Some(val) = get_attr(e, b"lastClr") {
                return Ok(Some(parse_hex_color(&val)?));
            }
        }
        _ => {}
    }
    Ok(None)
}

/// Parse hex color string "RRGGBB" into Rgb.
fn parse_hex_color(hex: &str) -> Result<Rgb, String> {
    crate::util::parse_hex_color_strict(hex)
}

/// Set color in scheme by name.
fn set_color(scheme: &mut ColorScheme, name: &str, rgb: Rgb) {
    match name {
        "dk1" => scheme.dk1 = rgb,
        "lt1" => scheme.lt1 = rgb,
        "dk2" => scheme.dk2 = rgb,
        "lt2" => scheme.lt2 = rgb,
        "accent1" => scheme.accent1 = rgb,
        "accent2" => scheme.accent2 = rgb,
        "accent3" => scheme.accent3 = rgb,
        "accent4" => scheme.accent4 = rgb,
        "accent5" => scheme.accent5 = rgb,
        "accent6" => scheme.accent6 = rgb,
        "hlink" => scheme.hlink = rgb,
        "folHlink" => scheme.fol_hlink = rgb,
        _ => {}
    }
}

/// Parse `<a:fontScheme>` element.
fn parse_font_scheme(reader: &mut Reader<&[u8]>) -> Result<FontScheme, String> {
    let mut scheme = FontScheme::default();
    let mut in_major = false;
    let mut in_minor = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"majorFont" => in_major = true,
                    b"minorFont" => in_minor = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name();
                if name.as_ref() == b"latin"
                    && let Some(typeface) = get_attr(&e, b"typeface")
                {
                    if in_major {
                        scheme.major_latin = typeface;
                    } else if in_minor {
                        scheme.minor_latin = typeface;
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"majorFont" => in_major = false,
                    b"minorFont" => in_minor = false,
                    b"fontScheme" => break,
                    _ => {}
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in fontScheme".to_string()),
            Err(e) => return Err(format!("XML error in fontScheme: {e}")),
            _ => {}
        }
    }

    Ok(scheme)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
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

    #[test]
    fn parse_theme_extracts_name() {
        let theme = parse_theme_xml(SAMPLE_THEME).unwrap();
        assert_eq!(theme.name, "TestTheme");
    }

    #[test]
    fn parse_theme_extracts_colors() {
        let theme = parse_theme_xml(SAMPLE_THEME).unwrap();
        assert_eq!(theme.color_scheme.dk1, Rgb(0, 0, 0));
        assert_eq!(theme.color_scheme.lt1, Rgb(255, 255, 255));
        assert_eq!(theme.color_scheme.accent1, Rgb(0x30, 0x54, 0x96));
    }

    #[test]
    fn parse_theme_extracts_fonts() {
        let theme = parse_theme_xml(SAMPLE_THEME).unwrap();
        assert_eq!(theme.font_scheme.major_latin, "Calibri Light");
        assert_eq!(theme.font_scheme.minor_latin, "Calibri");
    }
}
