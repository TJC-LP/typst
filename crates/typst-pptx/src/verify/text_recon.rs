//! Check (a): frame-based text-run reconciliation.
//!
//! Ground truth is the *compiled* Typst document: every shaped text run that
//! Typst laid out on a page is a claim that the exporter must honor. Source
//! tokens are deliberately not used — AST-side capture can invent or reshape
//! text (evaluated loops, show rules, smart quotes), so only frame nodes
//! count. The exported side is every `<a:t>` run across slide, layout,
//! master, and notes XML plus `<a:t>`/`<c:v>` in `ppt/charts/chartN.xml`,
//! XML-entity-unescaped. A layout's or master's static (non-placeholder)
//! shape text counts once for each slide that shows it, since `PowerPoint`
//! draws it on each of them. A slide-number field counts as the number
//! `PowerPoint` shows in it on each of those slides, not its cached text.
//!
//! Comparison model: claimed tokens (whitespace-split, punctuation-trimmed,
//! case-folded words of at least two characters) are counted per deck, then
//! looked up as substrings of the whitespace-squashed exported corpus. The
//! squash makes the check robust to run splitting/merging on either side;
//! its bias is toward false negatives at the margin (accidental substring
//! matches), never false positives, which is the right trade for an ERROR
//! severity gate. Math-font runs are excluded: equations legitimately export
//! as images, not text runs.

use std::collections::BTreeMap;

use serde::Serialize;
use typst::layout::{Frame, FrameItem, PageRanges};
use typst::text::FontFlags;
use typst_layout::PagedDocument;

use super::package::{
    CHART_NS, DRAWINGML_NS, PACKAGE_RELS_NS, PRESENTATIONML_NS, PptxPackage,
    RELATIONSHIP_NS, has_extension, is_chart_part, is_element, is_slide_part,
    rels_base_dir, resolve_rel_target,
};

/// One claimed-but-unexported token occurrence set (an ERROR-class finding).
#[derive(Debug, Clone, Serialize)]
pub struct MissingToken {
    /// Normalized token text.
    pub token: String,
    /// How many occurrences the compiled frames claim.
    pub claimed: usize,
    /// How many occurrences the exported XML text contains.
    pub found: usize,
    /// First compiled page (1-based) claiming the token.
    pub page: usize,
}

/// Report section for the text-run reconciliation.
#[derive(Debug, Clone, Serialize)]
pub struct TextRunsSection {
    /// Compiled pages checked: every page, or the ones exported (should
    /// equal the slide count).
    pub pages: usize,
    /// Exported slide part count.
    pub slides: usize,
    /// Total claimed token occurrences across the deck.
    pub claimed_tokens: usize,
    /// Claimed occurrences found in the exported XML.
    pub matched_tokens: usize,
    /// Tokens with fewer exported occurrences than claimed (each an ERROR).
    pub missing: Vec<MissingToken>,
}

/// Token claim ledger built from compiled frames.
#[derive(Debug, Default)]
pub struct TextInventory {
    /// Compiled pages read.
    pub pages: usize,
    /// token → (claimed occurrences, first claiming page).
    pub claims: BTreeMap<String, TokenClaim>,
}

/// Occurrence count and first claiming page for one normalized token.
#[derive(Debug, Clone, Copy)]
pub struct TokenClaim {
    /// Claimed occurrences across the deck.
    pub count: usize,
    /// First page (1-based) that claims the token.
    pub first_page: usize,
}

/// Collect the text-bearing frame nodes of every compiled page, or of the
/// pages `pages` selects (the ones a deck exported with them has), into a
/// normalized token ledger.
#[must_use]
pub fn compiled_text_inventory(
    document: &PagedDocument,
    pages: Option<&PageRanges>,
) -> TextInventory {
    let mut inventory = TextInventory { pages: 0, claims: BTreeMap::new() };
    for (page_idx, page) in document.pages().iter().enumerate() {
        if pages.is_some_and(|ranges| !ranges.includes_page_index(page_idx)) {
            continue;
        }
        inventory.pages += 1;
        let mut texts: Vec<String> = Vec::new();
        collect_frame_text(&page.frame, &mut texts);
        for text in texts {
            for raw in text.split_whitespace() {
                if let Some(token) = normalize_token(raw) {
                    let claim = inventory
                        .claims
                        .entry(token)
                        .or_insert(TokenClaim { count: 0, first_page: page_idx + 1 });
                    claim.count += 1;
                }
            }
        }
    }
    inventory
}

