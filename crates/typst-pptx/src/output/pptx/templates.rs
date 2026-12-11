use std::fmt::Write as _;

use crate::model::{Rgb, Size};
use crate::util::emu_from_pt;

use super::template_types::{ColorSchemeSpec, ThemeSpec};

const DEFAULT_PRESENTATION_TEXT_STYLE: &str = "<p:defaultTextStyle><a:defPPr><a:defRPr lang=\"en-US\"/></a:defPPr><a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl1pPr><a:lvl2pPr marL=\"457200\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl2pPr><a:lvl3pPr marL=\"914400\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl3pPr></p:defaultTextStyle>";

const TABLE_STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>"#;

const VIEW_PROPS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:normalViewPr><p:restoredLeft sz="15611"/><p:restoredTop sz="94635"/></p:normalViewPr><p:slideViewPr><p:cSldViewPr snapToGrid="0"><p:cViewPr varScale="1"><p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale><p:origin x="0" y="0"/></p:cViewPr><p:guideLst/></p:cSldViewPr></p:slideViewPr><p:notesTextViewPr><p:cViewPr><p:scale><a:sx n="1" d="1"/><a:sy n="1" d="1"/></p:scale><p:origin x="0" y="0"/></p:cViewPr></p:notesTextViewPr><p:gridSpacing cx="76200" cy="76200"/></p:viewPr>"#;

const PRES_PROPS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentationPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:extLst><p:ext uri="{E76CE94A-603C-4142-B9EB-6D1370010A27}"><p14:discardImageEditData xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" val="0"/></p:ext><p:ext uri="{D31A062A-798A-4329-ABDD-BBA856620510}"><p14:defaultImageDpi xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" val="32767"/></p:ext><p:ext uri="{FD5EFAAD-0ECE-453E-9831-46B23BE46B34}"><p15:chartTrackingRefBased xmlns:p15="http://schemas.microsoft.com/office/powerpoint/2012/main" val="1"/></p:ext></p:extLst></p:presentationPr>"#;

/// Default text styles for master slides.
pub const DEFAULT_MASTER_TEXT_STYLES: &str = r#"<p:txStyles>
  <p:titleStyle>
    <a:lvl1pPr algn="l">
      <a:lnSpc><a:spcPct val="90000"/></a:lnSpc>
      <a:spcBef><a:spcPct val="0"/></a:spcBef>
      <a:buNone/>
      <a:defRPr sz="4400" kern="1200">
        <a:solidFill><a:schemeClr val="tx1"/></a:solidFill>
        <a:latin typeface="+mj-lt"/>
        <a:ea typeface="+mj-ea"/>
        <a:cs typeface="+mj-cs"/>
      </a:defRPr>
    </a:lvl1pPr>
  </p:titleStyle>
  <p:bodyStyle>
    <a:lvl1pPr marL="228600" indent="-228600" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1">
      <a:lnSpc><a:spcPct val="90000"/></a:lnSpc>
      <a:spcBef><a:spcPct val="0"/></a:spcBef>
      <a:buChar char="&#8226;"/>
      <a:defRPr sz="2800" kern="1200">
        <a:solidFill><a:schemeClr val="tx1"/></a:solidFill>
        <a:latin typeface="+mn-lt"/>
        <a:ea typeface="+mn-ea"/>
        <a:cs typeface="+mn-cs"/>
      </a:defRPr>
    </a:lvl1pPr>
    <a:lvl2pPr marL="685800" indent="-228600" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1">
      <a:lnSpc><a:spcPct val="90000"/></a:lnSpc>
      <a:spcBef><a:spcPct val="0"/></a:spcBef>
      <a:buChar char="&#8226;"/>
      <a:defRPr sz="1200" kern="1200">
        <a:solidFill><a:schemeClr val="tx1"/></a:solidFill>
        <a:latin typeface="+mn-lt"/>
        <a:ea typeface="+mn-ea"/>
        <a:cs typeface="+mn-cs"/>
      </a:defRPr>
    </a:lvl2pPr>
    <a:lvl3pPr marL="1143000" indent="-228600" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1">
      <a:lnSpc><a:spcPct val="90000"/></a:lnSpc>
      <a:spcBef><a:spcPct val="0"/></a:spcBef>
      <a:buChar char="&#8226;"/>
      <a:defRPr sz="2200" kern="1200">
        <a:solidFill><a:schemeClr val="tx1"/></a:solidFill>
        <a:latin typeface="+mn-lt"/>
        <a:ea typeface="+mn-ea"/>
        <a:cs typeface="+mn-cs"/>
      </a:defRPr>
    </a:lvl3pPr>
  </p:bodyStyle>
  <p:otherStyle>
    <a:defPPr><a:defRPr lang="en-US"/></a:defPPr>
  </p:otherStyle>
