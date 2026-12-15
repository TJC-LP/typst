//! Series and data point serialization.

use super::{write_bool_val, write_empty_element, write_int_val};
use crate::ast::{
    AreaChart, AxisData, BubbleChart, BubbleSizeRepresents, DataLabel,
    DataLabelNumberFormat, DataLabelPosition, DataLabelText, DataLabels, DoughnutChart,
    Grouping, Marker, MarkerSymbol, NumericData, PieChart, RadarChart, RadarStyle,
    ScatterChart, ScatterStyle, Series, SeriesText, StockChart, StringLiteral,
    SurfaceChart,
};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use std::io::Write;

/// Which `CT_*Ser` schema type a `c:ser` element is serialized as.
///
/// The `Series` AST is shared by every chart type, but the OOXML schema
/// defines a distinct series type per chart, and only `CT_BarSer` and
/// `CT_BubbleSer` accept `c:invertIfNegative`. Callers pass the kind so the
/// shared serializer emits that element exactly where (and only where) it is
/// valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesKind {
    /// `CT_BarSer` — bar/column charts, including the stacked-bar encodings
    /// used by waterfall and range-bar charts.
    Bar,
    /// `CT_BubbleSer`.
    Bubble,
    /// Every other series type (line, pie, doughnut, area, scatter, radar,
    /// stock, surface); `c:invertIfNegative` is not allowed.
    Other,
}

