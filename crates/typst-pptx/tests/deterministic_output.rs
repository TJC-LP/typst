//! Reproducible output: the same source gives a byte-identical deck, and
//! the timestamp in `docProps/core.xml` is the one asked for.

mod support;

use support::{Deck, compile_str, export, unzip};
use typst_pptx::PptxOptions;

/// Two media extensions (PNG and JPEG) so the `[Content_Types].xml`
/// defaults' order is exercised, a list, a table and a second slide.
const SOURCE: &str = r#"
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Reproducible deck

#image("/assets/gradient.jpg", width: 120pt)
#image("/assets/image1.png", width: 60pt)

- Alpha
- Beta

#pagebreak()

= Second slide

#table(columns: 2, [A], [1], [B], [2])
"#;

#[test]
fn exporting_twice_is_byte_identical() {
    let first = export(&compile_str(SOURCE)).bytes;
    let second = export(&compile_str(SOURCE)).bytes;
    assert!(!first.is_empty());
    assert!(first == second, "two exports of the same source differ");

    // The same document exported twice, too.
    let document = compile_str(SOURCE);
    assert!(export(&document).bytes == export(&document).bytes);
}

#[test]
fn each_media_extension_is_declared_once() {
    let deck = Deck::new(export(&compile_str(SOURCE)));
    let types = deck.xml("[Content_Types].xml");
    let declared: Vec<&str> = types
        .split("Extension=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert!(declared.iter().any(|e| *e == "jpg" || *e == "jpeg"), "{declared:?}");
    assert!(declared.contains(&"png"), "{declared:?}");
    let mut unique = declared.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), declared.len(), "{declared:?}");
}

#[test]
fn core_properties_use_the_timestamp_asked_for() {
    let deck = Deck::new(export(&compile_str(SOURCE)));
    let core = deck.xml("docProps/core.xml");
    assert!(
        core.contains(r#"<dcterms:created xsi:type="dcterms:W3CDTF">2020-01-02T03:04:05Z</dcterms:created>"#),
        "{core}"
    );
    assert!(
        core.contains(r#"<dcterms:modified xsi:type="dcterms:W3CDTF">2020-01-02T03:04:05Z</dcterms:modified>"#),
        "{core}"
    );
}

/// Another timestamp changes `docProps/core.xml` and nothing else.
#[test]
fn the_timestamp_changes_only_the_core_properties() {
    let document = compile_str(SOURCE);
    let a = unzip(&export(&document).bytes);
    let options = PptxOptions {
        timestamp: Some("2024-06-30T12:00:00Z".into()),
        ..PptxOptions::default()
    };
    let b = unzip(&typst_pptx::pptx(&document, &options).unwrap().bytes);
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    let changed: Vec<&String> = a.keys().filter(|name| a[*name] != b[*name]).collect();
    assert_eq!(changed, ["docProps/core.xml"]);
    assert!(
        String::from_utf8_lossy(&b["docProps/core.xml"]).contains("2024-06-30T12:00:00Z")
    );
}

/// The zip's entries are in the same order, with the same stored
/// timestamps, every time.
#[test]
fn zip_entries_are_in_a_fixed_order() {
    let names = |bytes: &[u8]| {
        let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        zip.file_names().map(String::from).collect::<Vec<_>>()
    };
    let first = names(&export(&compile_str(SOURCE)).bytes);
    let second = names(&export(&compile_str(SOURCE)).bytes);
    assert_eq!(first, second);
    assert_eq!(first[0], "[Content_Types].xml");
}
