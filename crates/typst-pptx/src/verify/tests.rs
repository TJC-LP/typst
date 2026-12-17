//! The verifier against decks this exporter wrote, and against copies of
//! them doctored to carry each kind of loss or corruption it must catch.
//! Nothing here compares bytes; every broken deck is derived from a clean
//! export during the test.
//!
//! - clean export                → no findings
//! - `<a:t>` text removed        → text-runs ERROR (and text accounting)
//! - media part dropped          → assets ERROR
//! - full-slide occluder added   → occlusion ERROR
//! - text box over a table       → occlusion ERROR
//! - text box clear of the table → no findings
//! - shape text duplicated       → duplicates WARN, no ERROR
//! - same-colour run injected    → contrast WARN, no ERROR
//! - text in a filled block, loop rows and adjacent tables → no findings
//! - template text the master and layout carry on every slide → no findings
//! - the same with one slide hiding them, or a slide's own text removed
//!   → text-runs ERROR
//! - page numbers drawn as template art, carried by the layout's
//!   slide-number field → no findings; a slide hiding it → text-runs ERROR

use std::io::{Cursor, Read, Write};
use std::num::NonZeroUsize;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::PageRanges;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use super::{VerifyReport, text_accounting, verify_pptx_bytes};
use crate::PptxOptions;

/// Plain prose, a list and a table: exports without loss.
const CLEAN: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Verify Probe Deck

Alphaline sentinel prose with several stable words for reconciliation.

- Bravoline bullet item
- Charlieline bullet item

#table(
  columns: 2,
  [Metric], [Value],
  [Deltaline], [42.5],
)
";

/// A picture under a caption.
const IMAGE: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Image Probe

Echoline caption text under the placed image.

#image(\"image.png\", width: 240pt)
";

/// White text in filled blocks, one of them beside a table.
const FILLED_BLOCK_BANNER: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 14pt)

= Banner Probe

#let data-table(name, ..cells) = layout(size => {
  block(fill: rgb(\"#1F3864\"), width: 100%, inset: 6pt)[#text(fill: white, weight: \"bold\")[#name]]
  table(columns: 3, ..cells)
})

#data-table([Stand-Alone Transactions], [A], [B], [C], [1], [2], [3])

#v(20pt)
#block(fill: rgb(\"#1F3864\"), width: 100%, inset: 6pt)[#text(fill: white, weight: \"bold\")[Control Banner]]
";

/// Loop-generated paragraphs, a spread-built table and a literal table.
const LOOPS_AND_TABLES: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Verify Probe

#let items = (\"Alphaline\", \"Betaline\", \"Gammaline\")
#for it in items [Loop row #it \\ ]

#let data = (([Cell Adam], [1.25]), ([Cell Bravo], [2.50]))
#table(columns: 2, ..data.flatten())

#table(columns: 2, [Lit Charlie], [3.75])
";

/// A direct text box 120 pt tall at y = 100 pt, ending at 220 pt, above a
/// table that starts `gap` below the heading: with a 120 pt gap the table
/// starts at about 182 pt, inside the box; with 170 pt, below it.
fn text_box_and_table(gap: u32) -> String {
    format!(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n\
         #set text(size: 16pt)\n\
         #[#place(dx: 0pt, dy: 64pt, box(width: 400pt, height: 120pt, \
           text(size: 12pt)[Echoline sentinel caption])) \
           #label(\"pptx:slide:1:dtb:0:x=36.0;y=100.0;w=400.0;h=120.0;tv=top;as=1;af=1\")]\n\n\
         = Overlap Probe\n\n\
         #v({gap}pt)\n\n\
         #table(columns: 2, [Metric], [Value], [Deltaline], [42.5])\n"
    )
}

/// Three pages on the template's "Title Only" layout. Each draws, as
/// template art, the banner the master carries in a static text box and the
/// note the layout carries in one, then its own line of text.
const ON_TEMPLATE: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)
#metadata(read(\"template.potx\", encoding: none)) <pptx:template>