/// Serialize a data series.
pub fn serialize_series<W: Write>(
    writer: &mut Writer<W>,
    series: &Series,
    kind: SeriesKind,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:ser")))
        .map_err(|e| format!("Failed to write ser start: {e}"))?;

    // c:idx
    write_int_val(writer, b"c:idx", i64::from(series.idx))?;

    // c:order
    write_int_val(writer, b"c:order", i64::from(series.order))?;

    // c:tx (series name)
    if let Some(ref tx) = series.tx {
        serialize_series_text(writer, tx)?;
    }

    // c:spPr (shape properties)
    if let Some(ref sp_pr) = series.shape_properties {
        super::style::serialize_shape_properties(writer, sp_pr)?;
    }

    // c:invertIfNegative — directly after c:spPr per CT_BarSer/CT_BubbleSer.
    // PowerPoint treats a *missing* element on a bar series as "invert", which
    // paints negative bars white with a black outline. Excel always
    // writes an explicit value on bar series, so bar series always emit one.
    match kind {
        SeriesKind::Bar => {
            write_bool_val(writer, b"c:invertIfNegative", series.invert_if_negative)?;
        }
        SeriesKind::Bubble if series.invert_if_negative => {
            write_bool_val(writer, b"c:invertIfNegative", true)?;
        }
        SeriesKind::Bubble | SeriesKind::Other => {}
    }

    // c:marker
    if let Some(ref marker) = series.marker {
        serialize_marker(writer, marker)?;
    }

    // c:dPt (per-point formatting, e.g., pie slice colors)
    serialize_data_points(writer, series)?;

    // c:dLbls (per-series data labels; override chart-level defaults).
    // Used by waterfall/range-bar charts to label only visible series.
    if let Some(ref dlbls) = series.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    // c:cat (categories)
    if let Some(ref cat) = series.cat {
        serialize_axis_data(writer, cat, "c:cat")?;
    }

    // c:val (values)
    if let Some(ref val) = series.val {
        serialize_numeric_data(writer, val, "c:val")?;
    }

    // c:xVal (for scatter)
    if let Some(ref x_val) = series.x_val {
        serialize_numeric_data(writer, x_val, "c:xVal")?;
    }

    // c:yVal (for scatter)
    if let Some(ref y_val) = series.y_val {
        serialize_numeric_data(writer, y_val, "c:yVal")?;
    }

    // c:bubbleSize (for bubble)
    if let Some(ref bubble_size) = series.bubble_size {
        serialize_numeric_data(writer, bubble_size, "c:bubbleSize")?;
    }

    // c:smooth
    if let Some(smooth) = series.smooth {
        write_bool_val(writer, b"c:smooth", smooth)?;
    }

    // c:explosion (for pie)
    if let Some(explosion) = series.explosion {
        write_int_val(writer, b"c:explosion", i64::from(explosion))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:ser")))
        .map_err(|e| format!("Failed to write ser end: {e}"))?;

    Ok(())
}

/// Serialize per-point formatting entries (`c:dPt`).
///
/// Children follow the `CT_DPt` sequence: `idx`, `invertIfNegative`,
/// (`marker`, `bubble3D`: not serialized), `explosion`, `spPr`. A bar
/// chart's point carries an explicit `invertIfNegative` for the same reason
/// its series does; `None` omits it, as pie points do.
fn serialize_data_points<W: Write>(
    writer: &mut Writer<W>,
    series: &Series,
) -> Result<(), String> {
    for dp in &series.data_points {
        writer
            .write_event(Event::Start(BytesStart::new("c:dPt")))
            .map_err(|e| format!("Failed to write dPt start: {e}"))?;
        write_int_val(writer, b"c:idx", i64::from(dp.idx))?;
        if let Some(invert) = dp.invert_if_negative {
            write_bool_val(writer, b"c:invertIfNegative", invert)?;
        }
        if let Some(explosion) = dp.explosion {
            write_int_val(writer, b"c:explosion", i64::from(explosion))?;
        }
        if let Some(ref sp_pr) = dp.shape_properties {
            super::style::serialize_shape_properties(writer, sp_pr)?;
        }
        writer
            .write_event(Event::End(BytesEnd::new("c:dPt")))
            .map_err(|e| format!("Failed to write dPt end: {e}"))?;
    }

    Ok(())
}

/// Serialize series text (name).
fn serialize_series_text<W: Write>(
    writer: &mut Writer<W>,
    tx: &SeriesText,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:tx")))
        .map_err(|e| format!("Failed to write tx start: {e}"))?;

    match tx {
        SeriesText::Value(text) => {
            // c:v (literal value)
            super::write_element_with_text(writer, b"c:v", text)?;
        }
        SeriesText::Reference(str_ref) => {
            // c:strRef
            writer
                .write_event(Event::Start(BytesStart::new("c:strRef")))
                .map_err(|e| format!("Failed to write strRef start: {e}"))?;

            // c:f (formula)
            super::write_element_with_text(writer, b"c:f", &str_ref.formula)?;

            // c:strCache
            writer
                .write_event(Event::Start(BytesStart::new("c:strCache")))
                .map_err(|e| format!("Failed to write strCache start: {e}"))?;

            // c:ptCount
            write_int_val(writer, b"c:ptCount", i64::from(str_ref.cache.pt_count))?;

            // c:pt elements
            for pt in &str_ref.cache.points {
                let idx_str = pt.idx.to_string();
                let mut elem = BytesStart::new("c:pt");
                elem.push_attribute(("idx", idx_str.as_str()));
                writer
                    .write_event(Event::Start(elem))
                    .map_err(|e| format!("Failed to write pt start: {e}"))?;

                super::write_element_with_text(writer, b"c:v", &pt.value)?;

                writer
                    .write_event(Event::End(BytesEnd::new("c:pt")))
                    .map_err(|e| format!("Failed to write pt end: {e}"))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("c:strCache")))
                .map_err(|e| format!("Failed to write strCache end: {e}"))?;

            writer
                .write_event(Event::End(BytesEnd::new("c:strRef")))
                .map_err(|e| format!("Failed to write strRef end: {e}"))?;
        }
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:tx")))
        .map_err(|e| format!("Failed to write tx end: {e}"))?;

    Ok(())
}

/// Serialize axis data (categories).
fn serialize_axis_data<W: Write>(
    writer: &mut Writer<W>,
    data: &AxisData,
    elem_name: &str,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(elem_name)))
        .map_err(|e| format!("Failed to write {elem_name} start: {e}"))?;

    match data {
        AxisData::StringRef(str_ref) => {
            writer
                .write_event(Event::Start(BytesStart::new("c:strRef")))
                .map_err(|e| format!("Failed to write strRef start: {e}"))?;

            super::write_element_with_text(writer, b"c:f", &str_ref.formula)?;

            writer
                .write_event(Event::Start(BytesStart::new("c:strCache")))
                .map_err(|e| format!("Failed to write strCache start: {e}"))?;

            write_int_val(writer, b"c:ptCount", i64::from(str_ref.cache.pt_count))?;

            for pt in &str_ref.cache.points {
                let idx_str = pt.idx.to_string();
                let mut elem = BytesStart::new("c:pt");
                elem.push_attribute(("idx", idx_str.as_str()));
                writer
                    .write_event(Event::Start(elem))
                    .map_err(|e| format!("Failed to write pt start: {e}"))?;

                super::write_element_with_text(writer, b"c:v", &pt.value)?;

                writer
                    .write_event(Event::End(BytesEnd::new("c:pt")))
                    .map_err(|e| format!("Failed to write pt end: {e}"))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("c:strCache")))
                .map_err(|e| format!("Failed to write strCache end: {e}"))?;

            writer
                .write_event(Event::End(BytesEnd::new("c:strRef")))
                .map_err(|e| format!("Failed to write strRef end: {e}"))?;
        }
        AxisData::NumRef(num_ref) => {
            serialize_num_ref(writer, &num_ref.formula, &num_ref.cache)?;
        }
        AxisData::StringLit(lit) => {
            serialize_str_lit(writer, lit)?;
        }
        AxisData::MultiLvlStrRef(multi) => {
            writer
                .write_event(Event::Start(BytesStart::new("c:multiLvlStrRef")))
                .map_err(|e| format!("Failed to write multiLvlStrRef start: {e}"))?;

            super::write_element_with_text(writer, b"c:f", &multi.formula)?;

            // Serialize multi-level cache (simplified)
            writer
                .write_event(Event::Start(BytesStart::new("c:multiLvlStrCache")))
                .map_err(|e| format!("Failed to write multiLvlStrCache start: {e}"))?;

            write_int_val(writer, b"c:ptCount", i64::from(multi.cache.pt_count))?;

            writer
                .write_event(Event::End(BytesEnd::new("c:multiLvlStrCache")))
                .map_err(|e| format!("Failed to write multiLvlStrCache end: {e}"))?;

            writer
                .write_event(Event::End(BytesEnd::new("c:multiLvlStrRef")))
                .map_err(|e| format!("Failed to write multiLvlStrRef end: {e}"))?;
        }
    }

    writer
        .write_event(Event::End(BytesEnd::new(elem_name)))
        .map_err(|e| format!("Failed to write {elem_name} end: {e}"))?;

    Ok(())
}

