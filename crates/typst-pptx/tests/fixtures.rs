//! Every fixture deck under `tests/fixtures`, exported: the package is well
//! formed (see `support::package`), two exports of the same source are
//! byte-identical, and the deck keeps all the text typst drew.

mod support;

use support::{Deck, assert_text_kept, compile_fixture, export, fixtures, package};

/// The helpers the fixtures import, which aren't decks of their own.
const LIBRARIES: &[&str] = &["deck.typ", "templates/frames.typ", "templates/slides.typ"];

fn check(path: &str) {
    let document = compile_fixture(path);
    let first = export(&document);
    package::assert_valid(&first.bytes, path);
    // A fresh compile and export of the same source: the same bytes.
    let again = export(&compile_fixture(path));
    assert!(first.bytes == again.bytes, "{path}: two exports differ");
    let deck = Deck::new(first);
    assert!(deck.slide_count() > 0, "{path}: no slides");
    assert_eq!(deck.slide_count(), document.pages().len(), "{path}: a slide per page");
    assert_text_kept(&document, &deck, path);
}

macro_rules! fixtures {
    ($($name:ident: $path:literal,)*) => {
        $(
            #[test]
            fn $name() {
                check($path);
            }
        )*

        const LISTED: &[&str] = &[$($path),*];
    };
}

fixtures! {
    charts_axis_bounds: "charts/axis_bounds.typ",
    charts_kinds: "charts/kinds.typ",
    charts_labels: "charts/labels.typ",
    charts_legend_defaults: "charts/legend_defaults.typ",
    charts_negative_bars: "charts/negative_bars.typ",
    charts_same_data: "charts/same_data.typ",
    charts_settings: "charts/settings.typ",
    corpus_code_blocks: "corpus/code_blocks.typ",
    corpus_images_fit_modes: "corpus/images_fit_modes.typ",
    corpus_math_formulas: "corpus/math_formulas.typ",
    corpus_nested_lists: "corpus/nested_lists.typ",
    corpus_table_geometry: "corpus/table_geometry.typ",
    corpus_table_mixed: "corpus/table_mixed.typ",
    corpus_table_text_styles: "corpus/table_text_styles.typ",
    corpus_text_basics: "corpus/text_basics.typ",
    direct_computed_lengths: "direct/computed_lengths.typ",
    direct_text_boxes: "direct/text_boxes.typ",
    flow_dashed_strokes: "flow/dashed_strokes.typ",
    flow_escapes: "flow/escapes.typ",
    flow_filled_block_banner: "flow/filled_block_banner.typ",
    flow_gap_tables: "flow/gap_tables.typ",
    flow_images: "flow/images.typ",
    flow_line_dots_direction: "flow/line_dots_direction.typ",
    flow_links: "flow/links.typ",
    flow_loops_and_tables: "flow/loops_and_tables.typ",
    flow_math_polish: "flow/math_polish.typ",
    flow_multi_slide_nested_lists: "flow/multi_slide_nested_lists.typ",
    flow_outline_links: "flow/outline_links.typ",
    flow_pages: "flow/pages.typ",
    flow_see_through_and_turned: "flow/see_through_and_turned.typ",
    flow_shapes: "flow/shapes.typ",
    flow_slide_links: "flow/slide_links.typ",
    flow_smart_quotes: "flow/smart_quotes.typ",
    flow_speaker_notes: "flow/speaker_notes.typ",
    flow_styles: "flow/styles.typ",
    flow_table: "flow/table.typ",
    flow_table_stroke_fn: "flow/table_stroke_fn.typ",
    flow_text_basics: "flow/text_basics.typ",
    flow_text_over_table: "flow/text_over_table.typ",
    flow_text_then_table: "flow/text_then_table.typ",
    flow_vector_fallback: "flow/vector_fallback.typ",
    templates_basic: "templates/basic.typ",
    templates_dictionary: "templates/dictionary.typ",
    templates_direct_elements: "templates/direct_elements.typ",
    templates_inline_raw: "templates/inline_raw.typ",
    templates_layout_bullets: "templates/layout_bullets.typ",
    templates_layouts: "templates/layouts.typ",
    templates_list_then_table: "templates/list_then_table.typ",
    templates_notes: "templates/notes.typ",
    templates_placeholder_colspan: "templates/placeholder_colspan.typ",
    templates_placeholder_lists: "templates/placeholder_lists.typ",
    templates_switches: "templates/switches.typ",
}

/// A fixture added under `tests/fixtures` is listed above, so it is checked.
#[test]
fn every_fixture_is_listed() {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "typ") {
                let rel = path.strip_prefix(fixtures()).unwrap();
                out.push(rel.to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    let mut found = vec![];
    walk(&fixtures(), &mut found);
    found.retain(|path| !LIBRARIES.contains(&path.as_str()));
    found.sort();
    let mut listed: Vec<String> = LISTED.iter().map(|s| s.to_string()).collect();
    listed.sort();
    assert_eq!(found, listed);
}
