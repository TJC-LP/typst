//! Style serialization (fills, lines, effects, text, legend).

use super::{write_bool_val, write_empty_element};
use crate::ast::{
    BodyProperties, ColorModifier, ColorSpec, CompoundLine, EffectList, Fill,
    FontReference, GlowEffect, GradientFill, GradientPath, GradientStop, InnerShadow,
    Legend, LegendPosition, LineCap, LineDash, LineEnd, LineEndSize, LineEndType,
    LineJoin, LineProperties, ListLevel, ListStyle, OuterShadow, ParagraphProperties,
    PatternFill, PatternPreset, PenAlignment, PictureFill, RectAlign, Reflection,
    RunProperties, ShapeProperties, SolidFillDef, TextAlign, TextAnchor, TextParagraph,
    TextProperties, TextRun, TextStrike, TextUnderline, TextVerticalType, TextWrap,
    TileFill, TileFlip, TileRect,
};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use std::io::Write;

/// Serialize shape properties (c:spPr or a:spPr).
pub fn serialize_shape_properties<W: Write>(
    writer: &mut Writer<W>,
    sp_pr: &ShapeProperties,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:spPr")))
        .map_err(|e| format!("Failed to write spPr start: {e}"))?;

    // Fill
    if let Some(ref fill) = sp_pr.fill {
        serialize_fill(writer, fill)?;
    }

    // Line
    if let Some(ref line) = sp_pr.line {
        serialize_line_properties(writer, line)?;
    }

    // Effects
    if let Some(ref effects) = sp_pr.effect_list {
        serialize_effect_list(writer, effects)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:spPr")))
        .map_err(|e| format!("Failed to write spPr end: {e}"))?;

    Ok(())
}

/// Serialize fill.
pub fn serialize_fill<W: Write>(
    writer: &mut Writer<W>,
    fill: &Fill,
) -> Result<(), String> {
    match fill {
        Fill::NoFill => {
            writer
                .write_event(Event::Empty(BytesStart::new("a:noFill")))
                .map_err(|e| format!("Failed to write noFill: {e}"))?;
        }
        Fill::Solid(solid) => serialize_solid_fill(writer, solid)?,
        Fill::Gradient(gradient) => serialize_gradient_fill(writer, gradient)?,
        Fill::Pattern(pattern) => serialize_pattern_fill(writer, pattern)?,
        Fill::Picture(picture) => serialize_picture_fill(writer, picture)?,
    }
    Ok(())
}

/// Serialize solid fill.
fn serialize_solid_fill<W: Write>(
    writer: &mut Writer<W>,
    solid: &SolidFillDef,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:solidFill")))
        .map_err(|e| format!("Failed to write solidFill start: {e}"))?;

    serialize_color_spec(writer, &solid.color)?;

    writer
        .write_event(Event::End(BytesEnd::new("a:solidFill")))
        .map_err(|e| format!("Failed to write solidFill end: {e}"))?;

    Ok(())
}

/// Serialize color specification.
fn serialize_color_spec<W: Write>(
    writer: &mut Writer<W>,
    color: &ColorSpec,
) -> Result<(), String> {
    match color {
        ColorSpec::Scheme { val, modifiers } => {
            if modifiers.is_empty() {
                write_empty_element(writer, b"a:schemeClr", &[("val", val)])?;
            } else {
                let mut elem = BytesStart::new("a:schemeClr");
                elem.push_attribute(("val", val.as_str()));
                writer
                    .write_event(Event::Start(elem))
                    .map_err(|e| format!("Failed to write schemeClr start: {e}"))?;

                for modifier in modifiers {
                    serialize_color_modifier(writer, modifier)?;
                }

                writer
                    .write_event(Event::End(BytesEnd::new("a:schemeClr")))
                    .map_err(|e| format!("Failed to write schemeClr end: {e}"))?;
            }
        }
        ColorSpec::Srgb { val, modifiers } => {
            if modifiers.is_empty() {
                write_empty_element(writer, b"a:srgbClr", &[("val", val)])?;
            } else {
                let mut elem = BytesStart::new("a:srgbClr");
                elem.push_attribute(("val", val.as_str()));
                writer
                    .write_event(Event::Start(elem))
                    .map_err(|e| format!("Failed to write srgbClr start: {e}"))?;

                for modifier in modifiers {
                    serialize_color_modifier(writer, modifier)?;
                }

                writer
                    .write_event(Event::End(BytesEnd::new("a:srgbClr")))
                    .map_err(|e| format!("Failed to write srgbClr end: {e}"))?;
            }
        }
        ColorSpec::System { val, last_color } => {
            let mut elem = BytesStart::new("a:sysClr");
            elem.push_attribute(("val", val.as_str()));
            if let Some(last) = last_color {
                elem.push_attribute(("lastClr", last.as_str()));
            }
            writer
                .write_event(Event::Empty(elem))
                .map_err(|e| format!("Failed to write sysClr: {e}"))?;
        }
        ColorSpec::Preset { val } => {
            write_empty_element(writer, b"a:prstClr", &[("val", val)])?;
        }
    }
    Ok(())
}

/// Serialize color modifier.
fn serialize_color_modifier<W: Write>(
    writer: &mut Writer<W>,
    modifier: &ColorModifier,
) -> Result<(), String> {
    let (name, val) = match modifier {
        ColorModifier::Tint(v) => ("a:tint", i64::from(*v)),
        ColorModifier::Shade(v) => ("a:shade", i64::from(*v)),
        ColorModifier::LumMod(v) => ("a:lumMod", i64::from(*v)),
        ColorModifier::LumOff(v) => ("a:lumOff", i64::from(*v)),
        ColorModifier::SatMod(v) => ("a:satMod", i64::from(*v)),
        ColorModifier::SatOff(v) => ("a:satOff", i64::from(*v)),
        ColorModifier::Alpha(v) => ("a:alpha", i64::from(*v)),
        ColorModifier::HueMod(v) => ("a:hueMod", i64::from(*v)),
        ColorModifier::HueOff(v) => ("a:hueOff", i64::from(*v)),
    };
    let val_str = val.to_string();
    write_empty_element(writer, name.as_bytes(), &[("val", &val_str)])
}

/// Serialize gradient fill.
fn serialize_gradient_fill<W: Write>(
    writer: &mut Writer<W>,
    gradient: &GradientFill,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:gradFill")))
        .map_err(|e| format!("Failed to write gradFill start: {e}"))?;

    // Gradient stop list
    if !gradient.stops.is_empty() {
        writer
            .write_event(Event::Start(BytesStart::new("a:gsLst")))
            .map_err(|e| format!("Failed to write gsLst start: {e}"))?;

        for stop in &gradient.stops {
            serialize_gradient_stop(writer, stop)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("a:gsLst")))
            .map_err(|e| format!("Failed to write gsLst end: {e}"))?;
    }

    // Linear gradient
    if let Some(ref linear) = gradient.linear {
        let ang_str = linear.ang.to_string();
        let scaled_str = if linear.scaled { "1" } else { "0" };
        write_empty_element(
            writer,
            b"a:lin",
            &[("ang", &ang_str), ("scaled", scaled_str)],
        )?;
    }

    // Path gradient
    if let Some(ref path) = gradient.path {
        let path_val = match path.path {
            GradientPath::Circle => "circle",
            GradientPath::Rect => "rect",
            GradientPath::Shape => "shape",
        };
        let mut elem = BytesStart::new("a:path");
        elem.push_attribute(("path", path_val));

        if let Some(ref fill_rect) = path.fill_to_rect {
            writer
                .write_event(Event::Start(elem))
                .map_err(|e| format!("Failed to write path start: {e}"))?;

            serialize_tile_rect(writer, "a:fillToRect", fill_rect)?;

            writer
                .write_event(Event::End(BytesEnd::new("a:path")))
                .map_err(|e| format!("Failed to write path end: {e}"))?;
        } else {
            writer
                .write_event(Event::Empty(elem))
                .map_err(|e| format!("Failed to write path: {e}"))?;
        }
    }

    // Tile rect
    if let Some(ref tile_rect) = gradient.tile_rect {
        serialize_tile_rect(writer, "a:tileRect", tile_rect)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("a:gradFill")))
        .map_err(|e| format!("Failed to write gradFill end: {e}"))?;

    Ok(())
}