/// Serialize numeric data.
fn serialize_numeric_data<W: Write>(
    writer: &mut Writer<W>,
    data: &NumericData,
    elem_name: &str,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(elem_name)))
        .map_err(|e| format!("Failed to write {elem_name} start: {e}"))?;

    match data {
        NumericData::Reference(num_ref) => {
            serialize_num_ref(writer, &num_ref.formula, &num_ref.cache)?;
        }
        NumericData::Literal(lit) => {
            writer
                .write_event(Event::Start(BytesStart::new("c:numLit")))
                .map_err(|e| format!("Failed to write numLit start: {e}"))?;

            if let Some(ref fmt) = lit.format_code {
                super::write_element_with_text(writer, b"c:formatCode", fmt)?;
            }

            write_int_val(writer, b"c:ptCount", i64::from(lit.pt_count))?;

            for pt in &lit.points {
                let idx_str = pt.idx.to_string();
                let mut elem = BytesStart::new("c:pt");
                elem.push_attribute(("idx", idx_str.as_str()));
                writer
                    .write_event(Event::Start(elem))
                    .map_err(|e| format!("Failed to write pt start: {e}"))?;

                super::write_element_with_text(writer, b"c:v", &pt.value.to_string())?;

                writer
                    .write_event(Event::End(BytesEnd::new("c:pt")))
                    .map_err(|e| format!("Failed to write pt end: {e}"))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("c:numLit")))
                .map_err(|e| format!("Failed to write numLit end: {e}"))?;
        }
    }

    writer
        .write_event(Event::End(BytesEnd::new(elem_name)))
        .map_err(|e| format!("Failed to write {elem_name} end: {e}"))?;

    Ok(())
}