fn collect_frame_text(frame: &Frame, out: &mut Vec<String>) {
    for (_pos, item) in frame.items() {
        match item {
            FrameItem::Group(group) => collect_frame_text(&group.frame, out),
            // Equations export as images; their math-font glyph runs are
            // not text-run claims.
            FrameItem::Text(text)
                if !text.font.font().info().flags.contains(FontFlags::MATH) =>
            {
                out.push(text.text.to_string());
            }
            _ => {}
        }
    }
}

/// Normalize one whitespace-split word into a comparable token: strip soft
/// hyphens, trim non-alphanumeric edges (bullets, quotes, trailing
/// punctuation), case-fold, and require at least two characters. Interior
/// punctuation is kept so `3.75` and `year-over-year` stay exact.
///
/// The ≥2-character floor is a deliberate trade: bullet and list glyphs
/// (`•`, `-`, auto-numbered markers) would false-positive otherwise, at the
/// cost that single-character content corruption (e.g. a `3.` marker
/// renumbered to `1.` by `buAutoNum`, or a dropped one-digit table cell) is
/// invisible to the reconciliation. Claiming digit-only single-char tokens
/// (immune to the glyph motivation) is a possible refinement.
#[must_use]
pub fn normalize_token(raw: &str) -> Option<String> {
    let without_soft_hyphens: String = raw.chars().filter(|c| *c != '\u{ad}').collect();
    let trimmed = without_soft_hyphens.trim_matches(|c: char| !c.is_alphanumeric());
    if trimmed.chars().count() < 2 {
        return None;
    }
    Some(trimmed.to_lowercase())
}

/// Concatenated, entity-unescaped exported text: `<a:t>` runs across slide /
/// layout / master / notes XML, plus `<a:t>` and `<c:v>` in chart XML.
///
/// One bag, deck-wide: a claim is satisfiable by *any* part, so a token
/// dropped from a slide is masked whenever layout/master boilerplate (a
/// branded footer, "Click to edit…" prompt text) or speaker notes carry the
/// same token. That false-negative bias is deliberate — the exporter is free
/// to carry content through placeholders inherited from layouts — but it is
/// systematic for branded template decks, not marginal.
///
/// A layout's or master's static shapes (text boxes that are not
/// placeholders) appear on every slide that shows them, so their text is
/// counted once per such slide (at least once): a banner the master carries
/// on five slides satisfies a source that draws it on five pages.
/// Placeholder text on a layout or master is prompt text a slide replaces
/// with its own, so it is counted once, as before.
///
/// A slide-number field (`<a:fld type="slidenum">`) shows the number of the
/// slide it is drawn on, whatever its cached text says (a layout caches
/// `‹#›`): on a slide it counts as that slide's number, and in a layout's
/// or master's static shape as the number of each slide that shows it.
#[must_use]
pub fn exported_text_corpus(package: &PptxPackage) -> String {
    // Part names iterate in sorted order already; the corpus is an unordered
    // bag of text, so no slide-number ordering is needed.
    let text_parts: Vec<String> = package
        .part_names()
        .filter(|name| is_text_bearing_part(name))
        .map(ToOwned::to_owned)
        .collect();
    let numbers = slide_numbers(package);
    let showings = static_shape_showings(package, &numbers);

    let mut corpus = String::new();
    for name in text_parts {
        let Some(xml) = package.part_string(&name) else {
            continue;
        };
        // roxmltree unescapes XML entities (&amp;/&lt;/&gt;/&quot;) in text().
        let Ok(doc) = roxmltree::Document::parse(&xml) else {
            continue;
        };
        let chart = is_chart_part(&name);
        let inheritable = is_layout_part(&name) || is_master_part(&name);
        let own_number = numbers.get(&name).copied();
        // The static shapes' text, split at slide-number fields.
        let mut static_text: Vec<String> = vec![String::new()];
        for node in doc.descendants() {
            let take = is_element(&node, DRAWINGML_NS, "t")
                || (chart && is_element(&node, CHART_NS, "v"));
            let Some(text) = node.text().filter(|_| take) else {
                continue;
            };
            let field = is_slide_number_field(&node);
            if inheritable && !in_placeholder(&node) {
                if field {
                    static_text.push(String::new());
                } else if let Some(last) = static_text.last_mut() {
                    last.push_str(text);
                    last.push(' ');
                }
                continue;
            }
            match own_number.filter(|_| field) {
                Some(number) => corpus.push_str(&number.to_string()),
                None => corpus.push_str(text),
            }
            corpus.push(' ');
        }
        let shown = showings.get(&name).map(Vec::as_slice).unwrap_or_default();
        if shown.is_empty() {
            // Shown on no slide: its text once, without numbers.
            corpus.push_str(&static_text.concat());
            continue;
        }
        for number in shown {
            for (i, piece) in static_text.iter().enumerate() {
                if i > 0 {
                    corpus.push_str(&format!("{number} "));
                }
                corpus.push_str(piece);
            }
        }
    }
    corpus
}

