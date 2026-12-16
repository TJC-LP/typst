//! Master slide and layout generation using OOXML AST.

use super::export_context::ExportContext;
use crate::output::ir::{Item, Picture};
use crate::output::ooxml::ids::{RelType, RelationshipManager, ShapeIdAllocator};
use crate::output::ooxml::lower::{lower_picture, lower_table, lower_textbox};
use crate::output::ooxml::presentation_ml as p;
use crate::output::ooxml::{Element, drawing_ml as a, pt_to_emu, serialize};

use super::template_types::{
    Background, PlaceholderKind, PlaceholderSpec, TemplateSource,
};
use super::templates::DEFAULT_MASTER_TEXT_STYLES;
use crate::model::{ParaAlign, Size};
use std::collections::HashSet;

/// The file name of each of the deck's media parts in `ppt/media/`, by
/// media id: `image<n>.<ext>`, numbered on from the template's media count
/// and skipping any name the template's media already have, so a deck's
/// picture never replaces a template's.
pub(super) fn media_names(deck: &ExportContext) -> Vec<String> {
    let template_media: &[(String, Vec<u8>)] = match &deck.template_source {
        Some(TemplateSource::Passthrough(pt)) => &pt.media_files,
        _ => &[],
    };
    let taken: HashSet<&str> = template_media
        .iter()
        .map(|(path, _)| path.strip_prefix("ppt/media/").unwrap_or(path))
        .collect();
    let mut n = template_media.len();
    deck.media
        .iter()
        .map(|media| {
            loop {
                n += 1;
                let name = format!("image{n}.{}", media.extension());
                if !taken.contains(name.as_str()) {
                    break name;
                }
            }
        })
        .collect()
}

/// The relationship target of each of the deck's media parts, by media id
/// ([`media_names`]).
pub(super) fn media_targets(deck: &ExportContext) -> Vec<String> {
    media_names(deck)
        .into_iter()
        .map(|name| format!("../media/{name}"))
        .collect()
}

/// Get the relative path target for an image reference.
pub(super) fn image_target(deck: &ExportContext, pic: &Picture) -> String {
    media_targets(deck)
        .into_iter()
        .nth(pic.media_id)
        .unwrap_or_else(|| format!("../media/image{}.png", pic.media_id + 1))
}