/// Serialize inline string literal (c:strLit) — no external workbook reference.
fn serialize_str_lit<W: Write>(
    writer: &mut Writer<W>,
    lit: &StringLiteral,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:strLit")))
        .map_err(|e| format!("Failed to write strLit start: {e}"))?;

    write_int_val(writer, b"c:ptCount", i64::from(lit.pt_count))?;

    for pt in &lit.points {
        let idx_str = pt.idx.to_string();
        let mut elem = BytesStart::new("c:pt");
        elem.push_attribute(("idx", idx_str.as_str()));
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write pt start: {e}"))?;
        super::write_element_with_text(writer, b"c:v", &pt.value)?;
        writer
            .write_event(Event::End(BytesEnd::new("c:pt")))
            .map_err(|e| format!("Failed to write pt end: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:strLit")))
        .map_err(|e| format!("Failed to write strLit end: {e}"))?;

    Ok(())
}

/// Serialize numeric reference.
fn serialize_num_ref<W: Write>(
    writer: &mut Writer<W>,
    formula: &str,
    cache: &crate::ast::NumericCache,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:numRef")))
        .map_err(|e| format!("Failed to write numRef start: {e}"))?;

    super::write_element_with_text(writer, b"c:f", formula)?;

    writer
        .write_event(Event::Start(BytesStart::new("c:numCache")))
        .map_err(|e| format!("Failed to write numCache start: {e}"))?;

    if let Some(ref fmt) = cache.format_code {
        super::write_element_with_text(writer, b"c:formatCode", fmt)?;
    }

    write_int_val(writer, b"c:ptCount", i64::from(cache.pt_count))?;

    for pt in &cache.points {
        let idx_str = pt.idx.to_string();
        let mut elem = BytesStart::new("c:pt");
        elem.push_attribute(("idx", idx_str.as_str()));
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write pt start: {e}"))?;

        super::write_element_with_text(writer, b"c:v", &pt.value.to_string())?;

        writer
            .write_event(Event::End(BytesEnd::new("c:pt")))
            .map_err(|e| format!("Failed to write pt end: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:numCache")))
        .map_err(|e| format!("Failed to write numCache end: {e}"))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:numRef")))
        .map_err(|e| format!("Failed to write numRef end: {e}"))?;

    Ok(())
}