/// Serialize gradient stop.
fn serialize_gradient_stop<W: Write>(
    writer: &mut Writer<W>,
    stop: &GradientStop,
) -> Result<(), String> {
    let pos_str = stop.pos.to_string();
    let mut elem = BytesStart::new("a:gs");
    elem.push_attribute(("pos", pos_str.as_str()));
    writer
        .write_event(Event::Start(elem))
        .map_err(|e| format!("Failed to write gs start: {e}"))?;

    serialize_color_spec(writer, &stop.color)?;

    writer
        .write_event(Event::End(BytesEnd::new("a:gs")))
        .map_err(|e| format!("Failed to write gs end: {e}"))?;

    Ok(())
}

/// Serialize tile rect.
fn serialize_tile_rect<W: Write>(
    writer: &mut Writer<W>,
    name: &str,
    rect: &TileRect,
) -> Result<(), String> {
    let mut elem = BytesStart::new(name);
    if let Some(l) = rect.l {
        elem.push_attribute(("l", l.to_string().as_str()));
    }
    if let Some(t) = rect.t {
        elem.push_attribute(("t", t.to_string().as_str()));
    }
    if let Some(r) = rect.r {
        elem.push_attribute(("r", r.to_string().as_str()));
    }
    if let Some(b) = rect.b {
        elem.push_attribute(("b", b.to_string().as_str()));
    }
    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write {name}: {e}"))?;
    Ok(())
}

