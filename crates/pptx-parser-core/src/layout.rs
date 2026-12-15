//! Layout XML parsing for PPTX templates
//!
//! Parses `ppt/slideLayouts/slideLayout*.xml` to extract layout type, placeholders,
//! and layout-specific fixed shapes (background rectangles, lines, images).

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::background::parse_background;
use crate::types::{
    ColorModifiers, FontSchemeRef, Frame, GradientColor, LineStroke, MasterShapeType,
    ParsedBackground, ParsedLayout, ParsedMasterShape, ParsedPlaceholder,
    PlaceholderColor, PlaceholderListStyle, PlaceholderParaStyle, PlaceholderRunStyle,
    ShapeFill,
};
use crate::util::{
    EMU_PER_POINT, bullet_char, capture_color_modifier, emu_to_pt, get_attr,
    parse_hex_color,
};

/// Default line width in EMU (1pt)
const DEFAULT_LINE_WIDTH_EMU: i64 = EMU_PER_POINT;

/// Parse layout XML content into a `ParsedLayout`.
///
/// Extracts:
/// - Layout type from `<p:sldLayout type="...">`
/// - Layout name from `<p:cSld name="...">`
/// - Placeholders from `<p:sp>` shapes with `<p:ph>` markers
/// - Fixed shapes (non-placeholder shapes, connectors, pictures)
/// - Footer visibility from `<p:hf>` element
///
/// # Errors
///
/// Returns an error when the layout XML is malformed or required child
/// structures cannot be parsed.
pub fn parse_layout_xml(xml: &str) -> Result<ParsedLayout, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut layout_type = String::new();
    let mut layout_name = String::new();
    let mut placeholders = Vec::new();
    let mut fixed_shapes = Vec::new();
    let mut background: Option<ParsedBackground> = None;
    let mut in_sp_tree = false;
    let mut show_footer: Option<bool> = None; // None = not explicitly set
    let mut has_slidenum_field = false; // Track if layout has a slidenum field

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"sldLayout" => {
                        layout_type = get_attr(&e, b"type").unwrap_or_default();
                    }
                    b"cSld" => {
                        layout_name = get_attr(&e, b"name").unwrap_or_default();
                    }
                    b"bg" => {
                        background = parse_background(&mut reader)?;
                    }
                    b"spTree" => {
                        in_sp_tree = true;
                    }
                    b"sp" if in_sp_tree => {
                        let (placeholder, shape, has_fld) =
                            parse_layout_shape(&mut reader)?;
                        if let Some(ph) = placeholder {
                            placeholders.push(ph);
                        }
                        if let Some(s) = shape {
                            fixed_shapes.push(s);
                        }
                        if has_fld {
                            has_slidenum_field = true;
                        }
                    }
                    b"cxnSp" if in_sp_tree => {
                        if let Some(shape) = parse_layout_connector(&mut reader)? {
                            fixed_shapes.push(shape);
                        }
                    }
                    b"pic" if in_sp_tree => {
                        if let Some(shape) = parse_layout_picture(&mut reader)? {
                            fixed_shapes.push(shape);
                        }
                    }
                    b"hf" => {
                        show_footer = Some(parse_hf_visibility(&e));
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"sldLayout" => {
                        layout_type = get_attr(&e, b"type").unwrap_or_default();
                    }
                    b"hf" => {
                        show_footer = Some(parse_hf_visibility(&e));
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let local_name = e.local_name();
                if local_name.as_ref() == b"spTree" {
                    in_sp_tree = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error in layout: {e}")),
            _ => {}
        }
    }

    // If show_footer wasn't explicitly set via <p:hf>, determine from layout content.
    // A layout shows footer if it explicitly defines a slidenum field (<a:fld type="slidenum">).
    // This is the most explicit indicator from the PPTX itself - layouts that want footer
    // define their own slide number shape, while layouts without footer (like title slides) don't.
    let show_footer = show_footer.unwrap_or(has_slidenum_field);

    Ok(ParsedLayout {
        name: layout_name,
        layout_type,
        placeholders,
        fixed_shapes,
        background,
        media_rels: std::collections::HashMap::new(),
        show_footer,
        part: String::new(),
    })
}

/// Parse `<p:hf>` element to determine footer visibility.
///
/// Only checks the `sldNum` attribute, not `ftr`. In many templates,
/// the footer text (e.g., "Page X | Terms") is in the sldNum placeholder,
/// not the separate ftr placeholder. Checking ftr="0" would incorrectly hide
/// the slide number content when only the ftr placeholder is disabled.
fn parse_hf_visibility(e: &BytesStart<'_>) -> bool {
    if let Some(sld_num) = get_attr(e, b"sldNum")
        && (sld_num == "0" || sld_num.to_lowercase() == "false")
    {
        return false;
    }
    true
}