/// Serialize marker.
fn serialize_marker<W: Write>(
    writer: &mut Writer<W>,
    marker: &Marker,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:marker")))
        .map_err(|e| format!("Failed to write marker start: {e}"))?;

    // c:symbol
    let symbol_val = match marker.symbol {
        MarkerSymbol::Circle => "circle",
        MarkerSymbol::Diamond => "diamond",
        MarkerSymbol::Square => "square",
        MarkerSymbol::Triangle => "triangle",
        MarkerSymbol::X => "x",
        MarkerSymbol::Star => "star",
        MarkerSymbol::Plus => "plus",
        MarkerSymbol::Dash => "dash",
        MarkerSymbol::Dot => "dot",
        MarkerSymbol::Picture => "picture",
        MarkerSymbol::Auto => "auto",
        MarkerSymbol::None => "none",
    };
    write_empty_element(writer, b"c:symbol", &[("val", symbol_val)])?;

    // c:size
    if let Some(size) = marker.size {
        write_int_val(writer, b"c:size", i64::from(size))?;
    }

    // c:spPr
    if let Some(ref sp_pr) = marker.shape_properties {
        super::style::serialize_shape_properties(writer, sp_pr)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:marker")))
        .map_err(|e| format!("Failed to write marker end: {e}"))?;

    Ok(())
}

/// Serialize data labels.
pub fn serialize_data_labels<W: Write>(
    writer: &mut Writer<W>,
    dlbls: &DataLabels,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:dLbls")))
        .map_err(|e| format!("Failed to write dLbls start: {e}"))?;

    // Per-point overrides come first: the CT_DLbls schema sequence requires
    // every c:dLbl before numFmt/spPr/txPr/dLblPos/show*.
    for data_label in &dlbls.data_label {
        serialize_data_label(writer, data_label)?;
    }

    if let Some(ref num_fmt) = dlbls.number_format {
        serialize_data_label_number_format(writer, num_fmt)?;
    }

    // c:txPr (text properties for label font color, size, etc.)
    if let Some(ref tx_pr) = dlbls.text_properties {
        super::style::serialize_text_properties(writer, tx_pr)?;
    }

    if let Some(pos) = data_label_position_value(dlbls.position) {
        write_empty_element(writer, b"c:dLblPos", &[("val", pos)])?;
    }

    // c:showLegendKey
    write_bool_val(writer, b"c:showLegendKey", dlbls.show_legend_key)?;

    // c:showVal
    write_bool_val(writer, b"c:showVal", dlbls.show_val)?;

    // c:showCatName
    write_bool_val(writer, b"c:showCatName", dlbls.show_cat_name)?;

    // c:showSerName
    write_bool_val(writer, b"c:showSerName", dlbls.show_ser_name)?;

    // c:showPercent
    write_bool_val(writer, b"c:showPercent", dlbls.show_percent)?;

    // c:showBubbleSize
    write_bool_val(writer, b"c:showBubbleSize", dlbls.show_bubble_size)?;

    // c:showLeaderLines
    if dlbls.show_leader_lines {
        write_bool_val(writer, b"c:showLeaderLines", true)?;
    }

    if let Some(ref separator) = dlbls.separator {
        writer
            .write_event(Event::Start(BytesStart::new("c:separator")))
            .map_err(|e| format!("Failed to write separator start: {e}"))?;
        writer
            .write_event(Event::Text(BytesText::new(separator)))
            .map_err(|e| format!("Failed to write separator text: {e}"))?;
        writer
            .write_event(Event::End(BytesEnd::new("c:separator")))
            .map_err(|e| format!("Failed to write separator end: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:dLbls")))
        .map_err(|e| format!("Failed to write dLbls end: {e}"))?;

    Ok(())
}

/// `c:dLblPos` value for a label position, or `None` to omit the element.
///
/// `BestFit` is omitted: it is only valid for pie/doughnut charts and causes
/// a repair dialog on bar/line charts. Omitting it lets `PowerPoint` choose
/// the chart-type-appropriate default.
const fn data_label_position_value(position: DataLabelPosition) -> Option<&'static str> {
    match position {
        DataLabelPosition::BestFit => None,
        DataLabelPosition::Bottom => Some("b"),
        DataLabelPosition::Center => Some("ctr"),
        DataLabelPosition::InsideBase => Some("inBase"),
        DataLabelPosition::InsideEnd => Some("inEnd"),
        DataLabelPosition::Left => Some("l"),
        DataLabelPosition::OutsideEnd => Some("outEnd"),
        DataLabelPosition::Right => Some("r"),
        DataLabelPosition::Top => Some("t"),
    }
}

/// Serialize a data label `c:numFmt`.
fn serialize_data_label_number_format<W: Write>(
    writer: &mut Writer<W>,
    num_fmt: &DataLabelNumberFormat,
) -> Result<(), String> {
    let mut elem = BytesStart::new("c:numFmt");
    elem.push_attribute(("formatCode", num_fmt.format_code.as_str()));
    elem.push_attribute(("sourceLinked", if num_fmt.source_linked { "1" } else { "0" }));
    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write numFmt: {e}"))?;
    Ok(())
}