#for page in range(1, 4) [
  #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:\" + str(page) + \":layout:Title Only\")]
  #[#place(dx: 600pt, dy: -30pt, text(size: 11pt)[Restricted Distribution Banner]) #label(\"pptx:art\")]
  #[#place(bottom + left, dy: 30pt, text(size: 9pt)[Layoutnote corner text]) #label(\"pptx:art\")]
  Bodyline sentinel text for slide #page.
  #if page < 3 { pagebreak() }
]
";

/// Twelve pages on the template's "Title Only" layout, each drawing its page
/// number as template art: the layout's slide-number field carries it.
const NUMBERED: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)
#metadata(read(\"template.potx\", encoding: none)) <pptx:template>

#for page in range(1, 13) [
  #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:\" + str(page) + \":layout:Title Only\")]
  #[#place(bottom + right, dy: 30pt, text(size: 9pt, str(page))) #label(\"pptx:art\")]
  Bodyline sentinel text.
  #if page < 12 { pagebreak() }
]
";

/// A full-slide (960 × 540 pt) opaque white rectangle with no text.
const OCCLUDER_SP: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="990" name="Injected Occluder"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12192000" cy="6858000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></p:spPr><p:txBody><a:bodyPr/><a:p/></p:txBody></p:sp>"#;

/// A small shape whose run colour equals its own fill.
const SAME_COLOR_SP: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="991" name="Injected Contrast"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="100" y="100"/><a:ext cx="1000000" cy="500000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="112233"/></a:solidFill></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang="en-US"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:rPr><a:t>invisible sentinel run</a:t></a:r></a:p></p:txBody></p:sp>"#;

/// A 2 × 1 pixel PNG.
const PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1,
    8, 2, 0, 0, 0, 123, 64, 232, 221, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248,
    207, 0, 4, 255, 1, 7, 0, 1, 255, 226, 35, 158, 89, 0, 0, 0, 0, 73, 69, 78, 68, 174,
    66, 96, 130,
];

#[test]
fn clean_export_verifies_clean() {
    let (document, deck) = export(CLEAN);
    let report = verify(&document, &deck);
    assert!(
        !report.has_errors() && report.warning_count() == 0,
        "the clean deck should verify clean:\n{}",
        report.render_human()
    );
    // The frame inventory must actually claim tokens.
    assert!(report.text_runs.claimed_tokens >= 10, "{}", report.render_human());
    assert_eq!(report.text_runs.matched_tokens, report.text_runs.claimed_tokens);
    assert_eq!(report.text_runs.pages, 1);
    assert_eq!(report.text_runs.slides, 1);
}

#[test]
fn a_deck_of_some_pages_is_checked_against_them() {
    // Pages 1 and 3 of three exported: the text of page 2 isn't in the
    // deck, and isn't claimed when the check is given the same pages.
    let document = compile(
        "#set page(width: 960pt, height: 540pt)\n\
         Alphaline first\n#pagebreak()\n\
         Bravoline second\n#pagebreak()\n\
         Charlieline third",
    );
    let pages = PageRanges::new(vec![
        NonZeroUsize::new(1)..=NonZeroUsize::new(1),
        NonZeroUsize::new(3)..=None,
    ]);
    let options = PptxOptions {
        pages: Some(pages.clone()),
        ..PptxOptions::default()
    };
    let deck = crate::pptx(&document, &options).unwrap().bytes;

    let report = verify_pptx_bytes(&document, &deck, Some(&pages)).unwrap();
    assert!(!report.has_errors(), "{}", report.render_human());
    assert_eq!(report.text_runs.pages, 2);
    assert_eq!(report.text_runs.slides, 2);

    // Checked against every page, page 2's text is lost.
    let section = text_accounting(&document, &deck, None).unwrap();
    assert_eq!(section.pages, 3);
    assert!(
        section.missing.iter().any(|m| m.token == "bravoline" && m.page == 2),
        "{section:?}"
    );
    assert!(section.missing.iter().all(|m| m.page == 2), "{section:?}");
}

