//! CBOR serialization for parsed PPTX templates
//!
//! This module converts `ParsedTemplate` to CBOR bytes for use by the WASM plugin.

use ciborium::Value;
use ciborium::value::Integer;
use std::collections::HashMap;

use crate::{
    FontSchemeRef, FooterTemplate, GradientColor, MasterShapeType, MasterTextStyles,
    ParsedBackground, ParsedLayout, ParsedMaster, ParsedMasterShape, ParsedPlaceholder,
    ParsedTemplate, ParsedTheme, PlaceholderParaStyle, Rgb, ShapeFill,
};

use super::types::{
    ResolutionContext, ResolvedParaStyle, ResolvedPlaceholderStyle, base64_encode,
    placeholder_keys, sanitize_media_filename,
};
use crate::template::dedupe_layout_names;

// =============================================================================
// Public API
// =============================================================================

/// Convert a `ParsedTemplate` to CBOR bytes.
///
/// # Errors
///
/// Returns an error when CBOR serialization fails.
pub fn to_cbor_bytes(template: &ParsedTemplate) -> Result<Vec<u8>, String> {
    let cbor_value = template_to_cbor(template);

    let mut output = Vec::new();
    ciborium::into_writer(&cbor_value, &mut output)
        .map_err(|e| format!("CBOR encoding error: {e}"))?;

    Ok(output)
}

// =============================================================================
// CBOR Conversion
// =============================================================================

fn template_to_cbor(template: &ParsedTemplate) -> Value {
    let ctx = ResolutionContext::new(template);
    let mut map = vec![];

    // Slide dimensions
    if let Some((w, h)) = template.slide_size {
        map.push((Value::Text("slide-width".to_string()), Value::Float(w)));
        map.push((Value::Text("slide-height".to_string()), Value::Float(h)));
    }

    // Theme
    map.push((Value::Text("theme".to_string()), theme_to_cbor(&template.theme)));

    // Text styles (from first master)
    if let Some(master) = template.masters.first() {
        if let Some(ref text_styles) = master.text_styles {
            map.push((
                Value::Text("text-styles".to_string()),
                text_styles_to_cbor(text_styles, &ctx),
            ));
        }

        // Master data (with media lookup for images)
        map.push((Value::Text("master".to_string()), master_to_cbor(master, &ctx)));

        // Layouts (with media lookup for images and master text styles for merging)
        let layouts = layouts_to_cbor(&master.layouts, &ctx);
        map.push((Value::Text("layouts".to_string()), layouts));
    }

    // Export media for reference
    if !template.media.is_empty() {
        let media_arr: Vec<Value> = template
            .media
            .iter()
            .map(|m| {
                Value::Map(vec![
                    (Value::Text("path".to_string()), Value::Text(m.path.clone())),
                    (
                        Value::Text("content-type".to_string()),
                        Value::Text(m.content_type.clone()),
                    ),
                    (
                        Value::Text("data".to_string()),
                        Value::Text(base64_encode(&m.data)),
                    ),
                ])
            })
            .collect();
        map.push((Value::Text("media".to_string()), Value::Array(media_arr)));
    }

    Value::Map(map)
}

fn theme_to_cbor(theme: &ParsedTheme) -> Value {
    let cs = &theme.color_scheme;
    let fs = &theme.font_scheme;

    Value::Map(vec![
        (Value::Text("name".to_string()), Value::Text(theme.name.clone())),
        (Value::Text("dk1".to_string()), rgb_to_cbor(&cs.dk1)),
        (Value::Text("lt1".to_string()), rgb_to_cbor(&cs.lt1)),
        (Value::Text("dk2".to_string()), rgb_to_cbor(&cs.dk2)),
        (Value::Text("lt2".to_string()), rgb_to_cbor(&cs.lt2)),
        (Value::Text("accent1".to_string()), rgb_to_cbor(&cs.accent1)),
        (Value::Text("accent2".to_string()), rgb_to_cbor(&cs.accent2)),
        (Value::Text("accent3".to_string()), rgb_to_cbor(&cs.accent3)),
        (Value::Text("accent4".to_string()), rgb_to_cbor(&cs.accent4)),
        (Value::Text("accent5".to_string()), rgb_to_cbor(&cs.accent5)),
        (Value::Text("accent6".to_string()), rgb_to_cbor(&cs.accent6)),
        (Value::Text("hlink".to_string()), rgb_to_cbor(&cs.hlink)),
        (Value::Text("fol-hlink".to_string()), rgb_to_cbor(&cs.fol_hlink)),
        (Value::Text("major-font".to_string()), Value::Text(fs.major_latin.clone())),
        (Value::Text("minor-font".to_string()), Value::Text(fs.minor_latin.clone())),
    ])
}