/// Serialize pattern fill.
fn serialize_pattern_fill<W: Write>(
    writer: &mut Writer<W>,
    pattern: &PatternFill,
) -> Result<(), String> {
    let prst_val = pattern_preset_to_str(pattern.preset);
    let mut elem = BytesStart::new("a:pattFill");
    elem.push_attribute(("prst", prst_val));

    let has_colors = pattern.fg_color.is_some() || pattern.bg_color.is_some();
    if has_colors {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write pattFill start: {e}"))?;

        if let Some(ref fg) = pattern.fg_color {
            writer
                .write_event(Event::Start(BytesStart::new("a:fgClr")))
                .map_err(|e| format!("Failed to write fgClr start: {e}"))?;
            serialize_color_spec(writer, fg)?;
            writer
                .write_event(Event::End(BytesEnd::new("a:fgClr")))
                .map_err(|e| format!("Failed to write fgClr end: {e}"))?;
        }

        if let Some(ref bg) = pattern.bg_color {
            writer
                .write_event(Event::Start(BytesStart::new("a:bgClr")))
                .map_err(|e| format!("Failed to write bgClr start: {e}"))?;
            serialize_color_spec(writer, bg)?;
            writer
                .write_event(Event::End(BytesEnd::new("a:bgClr")))
                .map_err(|e| format!("Failed to write bgClr end: {e}"))?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("a:pattFill")))
            .map_err(|e| format!("Failed to write pattFill end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write pattFill: {e}"))?;
    }

    Ok(())
}

const fn pattern_preset_to_str(preset: PatternPreset) -> &'static str {
    match preset {
        PatternPreset::Pct5 => "pct5",
        PatternPreset::Pct10 => "pct10",
        PatternPreset::Pct20 => "pct20",
        PatternPreset::Pct25 => "pct25",
        PatternPreset::Pct30 => "pct30",
        PatternPreset::Pct40 => "pct40",
        PatternPreset::Pct50 => "pct50",
        PatternPreset::Pct60 => "pct60",
        PatternPreset::Pct70 => "pct70",
        PatternPreset::Pct75 => "pct75",
        PatternPreset::Pct80 => "pct80",
        PatternPreset::Pct90 => "pct90",
        PatternPreset::Horz => "horz",
        PatternPreset::Vert => "vert",
        PatternPreset::LtHorz => "ltHorz",
        PatternPreset::LtVert => "ltVert",
        PatternPreset::DkHorz => "dkHorz",
        PatternPreset::DkVert => "dkVert",
        PatternPreset::NarHorz => "narHorz",
        PatternPreset::NarVert => "narVert",
        PatternPreset::DashHorz => "dashHorz",
        PatternPreset::DashVert => "dashVert",
        PatternPreset::Cross => "cross",
        PatternPreset::DnDiag => "dnDiag",
        PatternPreset::UpDiag => "upDiag",
        PatternPreset::LtDnDiag => "ltDnDiag",
        PatternPreset::LtUpDiag => "ltUpDiag",
        PatternPreset::DkDnDiag => "dkDnDiag",
        PatternPreset::DkUpDiag => "dkUpDiag",
        PatternPreset::WdDnDiag => "wdDnDiag",
        PatternPreset::WdUpDiag => "wdUpDiag",
        PatternPreset::DashDnDiag => "dashDnDiag",
        PatternPreset::DashUpDiag => "dashUpDiag",
        PatternPreset::DiagCross => "diagCross",
        PatternPreset::SmCheck => "smCheck",
        PatternPreset::LgCheck => "lgCheck",
        PatternPreset::SmGrid => "smGrid",
        PatternPreset::LgGrid => "lgGrid",
        PatternPreset::DotGrid => "dotGrid",
        PatternPreset::SmConfetti => "smConfetti",
        PatternPreset::LgConfetti => "lgConfetti",
        PatternPreset::HorzBrick => "horzBrick",
        PatternPreset::DiagBrick => "diagBrick",
        PatternPreset::SolidDmnd => "solidDmnd",
        PatternPreset::OpenDmnd => "openDmnd",
        PatternPreset::DotDmnd => "dotDmnd",
        PatternPreset::Plaid => "plaid",
        PatternPreset::Sphere => "sphere",
        PatternPreset::Weave => "weave",
        PatternPreset::Divot => "divot",
        PatternPreset::Shingle => "shingle",
        PatternPreset::Wave => "wave",
        PatternPreset::Trellis => "trellis",
        PatternPreset::ZigZag => "zigZag",
    }
}

/// Serialize picture fill.
fn serialize_picture_fill<W: Write>(
    writer: &mut Writer<W>,
    picture: &PictureFill,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:blipFill")))
        .map_err(|e| format!("Failed to write blipFill start: {e}"))?;

    // a:blip (embedded image reference)
    if let Some(ref embed) = picture.embed {
        let mut elem = BytesStart::new("a:blip");
        elem.push_attribute(("r:embed", embed.as_str()));
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write blip: {e}"))?;
    }

    // a:stretch
    if let Some(ref stretch) = picture.stretch {
        writer
            .write_event(Event::Start(BytesStart::new("a:stretch")))
            .map_err(|e| format!("Failed to write stretch start: {e}"))?;

        if let Some(ref fill_rect) = stretch.fill_rect {
            serialize_tile_rect(writer, "a:fillRect", fill_rect)?;
        } else {
            writer
                .write_event(Event::Empty(BytesStart::new("a:fillRect")))
                .map_err(|e| format!("Failed to write fillRect: {e}"))?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("a:stretch")))
            .map_err(|e| format!("Failed to write stretch end: {e}"))?;
    }

    // a:tile
    if let Some(ref tile) = picture.tile {
        serialize_tile_fill(writer, tile)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("a:blipFill")))
        .map_err(|e| format!("Failed to write blipFill end: {e}"))?;

    Ok(())
}

