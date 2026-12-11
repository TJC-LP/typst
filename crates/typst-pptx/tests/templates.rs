//! Decks on a template: a template file (`templates/basic.pptx`, built from
//! `templates/basic.typ`) and a dictionary template. The deck gets the
//! template's master, layouts and theme; each slide goes on the layout its
//! page names, and each fill goes into the placeholder it names.

mod support;

use support::{Deck, deck_fixture, elements, shape_with, texts};
use typst_pptx::IssueKind;

/// The placeholder shape on `slide` whose `<p:ph` carries `ph`.
fn placeholder(slide: &str, ph: &str) -> String {
    support::shapes(slide)
        .into_iter()
        .find(|sp| sp.contains(&format!("<p:ph {ph}/>")))
        .unwrap_or_else(|| panic!("no placeholder {ph} in {slide}"))
}

fn layout_name(deck: &Deck, slide: usize) -> String {
    let layout = deck.xml(&deck.slide_layout(slide));
    let at = layout.find("<p:cSld name=\"").expect("the layout has a name") + 14;
    layout[at..].split('"').next().unwrap().to_string()
}

#[test]
fn the_template_file_carries_master_layouts_and_size() {
    let deck = deck_fixture("templates/layouts.typ");
    let template = deck_fixture("templates/basic.typ");
    // The template's slide size, theme, master and every layout.
    assert!(
        deck.xml("ppt/presentation.xml")
            .contains(r#"<p:sldSz cx="12192000" cy="6858000""#)
    );
    assert_eq!(deck.xml("ppt/theme/theme1.xml"), template.xml("ppt/theme/theme1.xml"));
    let layouts = deck.parts_under("ppt/slideLayouts/slideLayout");
    assert_eq!(layouts, template.parts_under("ppt/slideLayouts/slideLayout"));
    assert_eq!(layouts.iter().filter(|p| p.ends_with(".xml")).count(), 6);
    assert!(deck.report.issues.iter().all(|i| i.kind != IssueKind::Template));
}

#[test]
fn each_slide_on_its_layout() {
    let deck = deck_fixture("templates/layouts.typ");
    assert_eq!(deck.slide_count(), 5);
    let names: Vec<String> = (1..=5).map(|n| layout_name(&deck, n)).collect();
    assert_eq!(
        names,
        [
            "Title Slide",
            "Title and Content",
            "Two Content",
            "Title and Table",
            "Title and Picture"
        ]
    );
}

#[test]
fn fills_go_into_their_placeholders() {
    let deck = deck_fixture("templates/layouts.typ");

    // Title slide: title and subtitle, no free text boxes.
    let slide = deck.slide(1);
    assert_eq!(texts(&placeholder(&slide, r#"type="title""#)), "Quarterly review");
    let subtitle = elements(&slide, "p:sp")
        .into_iter()
        .find(|sp| sp.contains(r#"type="subTitle""#))
        .unwrap_or_else(|| panic!("{slide}"));
    assert_eq!(texts(&subtitle), "Prepared for the steering group");
    assert!(!slide.contains("TextBox"), "{slide}");

    // Title and content: bullets at their levels, in the template's bullet.
    let slide = deck.slide(2);
    assert_eq!(texts(&placeholder(&slide, r#"type="title""#)), "Highlights");
    let body = shape_with(&slide, "Revenue grew");
    assert!(body.contains("<p:ph"), "{body}");
    assert!(
        body.contains(r#"<a:pPr lvl="1"/>"#) || body.contains(r#"lvl="1""#),
        "{body}"
    );
    assert!(texts(&body).contains("North led with new accounts"), "{body}");
    assert!(
        elements(&body, "a:r")
            .iter()
            .any(|r| texts(r) == "new accounts" && r.contains(r#"b="1""#))
    );
    assert!(texts(&body).contains("Numbered follow-up"), "{body}");

    // Two content: each column in its body placeholder.
    let slide = deck.slide(3);
    let left = shape_with(&slide, "Left column prose");
    assert!(left.contains(r#"idx="1""#), "{left}");
    let right = shape_with(&slide, "Right bullet one");
    assert!(right.contains(r#"idx="2""#), "{right}");

    // The table in the table placeholder: a graphic frame on the
    // placeholder.
    let slide = deck.slide(4);
    let frame = elements(&slide, "p:graphicFrame").into_iter().next().unwrap();
    assert!(frame.contains("<p:ph") && frame.contains("<a:tbl>"), "{frame}");
    assert!(texts(&frame).contains("South"), "{frame}");

    // The picture in the picture placeholder.
    let slide = deck.slide(5);
    let pic = elements(&slide, "p:pic")
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{slide}"));
    assert!(pic.contains(r#"type="pic""#), "{pic}");
    assert!(deck.slide_rels(5).contains("../media/"), "{}", deck.slide_rels(5));

    let placeholders: Vec<usize> =
        deck.report.slides.iter().map(|s| s.placeholders).collect();
    assert_eq!(placeholders, [2, 2, 3, 2, 2], "{:?}", deck.report.issues);
}

/// The text placeholders take the template's look: only what differs from
/// it is written on the runs.
#[test]
fn fills_write_only_what_differs_from_the_template() {
    let deck = deck_fixture("templates/layouts.typ");
    let title = placeholder(&deck.slide(2), r#"type="title""#);
    assert!(!title.contains("sz="), "{title}");
    assert!(!title.contains("1A1A1A"), "{title}");
}

#[test]
fn behaviour_switches_turn_shrink_and_list_style_off() {
    let deck = deck_fixture("templates/switches.typ");
    let on = shape_with(&deck.slide(1), "The template");
    assert!(on.contains("<a:normAutofit/>"), "{on}");
    // The template's layout draws no bullet in its body (`a:buNone`), so
    // the fill writes the list's own, with the list style on too.
    assert!(on.contains("<a:buChar"), "{on}");
    let off = shape_with(&deck.slide(2), "Typst");
    assert!(!off.contains("normAutofit"), "{off}");
    assert!(off.contains("<a:buChar"), "{off}");
    let title = placeholder(&deck.slide(2), r#"type="title""#);
    assert!(!title.contains("normAutofit"), "{title}");
}

/// The `a:pPr` of the paragraph in `shape` whose text is `text`.
fn p_pr(shape: &str, text: &str) -> String {
    elements(shape, "a:p")
        .into_iter()
        .find(|p| texts(p).trim() == text)
        .and_then(|p| elements(&p, "a:pPr").into_iter().next())
        .unwrap_or_else(|| panic!("no paragraph {text:?} in {shape}"))
}

/// An `a:pPr` attribute in EMU (0 when it has none).
fn emu(ppr: &str, attr: &str) -> i64 {
    ppr.split(&format!(" {attr}=\""))
        .nth(1)
        .map_or(0, |rest| rest.split('"').next().unwrap().parse().unwrap())
}

/// The template's body layout says `a:buNone` at every level, as a layout
/// that leaves bullets to the slide's text does. A list in the placeholder
/// writes its bullets, with typst's hanging indents, as a list in a text
/// box does: the layout's level wins over the master's bullet, so a bullet
/// left to the template would show none.
#[test]
fn bullets_in_a_placeholder_whose_layout_has_none() {
    let deck = deck_fixture("templates/placeholder_lists.typ");
    let body = shape_with(&deck.slide(1), "Alpha bullet");
    assert!(body.contains("<p:ph"), "{body}");
    let free = shape_with(&deck.slide(3), "Alpha bullet");
    assert!(!free.contains("<p:ph"), "{free}");
    for item in ["Alpha bullet", "Beta bullet", "Beta nested bullet", "Gamma bullet"] {
        let ppr = p_pr(&body, item);
        assert!(ppr.contains("<a:buChar"), "{item}: {ppr}");
        assert!(emu(&ppr, "marL") > 0 && emu(&ppr, "indent") < 0, "{item}: {ppr}");
        // As in the text box.
        let in_box = p_pr(&free, item);
        assert_eq!(emu(&ppr, "marL"), emu(&in_box, "marL"), "{item}: {ppr} {in_box}");
        assert_eq!(emu(&ppr, "indent"), emu(&in_box, "indent"), "{item}: {ppr} {in_box}");
    }
    assert!(p_pr(&body, "Alpha bullet").contains(r#"<a:buChar char="•"/>"#), "{body}");
    assert!(
        emu(&p_pr(&body, "Beta nested bullet"), "marL")
            > emu(&p_pr(&body, "Beta bullet"), "marL"),
        "{body}"
    );
}

/// Numbered items in that placeholder: numbered, with a hanging indent, so
/// the number doesn't run into the text.
#[test]
fn numbers_in_a_placeholder_whose_layout_has_none() {
    let deck = deck_fixture("templates/placeholder_lists.typ");
    let body = shape_with(&deck.slide(2), "Alpha number");
    assert!(body.contains("<p:ph"), "{body}");
    for item in ["Alpha number", "Beta number", "Gamma number"] {
        let ppr = p_pr(&body, item);
        assert!(ppr.contains(r#"<a:buAutoNum type="arabicPeriod""#), "{item}: {ppr}");
        assert!(emu(&ppr, "marL") > 0, "{item}: {ppr}");
        assert!(emu(&ppr, "indent") < 0, "{item}: {ppr}");
    }
}

/// The same list in a text box of its own keeps typst's bullets and
/// indents.
#[test]
fn the_same_list_in_a_text_box() {
    let deck = deck_fixture("templates/placeholder_lists.typ");
    let free = shape_with(&deck.slide(3), "Alpha bullet");
    assert!(!free.contains("<p:ph"), "{free}");
    for item in ["Alpha bullet", "Beta bullet", "Beta nested bullet", "Gamma bullet"] {
        let ppr = p_pr(&free, item);
        assert!(ppr.contains("<a:buChar"), "{item}: {ppr}");
        assert!(emu(&ppr, "marL") > 0 && emu(&ppr, "indent") < 0, "{item}: {ppr}");
    }
}

/// Two lists side by side in a placeholder: each starts at the left of
/// its own column, the right one not indented as if nested.
#[test]
fn lists_side_by_side_in_a_placeholder() {
    let deck = deck_fixture("templates/placeholder_lists.typ");
    let body = shape_with(&deck.slide(4), "Left first");
    let left = p_pr(&body, "Left first");
    let right = p_pr(&body, "Right first");
    assert_eq!(emu(&left, "marL"), emu(&right, "marL"), "{body}");
    assert!(right.contains(r#"lvl="0""#), "{right}");
}

/// A layout that draws the list's bullets itself: the items take them,
/// writing no bullet of their own and none as text.
#[test]
fn bullets_the_layout_draws() {
    let deck = deck_fixture("templates/layout_bullets.typ");
    let layout = deck.xml(&deck.slide_layout(1));
    assert!(layout.contains(r#"<a:buChar char="•"/>"#), "{layout}");
    let body = shape_with(&deck.slide(1), "Alpha bullet");
    assert!(body.contains("<p:ph"), "{body}");
    for item in ["Alpha bullet", "Beta bullet", "Beta nested bullet", "Gamma bullet"] {
        let ppr = p_pr(&body, item);
        assert!(
            !ppr.contains("<a:buChar") && !ppr.contains("<a:buNone"),
            "{item}: {ppr}"
        );
        assert!(!ppr.contains("marL="), "{item}: {ppr}");
    }
    assert!(p_pr(&body, "Beta nested bullet").contains(r#"lvl="1""#), "{body}");
    assert!(!texts(&body).contains('•'), "{body}");
}

/// A body fill holding a list and a table fills no placeholder: the list
/// is a text box and the table a table, where typst drew them, and the
/// report says so.
#[test]
fn a_list_then_a_table_stays_as_drawn() {
    let deck = deck_fixture("templates/list_then_table.typ");
    let slide = deck.slide(1);
    assert_eq!(slide.matches("<a:tbl>").count(), 1, "{slide}");
    let list = shape_with(&slide, "First point about the quarter");
    assert!(!list.contains("<p:ph"), "{list}");
    assert!(list.contains("<a:buChar"), "{list}");
    assert!(deck.all_text().contains("Fifth point closing the list"));
    assert!(deck.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder));
}

#[test]
fn table_placeholder_spans() {
    let deck = deck_fixture("templates/placeholder_colspan.typ");
    let slide = deck.slide(1);
    let band = elements(&slide, "a:tc")
        .into_iter()
        .find(|tc| texts(tc) == "Band one")
        .unwrap();
    assert!(band.contains(r#"gridSpan="3""#) && band.contains("1F3864"), "{band}");
    assert_eq!(slide.matches(r#"hMerge="1""#).count(), 4, "{slide}");
    // A cell spanning twenty rows of nothing: one cell, in the
    // placeholder.
    let slide = deck.slide(2);
    let frame = elements(&slide, "p:graphicFrame").into_iter().next().unwrap();
    assert!(frame.contains(r#"<p:ph type="tbl""#), "{frame}");
    let cells: Vec<String> = elements(&frame, "a:tc")
        .iter()
        .map(|tc| texts(tc))
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(cells, ["One cell spans twenty rows"]);
}

/// Inline raw text in fills: all its text, in the placeholders, at the
/// size typst set it.
#[test]
fn inline_raw_in_fills() {
    let deck = deck_fixture("templates/inline_raw.typ");
    let slide = deck.slide(1);
    let body = shape_with(&slide, "Run cargo build before");
    assert!(body.contains("<p:ph"), "{body}");
    let raw = raw_run(&body);
    assert!(raw.contains(r#"sz="1440""#), "{raw}");
    let text = texts(&body);
    assert!(text.contains("Install with pip install example today"), "{text}");
    assert!(text.contains("Then call make wasm again"), "{text}");
    assert!(texts(&placeholder(&slide, r#"type="title""#)).contains("Inline raw probe"));
}

fn raw_run(body: &str) -> String {
    elements(body, "a:r")
        .into_iter()
        .find(|r| texts(r) == "cargo build")
        .unwrap()
}

/// Inline raw text in a fill keeps typst's monospace face, as it does in a
/// text box: the template's body font is not the face typst drew it in.
#[test]
fn inline_raw_in_fills_keeps_its_face() {
    let deck = deck_fixture("templates/inline_raw.typ");
    let raw = raw_run(&shape_with(&deck.slide(1), "Run cargo build before"));
    assert!(raw.contains(r#"typeface="DejaVu Sans Mono""#), "{raw}");
}

#[test]
fn direct_text_boxes_on_a_template() {
    let deck = deck_fixture("templates/direct_elements.typ");
    let slide = deck.slide(1);
    let hello = shape_with(&slide, "Hello direct world");
    assert!(!hello.contains("<p:ph"), "{hello}");
    assert_eq!(support::frame_pt(&hello), (100.0, 200.0, 300.0, 40.0));
    // The filled block: a filled rectangle, its text over it.
    assert!(support::shapes(&slide).iter().any(|sp| sp.contains("DEE7F9")), "{slide}");
    let shape = shape_with(&slide, "Shape text");
    let (x, y, _, _) = support::frame_pt(&shape);
    assert!((95.0..110.0).contains(&x) && (259.0..270.0).contains(&y), "{shape}");
    let list = shape_with(&slide, "A list in a direct text box");
    assert!(list.contains(r#"anchor="ctr""#), "{list}");
    assert!(!list.contains("normAutofit"), "{list}");
    assert!(list.contains("<a:buChar"), "{list}");
}

/// A dictionary template: the master's background is the dictionary's,
/// the art that draws it for the PDF is left out, and the layout has the
/// dictionary's placeholders.
#[test]
fn a_dictionary_template() {
    let deck = deck_fixture("templates/dictionary.typ");
    let master = deck.xml("ppt/slideMasters/slideMaster1.xml");
    assert!(master.contains(r#"<a:srgbClr val="1F3A5F"/>"#), "{master}");
    let slide = deck.slide(1);
    assert!(!slide.contains("1F3A5F"), "{slide}");
    assert_eq!(layout_name(&deck, 1), "Title and Content");
    assert_eq!(texts(&placeholder(&slide, r#"type="title""#)), "Background probe");
    let body = placeholder(&slide, r#"type="body" idx="1""#);
    assert!(texts(&body).contains("Charlieline bullet item"), "{body}");
    assert!(deck.report.issues.iter().all(|i| i.kind != IssueKind::Template));
}