fn text_styles_to_cbor(styles: &MasterTextStyles, ctx: &ResolutionContext) -> Value {
    let mut map = vec![];

    if let Some(ref title) = styles.title_style
        && let Some(lvl1) = title.levels.first()
    {
        map.push((Value::Text("title".to_string()), para_style_to_cbor(lvl1, ctx)));
    }

    if let Some(ref body) = styles.body_style {
        for (i, level) in body.levels.iter().enumerate() {
            let key = format!("body-{}", i + 1);
            map.push((Value::Text(key), para_style_to_cbor(level, ctx)));
        }
    }

    // Subtitle styling comes from "other" style (first level)
    if let Some(ref other) = styles.other_style
        && let Some(lvl1) = other.levels.first()
    {
        map.push((Value::Text("subtitle".to_string()), para_style_to_cbor(lvl1, ctx)));
    }

    Value::Map(map)
}

fn para_style_to_cbor(style: &PlaceholderParaStyle, ctx: &ResolutionContext) -> Value {
    let resolved = ResolvedParaStyle::from_para_style(style, ctx);
    let mut map = vec![];
    push_text_field(&mut map, "align", resolved.align.as_deref());
    push_float_field(&mut map, "size", resolved.size);
    push_text_field(&mut map, "weight", resolved.weight.as_deref());
    push_bool_field(&mut map, "italic", resolved.italic);
    push_text_field(&mut map, "font", resolved.font.as_deref());
    push_text_field(&mut map, "font-scheme", resolved.font_scheme.as_deref());
    push_text_field(&mut map, "fill", resolved.fill.as_deref());
    push_float_field(&mut map, "letter-spacing", resolved.letter_spacing);
    push_float_field(&mut map, "kerning", resolved.kerning);
    push_text_field(&mut map, "capitalization", resolved.capitalization.as_deref());
    push_float_field(&mut map, "space-before", resolved.space_before_pt);
    push_float_field(&mut map, "space-after", resolved.space_after_pt);
    push_float_field(&mut map, "mar-l", resolved.mar_l_pt);
    push_float_field(&mut map, "indent", resolved.indent_pt);
    if let Some(bullet_char) = resolved.bullet_char {
        push_string_field(&mut map, "bullet-char", bullet_char.to_string());
    }
    push_text_field(&mut map, "bullet-font", resolved.bullet_font.as_deref());
    push_text_field(&mut map, "bullet-auto-num", resolved.bullet_auto_num.as_deref());
    if resolved.bullet_none {
        push_bool_field(&mut map, "bullet-none", Some(true));
    }

    Value::Map(map)
}

fn push_string_field(map: &mut Vec<(Value, Value)>, key: &str, value: String) {
    map.push((Value::Text(key.to_string()), Value::Text(value)));
}

fn push_text_field(map: &mut Vec<(Value, Value)>, key: &str, value: Option<&str>) {
    if let Some(value) = value {
        push_string_field(map, key, value.to_string());
    }
}

fn push_float_field(map: &mut Vec<(Value, Value)>, key: &str, value: Option<f64>) {
    if let Some(value) = value {
        map.push((Value::Text(key.to_string()), Value::Float(value)));
    }
}

fn push_bool_field(map: &mut Vec<(Value, Value)>, key: &str, value: Option<bool>) {
    if let Some(value) = value {
        map.push((Value::Text(key.to_string()), Value::Bool(value)));
    }
}

fn master_to_cbor(master: &ParsedMaster, ctx: &ResolutionContext) -> Value {
    let mut map = vec![];

    // Background
    if let Some(ref bg) = master.background {
        map.push((
            Value::Text("background".to_string()),
            background_to_cbor(bg, &master.media_rels, ctx),
        ));
    }

    // Fixed shapes
    if !master.fixed_shapes.is_empty() {
        let shapes: Vec<Value> = master
            .fixed_shapes
            .iter()
            .map(|s| shape_to_cbor(s, &master.media_rels, ctx))
            .collect();
        map.push((Value::Text("fixed-shapes".to_string()), Value::Array(shapes)));
    }

    // Footer
    if let Some(ref footer) = master.footer {
        map.push((Value::Text("footer".to_string()), footer_to_cbor(footer, ctx)));
    }

    Value::Map(map)
}