/// Serialize tile fill settings.
fn serialize_tile_fill<W: Write>(
    writer: &mut Writer<W>,
    tile: &TileFill,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:tile");
    if let Some(tx) = tile.tx {
        elem.push_attribute(("tx", tx.to_string().as_str()));
    }
    if let Some(ty) = tile.ty {
        elem.push_attribute(("ty", ty.to_string().as_str()));
    }
    if let Some(sx) = tile.sx {
        elem.push_attribute(("sx", sx.to_string().as_str()));
    }
    if let Some(sy) = tile.sy {
        elem.push_attribute(("sy", sy.to_string().as_str()));
    }
    if let Some(flip) = tile.flip {
        let flip_val = match flip {
            TileFlip::None => "none",
            TileFlip::X => "x",
            TileFlip::Y => "y",
            TileFlip::XY => "xy",
        };
        elem.push_attribute(("flip", flip_val));
    }
    if let Some(algn) = tile.algn {
        elem.push_attribute(("algn", rect_align_to_str(algn)));
    }
    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write tile: {e}"))?;
    Ok(())
}

const fn rect_align_to_str(align: RectAlign) -> &'static str {
    match align {
        RectAlign::Tl => "tl",
        RectAlign::T => "t",
        RectAlign::Tr => "tr",
        RectAlign::L => "l",
        RectAlign::Ctr => "ctr",
        RectAlign::R => "r",
        RectAlign::Bl => "bl",
        RectAlign::B => "b",
        RectAlign::Br => "br",
    }
}

/// Serialize line properties.
fn serialize_line_properties<W: Write>(
    writer: &mut Writer<W>,
    line: &LineProperties,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:ln");

    if let Some(w) = line.w {
        elem.push_attribute(("w", w.to_string().as_str()));
    }
    if let Some(cap) = line.cap {
        elem.push_attribute(("cap", line_cap_to_str(cap)));
    }
    if let Some(cmpd) = line.cmpd {
        elem.push_attribute(("cmpd", compound_line_to_str(cmpd)));
    }
    if let Some(algn) = line.algn {
        elem.push_attribute(("algn", pen_alignment_to_str(algn)));
    }

    let has_children = line.fill.is_some()
        || line.dash.is_some()
        || line.join.is_some()
        || line.head_end.is_some()
        || line.tail_end.is_some();

    if has_children {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write ln start: {e}"))?;
        serialize_line_property_children(writer, line)?;

        writer
            .write_event(Event::End(BytesEnd::new("a:ln")))
            .map_err(|e| format!("Failed to write ln end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write ln: {e}"))?;
    }

    Ok(())
}

const fn line_cap_to_str(cap: LineCap) -> &'static str {
    match cap {
        LineCap::Flat => "flat",
        LineCap::Round => "rnd",
        LineCap::Square => "sq",
    }
}

const fn compound_line_to_str(cmpd: CompoundLine) -> &'static str {
    match cmpd {
        CompoundLine::Single => "sng",
        CompoundLine::Double => "dbl",
        CompoundLine::ThickThin => "thickThin",
        CompoundLine::ThinThick => "thinThick",
        CompoundLine::Triple => "tri",
    }
}

const fn pen_alignment_to_str(algn: PenAlignment) -> &'static str {
    match algn {
        PenAlignment::Center => "ctr",
        PenAlignment::Inset => "in",
    }
}

fn serialize_line_property_children<W: Write>(
    writer: &mut Writer<W>,
    line: &LineProperties,
) -> Result<(), String> {
    if let Some(fill) = &line.fill {
        serialize_fill(writer, fill)?;
    }
    if let Some(dash) = line.dash {
        write_empty_element(writer, b"a:prstDash", &[("val", line_dash_to_str(dash))])?;
    }
    if let Some(join) = line.join {
        write_line_join(writer, join)?;
    }
    if let Some(head) = &line.head_end {
        serialize_line_end(writer, "a:headEnd", head)?;
    }
    if let Some(tail) = &line.tail_end {
        serialize_line_end(writer, "a:tailEnd", tail)?;
    }
    Ok(())
}

const fn line_dash_to_str(dash: LineDash) -> &'static str {
    match dash {
        LineDash::Solid => "solid",
        LineDash::Dot => "dot",
        LineDash::Dash => "dash",
        LineDash::LgDash => "lgDash",
        LineDash::DashDot => "dashDot",
        LineDash::LgDashDot => "lgDashDot",
        LineDash::LgDashDotDot => "lgDashDotDot",
        LineDash::SysDash => "sysDash",
        LineDash::SysDot => "sysDot",
        LineDash::SysDashDot => "sysDashDot",
        LineDash::SysDashDotDot => "sysDashDotDot",
    }
}

fn write_line_join<W: Write>(
    writer: &mut Writer<W>,
    join: LineJoin,
) -> Result<(), String> {
    let tag = match join {
        LineJoin::Round => "a:round",
        LineJoin::Bevel => "a:bevel",
        LineJoin::Miter => "a:miter",
    };
    writer
        .write_event(Event::Empty(BytesStart::new(tag)))
        .map_err(|e| format!("Failed to write {tag}: {e}"))?;
    Ok(())
}