struct BodyPrInsets {
    left_pt: f64,
    top_pt: f64,
    right_pt: f64,
    bottom_pt: f64,
    vertical_anchor: Option<String>,
}

impl Default for BodyPrInsets {
    fn default() -> Self {
        Self {
            left_pt: emu_to_pt(91440),
            top_pt: emu_to_pt(45720),
            right_pt: emu_to_pt(91440),
            bottom_pt: emu_to_pt(45720),
            vertical_anchor: None,
        }
    }
}

fn parse_body_pr_attrs(e: &BytesStart<'_>, insets: &mut BodyPrInsets) {
    if let Some(l_ins) = get_attr(e, b"lIns")
        && let Ok(emu) = l_ins.parse::<i64>()
    {
        insets.left_pt = emu_to_pt(emu);
    }
    if let Some(t_ins) = get_attr(e, b"tIns")
        && let Ok(emu) = t_ins.parse::<i64>()
    {
        insets.top_pt = emu_to_pt(emu);
    }
    if let Some(r_ins) = get_attr(e, b"rIns")
        && let Ok(emu) = r_ins.parse::<i64>()
    {
        insets.right_pt = emu_to_pt(emu);
    }
    if let Some(b_ins) = get_attr(e, b"bIns")
        && let Ok(emu) = b_ins.parse::<i64>()
    {
        insets.bottom_pt = emu_to_pt(emu);
    }
    if let Some(anchor) = get_attr(e, b"anchor") {
        insets.vertical_anchor = Some(anchor);
    }
}

fn parse_ph_attrs(e: &BytesStart<'_>) -> (Option<String>, u32) {
    let ph_type = get_attr(e, b"type");
    let ph_idx = get_attr(e, b"idx").and_then(|s| s.parse().ok()).unwrap_or(0);
    (ph_type, ph_idx)
}

fn is_slidenum_field(e: &BytesStart<'_>) -> bool {
    get_attr(e, b"type").as_deref() == Some("slidenum")
}

