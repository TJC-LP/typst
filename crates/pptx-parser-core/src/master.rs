//! Master slide XML parsing for PPTX templates
//!
//! Parses `ppt/slideMasters/slideMaster*.xml` to extract master slide properties.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::background::parse_background;
use crate::layout::{parse_line_stroke, parse_list_style_content};
use crate::types::{
    ColorModifiers, FooterTemplate, Frame, LineStroke, MasterShapeType, MasterTextStyles,
    ParsedMaster, ParsedMasterShape, ParsedPlaceholder, PlaceholderListStyle, ShapeFill,
    TextBoxStyle,
};
use crate::util::{capture_color_modifier, emu_to_pt, get_attr, parse_hex_color};

type SpTreeParseResult =
    (Vec<ParsedMasterShape>, Vec<ParsedPlaceholder>, Option<FooterTemplate>);

type ShapeOrPlaceholderParseResult =
    (Option<ParsedMasterShape>, Option<ParsedPlaceholder>, Option<FooterTemplate>);

/// Parse master slide XML content into a `ParsedMaster`.
///
/// Returns (`parsed_master`, `layout_rel_ids`).
/// Parse a slide master XML document and collect its referenced layout rel IDs.
///
/// # Errors
///
/// Returns an error when the master XML is malformed or required nested
/// structures cannot be parsed.
pub fn parse_master_xml(xml: &str) -> Result<(ParsedMaster, Vec<String>), String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut master_name = String::new();
    let mut background = None;
    let mut layout_rel_ids: Vec<String> = Vec::new();
    let mut text_styles: Option<MasterTextStyles> = None;
    let mut fixed_shapes: Vec<ParsedMasterShape> = Vec::new();
    let mut placeholders: Vec<ParsedPlaceholder> = Vec::new();
    let mut footer: Option<FooterTemplate> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cSld" => {
                        master_name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"bg" => {
                        background = parse_background(&mut reader)?;
                    }
                    b"txStyles" => {
                        text_styles = Some(parse_tx_styles(&mut reader)?);
                    }
                    b"spTree" => {
                        let (shapes, phs, footer_template) = parse_sp_tree(&mut reader)?;
                        fixed_shapes = shapes;
                        placeholders = phs;
                        footer = footer_template;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cSld" => {
                        master_name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"sldLayoutId" => {
                        if let Some(rel_id) = get_prefixed_attr(&e, b"r", b"id") {
                            layout_rel_ids.push(rel_id);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in master: {e}")),
            _ => {}
        }
    }

    Ok((
        ParsedMaster {
            name: master_name,
            background,
            layouts: Vec::new(),
            skipped_layouts: Vec::new(),
            text_styles,
            fixed_shapes,
            placeholders,
            footer,
            media_rels: std::collections::HashMap::new(),
        },
        layout_rel_ids,
    ))
}

/// Parse `<p:txStyles>` element containing master text styles.
fn parse_tx_styles(reader: &mut Reader<&[u8]>) -> Result<MasterTextStyles, String> {
    let mut styles = MasterTextStyles::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"titleStyle" => {
                    let style = parse_list_style_content(reader, b"titleStyle")?;
                    if !style.levels.is_empty() {
                        styles.title_style = Some(style);
                    }
                }
                b"bodyStyle" => {
                    let style = parse_list_style_content(reader, b"bodyStyle")?;
                    if !style.levels.is_empty() {
                        styles.body_style = Some(style);
                    }
                }
                b"otherStyle" => {
                    let style = parse_list_style_content(reader, b"otherStyle")?;
                    if !style.levels.is_empty() {
                        styles.other_style = Some(style);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == b"txStyles" => break,
            Ok(Event::Eof) => return Err("Unexpected EOF in txStyles".to_string()),
            Err(e) => return Err(format!("XML error in txStyles: {e}")),
            _ => {}
        }
    }

    Ok(styles)
}

/// Parse `<p:spTree>` to extract fixed shapes, placeholders, and footer template.
fn parse_sp_tree(reader: &mut Reader<&[u8]>) -> Result<SpTreeParseResult, String> {
    let mut shapes: Vec<ParsedMasterShape> = Vec::new();
    let mut placeholders: Vec<ParsedPlaceholder> = Vec::new();
    let mut footer: Option<FooterTemplate> = None;
    let mut depth = 1;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"pic" => {
                        if let Some(shape) = parse_picture(reader)? {
                            shapes.push(shape);
                        }
                        depth -= 1;
                    }
                    b"cxnSp" => {
                        if let Some(shape) = parse_connector(reader)? {
                            shapes.push(shape);
                        }
                        depth -= 1;
                    }
                    b"sp" => {
                        let (shape, placeholder, footer_template) =
                            parse_shape_or_footer_or_placeholder(reader)?;
                        if let Some(s) = shape {
                            shapes.push(s);
                        }
                        if let Some(ph) = placeholder {
                            placeholders.push(ph);
                        }
                        if footer_template.is_some() {
                            footer = footer_template;
                        }
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"spTree" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in spTree".to_string()),
            Err(e) => return Err(format!("XML error in spTree: {e}")),
            _ => {}
        }
    }

    Ok((shapes, placeholders, footer))
}