/// Serialize line end (arrow head/tail).
fn serialize_line_end<W: Write>(
    writer: &mut Writer<W>,
    name: &str,
    end: &LineEnd,
) -> Result<(), String> {
    let mut elem = BytesStart::new(name);

    let type_val = match end.end_type {
        LineEndType::None => "none",
        LineEndType::Triangle => "triangle",
        LineEndType::Stealth => "stealth",
        LineEndType::Diamond => "diamond",
        LineEndType::Oval => "oval",
        LineEndType::Arrow => "arrow",
    };
    elem.push_attribute(("type", type_val));

    if let Some(w) = end.w {
        let w_val = match w {
            LineEndSize::Sm => "sm",
            LineEndSize::Med => "med",
            LineEndSize::Lg => "lg",
        };
        elem.push_attribute(("w", w_val));
    }

    if let Some(len) = end.len {
        let len_val = match len {
            LineEndSize::Sm => "sm",
            LineEndSize::Med => "med",
            LineEndSize::Lg => "lg",
        };
        elem.push_attribute(("len", len_val));
    }

    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write {name}: {e}"))?;

    Ok(())
}

/// Serialize effect list.
fn serialize_effect_list<W: Write>(
    writer: &mut Writer<W>,
    effects: &EffectList,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:effectLst")))
        .map_err(|e| format!("Failed to write effectLst start: {e}"))?;

    // Blur
    if let Some(ref blur) = effects.blur {
        let mut elem = BytesStart::new("a:blur");
        elem.push_attribute(("rad", blur.rad.to_string().as_str()));
        if blur.grow {
            elem.push_attribute(("grow", "1"));
        }
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write blur: {e}"))?;
    }

    // Glow
    if let Some(ref glow) = effects.glow {
        serialize_glow(writer, glow)?;
    }

    // Inner shadow
    if let Some(ref inner) = effects.inner_shadow {
        serialize_inner_shadow(writer, inner)?;
    }

    // Outer shadow
    if let Some(ref outer) = effects.outer_shadow {
        serialize_outer_shadow(writer, outer)?;
    }

    // Reflection
    if let Some(ref refl) = effects.reflection {
        serialize_reflection(writer, refl)?;
    }

    // Soft edge
    if let Some(ref soft) = effects.soft_edge {
        let mut elem = BytesStart::new("a:softEdge");
        elem.push_attribute(("rad", soft.rad.to_string().as_str()));
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write softEdge: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("a:effectLst")))
        .map_err(|e| format!("Failed to write effectLst end: {e}"))?;

    Ok(())
}

fn serialize_glow<W: Write>(
    writer: &mut Writer<W>,
    glow: &GlowEffect,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:glow");
    elem.push_attribute(("rad", glow.rad.to_string().as_str()));

    if let Some(ref color) = glow.color {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write glow start: {e}"))?;
        serialize_color_spec(writer, color)?;
        writer
            .write_event(Event::End(BytesEnd::new("a:glow")))
            .map_err(|e| format!("Failed to write glow end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write glow: {e}"))?;
    }

    Ok(())
}

fn serialize_inner_shadow<W: Write>(
    writer: &mut Writer<W>,
    shadow: &InnerShadow,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:innerShdw");
    elem.push_attribute(("blurRad", shadow.blur_rad.to_string().as_str()));
    elem.push_attribute(("dist", shadow.dist.to_string().as_str()));
    elem.push_attribute(("dir", shadow.dir.to_string().as_str()));

    if let Some(ref color) = shadow.color {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write innerShdw start: {e}"))?;
        serialize_color_spec(writer, color)?;
        writer
            .write_event(Event::End(BytesEnd::new("a:innerShdw")))
            .map_err(|e| format!("Failed to write innerShdw end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write innerShdw: {e}"))?;
    }

    Ok(())
}

fn serialize_outer_shadow<W: Write>(
    writer: &mut Writer<W>,
    shadow: &OuterShadow,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:outerShdw");
    elem.push_attribute(("blurRad", shadow.blur_rad.to_string().as_str()));
    elem.push_attribute(("dist", shadow.dist.to_string().as_str()));
    elem.push_attribute(("dir", shadow.dir.to_string().as_str()));

    if let Some(sx) = shadow.sx {
        elem.push_attribute(("sx", sx.to_string().as_str()));
    }
    if let Some(sy) = shadow.sy {
        elem.push_attribute(("sy", sy.to_string().as_str()));
    }
    if let Some(kx) = shadow.kx {
        elem.push_attribute(("kx", kx.to_string().as_str()));
    }
    if let Some(ky) = shadow.ky {
        elem.push_attribute(("ky", ky.to_string().as_str()));
    }
    if let Some(algn) = shadow.algn {
        elem.push_attribute(("algn", rect_align_to_str(algn)));
    }
    if shadow.rotate_with_shape {
        elem.push_attribute(("rotWithShape", "1"));
    }

    if let Some(ref color) = shadow.color {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write outerShdw start: {e}"))?;
        serialize_color_spec(writer, color)?;
        writer
            .write_event(Event::End(BytesEnd::new("a:outerShdw")))
            .map_err(|e| format!("Failed to write outerShdw end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write outerShdw: {e}"))?;
    }

    Ok(())
}

