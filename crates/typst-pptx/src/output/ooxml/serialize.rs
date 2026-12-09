//! XML serialization for OOXML AST elements.
//!
//! This module provides functions to serialize [`Element`] trees to XML strings.
//! It uses `quick_xml` for proper escaping and event-based writing.
//!
//! # Panics
//!
//! Serialization functions panic on write failures (which shouldn't occur
//! when writing to in-memory buffers) and on invalid UTF-8 output.

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};

use super::core::{Attribute, Element, ElementContent};

/// Serialize an element to a complete XML document string (with declaration).
///
/// # Panics
///
/// Panics if XML writing or UTF-8 conversion fails (shouldn't happen with in-memory buffers).
#[must_use]
pub fn serialize(element: &Element) -> String {
    let mut writer = Writer::new(Vec::new());

    // Write XML declaration: <?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))
        .expect("write xml decl");

    write_element(&mut writer, element);

    String::from_utf8(writer.into_inner()).expect("valid UTF-8")
}

/// Serialize an element to XML without the declaration (for embedding).
///
/// # Panics
///
/// Panics if XML writing or UTF-8 conversion fails (shouldn't happen with in-memory buffers).
#[must_use]
pub fn serialize_fragment(element: &Element) -> String {
    let mut writer = Writer::new(Vec::new());
    write_element(&mut writer, element);
    String::from_utf8(writer.into_inner()).expect("valid UTF-8")
}

/// Write an element to the writer.
fn write_element(writer: &mut Writer<Vec<u8>>, element: &Element) {
    let tag_name = element.qualified_name();

    match &element.content {
        ElementContent::Empty => {
            let start = build_start_tag(&tag_name, &element.attributes);
            writer.write_event(Event::Empty(start)).expect("write empty");
        }

        ElementContent::Text(text) => {
            let mut start = build_start_tag(&tag_name, &element.attributes);

            // Add xml:space="preserve" for whitespace-sensitive text, but NOT for
            // DrawingML <a:t> elements where whitespace is already preserved by spec.
            // Adding it to <a:t> triggers PowerPoint's repair dialog.
            if tag_name != "a:t" && needs_space_preserve(text) {
                start.push_attribute(("xml:space", "preserve"));
            }

            writer.write_event(Event::Start(start)).expect("write start");
            writer
                .write_event(Event::Text(BytesText::new(text)))
                .expect("write text");
            writer
                .write_event(Event::End(BytesEnd::new(&tag_name)))
                .expect("write end");
        }

        ElementContent::Children(children) => {
            let start = build_start_tag(&tag_name, &element.attributes);

            if children.is_empty() {
                // Empty children list - write as self-closing element
                writer.write_event(Event::Empty(start)).expect("write empty");
            } else {
                writer.write_event(Event::Start(start)).expect("write start");
                for child in children {
                    write_element(writer, child);
                }
                writer
                    .write_event(Event::End(BytesEnd::new(&tag_name)))
                    .expect("write end");
            }
        }

        ElementContent::RawXml(xml) => {
            // Special case for raw XML passthrough - write directly without escaping
            // This is used by the __raw_xml__ marker element
            if element.name == "__raw_xml__" {
                // Write the raw XML content directly
                writer.get_mut().extend_from_slice(xml.as_bytes());
            } else {
                // For normal elements with raw XML content, wrap in element tags
                let start = build_start_tag(&tag_name, &element.attributes);
                writer.write_event(Event::Start(start)).expect("write start");
                writer.get_mut().extend_from_slice(xml.as_bytes());
                writer
                    .write_event(Event::End(BytesEnd::new(&tag_name)))
                    .expect("write end");
            }
        }
    }
}

/// Build a `BytesStart` with the given tag name and attributes.
fn build_start_tag<'a>(tag_name: &'a str, attributes: &[Attribute]) -> BytesStart<'a> {
    let mut start = BytesStart::new(tag_name);
    for attr in attributes {
        let attr_name = attr.qualified_name();
        start.push_attribute((attr_name.as_str(), attr.value.as_str()));
    }
    start
}

/// Whether XML 1.0 has a place for `c`: it allows no C0 control character
/// but tab, line feed and carriage return, and neither U+FFFE nor U+FFFF.
#[must_use]
pub fn is_xml_char(c: char) -> bool {
    !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}

