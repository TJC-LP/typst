//! Speaker notes: a `metadata((t: "Note", v: text))` labelled `pdfpc` on a
//! page becomes its slide's notes, in a notes slide on the deck's notes
//! master. A deck without notes has no notes parts at all.

mod support;

use support::{Deck, compile_str, deck_fixture, deck_str, export, package, paragraphs};

/// The notes slide slide `n`'s relationships point at, if any.
fn notes_of(deck: &Deck, n: usize) -> Option<String> {
    let rels = deck.slide_rels(n);
    let at = rels.find("../notesSlides/")?;
    let name = rels[at + 3..].split('"').next().unwrap();
    Some(format!("ppt/{name}"))
}

/// The notes placeholder's paragraphs on slide `n`'s notes slide.
fn notes_text(deck: &Deck, n: usize) -> Vec<String> {
    let part = notes_of(deck, n).unwrap_or_else(|| panic!("slide {n} has no notes"));
    let xml = deck.xml(&part);
    let body = support::shapes(&xml)
        .into_iter()
        .find(|sp| sp.contains(r#"<p:ph type="body" idx="1"/>"#))
        .unwrap_or_else(|| panic!("no notes placeholder in {xml}"));
    paragraphs(&body)
}

#[test]
fn notes_go_on_their_slides() {
    let deck = deck_fixture("flow/speaker_notes.typ");
    assert_eq!(deck.slide_count(), 3);
    assert_eq!(
        notes_text(&deck, 1),
        ["Welcome everyone.", "Keep the intro under two minutes."]
    );
    assert_eq!(notes_of(&deck, 2), None);
    // Two notes on a page, joined by a blank line; the text escaped.
    assert_eq!(
        notes_text(&deck, 3),
        ["Thank the team <all of them> & the reviewers.", "", "Then open the floor."]
    );
    // The notes aren't on the slides.
    assert!(!deck.all_text().contains("Welcome"));
}

#[test]
fn notes_slides_are_wired_as_powerpoint_wires_them() {
    let deck = deck_fixture("flow/speaker_notes.typ");
    package::assert_valid(&deck.bytes, "speaker notes");
    assert_eq!(
        deck.parts_under("ppt/notesSlides/"),
        [
            "ppt/notesSlides/_rels/notesSlide1.xml.rels",
            "ppt/notesSlides/_rels/notesSlide2.xml.rels",
            "ppt/notesSlides/notesSlide1.xml",
            "ppt/notesSlides/notesSlide2.xml",
        ]
    );
    assert_eq!(notes_of(&deck, 1).as_deref(), Some("ppt/notesSlides/notesSlide1.xml"));
    assert_eq!(notes_of(&deck, 3).as_deref(), Some("ppt/notesSlides/notesSlide2.xml"));
    // Each notes slide points back at its slide and at the notes master.
    let rels = deck.xml("ppt/notesSlides/_rels/notesSlide2.xml.rels");
    assert!(rels.contains(r#"Target="../slides/slide3.xml""#), "{rels}");
    assert!(rels.contains(r#"Target="../notesMasters/notesMaster1.xml""#), "{rels}");
    // The presentation lists the notes master, which has a theme.
    let presentation = deck.xml("ppt/presentation.xml");
    assert!(
        presentation
            .contains("</p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="),
        "{presentation}"
    );
    assert!(
        deck.xml("ppt/_rels/presentation.xml.rels")
            .contains(r#"Target="notesMasters/notesMaster1.xml""#)
    );
    assert!(
        deck.xml("ppt/notesMasters/_rels/notesMaster1.xml.rels")
            .contains(r#"Target="../theme/theme2.xml""#)
    );
    let types = deck.xml("[Content_Types].xml");
    for (part, kind) in [
        ("/ppt/notesMasters/notesMaster1.xml", "presentationml.notesMaster+xml"),
        ("/ppt/notesSlides/notesSlide1.xml", "presentationml.notesSlide+xml"),
        ("/ppt/notesSlides/notesSlide2.xml", "presentationml.notesSlide+xml"),
        ("/ppt/theme/theme2.xml", "officedocument.theme+xml"),
    ] {
        let at = types.find(&format!("PartName=\"{part}\"")).expect(part);
        let declared = types[at..].split("/>").next().unwrap();
        assert!(declared.contains(kind), "{declared}");
    }
}

#[test]
fn a_deck_without_notes_has_no_notes_parts() {
    let deck = deck_str("#set page(width: 960pt, height: 540pt)\n= Hello\n\nNo notes.");
    assert!(deck.parts_under("ppt/notes").is_empty());
    assert!(deck.parts_under("ppt/theme/").len() == 1);
    assert!(!deck.xml("ppt/presentation.xml").contains("notesMaster"));
    assert!(!deck.xml("[Content_Types].xml").contains("notes"));
}

#[test]
fn other_pdfpc_metadata_and_empty_notes_change_nothing() {
    let plain = "#set page(width: 960pt, height: 540pt)\n= Hello\n\nSome text.\n";
    let marked = format!(
        "{plain}#metadata((t: \"NewSlide\")) <pdfpc>\n\
         #metadata((t: \"Duration\", v: 20)) <pdfpc>\n\
         #metadata((t: \"Note\", v: \"  \\n\")) <pdfpc>\n\
         #metadata((t: \"Note\", v: 3)) <pdfpc>\n\
         #metadata(\"A note\") <pdfpc>\n"
    );
    let a = export(&compile_str(plain));
    let b = export(&compile_str(&marked));
    assert!(a.bytes == b.bytes, "the metadata changed the deck");
}

#[test]
fn notes_on_a_template_deck() {
    let deck = deck_fixture("templates/notes.typ");
    let template = deck_fixture("templates/basic.typ");
    package::assert_valid(&deck.bytes, "notes on a template");
    // The template's theme stays the slides' theme.
    assert_eq!(deck.xml("ppt/theme/theme1.xml"), template.xml("ppt/theme/theme1.xml"));
    assert_eq!(notes_text(&deck, 1), ["Start with the headline number."]);
    assert_eq!(notes_text(&deck, 2), ["Two points only.", "Skip the regional detail."]);
}
