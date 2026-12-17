//! Text in the deck: run styles, escaped and special characters, quotes
//! and hyperlinks, each as typst set it.

mod support;

use support::{deck_fixture, deck_str, elements, paragraphs, shape_with, texts};

/// The run (`a:r`) whose text is `text`, on slide 1 of `xml`.
fn run(xml: &str, text: &str) -> String {
    elements(xml, "a:r")
        .into_iter()
        .find(|r| texts(r) == text)
        .unwrap_or_else(|| panic!("no run {text:?} in {xml}"))
}

/// The runs that make up `text`, which typst may set as several.
fn runs_of(xml: &str, text: &str) -> Vec<String> {
    let runs = elements(xml, "a:r");
    let found: Vec<String> = runs
        .into_iter()
        .filter(|r| !texts(r).is_empty() && text.contains(&texts(r)))
        .collect();
    assert!(!found.is_empty(), "no runs of {text:?} in {xml}");
    found
}

#[test]
fn colours_in_every_form() {
    let slide = deck_fixture("flow/styles.typ").slide(1);
    assert!(run(&slide, "Hex red").contains(r#"<a:srgbClr val="FF0000"/>"#));
    assert!(run(&slide, "Rgb green").contains(r#"<a:srgbClr val="008000"/>"#));
    // Typst's `blue` is #0074D9.
    assert!(run(&slide, "Named blue").contains(r#"<a:srgbClr val="0074D9"/>"#));
    let grey = run(&slide, "Luma grey");
    assert!(grey.contains(r#"<a:srgbClr val="808080"/>"#), "{grey}");
}

#[test]
fn font_families_and_sizes() {
    let slide = deck_fixture("flow/styles.typ").slide(1);
    assert!(run(&slide, "Mono family").contains(r#"typeface="DejaVu Sans Mono""#));
    assert!(run(&slide, "Modern family").contains(r#"typeface="NewComputerModern"#));
    assert!(run(&slide, "Big text").contains(r#"sz="2400""#));
    assert!(run(&slide, "Small text").contains(r#"sz="800""#));
}

#[test]
fn weight_style_underline_and_strike() {
    let slide = deck_fixture("flow/styles.typ").slide(1);
    assert!(run(&slide, "Underlined").contains(r#"u="sng""#));
    assert!(run(&slide, "Struck").contains(r#"strike="sngStrike""#));
    assert!(run(&slide, "Bold").contains(r#"b="1""#));
    assert!(run(&slide, "Italic").contains(r#"i="1""#));
    let both = run(&slide, "Bold italic");
    assert!(both.contains(r#"b="1""#) && both.contains(r#"i="1""#), "{both}");
    let struck_bold = run(&slide, "Struck bold");
    assert!(
        struck_bold.contains(r#"b="1""#) && struck_bold.contains(r#"strike="sngStrike""#),
        "{struck_bold}"
    );
    let blue = run(&slide, "Blue underlined");
    assert!(blue.contains(r#"u="sng""#) && blue.contains("0070C0"), "{blue}");
}

/// Bold segments in a paragraph are bold runs; the plain text between them
/// stays plain, and the paragraph stays one paragraph.
#[test]
fn bold_segments_inside_a_paragraph() {
    let slide = deck_fixture("flow/styles.typ").slide(1);
    let para = "A paragraph with several bold segments in the middle of plain text.";
    assert!(paragraphs(&slide).iter().any(|p| p == para), "{:?}", paragraphs(&slide));
    for bold in ["several", "segments", "of"] {
        let runs = elements(&slide, "a:r");
        let found =
            runs.iter().any(|r| texts(r).trim() == bold && r.contains(r#"b="1""#));
        assert!(found, "{bold} is a bold run");
    }
    for plain in runs_of(&slide, " in the middle ") {
        assert!(!plain.contains(r#"b="1""#), "{plain}");
    }
    // A bullet with a bold word: the bullet's paragraph, one bold run.
    let bullet = shape_with(&slide, "A bullet with");
    assert!(bullet.contains("<a:buChar") || bullet.contains("<a:buAutoNum"), "{bullet}");
    assert!(
        elements(&bullet, "a:r")
            .iter()
            .any(|r| texts(r) == "bold" && r.contains(r#"b="1""#))
    );
}

#[test]
fn escaped_and_special_characters_are_literal() {
    let deck = deck_fixture("flow/escapes.typ");
    let text = deck.all_text();
    for literal in [
        "Price $100 # 1",
        "Costs $5 & more: * _ [x] \\ and <tags> & \u{201C}quotes\u{201D}.",
        "Item with $9.99",
        "Item with a < b > c",
        "Styled $42",
        "$1,000",
        "A & B",
    ] {
        assert!(text.contains(literal), "{literal:?} in\n{text}");
    }
    // Escaped in the XML, never raw.
    let slide = deck.slide(1);
    assert!(slide.contains("&lt;tags&gt; &amp;"), "{slide}");
}

#[test]
fn typographic_quotes_as_typst_drew_them() {
    let text = deck_fixture("flow/smart_quotes.typ").all_text();
    for expected in [
        "\u{201C}Double quoted\u{201D} and \u{2018}single quoted\u{2019} text, it\u{2019}s here.",
        "\u{201C}Cell quote\u{201D}",
        "\"Straight quotes\" stay 'straight'.",
        "«Guillemets» here.",
    ] {
        assert!(text.contains(expected), "{expected:?} in\n{text}");
    }
}

/// Each authored link is written once, with its own target, and no link
/// text is duplicated.
#[test]
fn hyperlinks_once_each() {
    let deck = deck_fixture("flow/links.typ");
    let slide = deck.slide(1);
    let rels = deck.slide_rels(1);
    for target in [
        "https://example.com/docs",
        "https://example.com/guide",
        "https://example.com/other",
        "https://example.com/?q=Tom &amp; Jerry",
    ] {
        assert_eq!(
            rels.matches(&format!("Target=\"{target}\"")).count(),
            1,
            "{target}: {rels}"
        );
    }
    assert_eq!(rels.matches(r#"TargetMode="External""#).count(), 4, "{rels}");
    assert_eq!(slide.matches("<a:hlinkClick").count(), 4, "{slide}");
    let text = deck.all_text();
    assert_eq!(text.matches("Read the docs").count(), 1, "{text}");
    assert_eq!(text.matches("the guide").count(), 2, "{text}");
    assert!(text.contains("Before the link the guide after the link."), "{text}");
}

/// The relationship in `rels` that targets `target`: its id and its type.
fn rel_to(rels: &str, target: &str) -> (String, String) {
    let attr = |r: &str, name: &str| {
        Some(r.split(&format!(" {name}=\"")).nth(1)?.split('"').next()?.to_string())
    };
    rels.split("<Relationship")
        .find(|r| r.contains(&format!(" Target=\"{target}\"")))
        .and_then(|r| Some((attr(r, "Id")?, attr(r, "Type")?)))
        .unwrap_or_else(|| panic!("no relationship to {target} in {rels}"))
}

/// Links inside the document jump to the slide their target is on: by a
/// label, back by a label, and back by a position on a page.
#[test]
fn links_inside_the_document_jump_to_slides() {
    const SLIDE_REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    const JUMP: &str = r#"action="ppaction://hlinksldjump""#;
    let deck = deck_fixture("flow/slide_links.typ");
    assert!(
        deck.report
            .issues
            .iter()
            .all(|i| i.kind != typst_pptx::IssueKind::Link),
        "{:?}",
        deck.report.issues
    );

    for (n, links) in [
        (1, &[("Results", "slide3.xml"), ("Next steps", "slide4.xml")][..]),
        (3, &[("Back to the agenda", "slide1.xml")][..]),
        (4, &[("Back to the agenda", "slide1.xml")][..]),
    ] {
        let slide = deck.slide(n);
        let rels = deck.slide_rels(n);
        assert_eq!(slide.matches(JUMP).count(), links.len(), "slide {n}: {slide}");
        assert!(!rels.contains("TargetMode"), "slide {n}: {rels}");
        for (text, target) in links {
            let (id, kind) = rel_to(&rels, target);
            assert_eq!(kind, SLIDE_REL, "{rels}");
            for run in runs_of(&slide, text) {
                assert!(
                    run.contains(&format!(r#"<a:hlinkClick r:id="{id}" {JUMP}>"#)),
                    "slide {n}, {text:?}: {run}"
                );
            }
        }
    }
    // The slide without links has none.
    assert!(!deck.slide(2).contains("<a:hlinkClick"), "{}", deck.slide(2));
}

/// An outline's entries and references jump to the slide their target is
/// on; a reference to a figure on its own slide doesn't jump.
#[test]
fn outline_entries_and_references_jump_to_slides() {
    const SLIDE_REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    const JUMP: &str = r#"action="ppaction://hlinksldjump""#;
    let deck = deck_fixture("flow/outline_links.typ");
    assert!(
        deck.report
            .issues
            .iter()
            .all(|i| i.kind != typst_pptx::IssueKind::Link),
        "{:?}",
        deck.report.issues
    );

    for (n, links) in [
        (
            1,
            &[
                ("Background", "slide2.xml"),
                ("Results", "slide3.xml"),
                ("Next steps", "slide4.xml"),
            ][..],
        ),
        (2, &[("Section\u{a0}2", "slide3.xml"), ("Figure\u{a0}1", "slide3.xml")][..]),
        (3, &[("Section\u{a0}1", "slide2.xml")][..]),
        (4, &[("Section\u{a0}2", "slide3.xml")][..]),
    ] {
        let slide = deck.slide(n);
        let rels = deck.slide_rels(n);
        assert!(!rels.contains("TargetMode"), "slide {n}: {rels}");
        for (text, target) in links {
            let (id, kind) = rel_to(&rels, target);
            assert_eq!(kind, SLIDE_REL, "{rels}");
            let runs: Vec<String> = elements(&slide, "a:r")
                .into_iter()
                .filter(|r| texts(r).contains(text))
                .collect();
            assert!(!runs.is_empty(), "slide {n}, {text:?}: {slide}");
            for run in runs {
                assert!(
                    run.contains(&format!(r#"<a:hlinkClick r:id="{id}" {JUMP}>"#)),
                    "slide {n}, {text:?}: {run}"
                );
            }
        }
    }
    // The figure's own slide: its reference keeps its text without a jump,
    // and the slide has no relationship to itself.
    let slide = deck.slide(3);
    let figure: Vec<String> = elements(&slide, "a:r")
        .into_iter()
        .filter(|r| texts(r).contains("Figure\u{a0}1") && !texts(r).contains(':'))
        .collect();
    assert_eq!(figure.len(), 1, "{slide}");
    assert!(!figure[0].contains("<a:hlinkClick"), "{}", figure[0]);
    assert!(!deck.slide_rels(3).contains(r#"Target="slide3.xml""#));
    // The heading's equation is math in the agenda too, without the jump.
    let agenda = deck.slide(1);
    let math = elements(&agenda, "m:oMath");
    assert_eq!(math.len(), 1, "{agenda}");
    assert!(!math[0].contains("<a:hlinkClick"), "{}", math[0]);
    assert!(
        deck.report
            .issues
            .iter()
            .all(|i| i.kind != typst_pptx::IssueKind::Math),
        "{:?}",
        deck.report.issues
    );
}

/// Some of the pages exported: they are the slides, in order, each with
/// its page's notes; the links to them jump to their slides, and the
/// links to pages left out keep their text without a jump.
#[test]
fn links_to_pages_left_out_keep_their_text() {
    const SLIDE_REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    const JUMP: &str = r#"action="ppaction://hlinksldjump""#;
    let page = |n: usize| std::num::NonZeroUsize::new(n);
    let options = typst_pptx::PptxOptions {
        pages: Some(typst::layout::PageRanges::new(vec![
            page(1)..=page(1),
            page(3)..=page(3),
            page(5)..=None,
        ])),
        ..support::options()
    };
    let document = support::compile_fixture("flow/pages.typ");
    let deck = support::Deck::new(typst_pptx::pptx(&document, &options).unwrap());
    support::package::assert_valid(&deck.bytes, "flow/pages.typ, pages 1, 3, 5-");
    assert_eq!(deck.slide_count(), 4);
    for (n, badge, note) in [
        (1, "Page 1", "Five sections"),
        (2, "Page 3", "Market:"),
        (3, "Page 5", "Risks:"),
        (4, "Page 6", "Next steps:"),
    ] {
        assert!(texts(&deck.slide(n)).contains(badge), "slide {n}: {}", deck.slide(n));
        let rels = deck.slide_rels(n);
        let at = rels.find("../notesSlides/").unwrap_or_else(|| panic!("{rels}"));
        let name = rels[at + 3..].split('"').next().unwrap();
        let notes = texts(&deck.xml(&format!("ppt/{name}")));
        assert!(notes.contains(note), "slide {n}: {notes}");
    }

    for (n, jumps, kept) in [
        (
            1,
            &[
                ("Market", "slide2.xml"),
                ("Risks", "slide3.xml"),
                ("Next steps", "slide4.xml"),
            ][..],
            &["Background", "Results"][..],
        ),
        (2, &[("Section\u{a0}4", "slide3.xml")][..], &["Section\u{a0}1"][..]),
        (3, &[("Section\u{a0}2", "slide2.xml")][..], &[][..]),
        (4, &[("Section\u{a0}2", "slide2.xml")][..], &["Section\u{a0}3"][..]),
    ] {
        let slide = deck.slide(n);
        let rels = deck.slide_rels(n);
        // The slide's only jumps are these.
        let mut targets: Vec<&str> = rels
            .split("<Relationship")
            .filter(|r| r.contains(&format!(r#"Type="{SLIDE_REL}""#)))
            .filter_map(|r| r.split(r#" Target=""#).nth(1)?.split('"').next())
            .collect();
        targets.sort();
        let mut expected: Vec<&str> = jumps.iter().map(|(_, target)| *target).collect();
        expected.sort();
        expected.dedup();
        assert_eq!(targets, expected, "slide {n}: {rels}");
        for (text, target) in jumps {
            let (id, kind) = rel_to(&rels, target);
            assert_eq!(kind, SLIDE_REL, "{rels}");
            for run in runs_with(&slide, text) {
                assert!(
                    run.contains(&format!(r#"<a:hlinkClick r:id="{id}" {JUMP}>"#)),
                    "slide {n}, {text:?}: {run}"
                );
            }
        }
        for text in kept {
            for run in runs_with(&slide, text) {
                assert!(!run.contains("<a:hlinkClick"), "slide {n}, {text:?}: {run}");
            }
        }
    }

    // Each link left off is reported on the slide it is on.
    let left_off: Vec<_> = deck
        .report
        .issues
        .iter()
        .filter(|i| i.kind == typst_pptx::IssueKind::Link)
        .map(|i| (i.slide, i.message.clone()))
        .collect();
    assert!(
        left_off
            .iter()
            .all(|(s, m)| [1, 2, 4].contains(s) && m.contains("isn't exported")),
        "{left_off:?}"
    );
    for (slide, page) in [(1, 2), (1, 4), (2, 2), (4, 4)] {
        assert!(
            left_off.iter().any(|(s, m)| *s == slide
                && m.contains(&format!("links to page {page}, which isn't exported"))),
            "slide {slide}, page {page}: {left_off:?}"
        );
    }
}

/// The runs (`a:r`) whose text has `text` in it.
fn runs_with(xml: &str, text: &str) -> Vec<String> {
    let runs: Vec<String> = elements(xml, "a:r")
        .into_iter()
        .filter(|r| texts(r).contains(text))
        .collect();
    assert!(!runs.is_empty(), "no run with {text:?} in {xml}");
    runs
}

/// A long paragraph stays one paragraph in a box as wide as typst set it,
/// which `PowerPoint` wraps; every text box has a positive size.
#[test]
fn a_wrapping_paragraph_is_one_paragraph() {
    let words = "word ".repeat(120);
    let deck = deck_str(&format!(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n{words}\n"
    ));
    let slide = deck.slide(1);
    let shape = shape_with(&slide, "word word");
    assert_eq!(paragraphs(&shape).len(), 1, "{shape}");
    assert!(!shape.contains("<a:br"), "{shape}");
    let (_, _, w, h) = support::frame_pt(&shape);
    assert!(w > 850.0 && h > 0.0, "{w} × {h}");
    for shape in support::shapes(&slide) {
        let (_, _, w, h) = support::frame_pt(&shape);
        assert!(w > 0.0 && h > 0.0, "{shape}");
    }
}

#[test]
fn text_at_the_page_edge_keeps_its_box_on_the_slide() {
    // Text typst set at the page's very left and top (no margin): the text
    // box drops its inset on those sides, so the text lands where typst put
    // it. Its left edge stops at the slide's; its top stays above the slide
    // only by the font's ascent over typst's top edge (cap height).
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 0pt)\n#set text(size: 24pt)\nEdge text at the corner.",
    );
    let slide = deck.slide(1);
    let boxes = elements(&slide, "p:sp");
    let edge = boxes
        .iter()
        .find(|b| b.contains("Edge text"))
        .unwrap_or_else(|| panic!("{slide}"));
    let (x, y, w, h) = support::frame_pt(edge);
    assert!(x.abs() < 0.01, "{edge}");
    assert!(y < 0.0 && y > -0.25 * 24.0, "{edge}");
    assert!(x + w <= 960.0 && y + h <= 540.0, "{edge}");
    assert!(edge.contains(r#"lIns="0""#) && edge.contains(r#"tIns="0""#), "{edge}");
}