</p:txStyles>"#;

const THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="typst-pptx">
  <a:themeElements>
    <a:clrScheme name="typst-pptx">
      <a:dk1><a:srgbClr val="000000"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="44546A"/></a:dk2>
      <a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>
      <a:accent1><a:srgbClr val="4472C4"/></a:accent1>
      <a:accent2><a:srgbClr val="ED7D31"/></a:accent2>
      <a:accent3><a:srgbClr val="A5A5A5"/></a:accent3>
      <a:accent4><a:srgbClr val="FFC000"/></a:accent4>
      <a:accent5><a:srgbClr val="5B9BD5"/></a:accent5>
      <a:accent6><a:srgbClr val="70AD47"/></a:accent6>
      <a:hlink><a:srgbClr val="0563C1"/></a:hlink>
      <a:folHlink><a:srgbClr val="954F72"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="typst-pptx">
      <a:majorFont>
        <a:latin typeface="Calibri Light"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:majorFont>
      <a:minorFont>
        <a:latin typeface="Calibri"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="typst-pptx">
      <a:fillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="95000"/><a:satMod val="105000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="100000"/><a:satMod val="110000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>
        <a:solidFill><a:schemeClr val="accent1"/></a:solidFill>
      </a:fillStyleLst>
      <a:lnStyleLst>
        <a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
        <a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
        <a:ln w="25400" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
      </a:lnStyleLst>
      <a:effectStyleLst>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst><a:outerShdw blurRad="38100" dist="19050" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr></a:outerShdw></a:effectLst></a:effectStyle>
      </a:effectStyleLst>
      <a:bgFillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="93000"/><a:satMod val="150000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="85000"/><a:satMod val="120000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>
        <a:solidFill><a:schemeClr val="lt1"/></a:solidFill>
      </a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
  <a:objectDefaults>
    <a:spDef>
      <a:spPr/>
      <a:bodyPr/>
      <a:lstStyle/>
      <a:style>
        <a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef>
        <a:fillRef idx="3"><a:schemeClr val="accent1"/></a:fillRef>
        <a:effectRef idx="2"><a:schemeClr val="accent1"/></a:effectRef>
        <a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef>
      </a:style>
    </a:spDef>
    <a:lnDef>
      <a:spPr/>
      <a:bodyPr/>
      <a:lstStyle/>
      <a:style>
        <a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef>
        <a:fillRef idx="0"><a:schemeClr val="accent1"/></a:fillRef>
        <a:effectRef idx="1"><a:schemeClr val="accent1"/></a:effectRef>
        <a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef>
      </a:style>
    </a:lnDef>
  </a:objectDefaults>
  <a:extraClrSchemeLst/>
</a:theme>"#;

/// The content type of a media part by its extension; one the table doesn't
/// know is `application/octet-stream`, so every media part has a type.
fn media_content_type(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpeg" | "jpg" | "jpe" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" | "dib" => "image/bmp",
        "tiff" | "tif" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wdp" | "hdp" | "jxr" => "image/vnd.ms-photo",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "avi" => "video/x-msvideo",
        "mpg" | "mpeg" => "video/mpeg",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        _ => "application/octet-stream",
    }
}

/// Generate content types XML with optional chart and tags support.
#[must_use]
pub fn content_types_xml_with_charts(
    num_slides: usize,
    num_layouts: usize,
    num_charts: usize,
    extra_media_extensions: &[&str],
) -> String {
    content_types_xml_full(
        num_slides,
        num_layouts,
        num_charts,
        &std::collections::HashSet::new(),
        extra_media_extensions,
    )
}

/// Generate content types XML with full control over all part types.
/// `tag_paths` contains the ZIP-relative paths of tag files to declare (e.g. "ppt/tags/tag1.xml").
#[must_use]
#[allow(clippy::implicit_hasher)]
pub fn content_types_xml_full(
    num_slides: usize,
    num_layouts: usize,
    num_charts: usize,
    tag_paths: &std::collections::HashSet<String>,
    extra_media_extensions: &[&str],
) -> String {
    let layout_files: Vec<String> =
        (1..=num_layouts).map(|i| format!("slideLayout{i}.xml")).collect();
    content_types_xml_parts(
        num_slides,
        &layout_files,
        num_charts,
        tag_paths,
        extra_media_extensions,
        &[],
    )
}

