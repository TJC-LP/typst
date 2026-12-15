//! Background parsing for PPTX templates
//!
//! Parses `<p:bg>` elements from master and layout slides.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::types::{ColorModifiers, GradientColor, ParsedBackground};
use crate::util::{capture_color_modifier, get_attr, parse_hex_color};

#[derive(Default)]
struct GradientStopState {
    pos: Option<f64>,
    scheme: Option<String>,
    modifiers: ColorModifiers,
}

impl GradientStopState {
    fn set_pos_from_attr(&mut self, e: &quick_xml::events::BytesStart<'_>) {
        if let Some(pos_str) = get_attr(e, b"pos")
            && let Ok(pos) = pos_str.parse::<u32>()
        {
            self.pos = Some(f64::from(pos) / 100_000.0);
        }
    }

    fn finalize_scheme(&mut self) -> Option<(f64, GradientColor)> {
        if let (Some(pos), Some(scheme)) = (self.pos.take(), self.scheme.take()) {
            let stop = (
                pos,
                GradientColor::Scheme {
                    name: scheme,
                    modifiers: std::mem::take(&mut self.modifiers),
                },
            );
            Some(stop)
        } else {
            self.modifiers = ColorModifiers::default();
            None
        }
    }

    fn take_rgb_stop(&mut self, rgb: crate::types::Rgb) -> Option<(f64, GradientColor)> {
        self.pos.take().map(|pos| (pos, GradientColor::Rgb(rgb)))
    }
}

fn try_parse_blip_rel(e: &quick_xml::events::BytesStart<'_>) -> Option<ParsedBackground> {
    get_prefixed_attr(e, b"r", b"embed").map(|rel_id| ParsedBackground::Image { rel_id })
}

