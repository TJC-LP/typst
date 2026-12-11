//! Speaker notes: the text the author wrote for each slide's notes.
//!
//! A note is `metadata((t: "Note", v: text))` labelled `pdfpc`
//! ([`NOTES_LABEL`](crate::NOTES_LABEL)), the convention the `.pdfpc`
//! presenter files use and Polylux's and Touying's `speaker-note` write,
//! placed on the page whose slide it belongs to. Its text is a string;
//! each line becomes a paragraph of the slide's notes. Several notes on one
//! page are joined by a blank line, in document order, as a `.pdfpc` file
//! joins them. The other `pdfpc` metadata (slide markers, timing) is left
//! alone.

use std::collections::BTreeMap;

use typst::foundations::{Label, Selector, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

/// Each page's notes, by page number (from 1). A page without notes isn't
/// in the map.
pub(crate) fn read(document: &PagedDocument) -> BTreeMap<usize, String> {
    let mut notes: BTreeMap<usize, String> = BTreeMap::new();
    let Some(label) = Label::new(PicoStr::intern(crate::NOTES_LABEL)) else {
        return notes;
    };
    let introspector = document.introspector();
    for content in introspector.query(&Selector::Label(label)).iter() {
        let Some(metadata) = content.to_packed::<MetadataElem>() else { continue };
        let Value::Dict(dict) = &metadata.value else { continue };
        if !matches!(dict.get("t"), Ok(Value::Str(kind)) if kind.as_str() == "Note") {
            continue;
        }
        let Ok(Value::Str(text)) = dict.get("v") else { continue };
        let Some(page) = content.location().and_then(|at| introspector.page(at)) else {
            continue;
        };
        let text = text.as_str().replace("\r\n", "\n").replace('\r', "\n");
        let text = text.trim_matches('\n');
        if text.trim().is_empty() {
            continue;
        }
        notes
            .entry(page.get())
            .and_modify(|note| {
                note.push_str("\n\n");
                note.push_str(text);
            })
            .or_insert_with(|| text.to_string());
    }
    notes
}