/// Serialize an individual `<c:dLbl>` override.
///
/// `CT_DLbl` is either `(idx, delete)` or `(idx, <override group>)`:
///
/// - A deleted label (`delete: Some(true)`) carries ONLY idx + delete — any
///   other child makes `PowerPoint` offer to repair the file — so every
///   other field is ignored for it (chart-level `label-skip`).
/// - Otherwise the override group is written in schema order: `layout`,
///   `tx`, `numFmt`, `spPr`, `txPr`, `dLblPos`, the six `show*` flags and
///   `separator`, each only when set. A `tx` holding `c:rich` text is a
///   static label: `PowerPoint` draws that text instead of the value,
///   as long as one `show*` flag is on.
///
/// An override that sets nothing is rejected instead of serializing an empty
/// group.
fn serialize_data_label<W: Write>(
    writer: &mut Writer<W>,
    data_label: &DataLabel,
) -> Result<(), String> {
    let deleted = data_label.delete == Some(true);
    if !deleted && !data_label_has_overrides(data_label) {
        return Err(format!(
            "Empty c:dLbl override for data point {}: a label override must \
             delete the label or set at least one property",
            data_label.idx
        ));
    }

    writer
        .write_event(Event::Start(BytesStart::new("c:dLbl")))
        .map_err(|e| format!("Failed to write dLbl start: {e}"))?;
    write_empty_element(
        writer,
        b"c:idx",
        &[("val", data_label.idx.to_string().as_str())],
    )?;
    if deleted {
        write_bool_val(writer, b"c:delete", true)?;
    } else {
        serialize_data_label_override_group(writer, data_label)?;
    }
    writer
        .write_event(Event::End(BytesEnd::new("c:dLbl")))
        .map_err(|e| format!("Failed to write dLbl end: {e}"))?;

    Ok(())
}

/// Whether a non-deleted `c:dLbl` override sets any property.
const fn data_label_has_overrides(data_label: &DataLabel) -> bool {
    data_label.layout.is_some()
        || data_label.tx.is_some()
        || data_label.number_format.is_some()
        || data_label.shape_properties.is_some()
        || data_label.text_properties.is_some()
        || data_label.position.is_some()
        || data_label.show_legend_key.is_some()
        || data_label.show_val.is_some()
        || data_label.show_cat_name.is_some()
        || data_label.show_ser_name.is_some()
        || data_label.show_percent.is_some()
        || data_label.show_bubble_size.is_some()
        || data_label.separator.is_some()
}

/// Serialize the `Group_DLbl` children of a non-deleted `c:dLbl`.
fn serialize_data_label_override_group<W: Write>(
    writer: &mut Writer<W>,
    data_label: &DataLabel,
) -> Result<(), String> {
    if let Some(ref layout) = data_label.layout {
        super::chart::serialize_layout(writer, layout)?;
    }
    if let Some(ref tx) = data_label.tx {
        serialize_data_label_text(writer, tx)?;
    }
    if let Some(ref num_fmt) = data_label.number_format {
        serialize_data_label_number_format(writer, num_fmt)?;
    }
    if let Some(ref sp_pr) = data_label.shape_properties {
        super::style::serialize_shape_properties(writer, sp_pr)?;
    }
    if let Some(ref tx_pr) = data_label.text_properties {
        super::style::serialize_text_properties(writer, tx_pr)?;
    }
    if let Some(pos) = data_label.position.and_then(data_label_position_value) {
        write_empty_element(writer, b"c:dLblPos", &[("val", pos)])?;
    }
    for (name, flag) in [
        (b"c:showLegendKey".as_slice(), data_label.show_legend_key),
        (b"c:showVal".as_slice(), data_label.show_val),
        (b"c:showCatName".as_slice(), data_label.show_cat_name),
        (b"c:showSerName".as_slice(), data_label.show_ser_name),
        (b"c:showPercent".as_slice(), data_label.show_percent),
        (b"c:showBubbleSize".as_slice(), data_label.show_bubble_size),
    ] {
        if let Some(flag) = flag {
            write_bool_val(writer, name, flag)?;
        }
    }
    if let Some(ref separator) = data_label.separator {
        super::write_element_with_text(writer, b"c:separator", separator)?;
    }
    Ok(())
}

