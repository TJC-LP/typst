//! Speaker notes parts: a notes slide for each slide with notes, all on one
//! notes master with a theme of its own, as `PowerPoint` writes them. A deck
//! without notes has none of these parts.

use std::fmt::Write as _;

use super::export_context::ExportContext;
use super::template_types::TemplateSource;
use crate::model::Size;
use crate::util::emu_from_pt;

/// The top of the notes placeholder on the notes page.
const NOTES_TOP: i64 = 4_400_550;

/// The notes master's part.
pub(super) const NOTES_MASTER: &str = "ppt/notesMasters/notesMaster1.xml";

const PML: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// A notes page's size, the `notesSz` the presentation declares: portrait
/// letter, 7.5 × 10 inches.
const PAGE: (i64, i64) = (6_858_000, 9_144_000);

/// The theme part the notes master uses: the first `ppt/theme/themeN.xml`
/// from 2 on that isn't one of `taken`.
pub(super) fn theme_path<'a>(taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (2..)
        .map(|n| format!("ppt/theme/theme{n}.xml"))
        .find(|path| !taken.clone().any(|t| t == path))
        .expect("a free theme part")
}

/// The notes slide part of the `n`th slide with notes (from 1).
pub(super) fn notes_slide_path(n: usize) -> String {
    format!("ppt/notesSlides/notesSlide{n}.xml")
}

/// The notes parts a deck with notes gets.
pub(super) struct NotesPlan {
    /// The notes master's theme part.
    pub theme: String,
    /// Each slide's notes slide part, by slide index, when it has notes.
    pub parts: Vec<Option<String>>,
}

impl NotesPlan {
    /// The plan for `deck`'s notes; `None` when no slide has notes.
    pub fn new(deck: &ExportContext) -> Option<Self> {
        if deck.slides.iter().all(|slide| slide.notes.is_none()) {
            return None;
        }
        // The template's own parts the deck carries, which may include
        // themes besides the slide master's.
        let taken: Vec<&str> = match &deck.template_source {
            Some(TemplateSource::Passthrough(pt)) => {
                pt.extra_parts.iter().map(|(path, _)| path.as_str()).collect()
            }
            _ => vec![],
        };
        let theme = theme_path(
            taken.iter().copied().chain(std::iter::once("ppt/theme/theme1.xml")),
        );
        let mut count = 0;
        let parts = deck
            .slides
            .iter()
            .map(|slide| {
                slide.notes.as_ref().map(|_| {
                    count += 1;
                    notes_slide_path(count)
                })
            })
            .collect();
        Some(Self { theme, parts })
    }

    /// The content type of each part the notes add.
    pub fn content_types(&self) -> Vec<(String, String)> {
        const TYPES: &str = "application/vnd.openxmlformats-officedocument";
        let mut types = vec![
            (NOTES_MASTER.to_string(), format!("{TYPES}.presentationml.notesMaster+xml")),
            (self.theme.clone(), format!("{TYPES}.theme+xml")),
        ];
        types.extend(self.parts.iter().flatten().map(|part| {
            (part.clone(), format!("{TYPES}.presentationml.notesSlide+xml"))
        }));
        types
    }
}

/// The relationship type URI of a part a relationship of `kind` targets.
fn rel_type(kind: &str) -> String {
    format!("{REL}/{kind}")
}

fn rels(entries: &[(&str, String)]) -> String {
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"{PACKAGE_RELS}\">"
    );
    for (i, (kind, target)) in entries.iter().enumerate() {
        let _ = write!(
            xml,
            "<Relationship Id=\"rId{}\" Type=\"{}\" Target=\"{target}\"/>",
            i + 1,
            rel_type(kind)
        );
    }
    xml.push_str("</Relationships>");
    xml
}

/// The notes master's relationships: its theme, `theme` (a package path).
pub(super) fn notes_master_rels(theme: &str) -> String {
    let file = theme.trim_start_matches("ppt/theme/");
    rels(&[("theme", format!("../theme/{file}"))])
}