/// An XML part's bytes without the characters XML 1.0 has no place for
/// ([`is_xml_char`]): a part holding one isn't well-formed, and
/// `PowerPoint` refuses or repairs it. They can't be markup, so only text
/// and attribute values lose them. Borrowed when there is none.
#[must_use]
pub fn xml_chars(xml: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    // In UTF-8 the control characters are single bytes, and U+FFFE and
    // U+FFFF are EF BF BE and EF BF BF; no other character has these bytes.
    let at = |i: usize| -> usize {
        match xml[i] {
            b'\t' | b'\n' | b'\r' => 0,
            0..=0x1f => 1,
            0xef if xml.get(i + 1) == Some(&0xbf)
                && matches!(xml.get(i + 2), Some(0xbe | 0xbf)) =>
            {
                3
            }
            _ => 0,
        }
    };
    if !(0..xml.len()).any(|i| at(i) > 0) {
        return std::borrow::Cow::Borrowed(xml);
    }
    let mut out = Vec::with_capacity(xml.len());
    let mut i = 0;
    while i < xml.len() {
        match at(i) {
            0 => {
                out.push(xml[i]);
                i += 1;
            }
            n => i += n,
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Check if text content needs xml:space="preserve".
fn needs_space_preserve(text: &str) -> bool {
    text.starts_with(' ') || text.ends_with(' ') || text.contains("  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_chars_drops_what_xml_has_no_place_for() {
        let text =
            "a\u{1}b\u{8}c\u{b}d\u{c}e\u{1f}f\u{fffe}g\u{ffff}h\tj\nk\rl\u{fffd}m\u{e9}";
        let elem = Element::new(None, "t").with_text(text).with_attr("descr", "x\u{2}y");
        let xml = serialize(&elem);
        let clean = xml_chars(xml.as_bytes());
        let clean = std::str::from_utf8(&clean).unwrap();
        assert!(roxmltree::Document::parse(clean).is_ok(), "{clean:?}");
        assert!(clean.contains("abcdefgh\tj\nk\rl\u{fffd}m\u{e9}"), "{clean:?}");
        assert!(clean.contains(r#"descr="xy""#), "{clean:?}");
        assert!(matches!(xml_chars(b"<a>ok</a>"), std::borrow::Cow::Borrowed(_)));
        assert_eq!(text.chars().filter(|c| !is_xml_char(*c)).count(), 7);
    }

    #[test]
    fn test_serialize_empty_element() {
        let elem = Element::empty(Some("a"), "ext")
            .with_attr("cx", "100")
            .with_attr("cy", "200");
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:ext"));
        assert!(xml.contains("cx=\"100\""));
        assert!(xml.contains("cy=\"200\""));
        assert!(xml.contains("/>") || xml.contains("</a:ext>"));
    }

    #[test]
    fn test_serialize_text_element() {
        let elem = Element::new(Some("a"), "t").with_text("Hello World");
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<a:t>Hello World</a:t>"));
    }

    #[test]
    fn test_serialize_text_with_whitespace() {
        // Non-a:t elements get xml:space="preserve" for whitespace text
        let elem = Element::new(Some("dc"), "title").with_text("  Hello  ");
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("xml:space=\"preserve\""));
        assert!(xml.contains("  Hello  "));

        // a:t elements do NOT get xml:space="preserve" (OOXML preserves by spec)
        let elem = Element::new(Some("a"), "t").with_text("  Hello  ");
        let xml = serialize_fragment(&elem);
        assert!(!xml.contains("xml:space"), "a:t should not have xml:space");
        assert!(xml.contains("  Hello  "));
    }

    #[test]
    fn test_serialize_nested_elements() {
        let elem = Element::new(Some("p"), "sp").with_child(
            Element::new(Some("p"), "nvSpPr").with_child(
                Element::empty(Some("p"), "cNvPr")
                    .with_attr("id", "1")
                    .with_attr("name", "Shape 1"),
            ),
        );
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("<p:sp>"));
        assert!(xml.contains("<p:nvSpPr>"));
        assert!(xml.contains("<p:cNvPr"));
        assert!(xml.contains("id=\"1\""));
        assert!(xml.contains("name=\"Shape 1\""));
        assert!(xml.contains("</p:nvSpPr>"));
        assert!(xml.contains("</p:sp>"));
    }

    #[test]
    fn test_serialize_with_ns_attr() {
        let elem = Element::empty(Some("a"), "blip").with_ns_attr("r", "embed", "rId1");
        let xml = serialize_fragment(&elem);
        assert!(xml.contains("r:embed=\"rId1\""));
    }

    #[test]
    fn test_serialize_full_document() {
        let elem = Element::new(Some("p"), "sld").with_child(
            Element::new(Some("p"), "cSld").with_child(Element::empty(Some("p"), "bg")),
        );
        let xml = serialize(&elem);
        assert!(xml.starts_with("<?xml"));
        assert!(xml.contains("version=\"1.0\""));
        assert!(xml.contains("encoding=\"UTF-8\""));
        assert!(xml.contains("<p:sld>"));
    }

    #[test]
    fn test_serialize_empty_children() {
        // Element with empty children vec should serialize as self-closing
        let elem = Element::new(Some("a"), "lstStyle");
        let xml = serialize_fragment(&elem);
        // Should be self-closing since no children
        assert!(xml.contains("<a:lstStyle") && xml.contains("/>"));
    }

    #[test]
    fn test_serialize_special_characters() {
        let elem = Element::new(Some("a"), "t").with_text("Tom & Jerry < > \"quotes\"");
        let xml = serialize_fragment(&elem);
        // quick_xml should escape special characters
        assert!(xml.contains("&amp;"));
        assert!(xml.contains("&lt;"));
        assert!(xml.contains("&gt;"));
    }
}