fn layouts_to_cbor(layouts: &[ParsedLayout], ctx: &ResolutionContext) -> Value {
    // Names arrive unique from `parse_template_from_bytes`; re-applying the
    // idempotent dedupe keeps hand-built templates from collapsing duplicate
    // names onto one CBOR map entry.
    let keys = dedupe_layout_names(layouts.iter().map(|layout| layout.name.as_str()));
    let map = keys
        .into_iter()
        .zip(layouts)
        .map(|(key, layout)| (Value::Text(key), layout_to_cbor(layout, ctx)))
        .collect();

    Value::Map(map)
}

fn layout_to_cbor(layout: &ParsedLayout, ctx: &ResolutionContext) -> Value {
    let mut map = vec![];

    map.push((Value::Text("type".to_string()), Value::Text(layout.layout_type.clone())));

    map.push((Value::Text("show-footer".to_string()), Value::Bool(layout.show_footer)));

    // Background
    if let Some(ref bg) = layout.background {
        map.push((
            Value::Text("background".to_string()),
            background_to_cbor(bg, &layout.media_rels, ctx),
        ));
    }

    // Fixed shapes
    if !layout.fixed_shapes.is_empty() {
        let shapes: Vec<Value> = layout
            .fixed_shapes
            .iter()
            .map(|s| shape_to_cbor(s, &layout.media_rels, ctx))
            .collect();
        map.push((Value::Text("fixed-shapes".to_string()), Value::Array(shapes)));
    }

    // Placeholder keys come from `placeholder_keys` — the same keys the CLI's
    // `--list-layouts` prints and `slide(fills: (..))` must use.
    let placeholders = placeholder_keys(layout)
        .into_iter()
        .zip(&layout.placeholders)
        .map(|(key, ph)| (Value::Text(key), placeholder_to_cbor(ph, ctx)))
        .collect();
    map.push((Value::Text("placeholders".to_string()), Value::Map(placeholders)));

    Value::Map(map)
}

fn placeholder_to_cbor(ph: &ParsedPlaceholder, ctx: &ResolutionContext) -> Value {
    let resolved = ResolvedPlaceholderStyle::from_placeholder(ph, ctx);

    // Resolve frame with master inheritance for empty frames
    let frame = ctx.resolve_placeholder_frame(ph);

    let mut map = vec![
        (Value::Text("x".to_string()), Value::Float(frame.x_pt)),
        (Value::Text("y".to_string()), Value::Float(frame.y_pt)),
        (Value::Text("w".to_string()), Value::Float(frame.w_pt)),
        (Value::Text("h".to_string()), Value::Float(frame.h_pt)),
        (Value::Text("idx".to_string()), Value::Integer(Integer::from(ph.idx))),
        // Text body insets (where content should actually be placed within the placeholder)
        (Value::Text("inset-left".to_string()), Value::Float(ph.inset_left_pt)),
        (Value::Text("inset-top".to_string()), Value::Float(ph.inset_top_pt)),
        (Value::Text("inset-right".to_string()), Value::Float(ph.inset_right_pt)),
        (Value::Text("inset-bottom".to_string()), Value::Float(ph.inset_bottom_pt)),
    ];

    // Add vertical anchor if specified (t=top, ctr=center, b=bottom)
    if let Some(ref anchor) = ph.vertical_anchor {
        map.push((
            Value::Text("vertical-anchor".to_string()),
            Value::Text(anchor.clone()),
        ));
    }

    // Add merged properties
    if let Some(ref color) = resolved.color {
        map.push((Value::Text("color".to_string()), Value::Text(color.clone())));
    }
    if let Some(size) = resolved.size {
        map.push((Value::Text("size".to_string()), Value::Float(size)));
    }
    if let Some(ref align) = resolved.align {
        map.push((Value::Text("align".to_string()), Value::Text(align.clone())));
    }
    if let Some(ref weight) = resolved.weight {
        map.push((Value::Text("weight".to_string()), Value::Text(weight.clone())));
    }
    if let Some(italic) = resolved.italic {
        map.push((Value::Text("italic".to_string()), Value::Bool(italic)));
    }
    if let Some(ref cap) = resolved.capitalization {
        map.push((Value::Text("capitalization".to_string()), Value::Text(cap.clone())));
    }
    if let Some(ref font) = resolved.font {
        map.push((Value::Text("font".to_string()), Value::Text(font.clone())));
    }
    if let Some(space_before) = resolved.space_before_pt {
        map.push((Value::Text("space-before".to_string()), Value::Float(space_before)));
    }
    if let Some(space_after) = resolved.space_after_pt {
        map.push((Value::Text("space-after".to_string()), Value::Float(space_after)));
    }

    Value::Map(map)
}

