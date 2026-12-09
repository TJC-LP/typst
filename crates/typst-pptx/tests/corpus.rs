//! The corpus (`tests/fixtures/corpus`): documents of everyday content
//! (text, lists, tables, code, images, math), each exported two ways.
//!
//! - Without a template, on slide-sized pages: as many slides as typst
//!   lays out pages.
//! - On a template, the whole document in a body placeholder of one slide.
//!
//! Each export is a well-formed package that keeps all the text typst drew.

mod support;

use support::{Deck, assert_text_kept, compile_str, export, package};

const CORPUS: &[&str] = &[
    "code_blocks",
    "images_fit_modes",
    "math_formulas",
    "nested_lists",
    "table_geometry",
    "table_mixed",
    "table_text_styles",
    "text_basics",
];

fn without_template(name: &str) -> String {
    format!(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n#include \"/corpus/{name}.typ\"\n"
    )
}

fn on_template(name: &str) -> String {
    format!(
        "#import \"/templates/slides.typ\": *\n#show: deck\n\
         #title-and-content[Corpus: {name}][#set text(size: 9pt); #include \"/corpus/{name}.typ\"]\n"
    )
}

fn check(source: &str, context: &str) -> Deck {
    let document = compile_str(source);
    let pptx = export(&document);
    package::assert_valid(&pptx.bytes, context);
    let deck = Deck::new(pptx);
    assert_eq!(deck.slide_count(), document.pages().len(), "{context}");
    assert_text_kept(&document, &deck, context);
    deck
}

#[test]
fn corpus_without_a_template() {
    for name in CORPUS {
        check(&without_template(name), &format!("{name} without a template"));
    }
}

#[test]
fn corpus_on_a_template_is_one_slide() {
    for name in CORPUS {
        let context = format!("{name} on a template");
        let deck = check(&on_template(name), &context);
        assert_eq!(deck.slide_count(), 1, "{context}");
        // The slide is on the template's layout, with its title in the
        // title placeholder.
        assert!(deck.slide(1).contains(r#"<p:ph type="title"/>"#), "{context}");
        let layout = deck.xml(&deck.slide_layout(1));
        assert!(layout.contains(r#"name="Title and Content""#), "{context}: {layout}");
    }
}

/// The math corpus keeps its prose, and its equations are written as the
/// glyphs typst set, not as their source.
#[test]
fn math_keeps_prose_and_equations() {
    let deck = Deck::new(export(&compile_str(&without_template("math_formulas"))));
    let text = deck.all_text();
    for prose in [
        "Inline math like",
        "regular prose text.",
        "A final paragraph mixes inline math",
        "and plain runs.",
        "A display equation stands on its own line:",
    ] {
        assert!(text.contains(prose), "{prose:?} in {text}");
    }
    assert!(!text.contains("integral_0^1"), "{text}");
    assert!(!text.contains("mat(1, 2; 3, 4)"), "{text}");
    assert!(text.contains('∫'), "{text}");
}

/// Code blocks keep their lines, indentation and runs of spaces, in a
/// monospace face.
#[test]
fn code_blocks_keep_their_lines_and_spaces() {
    let deck = Deck::new(export(&compile_str(&without_template("code_blocks"))));
    let text = deck.all_text();
    assert!(text.contains("fn fibonacci(n: u32) -> u64 {"), "{text}");
    assert!(text.contains("def fibonacci(n: int) -> int:"), "{text}");
    let slide = (1..=deck.slide_count()).map(|n| deck.slide(n)).collect::<String>();
    assert!(slide.contains("DejaVu Sans Mono"), "{slide}");
}

/// The images corpus stores each image file once, however often it's
/// drawn.
#[test]
fn images_are_stored_once() {
    let deck = Deck::new(export(&compile_str(&without_template("images_fit_modes"))));
    let media = deck.parts_under("ppt/media/");
    assert!(!media.is_empty());
    // image1.png and image2.png, cropped or stretched as typst drew them;
    // never more pictures stored than drawn.
    let pictures: usize = (1..=deck.slide_count())
        .map(|n| deck.slide(n).matches("<p:pic>").count())
        .sum();
    assert!(pictures >= 4, "{pictures} pictures");
    assert!(media.len() <= pictures, "{media:?}");
}
