//! Lists: real bullets and numbers at each item's level, on one slide and
//! across slides.

mod support;

use support::{deck_fixture, deck_str, elements, texts};

/// Each paragraph of `xml` that has text: its text and its `a:pPr`.
fn paras(xml: &str) -> Vec<(String, String)> {
    elements(xml, "a:p")
        .into_iter()
        .filter(|p| !texts(p).is_empty())
        .map(|p| {
            let ppr = elements(&p, "a:pPr").into_iter().next().unwrap_or_default();
            (texts(&p), ppr)
        })
        .collect()
}

fn level(ppr: &str) -> usize {
    ppr.split("lvl=\"")
        .nth(1)
        .map_or(0, |rest| rest.split('"').next().unwrap().parse().unwrap())
}

fn para<'a>(paras: &'a [(String, String)], text: &str) -> &'a str {
    &paras
        .iter()
        .find(|(t, _)| t.trim() == text)
        .unwrap_or_else(|| panic!("no paragraph {text:?} in {paras:?}"))
        .1
}

fn margin(ppr: &str) -> i64 {
    ppr.split("marL=\"")
        .nth(1)
        .map_or(0, |rest| rest.split('"').next().unwrap().parse().unwrap())
}

#[test]
fn nested_bullets_take_their_levels() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n#include \"/corpus/nested_lists.typ\"\n",
    );
    let slide = deck.slide(1);
    let paras = paras(&slide);
    let names = [
        "Level one bullet",
        "Level two bullet",
        "Level three bullet",
        "Level four bullet",
        "Level five bullet",
        "Level six bullet",
    ];
    for (depth, name) in names.iter().enumerate() {
        let ppr = para(&paras, name);
        assert_eq!(level(ppr), depth, "{name}: {ppr}");
        assert!(ppr.contains("<a:buChar"), "{name}: {ppr}");
    }
    // Deeper items are indented further.
    let margins: Vec<i64> = names.iter().map(|n| margin(para(&paras, n))).collect();
    assert!(margins.windows(2).all(|w| w[0] < w[1]), "{margins:?}");
    assert_eq!(level(para(&paras, "Sibling at level one")), 0);
}

#[test]
fn numbered_items_are_numbered_at_their_levels() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n#include \"/corpus/nested_lists.typ\"\n",
    );
    let text = deck.all_text();
    let slide = (1..=deck.slide_count()).map(|n| deck.slide(n)).collect::<String>();
    let paras = paras(&slide);
    for (name, depth) in [
        ("Numbered level one", 0),
        ("Numbered level two", 1),
        ("Numbered level three", 2),
        ("Back to level two", 1),
        ("Sibling numbered level one", 0),
    ] {
        let ppr = para(&paras, name);
        assert_eq!(level(ppr), depth, "{name}: {ppr}");
        assert!(
            ppr.contains("<a:buAutoNum") || ppr.contains("<a:buChar"),
            "{name}: {ppr}"
        );
    }
    // A bullet under a number and a number under a bullet keep their kinds.
    let grandchild = para(&paras, "Bullet grandchild of a numbered child");
    assert!(grandchild.contains("<a:buChar"), "{grandchild}");
    assert!(text.contains("Numbered great-grandchild"), "{text}");
}

#[test]
fn nested_lists_on_three_slides() {
    let deck = deck_fixture("flow/multi_slide_nested_lists.typ");
    assert_eq!(deck.slide_count(), 3);
    let expect = [
        ["Alpha", "Alpha Sub 1", "Alpha Sub 1a"],
        ["Gamma", "Gamma Sub 1", "Gamma Sub 1a"],
        ["Epsilon", "Epsilon Sub 1", "Epsilon Sub 1a"],
    ];
    for (n, names) in expect.iter().enumerate() {
        let slide = deck.slide(n + 1);
        let paras = paras(&slide);
        for (depth, name) in names.iter().enumerate() {
            let ppr = para(&paras, name);
            assert_eq!(level(ppr), depth, "slide {}: {name}: {ppr}", n + 1);
            assert!(ppr.contains("<a:buChar"), "slide {}: {name}: {ppr}", n + 1);
        }
    }
}

/// A list's own marker is the bullet character written.
#[test]
fn custom_markers_are_the_bullet_characters() {
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n\
         #set list(marker: ([–], [▪]))\n- Dash item\n  - Square item\n- Second dash\n",
    );
    let slide = deck.slide(1);
    let paras = paras(&slide);
    assert!(para(&paras, "Dash item").contains(r#"<a:buChar char="–"/>"#), "{slide}");
    assert!(para(&paras, "Square item").contains(r#"<a:buChar char="▪"/>"#), "{slide}");
    assert!(para(&paras, "Second dash").contains(r#"<a:buChar char="–"/>"#), "{slide}");
}

/// An enum's numbering starts where typst started it: typst draws "3."
/// and "4.", so the auto-numbered paragraphs start at 3. Numbers typst
/// skips start a run of their own.
#[test]
fn an_enum_starting_at_three() {
    for source in ["#enum(start: 3, [Third], [Fourth])", "3. Third\n+ Fourth"] {
        let deck = deck_str(&format!(
            "#set page(width: 960pt, height: 540pt, margin: 36pt)\n{source}\n"
        ));
        let slide = deck.slide(1);
        let paras = paras(&slide);
        for item in ["Third", "Fourth"] {
            let ppr = para(&paras, item);
            assert!(
                ppr.contains(r#"<a:buAutoNum type="arabicPeriod" startAt="3"/>"#),
                "{source}: {ppr}"
            );
        }
    }
    // 1, 2, then 7: the first two numbered from 1, the third from 7.
    let deck = deck_str(
        "#set page(width: 960pt, height: 540pt, margin: 36pt)\n\
         #enum([One], [Two], enum.item(7)[Seven])\n",
    );
    let slide = deck.slide(1);
    let paras = paras(&slide);
    assert!(!para(&paras, "One").contains("startAt"), "{slide}");
    assert!(!para(&paras, "Two").contains("startAt"), "{slide}");
    assert!(para(&paras, "Seven").contains(r#"startAt="7""#), "{slide}");
}