fn background_to_cbor(
    bg: &ParsedBackground,
    media_rels: &HashMap<String, String>,
    ctx: &ResolutionContext,
) -> Value {
    match bg {
        ParsedBackground::Solid(rgb) => Value::Map(vec![
            (Value::Text("type".to_string()), Value::Text("solid".to_string())),
            (Value::Text("fill".to_string()), rgb_to_cbor(rgb)),
        ]),
        ParsedBackground::SchemeRef { idx, scheme_color } => Value::Map(vec![
            (Value::Text("type".to_string()), Value::Text("scheme".to_string())),
            (Value::Text("idx".to_string()), Value::Integer(Integer::from(*idx))),
            (Value::Text("scheme-color".to_string()), Value::Text(scheme_color.clone())),
        ]),
        ParsedBackground::Gradient { angle_deg, stops } => {
            let stops_cbor: Vec<Value> = stops
                .iter()
                .map(|(pos, color)| {
                    Value::Map(vec![
                        (Value::Text("pos".to_string()), Value::Float(*pos)),
                        (Value::Text("color".to_string()), gradient_color_to_cbor(color)),
                    ])
                })
                .collect();
            Value::Map(vec![
                (Value::Text("type".to_string()), Value::Text("gradient".to_string())),
                (Value::Text("angle".to_string()), Value::Float(*angle_deg)),
                (Value::Text("stops".to_string()), Value::Array(stops_cbor)),
            ])
        }
        ParsedBackground::Image { rel_id } => {
            // Try to resolve image data from rels and media lookup
            if let Some(target) = media_rels.get(rel_id)
                && let Some(filename) = sanitize_media_filename(target)
                && let Some((data, mime)) = ctx.media_lookup.get(&filename)
            {
                return Value::Map(vec![
                    (Value::Text("type".to_string()), Value::Text("image".to_string())),
                    (Value::Text("data".to_string()), Value::Text(data.clone())),
                    (Value::Text("mime".to_string()), Value::Text(mime.clone())),
                ]);
            }
            // Fallback if image can't be resolved
            Value::Map(vec![
                (Value::Text("type".to_string()), Value::Text("image".to_string())),
                (Value::Text("rel-id".to_string()), Value::Text(rel_id.clone())),
            ])
        }
    }
}

fn gradient_color_to_cbor(color: &GradientColor) -> Value {
    match color {
        GradientColor::Scheme { name, modifiers } => {
            let mut map = vec![
                (Value::Text("type".to_string()), Value::Text("scheme".to_string())),
                (Value::Text("name".to_string()), Value::Text(name.clone())),
            ];
            if let Some(t) = modifiers.tint {
                map.push((
                    Value::Text("tint".to_string()),
                    Value::Integer(Integer::from(t)),
                ));
            }
            if let Some(s) = modifiers.shade {
                map.push((
                    Value::Text("shade".to_string()),
                    Value::Integer(Integer::from(s)),
                ));
            }
            if let Some(l) = modifiers.lum_mod {
                map.push((
                    Value::Text("lumMod".to_string()),
                    Value::Integer(Integer::from(l)),
                ));
            }
            if let Some(l) = modifiers.lum_off {
                map.push((
                    Value::Text("lumOff".to_string()),
                    Value::Integer(Integer::from(l)),
                ));
            }
            Value::Map(map)
        }
        GradientColor::Rgb(rgb) => rgb_to_cbor(rgb),
    }
}