/// Serialize a data label's `c:tx`: static rich text or a string reference.
fn serialize_data_label_text<W: Write>(
    writer: &mut Writer<W>,
    tx: &DataLabelText,
) -> Result<(), String> {
    match tx {
        DataLabelText::Rich(rich) => {
            writer
                .write_event(Event::Start(BytesStart::new("c:tx")))
                .map_err(|e| format!("Failed to write tx start: {e}"))?;
            super::style::serialize_rich_text(writer, rich)?;
            writer
                .write_event(Event::End(BytesEnd::new("c:tx")))
                .map_err(|e| format!("Failed to write tx end: {e}"))?;
            Ok(())
        }
        // `CT_Tx` and `CT_SerTx` share the `c:strRef` form.
        DataLabelText::StrRef(str_ref) => {
            serialize_series_text(writer, &SeriesText::Reference(str_ref.clone()))
        }
    }
}

// ============================================================================
// Additional chart types
// ============================================================================

/// Serialize pie chart.
pub fn serialize_pie_chart<W: Write>(
    writer: &mut Writer<W>,
    pie: &PieChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:pieChart")))
        .map_err(|e| format!("Failed to write pieChart start: {e}"))?;

    write_bool_val(writer, b"c:varyColors", pie.vary_colors)?;

    for series in &pie.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = pie.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:firstSliceAng", i64::from(pie.first_slice_angle))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:pieChart")))
        .map_err(|e| format!("Failed to write pieChart end: {e}"))?;

    Ok(())
}

/// Serialize doughnut chart.
pub fn serialize_doughnut_chart<W: Write>(
    writer: &mut Writer<W>,
    doughnut: &DoughnutChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:doughnutChart")))
        .map_err(|e| format!("Failed to write doughnutChart start: {e}"))?;

    write_bool_val(writer, b"c:varyColors", doughnut.vary_colors)?;

    for series in &doughnut.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = doughnut.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:firstSliceAng", i64::from(doughnut.first_slice_angle))?;
    write_int_val(writer, b"c:holeSize", i64::from(doughnut.hole_size))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:doughnutChart")))
        .map_err(|e| format!("Failed to write doughnutChart end: {e}"))?;

    Ok(())
}

/// Serialize area chart.
pub fn serialize_area_chart<W: Write>(
    writer: &mut Writer<W>,
    area: &AreaChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:areaChart")))
        .map_err(|e| format!("Failed to write areaChart start: {e}"))?;

    let grouping_val = match area.grouping {
        Grouping::Stacked => "stacked",
        Grouping::PercentStacked => "percentStacked",
        Grouping::Standard | Grouping::Clustered => "standard",
    };
    write_empty_element(writer, b"c:grouping", &[("val", grouping_val)])?;

    write_bool_val(writer, b"c:varyColors", area.vary_colors)?;

    for series in &area.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = area.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:axId", i64::from(area.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(area.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:areaChart")))
        .map_err(|e| format!("Failed to write areaChart end: {e}"))?;

    Ok(())
}