/// A notes slide's relationships: the notes master, and slide `slide`
/// (from 1), whose notes these are.
pub(super) fn notes_slide_rels(slide: usize) -> String {
    rels(&[
        ("notesMaster", "../notesMasters/notesMaster1.xml".into()),
        ("slide", format!("../slides/slide{slide}.xml")),
    ])
}

/// A placeholder shape of the notes master.
fn master_placeholder(
    id: u32,
    name: &str,
    ph: &str,
    (x, y, cx, cy): (i64, i64, i64, i64),
    body: &str,
) -> String {
    let locks = if ph.starts_with("type=\"sldImg\"") {
        r#"<a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/>"#
    } else {
        r#"<a:spLocks noGrp="1"/>"#
    };
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr>{locks}</p:cNvSpPr>\
         <p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/>\
         <a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\
         {body}</p:sp>"
    )
}

/// The text body of a header, date, footer or slide number placeholder,
/// aligned `algn` and anchored `anchor`, holding `para`.
fn corner_body(algn: &str, anchor: &str, para: &str) -> String {
    format!(
        "</p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" \
         rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"{anchor}/><a:lstStyle><a:lvl1pPr \
         algn=\"{algn}\"><a:defRPr sz=\"1200\"/></a:lvl1pPr></a:lstStyle>{para}</p:txBody>"
    )
}

/// Where the notes page shows the slide: `size` scaled into the area above
/// the notes, at the place `PowerPoint` puts a 16:9 or 4:3 slide.
fn slide_image(size: Size) -> (i64, i64, i64, i64) {
    let size = super::templates::slide_size(size);
    let (w, h) = (emu_from_pt(size.w_pt), emu_from_pt(size.h_pt));
    // The area: 6 inches wide, 3.75 inches high.
    let (max_w, max_h) = (5_486_400_i64, 3_429_000_i64);
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let (cx, cy) = if w * max_h >= h * max_w {
        (max_w, (max_w as f64 * h as f64 / w as f64).round() as i64)
    } else {
        ((max_h as f64 * w as f64 / h as f64).round() as i64, max_h)
    };
    let x = (PAGE.0 - cx) / 2;
    // 0.75 inches down for a 4:3 slide, 1.25 for a 16:9 one, and never
    // closer than an eighth of an inch to the notes.
    let y = (685_800 + (max_h - cy) * 4 / 3).min(NOTES_TOP - 114_300 - cy);
    (x, y, cx, cy)
}

