//! Utility functions for PPTX XML parsing

use crate::types::{ColorModifiers, ColorTransform, Rgb};
use quick_xml::events::BytesStart;

/// EMU (English Metric Units) per point
/// 1 inch = 914400 EMU, 1 inch = 72 pt, so 1 pt = 12700 EMU
pub const EMU_PER_POINT: i64 = 12700;

/// Convert EMU (English Metric Units) to points
/// PPTX uses EMU for all dimensions: 1 pt = 12700 EMU
#[inline]
#[must_use]
#[allow(clippy::cast_precision_loss)] // PPTX EMU values are well within practical f64 precision.
pub fn emu_to_pt(emu: i64) -> f64 {
    emu as f64 / EMU_PER_POINT as f64
}

/// Extract an attribute value from an XML element by local name
#[must_use]
pub fn get_attr(e: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    e.attributes()
        .filter_map(std::result::Result::ok)
        .find(|a| a.key.local_name().as_ref() == name)
        .map(|a| String::from_utf8_lossy(&a.value).to_string())
}

/// A bullet's character (`a:buChar/@char`), with XML's character and entity
/// references resolved: `&#8226;` is `•`.
#[must_use]
pub fn bullet_char(e: &BytesStart<'_>) -> Option<char> {
    let attr = e
        .attributes()
        .filter_map(std::result::Result::ok)
        .find(|a| a.key.local_name().as_ref() == b"char")?;
    attr.unescape_value().ok()?.chars().next()
}

/// Capture a supported OOXML color modifier into `mods`.
///
/// Returns `true` when `tag` is a known color modifier, even if its value is
/// absent or malformed.
///
/// This is the single funnel through which every parse site (backgrounds,
/// layouts, masters, table styles) captures color modifiers. Transforms
/// outside {`tint`, `shade`, `lumMod`, `lumOff`} — `satMod`, `hueMod`,
/// `alpha`, etc. — are *intentionally* not captured: this function returns
/// `false` for them, callers skip the element, and the shared resolver
/// (`output::apply_color_modifiers`) never sees them. Support for a new
/// transform starts by adding an arm here plus a value-semantics helper in
/// `types.rs`.
pub fn capture_color_modifier(
    mods: &mut ColorModifiers,
    tag: &[u8],
    e: &BytesStart<'_>,
) -> bool {
    match tag {
        b"tint" => {
            if let Some(value) = get_attr(e, b"val").and_then(|val| val.parse().ok()) {
                mods.tint = Some(value);
                mods.transforms.push(ColorTransform::Tint(value));
            }
        }
        b"shade" => {
            if let Some(value) = get_attr(e, b"val").and_then(|val| val.parse().ok()) {
                mods.shade = Some(value);
                mods.transforms.push(ColorTransform::Shade(value));
            }
        }
        b"lumMod" => {
            if let Some(value) = get_attr(e, b"val").and_then(|val| val.parse().ok()) {
                mods.lum_mod = Some(value);
                mods.transforms.push(ColorTransform::LumMod(value));
            }
        }
        b"lumOff" => {
            if let Some(value) = get_attr(e, b"val").and_then(|val| val.parse().ok()) {
                mods.lum_off = Some(value);
                mods.transforms.push(ColorTransform::LumOff(value));
            }
        }
        _ => return false,
    }
    true
}

/// Parse a 6-digit hex color (`RRGGBB`, optionally `#`-prefixed) to RGB.
///
/// Returns `None` for anything else. Operates on bytes, so multibyte input such
/// as `"aé☃"` (6 bytes, 3 chars) is rejected instead of panicking on a
/// mid-character slice.
#[must_use]
pub fn parse_hex_color(hex: &str) -> Option<Rgb> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    match hex.as_bytes() {
        [r0, r1, g0, g1, b0, b1] => {
            Some(Rgb(hex_pair(*r0, *r1)?, hex_pair(*g0, *g1)?, hex_pair(*b0, *b1)?))
        }
        _ => None,
    }
}