fn serialize_reflection<W: Write>(
    writer: &mut Writer<W>,
    refl: &Reflection,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:reflection");
    elem.push_attribute(("blurRad", refl.blur_rad.to_string().as_str()));
    elem.push_attribute(("stA", refl.start_pos.to_string().as_str()));
    elem.push_attribute(("endA", refl.end_pos.to_string().as_str()));
    elem.push_attribute(("dist", refl.dist.to_string().as_str()));
    elem.push_attribute(("dir", refl.dir.to_string().as_str()));
    elem.push_attribute(("fadeDir", refl.fade_dir.to_string().as_str()));
    elem.push_attribute(("sx", refl.sx.to_string().as_str()));
    elem.push_attribute(("sy", refl.sy.to_string().as_str()));
    elem.push_attribute(("kx", refl.kx.to_string().as_str()));
    elem.push_attribute(("ky", refl.ky.to_string().as_str()));
    if let Some(algn) = refl.algn {
        elem.push_attribute(("algn", rect_align_to_str(algn)));
    }
    if refl.rotate_with_shape {
        elem.push_attribute(("rotWithShape", "1"));
    }

    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write reflection: {e}"))?;

    Ok(())
}

/// Serialize text properties (`c:txPr`).
pub fn serialize_text_properties<W: Write>(
    writer: &mut Writer<W>,
    tx_pr: &TextProperties,
) -> Result<(), String> {
    serialize_text_body(writer, "c:txPr", tx_pr)
}

/// Serialize rich text (`c:rich`, the body of a static `c:tx`).
///
/// Same `CT_TextBody` content as `c:txPr`; the runs carry the text.
pub fn serialize_rich_text<W: Write>(
    writer: &mut Writer<W>,
    rich: &TextProperties,
) -> Result<(), String> {
    serialize_text_body(writer, "c:rich", rich)
}