#[test]
fn removed_text_run_is_an_error() {
    let (document, deck) = export(CLEAN);
    let broken = patch_slide1(&deck, |xml| {
        assert!(xml.contains("Alphaline"), "the sentinel word is in the deck");
        xml.replace("Alphaline", "")
    });
    let report = verify(&document, &broken);
    assert!(report.has_errors(), "{}", report.render_human());
    assert!(
        report.text_runs.missing.iter().any(
            |missing| missing.token == "alphaline" && missing.found < missing.claimed
        ),
        "alphaline should be reported missing:\n{}",
        report.render_human()
    );

    // Text accounting alone finds the same loss, and nothing in the clean deck.
    let section = text_accounting(&document, &broken, None).unwrap();
    assert!(section.missing.iter().any(|missing| missing.token == "alphaline"));
    assert!(text_accounting(&document, &deck, None).unwrap().missing.is_empty());
}

#[test]
fn dropped_media_part_is_an_error() {
    let (document, deck) = export(IMAGE);
    let clean = verify(&document, &deck);
    assert!(!clean.has_errors(), "{}", clean.render_human());

    let mut dropped = 0;
    let broken = rewrite_parts(&deck, |name, data| {
        if name.starts_with("ppt/media/") {
            dropped += 1;
            None
        } else {
            Some(data)
        }
    });
    assert!(dropped > 0, "the image deck should carry a media part");
    let report = verify(&document, &broken);
    assert!(report.has_errors(), "{}", report.render_human());
    assert!(
        report
            .assets
            .errors
            .iter()
            .any(|error| error.contains("missing part")),
        "expected a missing-part asset error:\n{}",
        report.render_human()
    );
}

#[test]
fn injected_full_slide_occluder_is_an_error() {
    let (document, deck) = export(CLEAN);
    let broken = patch_slide1(&deck, |xml| append_to_sp_tree(&xml, OCCLUDER_SP));
    let report = verify(&document, &broken);
    assert!(report.has_errors(), "{}", report.render_human());
    assert!(
        report
            .occlusion
            .errors
            .iter()
            .any(|error| error.contains("Injected Occluder")),
        "the injected occluder should be flagged:\n{}",
        report.render_human()
    );
}

#[test]
fn text_box_over_table_is_an_occlusion_error() {
    let (document, deck) = export(&text_box_and_table(120));
    let report = verify(&document, &deck);
    assert!(
        report
            .occlusion
            .errors
            .iter()
            .any(|error| error.contains("below the top of table")),
        "the text box reaching into the table should be flagged:\n{}",
        report.render_human()
    );
}

#[test]
fn text_box_clear_of_table_verifies_clean() {
    let (document, deck) = export(&text_box_and_table(170));
    let report = verify(&document, &deck);
    assert!(!report.has_errors(), "{}", report.render_human());
    assert_eq!(report.occlusion.slides_checked, 1);
}

#[test]
fn duplicated_shape_text_is_a_warning_not_an_error() {
    let (document, deck) = export(CLEAN);
    let broken = patch_slide1(&deck, |xml| {
        let duplicate = sp_containing(&xml, "Alphaline");
        append_to_sp_tree(&xml, &duplicate)
    });
    let report = verify(&document, &broken);
    assert!(!report.has_errors(), "duplicates are advisory:\n{}", report.render_human());
    assert!(
        report
            .duplicates
            .warnings
            .iter()
            .any(|warning| warning.contains("identical text")),
        "expected a duplicate-text warning:\n{}",
        report.render_human()
    );
}