fn shape_to_cbor(
    shape: &ParsedMasterShape,
    media_rels: &HashMap<String, String>,
    ctx: &ResolutionContext,
) -> Value {
    let mut map = shape_base_map(shape);

    match &shape.shape_type {
        MasterShapeType::Picture { rel_id } => {
            add_picture_shape_fields(&mut map, rel_id, media_rels, ctx);
        }
        MasterShapeType::Line { preset: _, stroke } => {
            add_line_shape_fields(&mut map, shape, stroke.as_ref(), ctx);
        }
        MasterShapeType::Shape { preset: _, fill } => {
            add_rect_shape_fields(&mut map, fill.as_ref(), ctx);
        }
        MasterShapeType::TextBox { text, style } => {
            add_textbox_shape_fields(&mut map, text, style);
        }
    }

    Value::Map(map)
}

fn shape_base_map(shape: &ParsedMasterShape) -> Vec<(Value, Value)> {
    vec![
        (Value::Text("id".to_string()), Value::Integer(Integer::from(shape.id))),
        (Value::Text("name".to_string()), Value::Text(shape.name.clone())),
        (Value::Text("x".to_string()), Value::Float(shape.frame.x_pt)),
        (Value::Text("y".to_string()), Value::Float(shape.frame.y_pt)),
        (Value::Text("w".to_string()), Value::Float(shape.frame.w_pt)),
        (Value::Text("h".to_string()), Value::Float(shape.frame.h_pt)),
    ]
}

fn add_picture_shape_fields(
    map: &mut Vec<(Value, Value)>,
    rel_id: &str,
    media_rels: &HashMap<String, String>,
    ctx: &ResolutionContext,
) {
    push_string_field(map, "type", "image".to_string());
    if let Some(target) = media_rels.get(rel_id) {
        if let Some(filename) = sanitize_media_filename(target)
            && let Some((data, mime)) = ctx.media_lookup.get(&filename)
        {
            push_string_field(map, "data", data.clone());
            push_string_field(map, "mime", mime.clone());
            return;
        }
        push_string_field(map, "rel-id", rel_id.to_string());
        push_string_field(map, "target", target.clone());
        return;
    }
    push_string_field(map, "rel-id", rel_id.to_string());
}

fn add_line_shape_fields(
    map: &mut Vec<(Value, Value)>,
    shape: &ParsedMasterShape,
    stroke: Option<&crate::types::LineStroke>,
    ctx: &ResolutionContext,
) {
    push_string_field(map, "type", "line".to_string());
    let length = libm::hypot(shape.frame.w_pt, shape.frame.h_pt);
    push_float_field(map, "length", Some(length));
    let angle = if shape.frame.w_pt.abs() > 0.001 {
        libm::atan(shape.frame.h_pt / shape.frame.w_pt).to_degrees()
    } else {
        90.0
    };
    push_float_field(map, "angle", Some(angle));

    if let Some(stroke) = stroke {
        push_string_field(map, "stroke", stroke_value(stroke, ctx));
    }
}

fn stroke_value(stroke: &crate::types::LineStroke, ctx: &ResolutionContext) -> String {
    match &stroke.color {
        ShapeFill::Solid(rgb) => {
            format!("{}pt + #{:02X}{:02X}{:02X}", stroke.width_pt, rgb.0, rgb.1, rgb.2)
        }
        ShapeFill::Scheme(name, mods) => ctx.resolve_scheme_color(name).map_or_else(
            || format!("{}pt + scheme:{name}", stroke.width_pt),
            |rgb| {
                let rgb = apply_color_modifiers(rgb, mods);
                format!(
                    "{}pt + #{:02X}{:02X}{:02X}",
                    stroke.width_pt, rgb.0, rgb.1, rgb.2
                )
            },
        ),
        ShapeFill::Gradient { .. } | ShapeFill::None => format!("{}pt", stroke.width_pt),
    }
}

fn add_rect_shape_fields(
    map: &mut Vec<(Value, Value)>,
    fill: Option<&ShapeFill>,
    ctx: &ResolutionContext,
) {
    push_string_field(map, "type", "rect".to_string());
    if let Some(fill) = fill {
        map.push((Value::Text("fill".to_string()), shape_fill_to_cbor(fill, ctx)));
    }
}

fn add_textbox_shape_fields(
    map: &mut Vec<(Value, Value)>,
    text: &str,
    style: &crate::types::TextBoxStyle,
) {
    push_string_field(map, "type", "textbox".to_string());
    push_string_field(map, "text", text.to_string());
    push_float_field(map, "size", style.size_pt);
    push_text_field(map, "font", style.font.as_deref());
    push_text_field(map, "fill", style.color.as_deref());
    if style.bold {
        push_bool_field(map, "bold", Some(true));
    }
    if style.italic {
        push_bool_field(map, "italic", Some(true));
    }
    push_text_field(map, "align", style.align.as_deref());
}