/// Generate master slide XML and relationships using OOXML AST.
pub(super) fn master_and_rels(
    deck: &ExportContext,
    size: Size,
    next_shape_id: &mut u32,
) -> (String, String) {
    let cx = pt_to_emu(size.w_pt);
    let cy = pt_to_emu(size.h_pt);
    let master_name = deck.master.as_ref().map_or("Master", |m| m.name.as_str());

    // Set up ID allocators
    let mut shape_ids = ShapeIdAllocator::starting_at(*next_shape_id);
    let mut rels = RelationshipManager::new();

    // The layouts' and theme's relationships come first, as rId1..: layouts
    // before the theme, for PowerPoint, and both before any fixed item's
    // picture or link takes the next free id.
    let layout_count = deck.master.as_ref().map_or(1, |m| m.layouts.len());
    let mut sld_layout_id_lst = Element::new(Some("p"), "sldLayoutIdLst");

    for idx in 0..layout_count {
        let rel_id = idx + 1; // Layouts start at rId1
        rels.add_with_id(
            rel_id,
            RelType::SlideLayout,
            format!("../slideLayouts/slideLayout{}.xml", idx + 1),
            false,
        );

        #[allow(clippy::cast_possible_truncation)]
        let layout_id_elem = Element::empty(Some("p"), "sldLayoutId")
            .with_attr("id", (0x8000_0000_u32 + idx as u32 + 1).to_string())
            .with_ns_attr("r", "id", format!("rId{rel_id}"));
        sld_layout_id_lst = sld_layout_id_lst.with_child(layout_id_elem);
    }

    // Add theme relationship AFTER layouts
    rels.add_with_id(
        layout_count + 1,
        RelType::Theme,
        "../theme/theme1.xml".to_string(),
        false,
    );

    // Build shape tree
    let mut sp_tree = p::sp_tree()
        .with_child(p::nv_grp_sp_pr())
        .with_child(p::grp_sp_pr(0, 0, cx, cy));

    // Add fixed items from master
    if let Some(master) = deck.master.as_ref() {
        for item in &master.fixed {
            match item {
                Item::TextBox(tb) => {
                    let elem = lower_textbox(tb, &mut shape_ids, &mut rels, None);
                    sp_tree = sp_tree.with_child(elem);
                }
                Item::Picture(pic) => {
                    let target = image_target(deck, pic);
                    let elem = lower_picture(pic, &mut shape_ids, &mut rels, &target);
                    sp_tree = sp_tree.with_child(elem);
                }
                Item::Table(tbl) => {
                    // Tables in master slides don't use template styles
                    let elem = lower_table(tbl, &mut shape_ids, &mut rels, None);
                    sp_tree = sp_tree.with_child(elem);
                }
                _ => {}
            }
        }
    }

    // Build background
    let bg = deck.master.as_ref().and_then(|m| m.background.as_ref()).map_or_else(
        || p::bg_solid(255, 255, 255),
        |bg| match bg {
            Background::Solid(rgb) => p::bg_solid(rgb.r, rgb.g, rgb.b),
            Background::Image(_) => p::bg_solid(255, 255, 255),
        },
    );

    // Build cSld with background and shape tree
    let c_sld = Element::new(Some("p"), "cSld")
        .with_attr("name", master_name)
        .with_child(bg)
        .with_child(sp_tree);

    // Build master slide
    let sld_master = p::sld_master()
        .with_child(c_sld)
        .with_child(p::clr_map())
        .with_child(sld_layout_id_lst);

    // Add text styles (raw XML fragment - pragmatic approach for complex static content)
    // We need to append the text styles after serialization
    let xml_without_styles = serialize(&sld_master);
    let xml = insert_before_closing_tag(
        &xml_without_styles,
        "</p:sldMaster>",
        DEFAULT_MASTER_TEXT_STYLES,
    );

    let rels_xml = serialize(&rels.to_rels_element());

    *next_shape_id = shape_ids.current();
    (xml, rels_xml)
}

/// Insert content before a closing tag in XML.
fn insert_before_closing_tag(xml: &str, closing_tag: &str, content: &str) -> String {
    xml.rfind(closing_tag).map_or_else(
        || xml.to_string(),
        |pos| {
            let mut result = xml[..pos].to_string();
            result.push_str(content);
            result.push_str(closing_tag);
            result
        },
    )
}

/// Generate all layout files.
pub(super) fn layouts_write_all(
    deck: &ExportContext,
    size: Size,
) -> Vec<(String, String, String)> {
    let count = deck.master.as_ref().map_or(1, |m| m.layouts.len());
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let (xml, rels) = layout_and_rels_idx(deck, size, idx);
        out.push((format!("ppt/slideLayouts/slideLayout{}.xml", idx + 1), xml, rels));
    }
    out
}