/// For each layout and master part, the numbers of the slides that show its
/// static shapes.
///
/// A slide shows its layout's static shapes unless the slide sets
/// `showMasterSp="0"`, and its master's unless the slide or the layout does.
fn static_shape_showings(
    package: &PptxPackage,
    numbers: &BTreeMap<String, usize>,
) -> BTreeMap<String, Vec<usize>> {
    let mut showings: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for slide in package.slide_parts() {
        let number = numbers.get(&slide).copied().unwrap_or_default();
        if !shows_master_shapes(package, &slide) {
            continue;
        }
        let Some(layout) = package.related_part(&slide, "slideLayout") else {
            continue;
        };
        showings.entry(layout.clone()).or_default().push(number);
        if !shows_master_shapes(package, &layout) {
            continue;
        }
        if let Some(master) = package.related_part(&layout, "slideMaster") {
            showings.entry(master).or_default().push(number);
        }
    }
    showings
}

/// The number `PowerPoint` shows for each slide part: its place in the
/// presentation's slide list (part order where the list can't be read),
/// counted from `firstSlideNum`.
fn slide_numbers(package: &PptxPackage) -> BTreeMap<String, usize> {
    let presentation = package.part_string("ppt/presentation.xml").unwrap_or_default();
    let presentation = roxmltree::Document::parse(&presentation).ok();
    let first = presentation
        .as_ref()
        .and_then(|doc| doc.root_element().attribute("firstSlideNum"))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1);

    // The slide list's relationship ids, resolved to part names.
    let rels_name = "ppt/_rels/presentation.xml.rels";
    let rels_xml = package.part_string(rels_name).unwrap_or_default();
    let targets: BTreeMap<String, String> = roxmltree::Document::parse(&rels_xml)
        .ok()
        .zip(rels_base_dir(rels_name))
        .map(|(doc, base)| {
            doc.descendants()
                .filter(|node| is_element(node, PACKAGE_RELS_NS, "Relationship"))
                .filter_map(|rel| {
                    Some((
                        rel.attribute("Id")?.to_owned(),
                        resolve_rel_target(&base, rel.attribute("Target")?),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut order: Vec<String> = presentation
        .iter()
        .flat_map(|doc| doc.descendants())
        .filter(|node| is_element(node, PRESENTATIONML_NS, "sldId"))
        .filter_map(|node| node.attribute((RELATIONSHIP_NS, "id")))
        .filter_map(|id| targets.get(id).cloned())
        .filter(|part| is_slide_part(part) && package.has_part(part))
        .collect();
    if order.is_empty() {
        order = package.slide_parts();
    }
    order
        .into_iter()
        .enumerate()
        .map(|(i, part)| (part, first + i))
        .collect()
}

/// Whether a text node is a slide-number field's text
/// (`<a:fld type="slidenum"><a:t>`).
fn is_slide_number_field(node: &roxmltree::Node<'_, '_>) -> bool {
    node.parent().is_some_and(|parent| {
        is_element(&parent, DRAWINGML_NS, "fld")
            && parent
                .attribute("type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("slidenum"))
    })
}

/// Whether a slide or layout part shows the shapes of the part it inherits
/// from: its root's `showMasterSp`, true when absent.
fn shows_master_shapes(package: &PptxPackage, part: &str) -> bool {
    let Some(xml) = package.part_string(part) else {
        return true;
    };
    let Ok(doc) = roxmltree::Document::parse(&xml) else {
        return true;
    };
    !matches!(doc.root_element().attribute("showMasterSp"), Some("0" | "false"))
}

/// Whether a text node sits in a placeholder shape (`p:sp` with a `p:ph`).
fn in_placeholder(node: &roxmltree::Node<'_, '_>) -> bool {
    node.ancestors()
        .find(|ancestor| is_element(ancestor, PRESENTATIONML_NS, "sp"))
        .and_then(|sp| child(&sp, "nvSpPr"))
        .and_then(|nv| child(&nv, "nvPr"))
        .and_then(|nv| child(&nv, "ph"))
        .is_some()
}

fn child<'a, 'input>(
    node: &roxmltree::Node<'a, 'input>,
    local: &str,
) -> Option<roxmltree::Node<'a, 'input>> {
    node.children()
        .find(|child| is_element(child, PRESENTATIONML_NS, local))
}

fn is_layout_part(name: &str) -> bool {
    name.starts_with("ppt/slideLayouts/slideLayout") && has_extension(name, "xml")
}

fn is_master_part(name: &str) -> bool {
    name.starts_with("ppt/slideMasters/slideMaster") && has_extension(name, "xml")
}

fn is_text_bearing_part(name: &str) -> bool {
    if !has_extension(name, "xml") {
        return false;
    }
    name.starts_with("ppt/slides/slide")
        || name.starts_with("ppt/slideLayouts/slideLayout")
        || name.starts_with("ppt/slideMasters/slideMaster")
        || name.starts_with("ppt/notesSlides/")
        || is_chart_part(name)
}

/// Reconcile compiled frame claims against the exported corpus.
///
/// Strictly one-directional: claimed occurrences must be found in the
/// corpus; exported occurrences with no claim are ignored (`claim.count
/// .min(found)`). Loss detection only — fabricated text is out of scope
/// here (see the module docs of [`crate::verify`] for the full bound).
#[must_use]
pub fn reconcile(inventory: &TextInventory, package: &PptxPackage) -> TextRunsSection {
    /// Report at most this many distinct missing tokens; the counts still
    /// reflect the full deck.
    const MAX_REPORTED_MISSING: usize = 100;

    let corpus = exported_text_corpus(package);
    let squashed: String = corpus
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{ad}')
        .collect();

    let mut claimed_total = 0_usize;
    let mut matched_total = 0_usize;
    let mut missing: Vec<MissingToken> = Vec::new();
    for (token, claim) in &inventory.claims {
        claimed_total += claim.count;
        let found = count_non_overlapping(&squashed, token);
        matched_total += claim.count.min(found);
        if found < claim.count && missing.len() < MAX_REPORTED_MISSING {
            missing.push(MissingToken {
                token: token.clone(),
                claimed: claim.count,
                found,
                page: claim.first_page,
            });
        }
    }

    TextRunsSection {
        pages: inventory.pages,
        slides: package.slide_parts().len(),
        claimed_tokens: claimed_total,
        matched_tokens: matched_total,
        missing,
    }
}

fn count_non_overlapping(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0;
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        count += 1;
        start += pos + needle.len();
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_normalization_trims_and_folds() {
        assert_eq!(normalize_token("Hello,"), Some("hello".to_string()));
        assert_eq!(normalize_token("\u{201c}Quoted\u{201d}"), Some("quoted".to_string()));
        assert_eq!(normalize_token("3.75"), Some("3.75".to_string()));
        assert_eq!(normalize_token("year-over-year"), Some("year-over-year".to_string()));
        // Bullet glyphs and single characters are not claims.
        assert_eq!(normalize_token("\u{2022}"), None);
        assert_eq!(normalize_token("1."), None);
        assert_eq!(normalize_token("a"), None);
    }

    #[test]
    fn substring_counting_is_non_overlapping() {
        assert_eq!(count_non_overlapping("abcabcabc", "abc"), 3);
        assert_eq!(count_non_overlapping("aaaa", "aa"), 2);
        assert_eq!(count_non_overlapping("abc", "x"), 0);
        assert_eq!(count_non_overlapping("abc", ""), 0);
    }
}