fn shape_fill_to_cbor(fill: &ShapeFill, ctx: &ResolutionContext) -> Value {
    match fill {
        ShapeFill::Solid(rgb) => rgb_to_cbor(rgb),
        ShapeFill::Scheme(name, mods) => ctx.resolve_scheme_color(name).map_or_else(
            || Value::Text(format!("scheme:{name}")),
            |rgb| {
                let rgb = apply_color_modifiers(rgb, mods);
                rgb_to_cbor(&rgb)
            },
        ),
        ShapeFill::Gradient { angle_deg, stops } => {
            // Serialize gradient as a map for Typst rendering
            let mut grad_map = vec![
                (Value::Text("type".to_string()), Value::Text("gradient".to_string())),
                (Value::Text("angle".to_string()), Value::Float(*angle_deg)),
            ];
            let stops_array: Vec<Value> = stops
                .iter()
                .map(|(pos, color)| {
                    let color_val = match color {
                        crate::types::GradientColor::Rgb(rgb) => rgb_to_cbor(rgb),
                        crate::types::GradientColor::Scheme { name, modifiers } => {
                            ctx.resolve_scheme_color(name).map_or_else(
                                || Value::Text(format!("scheme:{name}")),
                                |rgb| {
                                    let rgb = apply_color_modifiers(rgb, modifiers);
                                    rgb_to_cbor(&rgb)
                                },
                            )
                        }
                    };
                    Value::Array(vec![Value::Float(*pos), color_val])
                })
                .collect();
            grad_map.push((Value::Text("stops".to_string()), Value::Array(stops_array)));
            Value::Map(grad_map)
        }
        ShapeFill::None => Value::Text("none".to_string()),
    }
}

fn footer_to_cbor(footer: &FooterTemplate, ctx: &ResolutionContext) -> Value {
    let mut map = vec![
        (Value::Text("text".to_string()), Value::Text(footer.text_template.clone())),
        (Value::Text("x".to_string()), Value::Float(footer.frame.x_pt)),
        (Value::Text("y".to_string()), Value::Float(footer.frame.y_pt)),
        (Value::Text("w".to_string()), Value::Float(footer.frame.w_pt)),
        (Value::Text("h".to_string()), Value::Float(footer.frame.h_pt)),
    ];

    // Flatten style properties for easier access in Typst
    if let Some(ref style) = footer.style
        && let Some(lvl1) = style.levels.first()
    {
        let resolved = ResolvedParaStyle::from_para_style(lvl1, ctx);

        if let Some(size) = resolved.size {
            map.push((Value::Text("size".to_string()), Value::Float(size)));
        }
        // Footer inherits minor font from theme per OOXML otherStyle
        let font = resolved
            .font
            .unwrap_or_else(|| ctx.resolve_font_scheme(&FontSchemeRef::Minor));
        map.push((Value::Text("font".to_string()), Value::Text(font)));
        if let Some(ref fill) = resolved.fill {
            map.push((Value::Text("fill".to_string()), Value::Text(fill.clone())));
        }
        if let Some(spacing) = resolved.letter_spacing {
            map.push((Value::Text("letter-spacing".to_string()), Value::Float(spacing)));
        }
        if let Some(ref cap) = resolved.capitalization {
            map.push((
                Value::Text("capitalization".to_string()),
                Value::Text(cap.clone()),
            ));
        }
        // Also keep full style for debugging/reference
        map.push((Value::Text("style".to_string()), para_style_to_cbor(lvl1, ctx)));
    }

    Value::Map(map)
}

use super::types::apply_color_modifiers;

