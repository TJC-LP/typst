//! Reads a picture the deck writes as its original file: an EMF or WMF
//! picture (`PowerPoint`'s vector formats, which typst can't draw), kept
//! byte for byte from the template or the deck it came from.
//!
//! The deck template draws a preview of it for the PDF (a PNG rendered from
//! it, or a box saying what it is) and labels what it draws
//! `pptx:media:<format>`, `emf` or `wmf`, with the file itself as
//! `metadata(bytes)` inside the labelled element:
//!
//! ```typ
//! #[#box(width: 200pt, height: 100pt)[#metadata(data) #preview] <pptx:media:emf>]
//! ```
//!
//! The deck writes the file as a picture where the preview is, in place of
//! what the preview draws. A label without the file, or with a file that
//! isn't one of that format, leaves the preview as typst drew it, and the
//! report says so. So does a preview drawn rotated, skewed or reflected:
//! the deck's picture is upright and fills its rectangle.

use std::ops::ControlFlow;

use typst::foundations::{Content, Value};
use typst::introspection::MetadataElem;

/// Start of a media label; the rest is the file's format.
const PREFIX: &str = "pptx:media:";

/// The file a media label's element carries, as its picture's extension
/// and bytes; `None` for a label that isn't a media label, and why the
/// preview stays for one whose file is missing or not of its format.
pub(crate) fn read(
    label: &str,
    elem: &Content,
) -> Option<Result<(&'static str, Vec<u8>), String>> {
    let format = label.strip_prefix(PREFIX)?;
    Some(file(format, elem))
}

fn file(format: &str, elem: &Content) -> Result<(&'static str, Vec<u8>), String> {
    let ext = match format.to_ascii_lowercase().as_str() {
        "emf" => "emf",
        "wmf" => "wmf",
        _ => return Err(format!("its format, {format:?}, isn't EMF or WMF")),
    };
    let bytes = carried(elem).ok_or("it carries no file (metadata(bytes))")?;
    if !is_format(ext, &bytes) {
        return Err(format!("the file it carries isn't an {} file", ext.to_uppercase()));
    }
    Ok((ext, bytes))
}

/// The bytes of the first `metadata(bytes)` in the element, itself
/// included.
fn carried(elem: &Content) -> Option<Vec<u8>> {
    elem.traverse(&mut |content: Content| match content.to_packed::<MetadataElem>() {
        Some(metadata) => match &metadata.value {
            Value::Bytes(bytes) if !bytes.is_empty() => {
                ControlFlow::Break(bytes.to_vec())
            }
            _ => ControlFlow::Continue(()),
        },
        None => ControlFlow::Continue(()),
    })
    .break_value()
}

/// Whether `bytes` start as a file of the format does: an EMF's header
/// record (type 1) with its signature, a WMF's placeable header or its
/// metafile header.
fn is_format(ext: &str, bytes: &[u8]) -> bool {
    let u16_at =
        |at: usize| bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    match ext {
        "emf" => u32_at(0) == Some(1) && bytes.get(40..44) == Some(b" EMF"),
        "wmf" => {
            u32_at(0) == Some(0x9AC6_CDD7)
                || (matches!(u16_at(0), Some(1 | 2)) && u16_at(2) == Some(9))
        }
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use typst::foundations::{Bytes, NativeElement, Value};
    use typst::introspection::MetadataElem;
    use typst::layout::BoxElem;

    use super::{is_format, read};

    /// The smallest EMF `PowerPoint` opens: a header record for a 1 cm
    /// square and the end-of-file record.
    pub(crate) fn emf() -> Vec<u8> {
        let mut file = Vec::new();
        let mut put = |values: &[i32]| {
            for v in values {
                file.extend_from_slice(&v.to_le_bytes());
            }
        };
        // EMR_HEADER: type, size, bounds, frame (0.01 mm), signature,
        // version, file size, records, handles + reserved, description
        // length and offset, palette entries, device size (px, mm).
        put(&[1, 88, 0, 0, 99, 99, 0, 0, 1000, 1000]);
        put(&[0x464D_4520, 0x10000, 108, 2, 1, 0, 0, 0, 1920, 1080, 508, 286]);
        // EMR_EOF: type, size, palette entries and offset, size again.
        put(&[14, 20, 0, 16, 20]);
        file
    }

    /// The smallest WMF: a metafile header and the end-of-file record.
    pub(crate) fn wmf() -> Vec<u8> {
        let words: [u16; 12] = [1, 9, 0x0300, 12, 0, 0, 3, 0, 0, 3, 0, 0];
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn carrying(bytes: &[u8]) -> typst::foundations::Content {
        let metadata = MetadataElem::new(Value::Bytes(Bytes::new(bytes.to_vec()))).pack();
        BoxElem::new().with_body(Some(metadata)).pack()
    }

    #[test]
    fn reads_the_file_its_label_names() {
        let (ext, bytes) = read("pptx:media:emf", &carrying(&emf())).unwrap().unwrap();
        assert_eq!((ext, bytes), ("emf", emf()));
        let (ext, _) = read("pptx:media:WMF", &carrying(&wmf())).unwrap().unwrap();
        assert_eq!(ext, "wmf");
        assert!(read("pptx:art", &carrying(&emf())).is_none());
    }

    #[test]
    fn a_missing_or_wrong_file_leaves_the_preview() {
        let empty = BoxElem::new().pack();
        assert!(read("pptx:media:emf", &empty).unwrap().is_err());
        // An EMF labelled as a WMF, and the other way round.
        assert!(read("pptx:media:wmf", &carrying(&emf())).unwrap().is_err());
        assert!(read("pptx:media:emf", &carrying(&wmf())).unwrap().is_err());
        assert!(read("pptx:media:png", &carrying(&emf())).unwrap().is_err());
    }

    #[test]
    fn format_signatures() {
        assert!(is_format("emf", &emf()));
        assert!(is_format("wmf", &wmf()));
        let placeable = [0xD7, 0xCD, 0xC6, 0x9A, 0, 0];
        assert!(is_format("wmf", &placeable));
        assert!(!is_format("emf", &emf()[..40]));
        assert!(!is_format("wmf", b"\x89PNG"));
    }
}