/// Serialize scatter chart.
pub fn serialize_scatter_chart<W: Write>(
    writer: &mut Writer<W>,
    scatter: &ScatterChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:scatterChart")))
        .map_err(|e| format!("Failed to write scatterChart start: {e}"))?;

    let style_val = match scatter.scatter_style {
        ScatterStyle::LineMarker => "lineMarker",
        ScatterStyle::Line => "line",
        ScatterStyle::Marker => "marker",
        ScatterStyle::Smooth => "smooth",
        ScatterStyle::SmoothMarker => "smoothMarker",
    };
    write_empty_element(writer, b"c:scatterStyle", &[("val", style_val)])?;

    write_bool_val(writer, b"c:varyColors", scatter.vary_colors)?;

    for series in &scatter.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = scatter.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:axId", i64::from(scatter.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(scatter.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:scatterChart")))
        .map_err(|e| format!("Failed to write scatterChart end: {e}"))?;

    Ok(())
}

/// Serialize bubble chart.
pub fn serialize_bubble_chart<W: Write>(
    writer: &mut Writer<W>,
    bubble: &BubbleChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:bubbleChart")))
        .map_err(|e| format!("Failed to write bubbleChart start: {e}"))?;

    write_bool_val(writer, b"c:varyColors", bubble.vary_colors)?;

    for series in &bubble.series {
        serialize_series(writer, series, SeriesKind::Bubble)?;
    }

    if let Some(ref dlbls) = bubble.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_bool_val(writer, b"c:bubble3D", false)?;

    let size_repr = match bubble.size_represents {
        BubbleSizeRepresents::Area => "area",
        BubbleSizeRepresents::Width => "w",
    };
    write_empty_element(writer, b"c:sizeRepresents", &[("val", size_repr)])?;

    write_int_val(writer, b"c:bubbleScale", i64::from(bubble.bubble_scale))?;

    write_bool_val(writer, b"c:showNegBubbles", bubble.show_neg_bubbles)?;

    write_int_val(writer, b"c:axId", i64::from(bubble.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(bubble.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:bubbleChart")))
        .map_err(|e| format!("Failed to write bubbleChart end: {e}"))?;

    Ok(())
}

/// Serialize radar chart.
pub fn serialize_radar_chart<W: Write>(
    writer: &mut Writer<W>,
    radar: &RadarChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:radarChart")))
        .map_err(|e| format!("Failed to write radarChart start: {e}"))?;

    let style_val = match radar.radar_style {
        RadarStyle::Standard => "standard",
        RadarStyle::Marker => "marker",
        RadarStyle::Filled => "filled",
    };
    write_empty_element(writer, b"c:radarStyle", &[("val", style_val)])?;

    write_bool_val(writer, b"c:varyColors", radar.vary_colors)?;

    for series in &radar.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = radar.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:axId", i64::from(radar.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(radar.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:radarChart")))
        .map_err(|e| format!("Failed to write radarChart end: {e}"))?;

    Ok(())
}

/// Serialize stock chart.
pub fn serialize_stock_chart<W: Write>(
    writer: &mut Writer<W>,
    stock: &StockChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:stockChart")))
        .map_err(|e| format!("Failed to write stockChart start: {e}"))?;

    for series in &stock.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    if let Some(ref dlbls) = stock.data_labels {
        serialize_data_labels(writer, dlbls)?;
    }

    write_int_val(writer, b"c:axId", i64::from(stock.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(stock.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:stockChart")))
        .map_err(|e| format!("Failed to write stockChart end: {e}"))?;

    Ok(())
}

/// Serialize surface chart.
pub fn serialize_surface_chart<W: Write>(
    writer: &mut Writer<W>,
    surface: &SurfaceChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:surfaceChart")))
        .map_err(|e| format!("Failed to write surfaceChart start: {e}"))?;

    write_bool_val(writer, b"c:wireframe", surface.wireframe)?;

    for series in &surface.series {
        serialize_series(writer, series, SeriesKind::Other)?;
    }

    write_int_val(writer, b"c:axId", i64::from(surface.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(surface.axis_ids.1))?;
    write_int_val(writer, b"c:axId", i64::from(surface.axis_ids.2))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:surfaceChart")))
        .map_err(|e| format!("Failed to write surfaceChart end: {e}"))?;

    Ok(())
}