/// Generate a single layout XML and relationships using OOXML AST.
fn layout_and_rels_idx(deck: &ExportContext, size: Size, idx: usize) -> (String, String) {
    let cx = pt_to_emu(size.w_pt);
    let cy = pt_to_emu(size.h_pt);

    // Set up shape ID allocator
    let mut shape_ids = ShapeIdAllocator::starting_at(2);

    // Build shape tree
    let mut sp_tree = p::sp_tree()
        .with_child(p::nv_grp_sp_pr())
        .with_child(p::grp_sp_pr(0, 0, cx, cy));

    // Track header/footer placeholders for p:hf element
    let mut has_dt = false;
    let mut has_ftr = false;
    let mut has_num = false;

    // Add placeholders
    if let Some(master) = deck.master.as_ref()
        && idx < master.layouts.len()
    {
        for ph in &master.layouts[idx].placeholders {
            let elem = layout_placeholder(ph, &mut shape_ids);
            sp_tree = sp_tree.with_child(elem);

            // Track special placeholders
            let ph_type = p::ph_type_attr(&ph.kind);
            match ph_type {
                Some("dt") => has_dt = true,
                Some("ftr") => has_ftr = true,
                Some("sldNum") => has_num = true,
                _ => {}
            }
        }
    }

    // Add p:hf if needed
    if has_dt || has_ftr || has_num {
        let mut hf = Element::empty(Some("p"), "hf");
        if has_dt {
            hf = hf.with_attr("dt", "1");
        }
        if has_ftr {
            hf = hf.with_attr("ftr", "1");
        }
        if has_num {
            hf = hf.with_attr("sldNum", "1");
        }
        sp_tree = sp_tree.with_child(hf);
    }

    // Build cSld with background and shape tree: a layout goes by its name,
    // and shows the master's background when the master has one.
    let master = deck.master.as_ref();
    let name = master
        .and_then(|m| m.layouts.get(idx))
        .map_or("Layout", |layout| layout.name.as_str());
    let mut c_sld = Element::new(Some("p"), "cSld").with_attr("name", name);
    if master.and_then(|m| m.background.as_ref()).is_none() {
        c_sld = c_sld.with_child(p::bg_solid(255, 255, 255));
    }
    let c_sld = c_sld.with_child(sp_tree);

    // Build layout
    let layout_type = deck
        .master
        .as_ref()
        .and_then(|master| master.layouts.get(idx))
        .map_or("blank", |layout| layout_type_for_placeholders(&layout.placeholders));
    let sld_layout = p::sld_layout(layout_type)
        .with_child(c_sld)
        .with_child(p::clr_map_ovr());

    let xml = serialize(&sld_layout);

    // Build relationships (just master reference)
    let mut rels = RelationshipManager::new();
    rels.add_with_id(
        1,
        RelType::SlideMaster,
        "../slideMasters/slideMaster1.xml".to_string(),
        false,
    );
    let rels_xml = serialize(&rels.to_rels_element());

    (xml, rels_xml)
}

fn layout_type_for_placeholders(placeholders: &[PlaceholderSpec]) -> &'static str {
    let mut has_title = false;
    let mut has_content = false;

    for ph in placeholders {
        match ph.kind {
            PlaceholderKind::Title => has_title = true,
            PlaceholderKind::Ftr | PlaceholderKind::Dt | PlaceholderKind::SldNum => {}
            _ => has_content = true,
        }
    }

    // Use valid ST_SlideLayoutType values per ECMA-376 spec
    if has_title && has_content {
        "obj" // Title + content - use "obj" (object placeholder)
    } else if has_title {
        "titleOnly"
    } else {
        "blank"
    }
}

/// Generate placeholder shape for a layout.
fn layout_placeholder(ph: &PlaceholderSpec, shape_ids: &mut ShapeIdAllocator) -> Element {
    let shape_id = shape_ids.allocate();
    let name = format!("Placeholder {shape_id}");
    let ph_type = p::ph_type_attr(&ph.kind);

    // Build non-visual properties with placeholder reference
    let nv_sp_pr = p::nv_sp_pr(shape_id, &name)
        .with_sp_locks(true)
        .with_ph_optional_type(ph_type, ph.idx)
        .build();

    // Build shape properties with position
    let sp_pr = p::sp_pr().with_child(a::xfrm(
        pt_to_emu(ph.frame.x_pt),
        pt_to_emu(ph.frame.y_pt),
        pt_to_emu(ph.frame.w_pt),
        pt_to_emu(ph.frame.h_pt),
    ));

    // Build text body with empty paragraph, in the placeholder's text style
    // when it has one.
    let tx_body = p::tx_body()
        .with_child(a::body_pr().build())
        .with_child(placeholder_list_style(ph))
        .with_child(a::p().with_child(Element::empty(Some("a"), "endParaRPr")));

    p::sp().with_child(nv_sp_pr).with_child(sp_pr).with_child(tx_body)
}