/// [`content_types_xml_full`] with the layouts' file names in
/// `ppt/slideLayouts/` as they are, and an Override for each of
/// `extra_parts`: `(package path, content type)`.
#[must_use]
#[allow(clippy::implicit_hasher)]
pub fn content_types_xml_parts(
    num_slides: usize,
    layout_files: &[String],
    num_charts: usize,
    tag_paths: &std::collections::HashSet<String>,
    extra_media_extensions: &[&str],
    extra_parts: &[(String, String)],
) -> String {
    let mut overrides = String::new();
    for i in 1..=num_slides {
        let _ = write!(
            overrides,
            r#"
  <Override PartName="/ppt/slides/slide{i}.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
        );
    }
    for file in layout_files {
        let _ = write!(
            overrides,
            r#"
  <Override PartName="/ppt/slideLayouts/{file}"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>"#
        );
    }
    for i in 1..=num_charts {
        let _ = write!(
            overrides,
            r#"
  <Override PartName="/ppt/charts/chart{i}.xml"
            ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#
        );
    }
    for (path, content_type) in extra_parts {
        let _ = write!(
            overrides,
            r#"
  <Override PartName="/{path}"
            ContentType="{content_type}"/>"#
        );
    }
    let mut sorted_tags: Vec<&String> = tag_paths.iter().collect();
    sorted_tags.sort();
    for path in sorted_tags {
        let _ = write!(
            overrides,
            r#"
  <Override PartName="/{path}"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.tags+xml"/>"#
        );
    }

    // Build additional media type declarations
    let mut extra_defaults = String::new();
    for ext in extra_media_extensions {
        let ext = ext.to_lowercase();
        // Skip types already declared in base template
        if !["png", "jpeg", "jpg", "xml", "rels"].contains(&ext.as_str()) {
            let _ = write!(
                extra_defaults,
                "\n  <Default Extension=\"{ext}\" ContentType=\"{}\"/>",
                media_content_type(&ext)
            );
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml"  ContentType="application/xml"/>
  <Default Extension="png"  ContentType="image/png"/>
  <Default Extension="jpeg" ContentType="image/jpeg"/>
  <Default Extension="jpg"  ContentType="image/jpeg"/>{extra_defaults}
  <Override PartName="/ppt/presentation.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/presProps.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/>
  <Override PartName="/ppt/viewProps.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/>
  <Override PartName="/ppt/theme/theme1.xml"
            ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/ppt/tableStyles.xml"
            ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/>
  <Override PartName="/docProps/core.xml"
            ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
  <Override PartName="/docProps/app.xml"
            ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
{overrides}
</Types>"#
    )
}

#[must_use]
pub fn root_rels() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\n</Relationships>".to_string()
}

/// The presentation's relationship id of its notes master, when it has one:
/// after the slides' and the other parts'.
#[must_use]
pub const fn notes_master_rel_id(num_slides: usize) -> usize {
    num_slides + 6
}

/// The presentation's relationships; `notes_master`: whether the deck has
/// a notes master ([`notes_master_rel_id`]).
#[must_use]
pub fn presentation_rels(
    _num_layouts: usize,
    num_slides: usize,
    notes_master: bool,
) -> String {
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>",
    );
    for i in 0..num_slides {
        let _ = write!(
            rels,
            "\n  <Relationship Id=\"rId{0}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{1}.xml\"/>",
            i + 2,
            i + 1
        );
    }
    let pres_id = num_slides + 2;
    let view_id = pres_id + 1;
    let theme_id = view_id + 1;
    let table_id = theme_id + 1;
    let _ = write!(
        rels,
        "\n  <Relationship Id=\"rId{pres_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps\" Target=\"presProps.xml\"/>\n  <Relationship Id=\"rId{view_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps\" Target=\"viewProps.xml\"/>\n  <Relationship Id=\"rId{theme_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>\n  <Relationship Id=\"rId{table_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles\" Target=\"tableStyles.xml\"/>",
    );
    if notes_master {
        let _ = write!(
            rels,
            "\n  <Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>",
            notes_master_rel_id(num_slides)
        );
    }
    rels.push_str("\n</Relationships>");
    rels
}