#[test]
fn same_color_text_on_fill_is_a_warning() {
    let (document, deck) = export(CLEAN);
    let broken = patch_slide1(&deck, |xml| append_to_sp_tree(&xml, SAME_COLOR_SP));
    let report = verify(&document, &broken);
    assert!(!report.has_errors(), "contrast is advisory:\n{}", report.render_human());
    assert!(
        report
            .contrast
            .warnings
            .iter()
            .any(|warning| warning.contains("112233")),
        "expected a same-colour contrast warning:\n{}",
        report.render_human()
    );
}

#[test]
fn filled_block_banner_verifies_clean() {
    let (document, deck) = export(FILLED_BLOCK_BANNER);
    let report = verify(&document, &deck);
    assert_eq!(report.error_count(), 0, "{}", report.render_human());
}

#[test]
fn loops_and_tables_verify_clean() {
    let (document, deck) = export(LOOPS_AND_TABLES);
    let report = verify(&document, &deck);
    assert_eq!(report.error_count(), 0, "{}", report.render_human());
}

#[test]
fn template_text_on_every_slide_verifies_clean() {
    let (document, deck) = export(ON_TEMPLATE);
    // The art is left out of the slides: only the master and layout carry it.
    for n in 1..=3 {
        let slide = part(&deck, &format!("ppt/slides/slide{n}.xml"));
        assert!(slide.contains("Bodyline"), "{slide}");
        assert!(
            !slide.contains("Restricted") && !slide.contains("Layoutnote"),
            "{slide}"
        );
    }
    let report = verify(&document, &deck);
    assert_eq!(report.error_count(), 0, "{}", report.render_human());
    assert_eq!(report.text_runs.matched_tokens, report.text_runs.claimed_tokens);
}

#[test]
fn template_text_a_slide_hides_is_an_error() {
    let (document, deck) = export(ON_TEMPLATE);
    // Slide 2 hides its layout's and master's shapes: two slides show the
    // banner and the note, the source drew them on three pages.
    let hidden = patch_part(&deck, "ppt/slides/slide2.xml", |xml| {
        xml.replacen("<p:sld ", "<p:sld showMasterSp=\"0\" ", 1)
    });
    let report = verify(&document, &hidden);
    for token in ["restricted", "layoutnote"] {
        assert!(
            report.text_runs.missing.iter().any(|missing| missing.token == token
                && missing.claimed == 3
                && missing.found == 2),
            "{token} should be reported missing:\n{}",
            report.render_human()
        );
    }

    // A slide's own text removed is still a loss, the template's text aside.
    let removed =
        patch_part(&deck, "ppt/slides/slide2.xml", |xml| xml.replace("Bodyline", ""));
    let report = verify(&document, &removed);
    assert!(
        report
            .text_runs
            .missing
            .iter()
            .any(|missing| missing.token == "bodyline" && missing.found == 2),
        "bodyline should be reported missing:\n{}",
        report.render_human()
    );
}

