//! Axis serialization.

use super::{
    write_bool_val, write_element_with_text, write_empty_element, write_float_val,
    write_int_val,
};
use crate::ast::{
    Axis, AxisCrosses, AxisPosition, CategoryAxis, CrossBetween, DateAxis,
    LabelAlignment, Orientation, Scaling, SeriesAxis, TickLabelPosition, TickMark,
    ValueAxis,
};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use std::io::Write;

/// Axis titles should read as chart annotations, not slide/chart titles.
/// `DrawingML` stores font sizes in hundredths of a point. An axis's
/// `title_font_size` (a chart-wide font size) replaces it.
const DEFAULT_AXIS_TITLE_FONT_SIZE_HUNDREDTHS: u32 = 900;

/// Serialize an axis.
pub fn serialize_axis<W: Write>(
    writer: &mut Writer<W>,
    axis: &Axis,
) -> Result<(), String> {
    match axis {
        Axis::Category(cat_ax) => serialize_category_axis(writer, cat_ax),
        Axis::Value(val_ax) => serialize_value_axis(writer, val_ax),
        Axis::Date(date_ax) => serialize_date_axis(writer, date_ax),
        Axis::Series(ser_ax) => serialize_series_axis(writer, ser_ax),
    }
}

/// Serialize category axis.
fn serialize_category_axis<W: Write>(
    writer: &mut Writer<W>,
    ax: &CategoryAxis,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:catAx")))
        .map_err(|e| format!("Failed to write catAx start: {e}"))?;

    // c:axId
    write_int_val(writer, b"c:axId", i64::from(ax.id))?;

    // c:scaling
    serialize_scaling(writer, &ax.scaling)?;

    // c:delete
    write_bool_val(writer, b"c:delete", ax.delete)?;

    // c:axPos
    serialize_axis_position(writer, ax.position)?;

    // c:title
    if let Some(ref title) = ax.title {
        serialize_axis_title(writer, title, ax.title_font_size)?;
    }

    // c:numFmt
    if let Some(ref num_fmt) = ax.number_format {
        let mut elem = BytesStart::new("c:numFmt");
        elem.push_attribute(("formatCode", num_fmt.format_code.as_str()));
        elem.push_attribute((
            "sourceLinked",
            if num_fmt.source_linked { "1" } else { "0" },
        ));
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write numFmt: {e}"))?;
    }

    // c:majorTickMark
    serialize_tick_mark(writer, "c:majorTickMark", ax.major_tick_mark)?;

    // c:minorTickMark
    serialize_tick_mark(writer, "c:minorTickMark", ax.minor_tick_mark)?;

    // c:tickLblPos
    serialize_tick_label_pos(writer, ax.tick_lbl_pos)?;

    // c:crossAx
    write_int_val(writer, b"c:crossAx", i64::from(ax.cross_ax))?;

    // c:crosses
    serialize_crosses(writer, ax.crosses)?;

    // c:auto
    write_bool_val(writer, b"c:auto", ax.auto)?;

    // c:lblAlgn
    let align_val = match ax.lbl_algn {
        LabelAlignment::Center => "ctr",
        LabelAlignment::Left => "l",
        LabelAlignment::Right => "r",
    };
    write_empty_element(writer, b"c:lblAlgn", &[("val", align_val)])?;

    // c:lblOffset
    write_int_val(writer, b"c:lblOffset", i64::from(ax.lbl_offset))?;

    // c:noMultiLvlLbl
    if ax.no_multi_lvl_lbl {
        write_bool_val(writer, b"c:noMultiLvlLbl", true)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:catAx")))
        .map_err(|e| format!("Failed to write catAx end: {e}"))?;

    Ok(())
}

/// Serialize value axis.
fn serialize_value_axis<W: Write>(
    writer: &mut Writer<W>,
    ax: &ValueAxis,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:valAx")))
        .map_err(|e| format!("Failed to write valAx start: {e}"))?;

    // c:axId
    write_int_val(writer, b"c:axId", i64::from(ax.id))?;

    // c:scaling
    serialize_scaling(writer, &ax.scaling)?;

    // c:delete
    write_bool_val(writer, b"c:delete", ax.delete)?;

    // c:axPos
    serialize_axis_position(writer, ax.position)?;

    // c:majorGridlines
    if ax.major_gridlines {
        writer
            .write_event(Event::Empty(BytesStart::new("c:majorGridlines")))
            .map_err(|e| format!("Failed to write majorGridlines: {e}"))?;
    }

    // c:title
    if let Some(ref title) = ax.title {
        serialize_axis_title(writer, title, ax.title_font_size)?;
    }

    // c:numFmt
    if let Some(ref num_fmt) = ax.number_format {
        let mut elem = BytesStart::new("c:numFmt");
        elem.push_attribute(("formatCode", num_fmt.format_code.as_str()));
        elem.push_attribute((
            "sourceLinked",
            if num_fmt.source_linked { "1" } else { "0" },
        ));
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write numFmt: {e}"))?;
    }

    // c:majorTickMark
    serialize_tick_mark(writer, "c:majorTickMark", ax.major_tick_mark)?;

    // c:minorTickMark
    serialize_tick_mark(writer, "c:minorTickMark", ax.minor_tick_mark)?;

    // c:tickLblPos
    serialize_tick_label_pos(writer, ax.tick_lbl_pos)?;

    // c:crossAx
    write_int_val(writer, b"c:crossAx", i64::from(ax.cross_ax))?;

    // c:crosses
    serialize_crosses(writer, ax.crosses)?;

    // c:crossBetween
    let cross_between = match ax.cross_between {
        CrossBetween::MidCat => "midCat",
        CrossBetween::Between => "between",
    };
    write_empty_element(writer, b"c:crossBetween", &[("val", cross_between)])?;

    // c:majorUnit
    if let Some(major) = ax.major_unit {
        write_float_val(writer, b"c:majorUnit", major)?;
    }

    // c:minorUnit
    if let Some(minor) = ax.minor_unit {
        write_float_val(writer, b"c:minorUnit", minor)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:valAx")))
        .map_err(|e| format!("Failed to write valAx end: {e}"))?;

    Ok(())
}

/// Serialize date axis.
fn serialize_date_axis<W: Write>(
    writer: &mut Writer<W>,
    ax: &DateAxis,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:dateAx")))
        .map_err(|e| format!("Failed to write dateAx start: {e}"))?;

    write_int_val(writer, b"c:axId", i64::from(ax.id))?;
    serialize_scaling(writer, &ax.scaling)?;
    write_bool_val(writer, b"c:delete", ax.delete)?;
    serialize_axis_position(writer, ax.position)?;

    if let Some(ref num_fmt) = ax.number_format {
        let mut elem = BytesStart::new("c:numFmt");
        elem.push_attribute(("formatCode", num_fmt.format_code.as_str()));
        elem.push_attribute((
            "sourceLinked",
            if num_fmt.source_linked { "1" } else { "0" },
        ));
        writer
            .write_event(Event::Empty(elem))
            .map_err(|e| format!("Failed to write numFmt: {e}"))?;
    }

    serialize_tick_mark(writer, "c:majorTickMark", ax.major_tick_mark)?;
    serialize_tick_mark(writer, "c:minorTickMark", ax.minor_tick_mark)?;
    serialize_tick_label_pos(writer, ax.tick_lbl_pos)?;

    write_int_val(writer, b"c:crossAx", i64::from(ax.cross_ax))?;
    serialize_crosses(writer, ax.crosses)?;

    write_bool_val(writer, b"c:auto", ax.auto)?;
    write_int_val(writer, b"c:lblOffset", i64::from(ax.lbl_offset))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:dateAx")))
        .map_err(|e| format!("Failed to write dateAx end: {e}"))?;

    Ok(())
}

/// Serialize series axis.
fn serialize_series_axis<W: Write>(
    writer: &mut Writer<W>,
    ax: &SeriesAxis,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:serAx")))
        .map_err(|e| format!("Failed to write serAx start: {e}"))?;

    write_int_val(writer, b"c:axId", i64::from(ax.id))?;
    serialize_scaling(writer, &ax.scaling)?;
    write_bool_val(writer, b"c:delete", ax.delete)?;
    serialize_axis_position(writer, ax.position)?;

    serialize_tick_mark(writer, "c:majorTickMark", ax.major_tick_mark)?;
    serialize_tick_mark(writer, "c:minorTickMark", ax.minor_tick_mark)?;
    serialize_tick_label_pos(writer, ax.tick_lbl_pos)?;

    write_int_val(writer, b"c:crossAx", i64::from(ax.cross_ax))?;
    serialize_crosses(writer, ax.crosses)?;

    writer
        .write_event(Event::End(BytesEnd::new("c:serAx")))
        .map_err(|e| format!("Failed to write serAx end: {e}"))?;

    Ok(())
}

/// Serialize scaling.
fn serialize_scaling<W: Write>(
    writer: &mut Writer<W>,
    scaling: &Scaling,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:scaling")))
        .map_err(|e| format!("Failed to write scaling start: {e}"))?;

    // c:orientation
    let orientation_val = match scaling.orientation {
        Orientation::MinMax => "minMax",
        Orientation::MaxMin => "maxMin",
    };
    write_empty_element(writer, b"c:orientation", &[("val", orientation_val)])?;

    // c:max
    if let Some(max) = scaling.max {
        write_float_val(writer, b"c:max", max)?;
    }

    // c:min
    if let Some(min) = scaling.min {
        write_float_val(writer, b"c:min", min)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:scaling")))
        .map_err(|e| format!("Failed to write scaling end: {e}"))?;

    Ok(())
}

/// Serialize axis position.
fn serialize_axis_position<W: Write>(
    writer: &mut Writer<W>,
    pos: AxisPosition,
) -> Result<(), String> {
    let pos_val = match pos {
        AxisPosition::Bottom => "b",
        AxisPosition::Left => "l",
        AxisPosition::Right => "r",
        AxisPosition::Top => "t",
    };
    write_empty_element(writer, b"c:axPos", &[("val", pos_val)])
}

/// Serialize tick mark.
fn serialize_tick_mark<W: Write>(
    writer: &mut Writer<W>,
    elem_name: &str,
    tick: TickMark,
) -> Result<(), String> {
    let tick_val = match tick {
        TickMark::None => "none",
        TickMark::In => "in",
        TickMark::Out => "out",
        TickMark::Cross => "cross",
    };
    write_empty_element(writer, elem_name.as_bytes(), &[("val", tick_val)])
}

/// Serialize tick label position.
fn serialize_tick_label_pos<W: Write>(
    writer: &mut Writer<W>,
    pos: TickLabelPosition,
) -> Result<(), String> {
    let pos_val = match pos {
        TickLabelPosition::High => "high",
        TickLabelPosition::Low => "low",
        TickLabelPosition::NextTo => "nextTo",
        TickLabelPosition::None => "none",
    };
    write_empty_element(writer, b"c:tickLblPos", &[("val", pos_val)])
}

/// Serialize crosses.
fn serialize_crosses<W: Write>(
    writer: &mut Writer<W>,
    crosses: AxisCrosses,
) -> Result<(), String> {
    let crosses_val = match crosses {
        AxisCrosses::AutoZero => "autoZero",
        AxisCrosses::Min => "min",
        AxisCrosses::Max => "max",
    };
    write_empty_element(writer, b"c:crosses", &[("val", crosses_val)])
}

/// Serialize axis title.
fn serialize_axis_title<W: Write>(
    writer: &mut Writer<W>,
    title: &str,
    font_size: Option<u32>,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:title")))
        .map_err(|e| format!("Failed to write title start: {e}"))?;

    // c:tx (title text)
    writer
        .write_event(Event::Start(BytesStart::new("c:tx")))
        .map_err(|e| format!("Failed to write tx start: {e}"))?;

    // c:rich (rich text)
    writer
        .write_event(Event::Start(BytesStart::new("c:rich")))
        .map_err(|e| format!("Failed to write rich start: {e}"))?;

    // a:bodyPr
    writer
        .write_event(Event::Empty(BytesStart::new("a:bodyPr")))
        .map_err(|e| format!("Failed to write bodyPr: {e}"))?;

    // a:lstStyle
    writer
        .write_event(Event::Empty(BytesStart::new("a:lstStyle")))
        .map_err(|e| format!("Failed to write lstStyle: {e}"))?;

    // a:p (paragraph)
    writer
        .write_event(Event::Start(BytesStart::new("a:p")))
        .map_err(|e| format!("Failed to write p start: {e}"))?;

    // a:r (text run)
    writer
        .write_event(Event::Start(BytesStart::new("a:r")))
        .map_err(|e| format!("Failed to write r start: {e}"))?;

    // DrawingML's font sizes run from 1 to 4000 pt.
    let size = font_size
        .unwrap_or(DEFAULT_AXIS_TITLE_FONT_SIZE_HUNDREDTHS)
        .clamp(100, 400_000)
        .to_string();
    let mut run_props = BytesStart::new("a:rPr");
    run_props.push_attribute(("sz", size.as_str()));
    writer
        .write_event(Event::Empty(run_props))
        .map_err(|e| format!("Failed to write title run properties: {e}"))?;

    // a:t (text)
    write_element_with_text(writer, b"a:t", title)?;

    writer
        .write_event(Event::End(BytesEnd::new("a:r")))
        .map_err(|e| format!("Failed to write r end: {e}"))?;

    writer
        .write_event(Event::End(BytesEnd::new("a:p")))
        .map_err(|e| format!("Failed to write p end: {e}"))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:rich")))
        .map_err(|e| format!("Failed to write rich end: {e}"))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:tx")))
        .map_err(|e| format!("Failed to write tx end: {e}"))?;

    // c:overlay
    write_bool_val(writer, b"c:overlay", false)?;

    writer
        .write_event(Event::End(BytesEnd::new("c:title")))
        .map_err(|e| format!("Failed to write title end: {e}"))?;

    Ok(())
}