/// The smallest and largest side of a slide `PowerPoint` opens, in pt: 1 and
/// 56 inches (`ST_SlideSizeCoordinate`, 914400 to 51206400 EMU).
pub const SLIDE_SIDE_PT: (f64, f64) = (72.0, 4032.0);

/// `size` with each side within [`SLIDE_SIDE_PT`].
#[must_use]
pub fn slide_size(size: Size) -> Size {
    let (min, max) = SLIDE_SIDE_PT;
    let side = |pt: f64| if pt.is_nan() { min } else { pt.clamp(min, max) };
    Size { w_pt: side(size.w_pt), h_pt: side(size.h_pt) }
}

/// The presentation part; `notes_master`: whether the deck has a notes
/// master ([`notes_master_rel_id`]).
#[must_use]
pub fn presentation_xml(size: Size, num_slides: usize, notes_master: bool) -> String {
    let size = slide_size(size);
    let cx = emu_from_pt(size.w_pt);
    let cy = emu_from_pt(size.h_pt);
    let mut sld_ids = String::new();
    for i in 0..num_slides {
        #[allow(clippy::cast_possible_wrap)]
        #[allow(clippy::cast_possible_truncation)]
        let id = 256 + i as i32;
        let _ = write!(sld_ids, r#"<p:sldId id="{}" r:id="rId{}"/>"#, id, i + 2);
    }
    let notes_master_ids = if notes_master {
        format!(
            r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId{}"/></p:notesMasterIdLst>"#,
            notes_master_rel_id(num_slides)
        )
    } else {
        String::new()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\n  <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>{notes_master_ids}\n  <p:sldIdLst>{sld_ids}</p:sldIdLst>\n  <p:sldSz cx=\"{cx}\" cy=\"{cy}\"/>\n  <p:notesSz cx=\"6858000\" cy=\"9144000\"/>\n{DEFAULT_PRESENTATION_TEXT_STYLE}\n</p:presentation>"
    )
}

#[must_use]
pub fn app_xml(slide_count: usize) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\"><Application>Typst</Application><Slides>{slide_count}</Slides><PresentationFormat>On-screen Show (16:9)</PresentationFormat></Properties>"
    )
}

#[must_use]
pub fn core_xml(now_iso: &str, title: &str, creator: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{title}</dc:title><dc:creator>{creator}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{now_iso}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now_iso}</dcterms:modified></cp:coreProperties>"
    )
}

#[must_use]
pub const fn theme_xml() -> &'static str {
    THEME_XML
}

/// Generate theme XML from `ThemeSpec`, supporting passthrough and custom colors.
#[must_use]
pub fn generate_theme_xml(theme: &ThemeSpec) -> String {
    // If raw XML available (passthrough mode), use it directly
    if let Some(ref raw) = theme.raw_theme_xml {
        return raw.clone();
    }

    // If color scheme available, generate custom theme
    if let Some(ref colors) = theme.color_scheme {
        return generate_theme_from_colors(theme, colors);
    }

    // Fall back to default theme
    THEME_XML.to_string()
}