#[test]
fn slide_number_fields_verify_clean() {
    let (document, deck) = export(NUMBERED);
    // The numbers are left out of the slides: the layout's field shows them.
    let slide = part(&deck, "ppt/slides/slide11.xml");
    assert!(!slide.contains(">11<"), "{slide}");
    let layout = part(&deck, "ppt/slideLayouts/slideLayout1.xml");
    assert!(layout.contains(r#"type="slidenum""#), "{layout}");
    let report = verify(&document, &deck);
    assert_eq!(report.error_count(), 0, "{}", report.render_human());
    assert_eq!(report.text_runs.matched_tokens, report.text_runs.claimed_tokens);

    // Slide 11 hides its layout's shapes: no slide shows the number 11.
    let hidden = patch_part(&deck, "ppt/slides/slide11.xml", |xml| {
        xml.replacen("<p:sld ", "<p:sld showMasterSp=\"0\" ", 1)
    });
    let report = verify(&document, &hidden);
    assert!(
        report
            .text_runs
            .missing
            .iter()
            .any(|missing| missing.token == "11" && missing.found == 0),
        "11 should be reported missing:\n{}",
        report.render_human()
    );
}

#[test]
fn report_json_has_schema_version_1() {
    let (document, deck) = export(CLEAN);
    let json: serde_json::Value =
        serde_json::from_str(&verify(&document, &deck).to_json().unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json["fit"].is_null(), "fit is reserved (null) in schema 1");
    for (section, fields) in [
        (
            "text_runs",
            &["pages", "slides", "claimed_tokens", "matched_tokens", "missing"][..],
        ),
        ("assets", &["media_parts", "rels_parts", "errors", "warnings"]),
        ("occlusion", &["slides_checked", "errors"]),
        ("contrast", &["warnings"]),
        ("duplicates", &["warnings"]),
    ] {
        for field in fields {
            assert!(
                json[section].get(field).is_some(),
                "{section}.{field} is missing: {json:#}"
            );
        }
    }
}

#[test]
fn a_slide_that_is_not_well_formed_is_an_error_naming_it() {
    // A slide without text: no other check notices it can't be parsed.
    let (document, deck) = export("#rect(width: 100pt, height: 50pt, fill: red)");
    assert!(!verify(&document, &deck).has_errors());
    let broken =
        patch_slide1(&deck, |xml| xml.replacen("<p:spTree>", "<p:spTree>\u{1}", 1));
    let report = verify(&document, &broken);
    assert!(report.has_errors(), "{}", report.render_human());
    assert!(
        report.assets.errors.iter().any(|error| error
            .starts_with("slide 1 (ppt/slides/slide1.xml) is not well-formed")),
        "{}",
        report.render_human()
    );
}

#[test]
fn unreadable_deck_is_an_error() {
    let (document, _) = export(CLEAN);
    assert!(verify_pptx_bytes(&document, b"not a zip", None).is_err());
}

fn verify(document: &PagedDocument, deck: &[u8]) -> VerifyReport {
    verify_pptx_bytes(document, deck, None).expect("the deck is a zip archive")
}

/// Compile `text` and export it.
fn export(text: &str) -> (PagedDocument, Vec<u8>) {
    let document = compile(text);
    let deck = crate::pptx(&document, &PptxOptions::default())
        .expect("the document exports")
        .bytes;
    (document, deck)
}

/// A world with one source file, `image.png`, and typst's own fonts.
struct TestWorld {
    main: Source,
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn id(path: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap()).intern()
}

impl World for TestWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self::id("image.png") {
            Ok(Bytes::new(PNG))
        } else if id == self::id("template.potx") {
            Ok(Bytes::new(banner_template()))
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn compile(text: &str) -> PagedDocument {
    let fonts: Vec<Font> = typst_assets::fonts()
        .flat_map(|data| Font::iter(Bytes::new(data)))
        .collect();
    let world = TestWorld {
        main: Source::new(id("main.typ"), text.into()),
        library: LazyHash::new(Library::builder().build()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
    };
    typst::compile::<PagedDocument>(&world)
        .output
        .expect("the test document compiles")
}

/// Rewrite a deck part by part: `edit` returns `None` to drop a part.
fn rewrite_parts(
    deck: &[u8],
    mut edit: impl FnMut(&str, Vec<u8>) -> Option<Vec<u8>>,
) -> Vec<u8> {
    let mut input = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..input.len() {
        let mut entry = input.by_index(index).unwrap();
        let name = entry.name().to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if let Some(replacement) = edit(&name, data) {
            output
                .start_file(&name, zip::write::SimpleFileOptions::default())
                .unwrap();
            output.write_all(&replacement).unwrap();
        }
    }
    output.finish().unwrap().into_inner()
}

/// Apply a string transform to `ppt/slides/slide1.xml` only.
fn patch_slide1(deck: &[u8], patch: impl Fn(String) -> String) -> Vec<u8> {
    patch_part(deck, "ppt/slides/slide1.xml", patch)
}

/// Apply a string transform to the part `target` only.
fn patch_part(deck: &[u8], target: &str, patch: impl Fn(String) -> String) -> Vec<u8> {
    rewrite_parts(deck, |name, data| {
        if name == target {
            Some(patch(String::from_utf8(data).unwrap()).into_bytes())
        } else {
            Some(data)
        }
    })
}

fn append_to_sp_tree(xml: &str, snippet: &str) -> String {
    assert!(xml.contains("</p:spTree>"), "the slide closes its spTree");
    xml.replacen("</p:spTree>", &format!("{snippet}</p:spTree>"), 1)
}

/// The first whole `<p:sp>...</p:sp>` block containing `needle`.
fn sp_containing(xml: &str, needle: &str) -> String {
    xml.split("<p:sp>")
        .skip(1)
        .map(|sp| format!("<p:sp>{}</p:sp>", sp.split("</p:sp>").next().unwrap()))
        .find(|sp| sp.contains(needle))
        .unwrap_or_else(|| panic!("no <p:sp> block contains {needle:?}"))
}

/// One part of a deck as text.
fn part(deck: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
    let mut xml = String::new();
    archive
        .by_name(name)
        .unwrap_or_else(|_| panic!("the deck has {name}"))
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// A 960 × 540 pt template: a master with a title placeholder and a static
/// text box (the banner), and one layout, "Title Only", with a title
/// placeholder and a static text box of its own (the note).
fn banner_template() -> Vec<u8> {
    use crate::output::pptx::templates::{DEFAULT_MASTER_TEXT_STYLES, theme_xml};

    const NS: &str = concat!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#,
    );
    const REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
    const SLIDE_NUMBER: &str = r#"<a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr lang="en-US"/><a:t>‹#›</a:t></a:fld>"#;
    const TITLE: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="457200" y="457200"/><a:ext cx="11277600" cy="914400"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Click to edit Master title style</a:t></a:r></a:p></p:txBody></p:sp>"#;
    let text_box = |id: u32, y: u32, text: &str| {
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="TextBox {id}"/><p:cNvSpPr txBox="1"/><p:nvPr userDrawn="1"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="7620000" y="{y}"/><a:ext cx="3576066" cy="400110"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    };
    let rels = |kind: &str, target: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/{kind}" Target="{target}"/></Relationships>"#
        )
    };
    let parts = [
        (
            "ppt/presentation.xml",
            format!(
                r#"<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
            ),
        ),
        ("ppt/_rels/presentation.xml.rels", rels("slideMaster", "slideMasters/slideMaster1.xml")),
        ("ppt/theme/theme1.xml", theme_xml().to_string()),
        (
            "ppt/slideMasters/slideMaster1.xml",
            format!(
                r#"<p:sldMaster {NS}><p:cSld><p:spTree>{TREE}{TITLE}{banner}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>{DEFAULT_MASTER_TEXT_STYLES}</p:sldMaster>"#,
                banner = text_box(10, 34925, "Restricted Distribution Banner"),
            ),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            rels("slideLayout", "../slideLayouts/slideLayout1.xml").replace(
                "</Relationships>",
                &format!(r#"<Relationship Id="rId2" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#),
            ),
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml",
            format!(
                r#"<p:sldLayout {NS} type="titleOnly" preserve="1"><p:cSld name="Title Only"><p:spTree>{TREE}{TITLE}{note}{number}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
                note = text_box(11, 6400000, "Layoutnote corner text"),
                number = text_box(12, 6400000, "")
                    .replace("<a:r><a:t></a:t></a:r>", SLIDE_NUMBER)
                    .replace(r#"x="7620000""#, r#"x="11277600""#)
                    .replace(r#"cx="3576066""#, r#"cx="457200""#),
            ),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            rels("slideMaster", "../slideMasters/slideMaster1.xml"),
        ),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, xml) in parts {
        zip.start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