/// Serialize a `CT_TextBody` (`a:bodyPr`, `a:lstStyle`, `a:p`+) under `name`.
fn serialize_text_body<W: Write>(
    writer: &mut Writer<W>,
    name: &str,
    tx_pr: &TextProperties,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(name)))
        .map_err(|e| format!("Failed to write {name} start: {e}"))?;

    // a:bodyPr
    if let Some(ref body) = tx_pr.body_properties {
        serialize_body_properties(writer, body)?;
    } else {
        writer
            .write_event(Event::Empty(BytesStart::new("a:bodyPr")))
            .map_err(|e| format!("Failed to write bodyPr: {e}"))?;
    }

    // a:lstStyle
    if let Some(ref lst) = tx_pr.list_style {
        serialize_list_style(writer, lst)?;
    } else {
        writer
            .write_event(Event::Empty(BytesStart::new("a:lstStyle")))
            .map_err(|e| format!("Failed to write lstStyle: {e}"))?;
    }

    // a:p (paragraphs)
    for para in &tx_pr.paragraphs {
        serialize_text_paragraph(writer, para)?;
    }

    // If no paragraphs, write an empty one
    if tx_pr.paragraphs.is_empty() {
        writer
            .write_event(Event::Start(BytesStart::new("a:p")))
            .map_err(|e| format!("Failed to write p start: {e}"))?;
        writer
            .write_event(Event::Empty(BytesStart::new("a:endParaRPr")))
            .map_err(|e| format!("Failed to write endParaRPr: {e}"))?;
        writer
            .write_event(Event::End(BytesEnd::new("a:p")))
            .map_err(|e| format!("Failed to write p end: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new(name)))
        .map_err(|e| format!("Failed to write {name} end: {e}"))?;

    Ok(())
}

fn serialize_body_properties<W: Write>(
    writer: &mut Writer<W>,
    body: &BodyProperties,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:bodyPr");

    if let Some(rot) = body.rot {
        elem.push_attribute(("rot", rot.to_string().as_str()));
    }
    if let Some(vert) = body.vert {
        let vert_val = match vert {
            TextVerticalType::Horz => "horz",
            TextVerticalType::Vert => "vert",
            TextVerticalType::Vert270 => "vert270",
            TextVerticalType::WordArtVert => "wordArtVert",
            TextVerticalType::EaVert => "eaVert",
            TextVerticalType::MongolianVert => "mongolianVert",
            TextVerticalType::WordArtVertRtl => "wordArtVertRtl",
        };
        elem.push_attribute(("vert", vert_val));
    }
    if let Some(wrap) = body.wrap {
        let wrap_val = match wrap {
            TextWrap::Square => "square",
            TextWrap::None => "none",
        };
        elem.push_attribute(("wrap", wrap_val));
    }
    if let Some(l) = body.l_ins {
        elem.push_attribute(("lIns", l.to_string().as_str()));
    }
    if let Some(t) = body.t_ins {
        elem.push_attribute(("tIns", t.to_string().as_str()));
    }
    if let Some(r) = body.r_ins {
        elem.push_attribute(("rIns", r.to_string().as_str()));
    }
    if let Some(b) = body.b_ins {
        elem.push_attribute(("bIns", b.to_string().as_str()));
    }
    if let Some(anchor) = body.anchor {
        let anchor_val = match anchor {
            TextAnchor::T => "t",
            TextAnchor::Ctr => "ctr",
            TextAnchor::B => "b",
        };
        elem.push_attribute(("anchor", anchor_val));
    }
    if body.anchor_ctr {
        elem.push_attribute(("anchorCtr", "1"));
    }

    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write bodyPr: {e}"))?;

    Ok(())
}

fn serialize_list_style<W: Write>(
    writer: &mut Writer<W>,
    lst: &ListStyle,
) -> Result<(), String> {
    if lst.levels.is_empty() {
        writer
            .write_event(Event::Empty(BytesStart::new("a:lstStyle")))
            .map_err(|e| format!("Failed to write lstStyle: {e}"))?;
    } else {
        writer
            .write_event(Event::Start(BytesStart::new("a:lstStyle")))
            .map_err(|e| format!("Failed to write lstStyle start: {e}"))?;

        for level in &lst.levels {
            serialize_list_level(writer, level)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("a:lstStyle")))
            .map_err(|e| format!("Failed to write lstStyle end: {e}"))?;
    }

    Ok(())
}

fn serialize_list_level<W: Write>(
    writer: &mut Writer<W>,
    level: &ListLevel,
) -> Result<(), String> {
    let elem_name = format!("a:lvl{}pPr", level.level + 1);

    if let Some(ref rpr) = level.default_run_properties {
        writer
            .write_event(Event::Start(BytesStart::new(&elem_name)))
            .map_err(|e| format!("Failed to write {elem_name} start: {e}"))?;

        serialize_run_properties(writer, "a:defRPr", rpr)?;

        writer
            .write_event(Event::End(BytesEnd::new(&elem_name)))
            .map_err(|e| format!("Failed to write {elem_name} end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(BytesStart::new(&elem_name)))
            .map_err(|e| format!("Failed to write {elem_name}: {e}"))?;
    }

    Ok(())
}

fn serialize_text_paragraph<W: Write>(
    writer: &mut Writer<W>,
    para: &TextParagraph,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:p")))
        .map_err(|e| format!("Failed to write p start: {e}"))?;

    // a:pPr (paragraph properties)
    if let Some(ref props) = para.properties {
        serialize_paragraph_properties(writer, props)?;
    }

    // a:r (text runs)
    for run in &para.runs {
        serialize_text_run(writer, run)?;
    }

    // a:endParaRPr
    if let Some(ref end_rpr) = para.end_para_rpr {
        serialize_run_properties(writer, "a:endParaRPr", end_rpr)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("a:p")))
        .map_err(|e| format!("Failed to write p end: {e}"))?;

    Ok(())
}

fn serialize_paragraph_properties<W: Write>(
    writer: &mut Writer<W>,
    props: &ParagraphProperties,
) -> Result<(), String> {
    let mut elem = BytesStart::new("a:pPr");

    if let Some(algn) = props.algn {
        let algn_val = match algn {
            TextAlign::L => "l",
            TextAlign::Ctr => "ctr",
            TextAlign::R => "r",
            TextAlign::Just => "just",
            TextAlign::Dist => "dist",
        };
        elem.push_attribute(("algn", algn_val));
    }

    if let Some(ref def_rpr) = props.def_rpr {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write pPr start: {e}"))?;

        serialize_run_properties(writer, "a:defRPr", def_rpr)?;

        writer
            .write_event(Event::End(BytesEnd::new("a:pPr")))
            .map_err(|e| format!("Failed to write pPr end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write pPr: {e}"))?;
    }

    Ok(())
}

fn serialize_text_run<W: Write>(
    writer: &mut Writer<W>,
    run: &TextRun,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("a:r")))
        .map_err(|e| format!("Failed to write r start: {e}"))?;

    // a:rPr (run properties)
    if let Some(ref props) = run.properties {
        serialize_run_properties(writer, "a:rPr", props)?;
    }

    // a:t (text)
    writer
        .write_event(Event::Start(BytesStart::new("a:t")))
        .map_err(|e| format!("Failed to write t start: {e}"))?;
    writer
        .write_event(Event::Text(BytesText::new(&run.text)))
        .map_err(|e| format!("Failed to write text: {e}"))?;
    writer
        .write_event(Event::End(BytesEnd::new("a:t")))
        .map_err(|e| format!("Failed to write t end: {e}"))?;

    writer
        .write_event(Event::End(BytesEnd::new("a:r")))
        .map_err(|e| format!("Failed to write r end: {e}"))?;

    Ok(())
}

fn serialize_run_properties<W: Write>(
    writer: &mut Writer<W>,
    name: &str,
    rpr: &RunProperties,
) -> Result<(), String> {
    let mut elem = BytesStart::new(name);
    apply_run_property_attrs(&mut elem, rpr);

    let has_children = rpr.solid_fill.is_some()
        || rpr.latin.is_some()
        || rpr.ea.is_some()
        || rpr.cs.is_some();

    if has_children {
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write {name} start: {e}"))?;
        serialize_run_property_children(writer, rpr)?;

        writer
            .write_event(Event::End(BytesEnd::new(name)))
            .map_err(|e| format!("Failed to write {name} end: {e}"))?;
    } else {
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write {name}: {e}"))?;
    }

    Ok(())
}