/// Generate theme XML from structured color scheme and fonts.
fn generate_theme_from_colors(theme: &ThemeSpec, colors: &ColorSchemeSpec) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}">
  <a:themeElements>
    <a:clrScheme name="{name}">
      <a:dk1><a:srgbClr val="{dk1}"/></a:dk1>
      <a:lt1><a:srgbClr val="{lt1}"/></a:lt1>
      <a:dk2><a:srgbClr val="{dk2}"/></a:dk2>
      <a:lt2><a:srgbClr val="{lt2}"/></a:lt2>
      <a:accent1><a:srgbClr val="{accent1}"/></a:accent1>
      <a:accent2><a:srgbClr val="{accent2}"/></a:accent2>
      <a:accent3><a:srgbClr val="{accent3}"/></a:accent3>
      <a:accent4><a:srgbClr val="{accent4}"/></a:accent4>
      <a:accent5><a:srgbClr val="{accent5}"/></a:accent5>
      <a:accent6><a:srgbClr val="{accent6}"/></a:accent6>
      <a:hlink><a:srgbClr val="{hlink}"/></a:hlink>
      <a:folHlink><a:srgbClr val="{fol_hlink}"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="{name}">
      <a:majorFont>
        <a:latin typeface="{major_font}"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:majorFont>
      <a:minorFont>
        <a:latin typeface="{minor_font}"/>
        <a:ea typeface=""/>
        <a:cs typeface=""/>
      </a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="{name}">
      <a:fillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="95000"/><a:satMod val="105000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="100000"/><a:satMod val="110000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>
        <a:solidFill><a:schemeClr val="accent1"/></a:solidFill>
      </a:fillStyleLst>
      <a:lnStyleLst>
        <a:ln w="12700" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
        <a:ln w="19050" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
        <a:ln w="25400" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>
      </a:lnStyleLst>
      <a:effectStyleLst>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst><a:outerShdw blurRad="38100" dist="19050" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr></a:outerShdw></a:effectLst></a:effectStyle>
      </a:effectStyleLst>
      <a:bgFillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:schemeClr val="phClr"><a:tint val="93000"/><a:satMod val="150000"/></a:schemeClr></a:gs><a:gs pos="100000"><a:schemeClr val="phClr"><a:shade val="85000"/><a:satMod val="120000"/></a:schemeClr></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>
        <a:solidFill><a:schemeClr val="lt1"/></a:solidFill>
      </a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
  <a:objectDefaults>
    <a:spDef>
      <a:spPr/>
      <a:bodyPr/>
      <a:lstStyle/>
      <a:style>
        <a:lnRef idx="1"><a:schemeClr val="accent1"/></a:lnRef>
        <a:fillRef idx="3"><a:schemeClr val="accent1"/></a:fillRef>
        <a:effectRef idx="2"><a:schemeClr val="accent1"/></a:effectRef>
        <a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef>
      </a:style>
    </a:spDef>
    <a:lnDef>
      <a:spPr/>
      <a:bodyPr/>
      <a:lstStyle/>
      <a:style>
        <a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef>
        <a:fillRef idx="0"><a:schemeClr val="accent1"/></a:fillRef>
        <a:effectRef idx="1"><a:schemeClr val="accent1"/></a:effectRef>
        <a:fontRef idx="minor"><a:schemeClr val="tx1"/></a:fontRef>
      </a:style>
    </a:lnDef>
  </a:objectDefaults>
  <a:extraClrSchemeLst/>
</a:theme>"#,
        name = theme.name,
        dk1 = rgb_to_hex(colors.dk1),
        lt1 = rgb_to_hex(colors.lt1),
        dk2 = rgb_to_hex(colors.dk2),
        lt2 = rgb_to_hex(colors.lt2),
        accent1 = rgb_to_hex(colors.accent1),
        accent2 = rgb_to_hex(colors.accent2),
        accent3 = rgb_to_hex(colors.accent3),
        accent4 = rgb_to_hex(colors.accent4),
        accent5 = rgb_to_hex(colors.accent5),
        accent6 = rgb_to_hex(colors.accent6),
        hlink = rgb_to_hex(colors.hlink),
        fol_hlink = rgb_to_hex(colors.fol_hlink),
        major_font = theme.major_font,
        minor_font = theme.minor_font,
    )
}

/// Convert RGB to hex string for theme XML.
fn rgb_to_hex(rgb: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

#[must_use]
pub const fn table_styles_xml() -> &'static str {
    TABLE_STYLES_XML
}

#[must_use]
pub const fn view_props_xml() -> &'static str {
    VIEW_PROPS_XML
}

#[must_use]
pub const fn pres_props_xml() -> &'static str {
    PRES_PROPS_XML
}

#[cfg(test)]
mod tests {
    use super::THEME_XML;

    #[test]
    fn theme_line_props_emit_prst_dash_before_join() {
        // CT_LineProperties orders the dash (prstDash) ahead of the
        // line-join (miter). The bundled default theme previously emitted miter
        // first, which failed the OOXML validation gate on every no-template
        // deck (the text_basics repro). The three lnStyleLst entries here must
        // all emit prstDash first; the sibling `generate_theme_from_colors`
        // template got the same reorder.
        assert!(
            !THEME_XML.contains("<a:miter lim=\"800000\"/><a:prstDash"),
            "no theme a:ln may emit miter before prstDash"
        );
        assert_eq!(
            THEME_XML
                .matches("<a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/>")
                .count(),
            3,
            "all three THEME_XML a:ln must emit prstDash before miter"
        );
    }
}