/// The notes master: the notes page's header, date, slide image, notes,
/// footer and slide number placeholders, and the notes' text styles.
pub(super) fn notes_master_xml(size: Size) -> String {
    let empty = "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>";
    let slide_number = "<a:p><a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" \
                        type=\"slidenum\"><a:rPr lang=\"en-US\"/><a:t>‹#›</a:t></a:fld>\
                        <a:endParaRPr lang=\"en-US\"/></a:p>";
    let (w, h) = (2_971_800, 458_788);
    let bottom = PAGE.1 - h;
    let right = PAGE.0 - w;
    let mut shapes = String::new();
    shapes.push_str(&master_placeholder(
        2,
        "Header Placeholder 1",
        r#"type="hdr" sz="quarter""#,
        (0, 0, w, h),
        &corner_body("l", "", empty),
    ));
    shapes.push_str(&master_placeholder(
        3,
        "Date Placeholder 2",
        r#"type="dt" idx="1""#,
        (right, 0, w, h),
        &corner_body("r", "", empty),
    ));
    shapes.push_str(&master_placeholder(
        4,
        "Slide Image Placeholder 3",
        r#"type="sldImg" idx="2""#,
        slide_image(size),
        "<a:noFill/><a:ln w=\"12700\"><a:solidFill><a:prstClr val=\"black\"/>\
         </a:solidFill></a:ln></p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" \
         tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"ctr\"/>\
         <a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody>",
    ));
    let levels = ["Click to edit Master text styles", "Second level", "Third level"];
    let mut body = String::from(
        "</p:spPr><p:txBody><a:bodyPr vert=\"horz\" lIns=\"91440\" tIns=\"45720\" \
         rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"/><a:lstStyle/>",
    );
    for (lvl, text) in levels.iter().enumerate() {
        let _ = write!(
            body,
            "<a:p><a:pPr lvl=\"{lvl}\"/><a:r><a:rPr lang=\"en-US\"/><a:t>{text}</a:t></a:r></a:p>"
        );
    }
    body.push_str("</p:txBody>");
    shapes.push_str(&master_placeholder(
        5,
        "Notes Placeholder 4",
        r#"type="body" sz="quarter" idx="3""#,
        (685_800, NOTES_TOP, 5_486_400, 3_600_450),
        &body,
    ));
    shapes.push_str(&master_placeholder(
        6,
        "Footer Placeholder 5",
        r#"type="ftr" sz="quarter" idx="4""#,
        (0, bottom, w, h),
        &corner_body("l", " anchor=\"b\"", empty),
    ));
    shapes.push_str(&master_placeholder(
        7,
        "Slide Number Placeholder 6",
        r#"type="sldNum" sz="quarter" idx="5""#,
        (right, bottom, w, h),
        &corner_body("r", " anchor=\"b\"", slide_number),
    ));

    let mut styles = String::new();
    for lvl in 1..=9_i64 {
        let _ = write!(
            styles,
            "<a:lvl{lvl}pPr marL=\"{}\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" \
             eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1200\" \
             kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill>\
             <a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/>\
             <a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{lvl}pPr>",
            (lvl - 1) * 457_200
        );
    }

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <p:notesMaster xmlns:a=\"{DML}\" xmlns:r=\"{REL}\" xmlns:p=\"{PML}\"><p:cSld>\
         <p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>\
         <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
         {shapes}</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" \
         tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" \
         accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" \
         folHlink=\"folHlink\"/><p:notesStyle>{styles}</p:notesStyle></p:notesMaster>"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// A notes slide: the slide's picture, and `text` in the notes placeholder,
/// each line a paragraph.
pub(super) fn notes_slide_xml(text: &str) -> String {
    let mut paragraphs = String::new();
    for line in text.split('\n') {
        if line.is_empty() {
            paragraphs.push_str("<a:p><a:endParaRPr lang=\"en-US\" dirty=\"0\"/></a:p>");
        } else {
            let _ = write!(
                paragraphs,
                "<a:p><a:r><a:rPr lang=\"en-US\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>",
                escape(line)
            );
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <p:notes xmlns:a=\"{DML}\" xmlns:r=\"{REL}\" xmlns:p=\"{PML}\"><p:cSld><p:spTree>\
         <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr>\
         <p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes Placeholder 2\"/><p:cNvSpPr>\
         <a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr>\
         </p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>\
         </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slide_image_sits_where_powerpoint_puts_it() {
        let wide = Size { w_pt: 960.0, h_pt: 540.0 };
        assert_eq!(slide_image(wide), (685_800, 1_143_000, 5_486_400, 3_086_100));
        let standard = Size { w_pt: 720.0, h_pt: 540.0 };
        assert_eq!(slide_image(standard), (1_143_000, 685_800, 4_572_000, 3_429_000));
        // A very wide slide stays above the notes.
        let (_, y, _, cy) = slide_image(Size { w_pt: 4000.0, h_pt: 100.0 });
        assert!(y + cy < NOTES_TOP);
    }

    #[test]
    fn each_line_is_a_paragraph() {
        let xml = notes_slide_xml("One & <two>\n\nThree");
        assert!(
            xml.contains(
                "<a:t>One &amp; &lt;two&gt;</a:t></a:r></a:p><a:p><a:endParaRPr"
            )
        );
        assert_eq!(xml.matches("<a:p>").count(), 3);
    }

    #[test]
    fn the_theme_part_is_a_free_one() {
        assert_eq!(theme_path(std::iter::empty()), "ppt/theme/theme2.xml");
        let taken = ["ppt/theme/theme2.xml", "ppt/theme/theme3.xml"];
        assert_eq!(theme_path(taken.iter().copied()), "ppt/theme/theme4.xml");
    }
}