fn apply_run_property_attrs(elem: &mut BytesStart<'_>, rpr: &RunProperties) {
    if let Some(sz) = rpr.sz {
        // DrawingML's font sizes run from 1 to 4000 pt.
        let sz = sz.clamp(100, 400_000);
        elem.push_attribute(("sz", sz.to_string().as_str()));
    }
    if let Some(bold) = rpr.b {
        elem.push_attribute(("b", if bold { "1" } else { "0" }));
    }
    if let Some(italic) = rpr.i {
        elem.push_attribute(("i", if italic { "1" } else { "0" }));
    }
    if let Some(underline) = rpr.u {
        elem.push_attribute(("u", underline_to_str(underline)));
    }
    if let Some(strike) = rpr.strike {
        elem.push_attribute(("strike", text_strike_to_str(strike)));
    }
    if let Some(kern) = rpr.kern {
        elem.push_attribute(("kern", kern.to_string().as_str()));
    }
    if let Some(baseline) = rpr.baseline {
        elem.push_attribute(("baseline", baseline.to_string().as_str()));
    }
}

const fn text_strike_to_str(strike: TextStrike) -> &'static str {
    match strike {
        TextStrike::NoStrike => "noStrike",
        TextStrike::SngStrike => "sngStrike",
        TextStrike::DblStrike => "dblStrike",
    }
}

fn serialize_run_property_children<W: Write>(
    writer: &mut Writer<W>,
    rpr: &RunProperties,
) -> Result<(), String> {
    if let Some(fill) = &rpr.solid_fill {
        serialize_solid_fill(writer, fill)?;
    }
    if let Some(latin) = &rpr.latin {
        serialize_font_ref(writer, "a:latin", latin)?;
    }
    if let Some(ea) = &rpr.ea {
        serialize_font_ref(writer, "a:ea", ea)?;
    }
    if let Some(cs) = &rpr.cs {
        serialize_font_ref(writer, "a:cs", cs)?;
    }
    Ok(())
}

const fn underline_to_str(u: TextUnderline) -> &'static str {
    match u {
        TextUnderline::None => "none",
        TextUnderline::Sng => "sng",
        TextUnderline::Dbl => "dbl",
        TextUnderline::Heavy => "heavy",
        TextUnderline::Dotted => "dotted",
        TextUnderline::DottedHeavy => "dottedHeavy",
        TextUnderline::Dash => "dash",
        TextUnderline::DashHeavy => "dashHeavy",
        TextUnderline::DashLong => "dashLong",
        TextUnderline::DashLongHeavy => "dashLongHeavy",
        TextUnderline::DotDash => "dotDash",
        TextUnderline::DotDashHeavy => "dotDashHeavy",
        TextUnderline::DotDotDash => "dotDotDash",
        TextUnderline::DotDotDashHeavy => "dotDotDashHeavy",
        TextUnderline::Wavy => "wavy",
        TextUnderline::WavyHeavy => "wavyHeavy",
        TextUnderline::WavyDbl => "wavyDbl",
        TextUnderline::Words => "words",
    }
}

fn serialize_font_ref<W: Write>(
    writer: &mut Writer<W>,
    name: &str,
    font: &FontReference,
) -> Result<(), String> {
    let mut elem = BytesStart::new(name);

    if let Some(ref typeface) = font.typeface {
        elem.push_attribute(("typeface", typeface.as_str()));
    }
    if let Some(ref panose) = font.panose {
        elem.push_attribute(("panose", panose.as_str()));
    }
    if let Some(pitch) = font.pitch_family {
        elem.push_attribute(("pitchFamily", pitch.to_string().as_str()));
    }
    if let Some(charset) = font.charset {
        elem.push_attribute(("charset", charset.to_string().as_str()));
    }

    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write {name}: {e}"))?;

    Ok(())
}

/// Serialize legend.
pub fn serialize_legend<W: Write>(
    writer: &mut Writer<W>,
    legend: &Legend,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:legend")))
        .map_err(|e| format!("Failed to write legend start: {e}"))?;

    // c:legendPos
    let pos_val = match legend.position {
        LegendPosition::Bottom => "b",
        LegendPosition::Left => "l",
        LegendPosition::Right => "r",
        LegendPosition::Top => "t",
        LegendPosition::TopRight => "tr",
    };
    write_empty_element(writer, b"c:legendPos", &[("val", pos_val)])?;

    // c:legendEntry
    for entry in &legend.legend_entries {
        writer
            .write_event(Event::Start(BytesStart::new("c:legendEntry")))
            .map_err(|e| format!("Failed to write legendEntry start: {e}"))?;

        super::write_int_val(writer, b"c:idx", i64::from(entry.idx))?;

        if entry.delete {
            write_bool_val(writer, b"c:delete", true)?;
        }

        if let Some(ref tx_pr) = entry.text_properties {
            serialize_text_properties(writer, tx_pr)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("c:legendEntry")))
            .map_err(|e| format!("Failed to write legendEntry end: {e}"))?;
    }

    // c:layout
    if let Some(ref layout) = legend.layout {
        super::chart::serialize_layout(writer, layout)?;
    }

    // c:overlay
    write_bool_val(writer, b"c:overlay", legend.overlay)?;

    // c:spPr
    if let Some(ref sp_pr) = legend.shape_properties {
        serialize_shape_properties(writer, sp_pr)?;
    }

    // c:txPr
    if let Some(ref tx_pr) = legend.text_properties {
        serialize_text_properties(writer, tx_pr)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:legend")))
        .map_err(|e| format!("Failed to write legend end: {e}"))?;

    Ok(())
}