/// Parse `<p:pic>` element to extract a picture shape.
fn parse_picture(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<ParsedMasterShape>, String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
    let mut is_user_drawn = false;
    let mut rel_id: Option<String> = None;
    let mut frame: Option<Frame> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"blip" => {
                        rel_id = get_prefixed_attr(&e, b"r", b"embed");
                    }
                    b"xfrm" => {
                        frame = Some(parse_xfrm(reader)?);
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"nvPr" => {
                        is_user_drawn =
                            get_attr(&e, b"userDrawn") == Some("1".to_string());
                    }
                    b"blip" => {
                        rel_id = get_prefixed_attr(&e, b"r", b"embed");
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"pic" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in pic".to_string()),
            Err(e) => return Err(format!("XML error in pic: {e}")),
            _ => {}
        }
    }

    if is_user_drawn && let (Some(id), Some(rel_id), Some(frame)) = (id, rel_id, frame) {
        return Ok(Some(ParsedMasterShape {
            id,
            name,
            shape_type: MasterShapeType::Picture { rel_id },
            frame,
        }));
    }

    Ok(None)
}

/// Parse `<p:cxnSp>` element to extract a connector/line shape.
fn parse_connector(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<ParsedMasterShape>, String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
    let mut is_user_drawn = false;
    let mut preset = String::new();
    let mut frame: Option<Frame> = None;
    let mut stroke: Option<LineStroke> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"xfrm" => {
                        frame = Some(parse_xfrm(reader)?);
                        depth -= 1;
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    b"ln" => {
                        stroke = parse_line_stroke(reader, &e)?;
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"nvPr" => {
                        is_user_drawn =
                            get_attr(&e, b"userDrawn") == Some("1".to_string());
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"cxnSp" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in cxnSp".to_string()),
            Err(e) => return Err(format!("XML error in cxnSp: {e}")),
            _ => {}
        }
    }

    if is_user_drawn && let (Some(id), Some(frame)) = (id, frame) {
        return Ok(Some(ParsedMasterShape {
            id,
            name,
            shape_type: MasterShapeType::Line { preset, stroke },
            frame,
        }));
    }

    Ok(None)
}

/// Parse `<p:sp>` element to extract a fixed shape, placeholder, or footer template.
#[allow(clippy::too_many_lines)] // Master shape parsing stays as one XML state machine.
fn parse_shape_or_footer_or_placeholder(
    reader: &mut Reader<&[u8]>,
) -> Result<ShapeOrPlaceholderParseResult, String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
    let mut is_user_drawn = false;
    let mut is_placeholder = false;
    let mut is_textbox = false;
    let mut ph_type: Option<String> = None;
    let mut ph_idx: u32 = 0;
    let mut preset = String::new();
    let mut fill: Option<ShapeFill> = None;
    let mut frame: Option<Frame> = None;
    let mut text_content = String::new();
    let mut text_style = TextBoxStyle::default();
    let mut list_style: Option<PlaceholderListStyle> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"cNvSpPr"
                        // Check for txBox attribute to identify textbox shapes
                        if get_attr(&e, b"txBox") == Some("1".to_string()) => {
                            is_textbox = true;
                        }
                    b"nvPr" => {
                        is_user_drawn = get_attr(&e, b"userDrawn") == Some("1".to_string());
                    }
                    b"ph" => {
                        is_placeholder = true;
                        ph_type = get_attr(&e, b"type");
                        if let Some(idx_str) = get_attr(&e, b"idx") {
                            ph_idx = idx_str.parse().unwrap_or(0);
                        }
                    }
                    b"xfrm" => {
                        frame = Some(parse_xfrm(reader)?);
                        depth -= 1;
                    }
                    b"solidFill" => {
                        fill = Some(parse_solid_fill(reader)?);
                        depth -= 1;
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    b"txBody" => {
                        let (txt, style, inline_style) = parse_tx_body_with_inline_style(reader)?;
                        text_content = txt;
                        list_style = style;
                        text_style = inline_style;
                        depth -= 1;
                    }
                    b"lstStyle" => {
                        list_style = Some(parse_list_style_content(reader, b"lstStyle")?);
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"cNvPr" => {
                        id = get_attr(&e, b"id").and_then(|s| s.parse().ok());
                        name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"cNvSpPr"
                        // Check for txBox attribute to identify textbox shapes
                        if get_attr(&e, b"txBox") == Some("1".to_string()) => {
                            is_textbox = true;
                        }
                    b"nvPr" => {
                        is_user_drawn = get_attr(&e, b"userDrawn") == Some("1".to_string());
                    }
                    b"ph" => {
                        is_placeholder = true;
                        ph_type = get_attr(&e, b"type");
                        if let Some(idx_str) = get_attr(&e, b"idx") {
                            ph_idx = idx_str.parse().unwrap_or(0);
                        }
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    b"noFill" => {
                        fill = Some(ShapeFill::None);
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"sp" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in sp".to_string()),
            Err(e) => return Err(format!("XML error in sp: {e}")),
            _ => {}
        }
    }

    let frame = frame.unwrap_or_default();

    // Check if this is an sldNum placeholder (footer)
    if ph_type.as_deref() == Some("sldNum") && !text_content.is_empty() {
        return Ok((
            None,
            None,
            Some(FooterTemplate {
                text_template: text_content,
                frame,
                style: list_style,
            }),
        ));
    }

    // Return as placeholder if it has <p:ph> marker
    if is_placeholder {
        return Ok((
            None,
            Some(ParsedPlaceholder {
                ph_type,
                idx: ph_idx,
                frame,
                list_style,
                color: None,
                inset_left_pt: crate::util::emu_to_pt(91440),
                inset_top_pt: crate::util::emu_to_pt(45720),
                inset_right_pt: crate::util::emu_to_pt(91440),
                inset_bottom_pt: crate::util::emu_to_pt(45720),
                vertical_anchor: None,
            }),
            None,
        ));
    }

    // Return as user-drawn shape if applicable
    if is_user_drawn
        && ph_type.is_none()
        && let Some(id) = id
    {
        // If this is a textbox with text content, create a TextBox shape
        if is_textbox && !text_content.is_empty() {
            return Ok((
                Some(ParsedMasterShape {
                    id,
                    name,
                    shape_type: MasterShapeType::TextBox {
                        text: text_content,
                        style: text_style,
                    },
                    frame,
                }),
                None,
                None,
            ));
        }
        // Otherwise create a regular Shape
        return Ok((
            Some(ParsedMasterShape {
                id,
                name,
                shape_type: MasterShapeType::Shape { preset, fill },
                frame,
            }),
            None,
            None,
        ));
    }

    Ok((None, None, None))
}

fn apply_rpr_attributes(e: &quick_xml::events::BytesStart<'_>, style: &mut TextBoxStyle) {
    if let Some(sz) = get_attr(e, b"sz")
        && let Ok(sz_val) = sz.parse::<i32>()
    {
        style.size_pt = Some(f64::from(sz_val) / 100.0);
    }
    if get_attr(e, b"b") == Some("1".to_string()) {
        style.bold = true;
    }
    if get_attr(e, b"i") == Some("1".to_string()) {
        style.italic = true;
    }
}

fn rgb_to_hex_string(rgb: crate::types::Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2)
}

#[derive(Default)]
struct TxBodyParseState {
    in_fld: bool,
    in_rpr: bool,
    rpr_depth: usize,
}

fn apply_paragraph_alignment(
    e: &quick_xml::events::BytesStart<'_>,
    text_style: &mut TextBoxStyle,
) {
    if let Some(algn) = get_attr(e, b"algn") {
        text_style.align = Some(algn);
    }
}

fn is_slide_number_field(e: &quick_xml::events::BytesStart<'_>) -> bool {
    get_attr(e, b"type").as_deref() == Some("slidenum")
}

fn handle_tx_body_start_event(
    reader: &mut Reader<&[u8]>,
    e: &quick_xml::events::BytesStart<'_>,
    depth: usize,
    state: &mut TxBodyParseState,
    list_style: &mut Option<PlaceholderListStyle>,
    text_style: &mut TextBoxStyle,
) -> Result<bool, String> {
    match e.local_name().as_ref() {
        b"pPr" => apply_paragraph_alignment(e, text_style),
        b"fld" if is_slide_number_field(e) => {
            state.in_fld = true;
        }
        b"lstStyle" => {
            *list_style = Some(parse_list_style_content(reader, b"lstStyle")?);
            return Ok(true);
        }
        b"rPr" => {
            state.in_rpr = true;
            state.rpr_depth = depth;
            apply_rpr_attributes(e, text_style);
        }
        b"solidFill" if state.in_rpr => {
            if let Ok(ShapeFill::Solid(rgb)) = parse_solid_fill(reader) {
                text_style.color = Some(rgb_to_hex_string(rgb));
            }
            return Ok(true);
        }
        b"latin" if state.in_rpr => {
            if let Some(typeface) = get_attr(e, b"typeface") {
                text_style.font = Some(typeface);
            }
        }
        _ => {}
    }
    Ok(false)
}

fn handle_tx_body_empty_event(
    e: &quick_xml::events::BytesStart<'_>,
    state: &TxBodyParseState,
    list_style: &mut Option<PlaceholderListStyle>,
    text_style: &mut TextBoxStyle,
) {
    match e.local_name().as_ref() {
        b"pPr" => apply_paragraph_alignment(e, text_style),
        b"lstStyle" => *list_style = Some(PlaceholderListStyle::default()),
        b"rPr" => apply_rpr_attributes(e, text_style),
        b"srgbClr" if state.in_rpr => {
            if let Some(val) = get_attr(e, b"val")
                && let Some(rgb) = parse_hex_color(&val)
            {
                text_style.color = Some(rgb_to_hex_string(rgb));
            }
        }
        b"latin" if state.in_rpr => {
            if let Some(typeface) = get_attr(e, b"typeface") {
                text_style.font = Some(typeface);
            }
        }
        _ => {}
    }
}

fn append_tx_body_text(text_content: &mut String, text: &str, in_fld: bool) {
    if in_fld {
        if !text_content.is_empty() && !text_content.ends_with(' ') {
            text_content.push(' ');
        }
        text_content.push_str("‹#› ");
    } else {
        text_content.push_str(text);
    }
}

fn handle_tx_body_end_event(
    e: &quick_xml::events::BytesEnd<'_>,
    depth: usize,
    state: &mut TxBodyParseState,
) -> bool {
    let local_name = e.local_name();
    if local_name.as_ref() == b"fld" {
        state.in_fld = false;
    }
    if local_name.as_ref() == b"rPr" && depth < state.rpr_depth {
        state.in_rpr = false;
    }
    local_name.as_ref() == b"txBody" || depth == 0
}

/// Parse `<p:txBody>` element to extract text content, list style, and inline text styling.
///
/// This extracts styling from `<a:rPr>` elements including:
/// - Font size from `sz` attribute (hundredths of a point)
/// - Bold/italic from `b`/`i` attributes
/// - Color from `<a:solidFill><a:srgbClr val="..."/>`
/// - Font from `<a:latin typeface="..."/>`
fn parse_tx_body_with_inline_style(
    reader: &mut Reader<&[u8]>,
) -> Result<(String, Option<PlaceholderListStyle>, TextBoxStyle), String> {
    // The text is trimmed below, once a whole text node is collected: the
    // reader reports each `&...;` reference as its own event, and trimming
    // the pieces would drop the spaces next to a reference.
    let config = reader.config_mut();
    let trim = (config.trim_text_start, config.trim_text_end);
    config.trim_text(false);
    let parsed = parse_tx_body_untrimmed(reader);
    let config = reader.config_mut();
    (config.trim_text_start, config.trim_text_end) = trim;
    parsed
}

fn parse_tx_body_untrimmed(
    reader: &mut Reader<&[u8]>,
) -> Result<(String, Option<PlaceholderListStyle>, TextBoxStyle), String> {
    let mut depth: usize = 1;
    let mut text_content = String::new();
    let mut list_style: Option<PlaceholderListStyle> = None;
    let mut text_style = TextBoxStyle::default();
    let mut state = TxBodyParseState::default();
    // The current text node, still escaped.
    let mut text = String::new();

    loop {
        let event = reader.read_event();
        match &event {
            Ok(Event::Text(e)) => {
                text.push_str(&e.decode().map_err(text_error)?);
                continue;
            }
            Ok(Event::GeneralRef(e)) => {
                text.push('&');
                text.push_str(&e.decode().map_err(text_error)?);
                text.push(';');
                continue;
            }
            _ => {}
        }
        let trimmed = text.trim_matches([' ', '\t', '\r', '\n']);
        if !trimmed.is_empty() {
            let unescaped = quick_xml::escape::unescape(trimmed).map_err(text_error)?;
            append_tx_body_text(&mut text_content, &unescaped, state.in_fld);
        }
        text.clear();
        match event {
            Ok(Event::Start(e)) => {
                depth += 1;
                if handle_tx_body_start_event(
                    reader,
                    &e,
                    depth,
                    &mut state,
                    &mut list_style,
                    &mut text_style,
                )? {
                    depth -= 1;
                }
            }
            Ok(Event::Empty(e)) => {
                handle_tx_body_empty_event(&e, &state, &mut list_style, &mut text_style);
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if handle_tx_body_end_event(&e, depth, &mut state) {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in txBody".to_string()),
            Err(e) => return Err(format!("XML error in txBody: {e}")),
            _ => {}
        }
    }

    Ok((text_content, list_style, text_style))
}

fn text_error(err: impl std::fmt::Display) -> String {
    format!("Text unescape error: {err}")
}

/// Parse `<a:xfrm>` element to extract position and size.
fn parse_xfrm(reader: &mut Reader<&[u8]>) -> Result<Frame, String> {
    let mut depth = 1;
    let mut x: i64 = 0;
    let mut y: i64 = 0;
    let mut cx: i64 = 0;
    let mut cy: i64 = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(_)) => {
                depth += 1;
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"off" => {
                        if let Some(val) = get_attr(&e, b"x") {
                            x = val.parse().unwrap_or(0);
                        }
                        if let Some(val) = get_attr(&e, b"y") {
                            y = val.parse().unwrap_or(0);
                        }
                    }
                    b"ext" => {
                        if let Some(val) = get_attr(&e, b"cx") {
                            cx = val.parse().unwrap_or(0);
                        }
                        if let Some(val) = get_attr(&e, b"cy") {
                            cy = val.parse().unwrap_or(0);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"xfrm" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in xfrm".to_string()),
            Err(e) => return Err(format!("XML error in xfrm: {e}")),
            _ => {}
        }
    }

    Ok(Frame {
        x_pt: emu_to_pt(x),
        y_pt: emu_to_pt(y),
        w_pt: emu_to_pt(cx),
        h_pt: emu_to_pt(cy),
    })
}

/// Parse `<a:solidFill>` element to extract fill color.
fn parse_solid_fill(reader: &mut Reader<&[u8]>) -> Result<ShapeFill, String> {
    let mut depth = 1;
    let mut result = ShapeFill::None;
    let mut current_scheme: Option<String> = None;
    let mut current_mods = ColorModifiers::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                match e.local_name().as_ref() {
                    b"schemeClr" => {
                        current_scheme = get_attr(&e, b"val");
                        current_mods = ColorModifiers::default();
                    }
                    name if current_scheme.is_some() => {
                        capture_color_modifier(&mut current_mods, name, &e);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"srgbClr" => {
                        if let Some(val) = get_attr(&e, b"val")
                            && let Some(rgb) = parse_hex_color(&val)
                        {
                            result = ShapeFill::Solid(rgb);
                        }
                    }
                    b"schemeClr" => {
                        if let Some(val) = get_attr(&e, b"val") {
                            result = ShapeFill::Scheme(val, ColorModifiers::default());
                        }
                    }
                    name if current_scheme.is_some() => {
                        capture_color_modifier(&mut current_mods, name, &e);
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                let local = e.local_name();
                if local.as_ref() == b"schemeClr"
                    && let Some(name) = current_scheme.take()
                {
                    result = ShapeFill::Scheme(name, std::mem::take(&mut current_mods));
                }
                if local.as_ref() == b"solidFill" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in solidFill".to_string()),
            Err(e) => return Err(format!("XML error in solidFill: {e}")),
            _ => {}
        }
    }

    Ok(result)
}

/// Get prefixed attribute value (e.g., r:id -> prefix="r", `local_name="id`").
fn get_prefixed_attr(
    e: &quick_xml::events::BytesStart<'_>,
    prefix: &[u8],
    local_name: &[u8],
) -> Option<String> {
    e.attributes()
        .filter_map(std::result::Result::ok)
        .find(|a| {
            a.key.local_name().as_ref() == local_name
                && a.key.prefix().is_some_and(|p| p.as_ref() == prefix)
        })
        .map(|a| String::from_utf8_lossy(&a.value).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tx_body_text_with_references_is_read_whole() {
        let xml = r#"<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
             xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="4" name="Slide Number"/><p:cNvSpPr/>
        <p:nvPr><p:ph type="sldNum"/></p:nvPr>
      </p:nvSpPr>
      <p:spPr/>
      <p:txBody>
        <a:bodyPr/>
        <a:p><a:r><a:t> Q&amp;A &#8211; page </a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sldMaster>"#;

        let (master, _) = parse_master_xml(xml).expect("Failed to parse master");
        let footer = master.footer.expect("Expected a footer template");
        assert_eq!(footer.text_template, "Q&A \u{2013} page");
    }
}