/// Parse `<p:sp>` element to extract either a placeholder OR a fixed shape.
/// Returns (placeholder, shape, `has_slidenum_field`).
#[allow(clippy::too_many_lines)] // Layout placeholder parsing is a single XML state machine.
fn parse_layout_shape(
    reader: &mut Reader<&[u8]>,
) -> Result<(Option<ParsedPlaceholder>, Option<ParsedMasterShape>, bool), String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
    let mut is_placeholder = false;
    let mut ph_type: Option<String> = None;
    let mut ph_idx: u32 = 0;
    let mut frame: Option<Frame> = None;
    let mut list_style: Option<PlaceholderListStyle> = None;
    let mut preset = String::new();
    let mut fill: Option<ShapeFill> = None;
    let mut color: Option<PlaceholderColor> = None;
    let mut has_slidenum_field = false;
    let mut insets = BodyPrInsets::default();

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
                        frame = Some(parse_xfrm_nested(reader)?);
                        depth -= 1;
                    }
                    b"lstStyle" => {
                        list_style = Some(parse_lst_style(reader)?);
                        depth -= 1;
                    }
                    b"solidFill" => {
                        fill = Some(parse_shape_fill(reader)?);
                        depth -= 1;
                    }
                    b"gradFill" => {
                        fill = Some(parse_grad_fill(reader)?);
                        depth -= 1;
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    b"defRPr" => {
                        let (run_style, extracted_color) =
                            parse_def_r_pr_with_color(reader, &e)?;
                        if extracted_color.is_some() {
                            color = extracted_color;
                        }
                        let _ = run_style;
                        depth -= 1;
                    }
                    b"fld" if is_slidenum_field(&e) => {
                        has_slidenum_field = true;
                    }
                    b"bodyPr" => {
                        parse_body_pr_attrs(&e, &mut insets);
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
                    b"ph" => {
                        is_placeholder = true;
                        (ph_type, ph_idx) = parse_ph_attrs(&e);
                    }
                    b"prstGeom" => {
                        preset = get_attr(&e, b"prst").unwrap_or_default();
                    }
                    b"noFill" if fill.is_none() => {
                        fill = Some(ShapeFill::None);
                    }
                    b"lstStyle" => {
                        list_style = Some(PlaceholderListStyle::default());
                    }
                    b"schemeClr" => {
                        if let Some(val) = get_attr(&e, b"val") {
                            color = Some(PlaceholderColor::Scheme(
                                val,
                                ColorModifiers::default(),
                            ));
                        }
                    }
                    b"srgbClr" => {
                        if let Some(val) = get_attr(&e, b"val")
                            && let Some(rgb) = parse_hex_color(&val)
                        {
                            color = Some(PlaceholderColor::Rgb(rgb));
                        }
                    }
                    b"fld" if is_slidenum_field(&e) => {
                        has_slidenum_field = true;
                    }
                    b"bodyPr" => {
                        parse_body_pr_attrs(&e, &mut insets);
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

    if is_placeholder {
        Ok((
            Some(ParsedPlaceholder {
                ph_type,
                idx: ph_idx,
                frame,
                list_style,
                color,
                inset_left_pt: insets.left_pt,
                inset_top_pt: insets.top_pt,
                inset_right_pt: insets.right_pt,
                inset_bottom_pt: insets.bottom_pt,
                vertical_anchor: insets.vertical_anchor,
            }),
            None,
            has_slidenum_field,
        ))
    } else if let Some(id) = id {
        Ok((
            None,
            Some(ParsedMasterShape {
                id,
                name,
                shape_type: MasterShapeType::Shape { preset, fill },
                frame,
            }),
            has_slidenum_field,
        ))
    } else {
        Ok((None, None, has_slidenum_field))
    }
}

/// Parse `<p:cxnSp>` element to extract a connector/line shape.
fn parse_layout_connector(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<ParsedMasterShape>, String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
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
                        frame = Some(parse_xfrm_nested(reader)?);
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

    if let (Some(id), Some(frame)) = (id, frame) {
        Ok(Some(ParsedMasterShape {
            id,
            name,
            shape_type: MasterShapeType::Line { preset, stroke },
            frame,
        }))
    } else {
        Ok(None)
    }
}

/// Parse `<p:pic>` element to extract a picture shape.
fn parse_layout_picture(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<ParsedMasterShape>, String> {
    let mut depth = 1;
    let mut id: Option<u32> = None;
    let mut name = String::new();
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
                        frame = Some(parse_xfrm_nested(reader)?);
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

    if let (Some(id), Some(rel_id), Some(frame)) = (id, rel_id, frame) {
        Ok(Some(ParsedMasterShape {
            id,
            name,
            shape_type: MasterShapeType::Picture { rel_id },
            frame,
        }))
    } else {
        Ok(None)
    }
}

/// Parse `<a:ln>` element to extract line stroke (width and color).
pub(crate) fn parse_line_stroke(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<Option<LineStroke>, String> {
    let mut depth = 1;

    let width_emu: i64 = get_attr(start, b"w")
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_LINE_WIDTH_EMU);
    let width_pt = emu_to_pt(width_emu);

    let mut color = ShapeFill::None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                if e.local_name().as_ref() == b"solidFill" {
                    color = parse_shape_fill(reader)?;
                    depth -= 1;
                }
            }
            Ok(Event::Empty(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"schemeClr" => {
                        if let Some(val) = get_attr(&e, b"val") {
                            color = ShapeFill::Scheme(val, ColorModifiers::default());
                        }
                    }
                    b"srgbClr" => {
                        if let Some(val) = get_attr(&e, b"val")
                            && let Some(rgb) = parse_hex_color(&val)
                        {
                            color = ShapeFill::Solid(rgb);
                        }
                    }
                    b"noFill" => {
                        color = ShapeFill::None;
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if e.local_name().as_ref() == b"ln" || depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in ln".to_string()),
            Err(e) => return Err(format!("XML error in ln: {e}")),
            _ => {}
        }
    }

    Ok(Some(LineStroke { width_pt, color }))
}

/// Parse `<a:solidFill>` element to extract shape fill color.
fn parse_shape_fill(reader: &mut Reader<&[u8]>) -> Result<ShapeFill, String> {
    let mut depth = 1;
    let mut fill = ShapeFill::None;
    let mut current_scheme: Option<String> = None;
    let mut current_mods = ColorModifiers::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"schemeClr" => {
                        // schemeClr with children (e.g., <a:lumMod>, <a:lumOff>)
                        current_scheme = get_attr(&e, b"val");
                        current_mods = ColorModifiers::default();
                    }
                    b"srgbClr" => {
                        if let Some(val) = get_attr(&e, b"val")
                            && let Some(rgb) = parse_hex_color(&val)
                        {
                            fill = ShapeFill::Solid(rgb);
                        }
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
                    b"schemeClr" => {
                        // Self-closing schemeClr (no children)
                        if let Some(val) = get_attr(&e, b"val") {
                            fill = ShapeFill::Scheme(val, ColorModifiers::default());
                        }
                    }
                    b"srgbClr" => {
                        if let Some(val) = get_attr(&e, b"val")
                            && let Some(rgb) = parse_hex_color(&val)
                        {
                            fill = ShapeFill::Solid(rgb);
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
                // When schemeClr closes, commit the scheme and collected modifiers.
                if local.as_ref() == b"schemeClr"
                    && let Some(name) = current_scheme.take()
                {
                    fill = ShapeFill::Scheme(name, std::mem::take(&mut current_mods));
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

    Ok(fill)
}

/// Parse `<a:gradFill>` element to extract gradient fill.
///
/// Handles:
/// - Gradient stops with RGB or scheme colors
/// - Linear gradient angle from `<a:lin ang="...">`
#[derive(Default)]
struct GradientStopState {
    pos: Option<f64>,
    scheme: Option<String>,
    modifiers: ColorModifiers,
}

impl GradientStopState {
    fn set_pos(&mut self, e: &BytesStart<'_>) {
        if let Some(pos_str) = get_attr(e, b"pos")
            && let Ok(pos) = pos_str.parse::<u32>()
        {
            self.pos = Some(f64::from(pos) / 100_000.0);
        }
    }

    fn set_scheme(&mut self, e: &BytesStart<'_>) {
        if let Some(val) = get_attr(e, b"val") {
            self.scheme = Some(val);
        }
    }

    fn take_rgb_stop(&mut self, rgb: crate::types::Rgb) -> Option<(f64, GradientColor)> {
        self.pos.take().map(|pos| (pos, GradientColor::Rgb(rgb)))
    }

    fn finalize_scheme_stop(&mut self) -> Option<(f64, GradientColor)> {
        if let (Some(pos), Some(name)) = (self.pos.take(), self.scheme.take()) {
            Some((
                pos,
                GradientColor::Scheme {
                    name,
                    modifiers: std::mem::take(&mut self.modifiers),
                },
            ))
        } else {
            self.modifiers = ColorModifiers::default();
            None
        }
    }
}

fn handle_grad_fill_start(state: &mut GradientStopState, e: &BytesStart<'_>) {
    match e.local_name().as_ref() {
        b"gs" => state.set_pos(e),
        b"schemeClr" => state.set_scheme(e),
        _ => {}
    }
}

#[allow(clippy::cast_precision_loss)] // OOXML gradient angles fit within practical f64 precision.
fn handle_grad_fill_empty(
    state: &mut GradientStopState,
    e: &BytesStart<'_>,
    stops: &mut Vec<(f64, GradientColor)>,
    angle_deg: &mut f64,
) {
    match e.local_name().as_ref() {
        b"srgbClr" => {
            if let Some(val) = get_attr(e, b"val")
                && let Some(rgb) = parse_hex_color(&val)
                && let Some(stop) = state.take_rgb_stop(rgb)
            {
                stops.push(stop);
            }
        }
        b"schemeClr" => state.set_scheme(e),
        b"tint" | b"shade" | b"lumMod" | b"lumOff" => {
            capture_color_modifier(&mut state.modifiers, e.local_name().as_ref(), e);
        }
        b"lin" => {
            if let Some(ang_str) = get_attr(e, b"ang")
                && let Ok(ang) = ang_str.parse::<i64>()
            {
                *angle_deg = ang as f64 / 60000.0;
            }
        }
        _ => {}
    }
}

fn handle_grad_fill_end(
    state: &mut GradientStopState,
    e: &quick_xml::events::BytesEnd<'_>,
    depth: usize,
    stops: &mut Vec<(f64, GradientColor)>,
) -> bool {
    match e.local_name().as_ref() {
        b"gs" => {
            if let Some(stop) = state.finalize_scheme_stop() {
                stops.push(stop);
            }
            false
        }
        b"gradFill" => true,
        _ => depth == 0,
    }
}

fn parse_grad_fill(reader: &mut Reader<&[u8]>) -> Result<ShapeFill, String> {
    let mut depth: usize = 1;
    let mut stops: Vec<(f64, GradientColor)> = Vec::new();
    let mut angle_deg: f64 = 90.0; // default: down
    let mut current_stop = GradientStopState::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                handle_grad_fill_start(&mut current_stop, &e);
            }
            Ok(Event::Empty(e)) => {
                handle_grad_fill_empty(&mut current_stop, &e, &mut stops, &mut angle_deg);
            }
            Ok(Event::End(e)) => {
                depth -= 1;
                if handle_grad_fill_end(&mut current_stop, &e, depth, &mut stops) {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in gradFill".to_string()),
            Err(e) => return Err(format!("XML error in gradFill: {e}")),
            _ => {}
        }
    }

    // Return gradient if we have stops, otherwise None
    if stops.is_empty() {
        Ok(ShapeFill::None)
    } else {
        Ok(ShapeFill::Gradient { angle_deg, stops })
    }
}

/// Parse `<a:xfrm>` element (nested version that consumes end tag).
fn parse_xfrm_nested(reader: &mut Reader<&[u8]>) -> Result<Frame, String> {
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

/// Get prefixed attribute value (e.g., r:embed -> prefix="r", `local_name="embed`").
fn get_prefixed_attr(
    e: &BytesStart<'_>,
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

// =============================================================================
// lstStyle Parsing
// =============================================================================

/// Parse `<a:lstStyle>` element containing level-based text styles.
///
/// # Errors
///
/// Returns an error when the list-style XML is malformed or ends unexpectedly.
pub fn parse_lst_style(
    reader: &mut Reader<&[u8]>,
) -> Result<PlaceholderListStyle, String> {
    parse_list_style_content(reader, b"lstStyle")
}

/// Parse list style content (works for lstStyle, titleStyle, bodyStyle, otherStyle).
///
/// # Errors
///
/// Returns an error when the list-style XML is malformed or the closing tag is
/// not found.
pub fn parse_list_style_content(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<PlaceholderListStyle, String> {
    let mut style = PlaceholderListStyle::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if let Some(level) = parse_level_name(e.local_name().as_ref()) {
                    let para_style = parse_lvl_p_pr(reader, &e)?;
                    while style.levels.len() < level {
                        style.levels.push(PlaceholderParaStyle::default());
                    }
                    if level > 0 && level <= style.levels.len() {
                        style.levels[level - 1] = para_style;
                    } else if level > 0 {
                        style.levels.push(para_style);
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if let Some(level) = parse_level_name(e.local_name().as_ref()) {
                    let para_style = parse_lvl_p_pr_attrs(&e);
                    while style.levels.len() < level {
                        style.levels.push(PlaceholderParaStyle::default());
                    }
                    if level > 0 && level <= style.levels.len() {
                        style.levels[level - 1] = para_style;
                    } else if level > 0 {
                        style.levels.push(para_style);
                    }
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == end_tag => break,
            Ok(Event::Eof) => return Err("Unexpected EOF in list style".to_string()),
            Err(e) => return Err(format!("XML error in list style: {e}")),
            _ => {}
        }
    }

    Ok(style)
}

/// Parse level number from element name (lvl1pPr -> 1, lvl2pPr -> 2, etc.)
fn parse_level_name(name: &[u8]) -> Option<usize> {
    if name.len() == 7 && name.starts_with(b"lvl") && name.ends_with(b"pPr") {
        let digit = name[3] as char;
        digit.to_digit(10).map(|d| d as usize)
    } else {
        None
    }
}

/// Parse `<a:lvlNpPr>` element with children.
fn parse_lvl_p_pr(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<PlaceholderParaStyle, String> {
    let mut style = parse_lvl_p_pr_attrs(start);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                match e.local_name().as_ref() {
                    b"defRPr" => {
                        style.def_run = parse_def_r_pr(reader, &e)?;
                    }
                    b"buChar" => {
                        // Extract char attribute and skip to end of element
                        if let Some(ch) = bullet_char(&e) {
                            style.bullet_char = Some(ch);
                        }
                        skip_to_end(reader, b"buChar")?;
                    }
                    b"buFont" => {
                        // Extract typeface attribute and skip to end of element
                        if let Some(typeface) = get_attr(&e, b"typeface") {
                            style.bullet_font = Some(typeface);
                        }
                        skip_to_end(reader, b"buFont")?;
                    }
                    b"buAutoNum" => {
                        if let Some(num_type) = get_attr(&e, b"type") {
                            style.bullet_auto_num = Some(num_type);
                        }
                        skip_to_end(reader, b"buAutoNum")?;
                    }
                    b"buNone" => {
                        style.bullet_none = true;
                        skip_to_end(reader, b"buNone")?;
                    }
                    b"spcBef" => {
                        // Parse space before: <a:spcBef><a:spcPts val="600"/></a:spcBef>
                        // val is in hundredths of a point (600 = 6pt)
                        if let Some(pts) = parse_spc_element(reader, b"spcBef")? {
                            style.space_before_pt = Some(pts);
                        }
                    }
                    b"spcAft" => {
                        // Parse space after: <a:spcAft><a:spcPts val="600"/></a:spcAft>
                        if let Some(pts) = parse_spc_element(reader, b"spcAft")? {
                            style.space_after_pt = Some(pts);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"defRPr" => {
                    style.def_run = parse_def_r_pr_attrs(&e);
                }
                b"buChar" => {
                    if let Some(ch) = bullet_char(&e) {
                        style.bullet_char = Some(ch);
                    }
                }
                b"buFont" => {
                    if let Some(typeface) = get_attr(&e, b"typeface") {
                        style.bullet_font = Some(typeface);
                    }
                }
                b"buAutoNum" => {
                    if let Some(num_type) = get_attr(&e, b"type") {
                        style.bullet_auto_num = Some(num_type);
                    }
                }
                b"buNone" => {
                    style.bullet_none = true;
                }
                _ => {}
            },
            Ok(Event::End(e)) if parse_level_name(e.local_name().as_ref()).is_some() => {
                break;
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in lvlNpPr".to_string()),
            Err(e) => return Err(format!("XML error in lvlNpPr: {e}")),
            _ => {}
        }
    }

    Ok(style)
}

/// Parse attributes from `<a:lvlNpPr>` element.
fn parse_lvl_p_pr_attrs(e: &BytesStart<'_>) -> PlaceholderParaStyle {
    PlaceholderParaStyle {
        align: get_attr(e, b"algn"),
        def_run: PlaceholderRunStyle::default(),
        bullet_char: None,
        bullet_font: None,
        bullet_auto_num: None,
        bullet_none: false,
        space_before_pt: None,
        space_after_pt: None,
        mar_l_emu: get_attr(e, b"marL").and_then(|s| s.parse().ok()),
        indent_emu: get_attr(e, b"indent").and_then(|s| s.parse().ok()),
    }
}

/// Skip to the end of an element (consume all events until matching End tag).
fn skip_to_end(reader: &mut Reader<&[u8]>, end_tag: &[u8]) -> Result<(), String> {
    let mut depth = 1;
    loop {
        match reader.read_event() {
            Ok(Event::Start(_)) => depth += 1,
            Ok(Event::End(e)) => {
                depth -= 1;
                if depth == 0 && e.local_name().as_ref() == end_tag {
                    break;
                }
            }
            Ok(Event::Eof) => {
                return Err(format!(
                    "Unexpected EOF while skipping to end of {}",
                    String::from_utf8_lossy(end_tag)
                ));
            }
            Err(e) => return Err(format!("XML error while skipping: {e}")),
            _ => {}
        }
    }
    Ok(())
}

/// Parse spacing element (`<a:spcBef>` or `<a:spcAft>`).
///
/// Returns spacing in points. The child element can be:
/// - `<a:spcPts val="600"/>` - value is in hundredths of a point (600 = 6pt)
/// - `<a:spcPct val="100000"/>` - percentage (not currently supported, returns None)
#[allow(clippy::cast_precision_loss)] // Paragraph spacing values are small OOXML units.
fn parse_spc_element(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<Option<f64>, String> {
    let mut result: Option<f64> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"spcPts" => {
                // Value is in hundredths of a point
                if let Some(val) = get_attr(&e, b"val")
                    && let Ok(hundredths) = val.parse::<i64>()
                {
                    result = Some(hundredths as f64 / 100.0);
                }
            }
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"spcPts" {
                    if let Some(val) = get_attr(&e, b"val")
                        && let Ok(hundredths) = val.parse::<i64>()
                    {
                        result = Some(hundredths as f64 / 100.0);
                    }
                    skip_to_end(reader, b"spcPts")?;
                }
                if e.local_name().as_ref() == b"spcPct" {
                    skip_to_end(reader, b"spcPct")?;
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == end_tag => break,
            Ok(Event::Eof) => {
                return Err(format!(
                    "Unexpected EOF while parsing {}",
                    String::from_utf8_lossy(end_tag)
                ));
            }
            Err(e) => return Err(format!("XML error while parsing spacing: {e}")),
            _ => {}
        }
    }

    Ok(result)
}

/// Parse `<a:defRPr>` element with children (color, font, etc.).
fn parse_def_r_pr(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<PlaceholderRunStyle, String> {
    let mut style = parse_def_r_pr_attrs(start);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"solidFill"
                    && let Some(color) = parse_solid_fill(reader)?
                {
                    style.color = Some(color);
                }
            }
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"latin" => {
                    if let Some(typeface) = get_attr(&e, b"typeface") {
                        if let Some(scheme_ref) = parse_font_scheme_ref(&typeface) {
                            style.font_scheme = Some(scheme_ref);
                        } else {
                            style.font = Some(typeface);
                        }
                    }
                }
                b"schemeClr" => {
                    if let Some(val) = get_attr(&e, b"val") {
                        style.color = Some(PlaceholderColor::Scheme(
                            val,
                            ColorModifiers::default(),
                        ));
                    }
                }
                b"srgbClr" => {
                    if let Some(val) = get_attr(&e, b"val")
                        && let Some(rgb) = parse_hex_color(&val)
                    {
                        style.color = Some(PlaceholderColor::Rgb(rgb));
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == b"defRPr" => break,
            Ok(Event::Eof) => return Err("Unexpected EOF in defRPr".to_string()),
            Err(e) => return Err(format!("XML error in defRPr: {e}")),
            _ => {}
        }
    }

    Ok(style)
}

/// Parse `<a:defRPr>` element with children, returning both style and extracted color.
fn parse_def_r_pr_with_color(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<(PlaceholderRunStyle, Option<PlaceholderColor>), String> {
    let mut style = parse_def_r_pr_attrs(start);
    let mut extracted_color: Option<PlaceholderColor> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"solidFill"
                    && let Some(color) = parse_solid_fill(reader)?
                {
                    style.color = Some(color.clone());
                    extracted_color = Some(color);
                }
            }
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"latin" => {
                    if let Some(typeface) = get_attr(&e, b"typeface") {
                        if let Some(scheme_ref) = parse_font_scheme_ref(&typeface) {
                            style.font_scheme = Some(scheme_ref);
                        } else {
                            style.font = Some(typeface);
                        }
                    }
                }
                b"schemeClr" => {
                    if let Some(val) = get_attr(&e, b"val") {
                        let color =
                            PlaceholderColor::Scheme(val, ColorModifiers::default());
                        style.color = Some(color.clone());
                        extracted_color = Some(color);
                    }
                }
                b"srgbClr" => {
                    if let Some(val) = get_attr(&e, b"val")
                        && let Some(rgb) = parse_hex_color(&val)
                    {
                        let color = PlaceholderColor::Rgb(rgb);
                        style.color = Some(color.clone());
                        extracted_color = Some(color);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == b"defRPr" => break,
            Ok(Event::Eof) => return Err("Unexpected EOF in defRPr".to_string()),
            Err(e) => return Err(format!("XML error in defRPr: {e}")),
            _ => {}
        }
    }

    Ok((style, extracted_color))
}

/// Parse attributes from `<a:defRPr>` element.
fn parse_def_r_pr_attrs(e: &BytesStart<'_>) -> PlaceholderRunStyle {
    let mut style = PlaceholderRunStyle::default();

    if let Some(sz) = get_attr(e, b"sz") {
        style.size_hundredths = sz.parse().ok();
    }
    if let Some(b) = get_attr(e, b"b") {
        style.bold = Some(b == "1" || b.to_lowercase() == "true");
    }
    if let Some(i) = get_attr(e, b"i") {
        style.italic = Some(i == "1" || i.to_lowercase() == "true");
    }
    // Letter spacing (hundredths of a point)
    if let Some(spc) = get_attr(e, b"spc") {
        style.spc = spc.parse().ok();
    }
    // Kerning threshold (hundredths of a point)
    if let Some(kern) = get_attr(e, b"kern") {
        style.kern = kern.parse().ok();
    }
    // Capitalization: "all", "small", "none"
    if let Some(cap) = get_attr(e, b"cap") {
        style.cap = Some(cap);
    }

    style
}

/// Parse `<a:solidFill>` element to extract color.
fn parse_solid_fill(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<PlaceholderColor>, String> {
    let mut color = None;
    let mut current_scheme: Option<String> = None;
    let mut current_mods = ColorModifiers::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"schemeClr" => {
                    current_scheme = get_attr(&e, b"val");
                    current_mods = ColorModifiers::default();
                }
                b"srgbClr" => {
                    if let Some(val) = get_attr(&e, b"val")
                        && let Some(rgb) = parse_hex_color(&val)
                    {
                        color = Some(PlaceholderColor::Rgb(rgb));
                    }
                }
                name if current_scheme.is_some() => {
                    capture_color_modifier(&mut current_mods, name, &e);
                }
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"schemeClr" => {
                    if let Some(val) = get_attr(&e, b"val") {
                        color = Some(PlaceholderColor::Scheme(
                            val,
                            ColorModifiers::default(),
                        ));
                    }
                }
                b"srgbClr" => {
                    if let Some(val) = get_attr(&e, b"val")
                        && let Some(rgb) = parse_hex_color(&val)
                    {
                        color = Some(PlaceholderColor::Rgb(rgb));
                    }
                }
                name if current_scheme.is_some() => {
                    capture_color_modifier(&mut current_mods, name, &e);
                }
                _ => {}
            },
            Ok(Event::End(e)) => {
                let local = e.local_name();
                if local.as_ref() == b"schemeClr"
                    && let Some(name) = current_scheme.take()
                {
                    color = Some(PlaceholderColor::Scheme(
                        name,
                        std::mem::take(&mut current_mods),
                    ));
                }
                if local.as_ref() == b"solidFill" {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in solidFill".to_string()),
            Err(e) => return Err(format!("XML error in solidFill: {e}")),
            _ => {}
        }
    }

    Ok(color)
}

/// Parse font scheme reference from typeface attribute.
fn parse_font_scheme_ref(typeface: &str) -> Option<FontSchemeRef> {
    if typeface.starts_with("+mj-") {
        Some(FontSchemeRef::Major)
    } else if typeface.starts_with("+mn-") {
        Some(FontSchemeRef::Minor)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_layout_basic() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
             type="titleAndTx" preserve="1">
  <p:cSld name="Title and Content">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="2" name="Title 1"/>
          <p:cNvSpPr/>
          <p:nvPr><p:ph type="title"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr>
          <a:xfrm>
            <a:off x="457200" y="274638"/>
            <a:ext cx="8229600" cy="1143000"/>
          </a:xfrm>
        </p:spPr>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#;

        let layout = parse_layout_xml(xml).unwrap();
        assert_eq!(layout.name, "Title and Content");
        assert_eq!(layout.layout_type, "titleAndTx");
        assert_eq!(layout.placeholders.len(), 1);
        assert_eq!(layout.placeholders[0].ph_type, Some("title".to_string()));
    }

    #[test]
    fn test_emu_conversion() {
        let frame = Frame {
            x_pt: emu_to_pt(457_200),
            y_pt: emu_to_pt(274_638),
            w_pt: emu_to_pt(8_229_600),
            h_pt: emu_to_pt(1_143_000),
        };
        assert!((frame.x_pt - 36.0).abs() < 0.1);
        assert!((frame.w_pt - 648.0).abs() < 0.1);
        assert!((frame.h_pt - 90.0).abs() < 0.1);
    }

    #[test]
    fn test_parse_vertical_anchor() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
             type="obj" preserve="1">
  <p:cSld name="Test Layout">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="2" name="Body 1"/>
          <p:cNvSpPr/>
          <p:nvPr><p:ph type="body" idx="1"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr>
          <a:xfrm>
            <a:off x="457200" y="274638"/>
            <a:ext cx="8229600" cy="1143000"/>
          </a:xfrm>
        </p:spPr>
        <p:txBody>
          <a:bodyPr anchor="ctr"/>
          <a:lstStyle/>
          <a:p><a:endParaRPr/></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#;

        let layout = parse_layout_xml(xml).unwrap();
        assert_eq!(layout.placeholders.len(), 1);
        assert_eq!(layout.placeholders[0].ph_type, Some("body".to_string()));
        assert_eq!(
            layout.placeholders[0].vertical_anchor,
            Some("ctr".to_string()),
            "Should parse vertical anchor 'ctr' from bodyPr"
        );
    }

    #[test]
    fn test_parse_vertical_anchor_empty_bodypr() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
             type="obj" preserve="1">
  <p:cSld name="Test Layout">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="2" name="Title 1"/>
          <p:cNvSpPr/>
          <p:nvPr><p:ph type="title"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr>
          <a:xfrm>
            <a:off x="457200" y="274638"/>
            <a:ext cx="8229600" cy="1143000"/>
          </a:xfrm>
        </p:spPr>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          <a:p><a:endParaRPr/></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sldLayout>"#;

        let layout = parse_layout_xml(xml).unwrap();
        assert_eq!(layout.placeholders.len(), 1);
        assert_eq!(
            layout.placeholders[0].vertical_anchor, None,
            "Should be None when bodyPr has no anchor attribute"
        );
    }
}