/// A layout placeholder's list style: its default text style at every level
/// (one for a title), without the master's bullets, or none.
fn placeholder_list_style(ph: &PlaceholderSpec) -> Element {
    let mut list = a::lst_style();
    let Some(style) = &ph.default_style else {
        return list;
    };
    let levels = if ph.kind == PlaceholderKind::Title { 1 } else { 9 };
    for level in 1..=levels {
        let mut r_pr = Element::new(Some("a"), "defRPr");
        if let Some(size) = style.size_pt {
            r_pr = r_pr.with_attr("sz", (size * 100.0).round().to_string());
        }
        if let Some(bold) = style.bold {
            r_pr = r_pr.with_attr("b", if bold { "1" } else { "0" });
        }
        if let Some(italic) = style.italic {
            r_pr = r_pr.with_attr("i", if italic { "1" } else { "0" });
        }
        if let Some(c) = style.color {
            r_pr = r_pr.with_child(a::solid_fill_rgb(c.r, c.g, c.b));
        }
        if let Some(font) = &style.font {
            r_pr = r_pr.with_child(
                Element::empty(Some("a"), "latin").with_attr("typeface", font.clone()),
            );
        }
        const LEVELS: [&str; 9] = [
            "lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr",
            "lvl8pPr", "lvl9pPr",
        ];
        let mut p_pr = Element::new(Some("a"), LEVELS[level - 1]);
        // typst draws a bullet only for a list item, which the slide's
        // paragraph carries: none from the master's body style, and the
        // first level's text at the placeholder's left edge.
        let body = ph.kind != PlaceholderKind::Title;
        if body && level == 1 {
            p_pr = p_pr.with_attr("marL", "0").with_attr("indent", "0");
        }
        if let Some(align) = style.align {
            let algn = match align {
                ParaAlign::Left => "l",
                ParaAlign::Center => "ctr",
                ParaAlign::Right => "r",
                ParaAlign::Justify => "just",
            };
            p_pr = p_pr.with_attr("algn", algn);
        }
        if body {
            p_pr = p_pr.with_child(Element::empty(Some("a"), "buNone"));
        }
        list = list.with_child(p_pr.with_child(r_pr));
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ImageFit;
    use crate::output::ir::Frame;
    use crate::output::pptx::{LayoutSpec, MasterSpec, Media, ThemeSpec};

    #[test]
    fn a_masters_fixed_picture_gets_its_own_relationship_id() {
        let layout = |name: &str| LayoutSpec { name: name.into(), placeholders: vec![] };
        let deck = ExportContext {
            size_pt: Size { w_pt: 960.0, h_pt: 540.0 },
            slides: Vec::new(),
            media: vec![Media::Png(vec![0x89, b'P', b'N', b'G'])],
            charts: Vec::new(),
            theme: ThemeSpec::default(),
            master: Some(MasterSpec {
                name: "Master".into(),
                background: None,
                fixed: vec![Item::Picture(Picture {
                    frame: Frame { x_pt: 0.0, y_pt: 0.0, w_pt: 10.0, h_pt: 10.0 },
                    media_id: 0,
                    fit: ImageFit::Stretch,
                    natural_w_pt: None,
                    natural_h_pt: None,
                    alt: None,
                    rotation_deg: 0.0,
                })],
                layouts: vec![layout("One"), layout("Two")],
                body_style_levels: None,
            }),
            template_source: None,
        };
        let (xml, rels) = master_and_rels(&deck, deck.size_pt, &mut 2);
        let doc = roxmltree::Document::parse(&rels).unwrap();
        let ids: Vec<&str> =
            doc.descendants().filter_map(|node| node.attribute("Id")).collect();
        let unique: HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(ids.len(), 4, "{rels}");
        assert_eq!(unique.len(), ids.len(), "duplicate relationship ids: {rels}");
        // The picture uses the relationship to its image.
        assert!(
            rels.contains(r#"Id="rId4""#) && rels.contains("../media/image1.png"),
            "{rels}"
        );
        assert!(xml.contains(r#"r:embed="rId4""#), "{xml}");
    }
}