/// Parse `<p:bg>` element to extract background fill.
///
/// Supports:
/// - Solid color fills (`<a:solidFill><a:srgbClr val="..."/></a:solidFill>`)
/// - Scheme references (`<p:bgRef idx="1001"><a:schemeClr val="dk1"/></p:bgRef>`)
/// - Gradient fills (`<a:gradFill>...<a:lin ang="..."/></a:gradFill>`)
/// - Image backgrounds (`<a:blipFill><a:blip r:embed="..."/></a:blipFill>`)
///
/// # Errors
///
/// Returns an error when the background XML is malformed or ends unexpectedly.
pub fn parse_background(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<ParsedBackground>, String> {
    let mut depth = 1;
    let mut result: Option<ParsedBackground> = None;

    let mut in_bg_ref = false;
    let mut bg_ref_idx: Option<u32> = None;

    let mut in_grad_fill = false;
    let mut grad_stops: Vec<(f64, GradientColor)> = Vec::new();
    let mut grad_angle_deg: f64 = 90.0;

    let mut gs = GradientStopState::default();

    let mut in_blip_fill = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"bgRef" => {
                        in_bg_ref = true;
                        if let Some(idx_str) = get_attr(&e, b"idx") {
                            bg_ref_idx = idx_str.parse().ok();
                        }
                    }
                    b"gradFill" => {
                        in_grad_fill = true;
                    }
                    b"blipFill" => {
                        in_blip_fill = true;
                    }
                    b"gs" => {
                        gs.set_pos_from_attr(&e);
                    }
                    b"schemeClr" => {
                        if let Some(val) = get_attr(&e, b"val") {
                            gs.scheme = Some(val);
                        }
                    }
                    b"blip" if in_blip_fill => {
                        if let Some(bg) = try_parse_blip_rel(&e) {
                            result = Some(bg);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                handle_empty_event(
                    &e,
                    in_bg_ref,
                    bg_ref_idx,
                    in_grad_fill,
                    in_blip_fill,
                    &mut gs,
                    &mut grad_stops,
                    &mut grad_angle_deg,
                    &mut result,
                );
            }
            Ok(Event::End(e)) => {
                let local_name = e.local_name();
                match local_name.as_ref() {
                    b"bgRef" => {
                        in_bg_ref = false;
                    }
                    b"gradFill" => {
                        in_grad_fill = false;
                        if !grad_stops.is_empty() {
                            result = Some(ParsedBackground::Gradient {
                                angle_deg: grad_angle_deg,
                                stops: grad_stops.clone(),
                            });
                        }
                    }
                    b"blipFill" => {
                        in_blip_fill = false;
                    }
                    b"gs" => {
                        if let Some(stop) = gs.finalize_scheme() {
                            grad_stops.push(stop);
                        }
                    }
                    b"bg" => {
                        break;
                    }
                    _ => {}
                }
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => return Err("Unexpected EOF in bg".to_string()),
            Err(e) => return Err(format!("XML error in bg: {e}")),
            _ => {}
        }
    }

    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn handle_empty_event(
    e: &quick_xml::events::BytesStart<'_>,
    in_bg_ref: bool,
    bg_ref_idx: Option<u32>,
    in_grad_fill: bool,
    in_blip_fill: bool,
    gs: &mut GradientStopState,
    grad_stops: &mut Vec<(f64, GradientColor)>,
    grad_angle_deg: &mut f64,
    result: &mut Option<ParsedBackground>,
) {
    match e.local_name().as_ref() {
        b"srgbClr" => handle_empty_srgb(e, in_grad_fill, gs, grad_stops, result),
        b"schemeClr" => {
            handle_empty_scheme(e, in_bg_ref, bg_ref_idx, in_grad_fill, gs, result);
        }
        b"tint" | b"shade" | b"lumMod" | b"lumOff" => {
            capture_color_modifier(&mut gs.modifiers, e.local_name().as_ref(), e);
        }
        b"lin" => handle_empty_linear_gradient(e, grad_angle_deg),
        b"bgRef" => handle_empty_bg_ref(e, result),
        b"blip" if in_blip_fill => {
            if let Some(bg) = try_parse_blip_rel(e) {
                *result = Some(bg);
            }
        }
        _ => {}
    }
}

fn handle_empty_srgb(
    e: &quick_xml::events::BytesStart<'_>,
    in_grad_fill: bool,
    gs: &mut GradientStopState,
    grad_stops: &mut Vec<(f64, GradientColor)>,
    result: &mut Option<ParsedBackground>,
) {
    if let Some(val) = get_attr(e, b"val")
        && let Some(rgb) = parse_hex_color(&val)
    {
        if in_grad_fill {
            if let Some(stop) = gs.take_rgb_stop(rgb) {
                grad_stops.push(stop);
            }
        } else {
            *result = Some(ParsedBackground::Solid(rgb));
        }
    }
}

fn handle_empty_scheme(
    e: &quick_xml::events::BytesStart<'_>,
    in_bg_ref: bool,
    bg_ref_idx: Option<u32>,
    in_grad_fill: bool,
    gs: &mut GradientStopState,
    result: &mut Option<ParsedBackground>,
) {
    let Some(val) = get_attr(e, b"val") else {
        return;
    };
    if in_bg_ref {
        if let Some(idx) = bg_ref_idx {
            *result = Some(ParsedBackground::SchemeRef { idx, scheme_color: val });
        }
    } else if in_grad_fill {
        gs.scheme = Some(val);
    }
}

#[allow(clippy::cast_precision_loss)] // OOXML gradient angles fit within practical f64 precision.
fn handle_empty_linear_gradient(
    e: &quick_xml::events::BytesStart<'_>,
    grad_angle_deg: &mut f64,
) {
    if let Some(ang_str) = get_attr(e, b"ang")
        && let Ok(ang) = ang_str.parse::<i64>()
    {
        *grad_angle_deg = ang as f64 / 60000.0;
    }
}

fn handle_empty_bg_ref(
    e: &quick_xml::events::BytesStart<'_>,
    result: &mut Option<ParsedBackground>,
) {
    if let Some(idx_str) = get_attr(e, b"idx")
        && let Ok(idx) = idx_str.parse::<u32>()
    {
        *result =
            Some(ParsedBackground::SchemeRef { idx, scheme_color: "phClr".to_string() });
    }
}

/// Get prefixed attribute value (e.g., r:embed -> prefix="r", `local_name="embed`").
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