/// Parse a CSS-style hex color: `#RGB` or `#RRGGBB` (the `#` is optional).
///
/// The 3-digit form doubles each digit (`#f0a` → `ff00aa`), matching Typst's
/// `rgb("#f0a")`. Multibyte input never panics.
#[must_use]
pub fn parse_css_hex_color(hex: &str) -> Option<Rgb> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    match hex.as_bytes() {
        [r, g, b] => Some(Rgb(hex_pair(*r, *r)?, hex_pair(*g, *g)?, hex_pair(*b, *b)?)),
        _ => parse_hex_color(hex),
    }
}

const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

const fn hex_pair(hi: u8, lo: u8) -> Option<u8> {
    match (hex_digit(hi), hex_digit(lo)) {
        (Some(hi), Some(lo)) => Some((hi << 4) | lo),
        _ => None,
    }
}

/// Parse a 6-character hex color string to RGB
/// Returns an error string for invalid hex strings
///
/// # Errors
///
/// Returns an error when the input is not a valid 6-character hex RGB string.
pub fn parse_hex_color_strict(hex: &str) -> Result<Rgb, String> {
    parse_hex_color(hex).ok_or_else(|| format!("Invalid hex color: {hex}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]

    use super::*;

    #[test]
    fn bullet_chars_resolve_references() {
        let read = |xml: &str| {
            let mut reader = quick_xml::Reader::from_str(xml);
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Empty(e) => bullet_char(&e),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(read(r#"<a:buChar char="&#8226;"/>"#), Some('•'));
        assert_eq!(read(r#"<a:buChar char="&amp;"/>"#), Some('&'));
        assert_eq!(read(r#"<a:buChar char="§"/>"#), Some('§'));
        assert_eq!(read("<a:buChar/>"), None);
    }

    #[test]
    fn test_emu_to_pt() {
        assert_eq!(emu_to_pt(12700), 1.0);
        assert_eq!(emu_to_pt(127_000), 10.0);
        assert_eq!(emu_to_pt(914_400), 72.0); // 1 inch
    }

    #[test]
    fn test_parse_hex_color() {
        assert_eq!(parse_hex_color("FF0000"), Some(Rgb(255, 0, 0)));
        assert_eq!(parse_hex_color("00FF00"), Some(Rgb(0, 255, 0)));
        assert_eq!(parse_hex_color("0000FF"), Some(Rgb(0, 0, 255)));
        assert_eq!(parse_hex_color("FFFFFF"), Some(Rgb(255, 255, 255)));
        assert_eq!(parse_hex_color("000000"), Some(Rgb(0, 0, 0)));
        assert_eq!(parse_hex_color("FFF"), None); // Too short
        assert_eq!(parse_hex_color("GGGGGG"), None); // Invalid hex
        assert_eq!(parse_hex_color("#FF0000"), Some(Rgb(255, 0, 0))); // optional '#'
        // Multibyte input: 6 bytes but 3 chars — must not panic on a mid-char slice.
        assert_eq!(parse_hex_color("aé☃"), None);
        assert_eq!(parse_hex_color("é4"), None);
        assert_eq!(parse_hex_color("FFFFFF7"), None); // Too long
    }

    #[test]
    fn test_parse_css_hex_color() {
        assert_eq!(parse_css_hex_color("#f0a"), Some(Rgb(255, 0, 170)));
        assert_eq!(parse_css_hex_color("F0A"), Some(Rgb(255, 0, 170)));
        assert_eq!(parse_css_hex_color("#FF0000"), Some(Rgb(255, 0, 0)));
        assert_eq!(parse_css_hex_color("#é4"), None); // 3 bytes, 2 chars
        assert_eq!(parse_css_hex_color("#ggg"), None);
        assert_eq!(parse_css_hex_color("#FFFF"), None);
    }
}