#[allow(clippy::trivially_copy_pass_by_ref)] // Kept by-ref to match surrounding conversion helpers.
fn rgb_to_cbor(rgb: &Rgb) -> Value {
    Value::Text(rgb.to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ColorScheme, FontScheme, MasterTextStyles, ParsedMaster, ParsedTemplate,
        ParsedTheme, PlaceholderListStyle, PlaceholderParaStyle, PlaceholderRunStyle,
    };

    fn test_template_with_body_style(style: PlaceholderParaStyle) -> ParsedTemplate {
        ParsedTemplate {
            theme: ParsedTheme {
                name: "Test Theme".to_string(),
                color_scheme: ColorScheme {
                    dk1: Rgb(0x00, 0x00, 0x00),
                    lt1: Rgb(0xFF, 0xFF, 0xFF),
                    dk2: Rgb(0x11, 0x11, 0x11),
                    lt2: Rgb(0xEE, 0xEE, 0xEE),
                    accent1: Rgb(0x30, 0x7F, 0xE2),
                    accent2: Rgb(0x66, 0x66, 0x66),
                    accent3: Rgb(0x77, 0x77, 0x77),
                    accent4: Rgb(0x88, 0x88, 0x88),
                    accent5: Rgb(0x99, 0x99, 0x99),
                    accent6: Rgb(0xAA, 0xAA, 0xAA),
                    hlink: Rgb(0x00, 0x00, 0xFF),
                    fol_hlink: Rgb(0x80, 0x00, 0x80),
                },
                font_scheme: FontScheme {
                    major_latin: "Aptos Display".to_string(),
                    minor_latin: "Aptos".to_string(),
                },
                raw_xml: None,
            },
            masters: vec![ParsedMaster {
                name: "Test Master".to_string(),
                background: None,
                layouts: vec![],
                skipped_layouts: vec![],
                text_styles: Some(MasterTextStyles {
                    title_style: None,
                    body_style: Some(PlaceholderListStyle { levels: vec![style] }),
                    other_style: None,
                }),
                fixed_shapes: vec![],
                footer: None,
                media_rels: HashMap::new(),
                placeholders: vec![],
            }],
            media: vec![],
            slide_size: Some((960.0, 540.0)),
            table_styles_xml: None,
            default_table_style_id: None,
        }
    }

    fn lookup_map<'a>(map: &'a [(Value, Value)], key: &str) -> &'a Value {
        map.iter()
            .find(|(candidate, _)| matches!(candidate, Value::Text(text) if text == key))
            .map_or_else(|| panic!("missing key {key}"), |(_, value)| value)
    }

    #[test]
    fn layouts_to_cbor_keeps_duplicate_layout_names_distinct() {
        let layout = |name: &str| ParsedLayout {
            name: name.to_string(),
            layout_type: "obj".to_string(),
            placeholders: vec![],
            fixed_shapes: vec![],
            background: None,
            media_rels: HashMap::new(),
            show_footer: false,
            part: String::new(),
        };
        let mut template = test_template_with_body_style(PlaceholderParaStyle::default());
        template.masters[0].layouts =
            vec![layout("Layout"), layout("Layout"), layout("Layout")];

        let value = template_to_cbor(&template);
        let Value::Map(template_map) = value else {
            panic!("template CBOR should be a map");
        };
        let Value::Map(layouts) = lookup_map(&template_map, "layouts") else {
            panic!("layouts should be a map");
        };
        let keys: Vec<&str> = layouts
            .iter()
            .filter_map(|(key, _)| match key {
                Value::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(keys, vec!["Layout", "Layout (2)", "Layout (3)"]);
    }

    #[test]
    fn para_style_to_cbor_includes_indent_fields() {
        let template = test_template_with_body_style(PlaceholderParaStyle {
            align: Some("l".to_string()),
            def_run: PlaceholderRunStyle::default(),
            bullet_char: Some('•'),
            bullet_font: Some("Arial".to_string()),
            bullet_auto_num: None,
            bullet_none: false,
            space_before_pt: Some(6.0),
            space_after_pt: Some(3.0),
            mar_l_emu: Some(342_900),
            indent_emu: Some(-171_450),
        });

        let value = template_to_cbor(&template);
        let Value::Map(template_map) = value else {
            panic!("template CBOR should be a map");
        };
        let Value::Map(text_styles) = lookup_map(&template_map, "text-styles") else {
            panic!("text-styles should be a map");
        };
        let Value::Map(body_1) = lookup_map(text_styles, "body-1") else {
            panic!("body-1 should be a map");
        };

        assert_eq!(lookup_map(body_1, "mar-l"), &Value::Float(27.0));
        assert_eq!(lookup_map(body_1, "indent"), &Value::Float(-13.5));
        assert_eq!(lookup_map(body_1, "space-before"), &Value::Float(6.0));
        assert_eq!(lookup_map(body_1, "space-after"), &Value::Float(3.0));
    }
}
