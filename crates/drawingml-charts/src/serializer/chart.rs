//! `ChartSpace` and Chart serialization.

use super::series::SeriesKind;
use super::{ns, write_bool_val, write_empty_element, write_int_val};
use crate::ast::{
    BarChart, BarDirection, Chart, ChartKind, ChartSpace, ChartTitle, DisplayBlanksAs,
    Grouping, Layout, LayoutMode, LineChart, PlotArea,
};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use std::io::Write;

/// Serialize a `ChartSpace` to XML.
///
/// # Errors
///
/// Returns an error if writing chart XML to the output stream fails.
pub fn serialize_chart_space<W: Write>(
    writer: &mut Writer<W>,
    chart_space: &ChartSpace,
) -> Result<(), String> {
    // Start c:chartSpace with namespaces
    let mut elem = BytesStart::new("c:chartSpace");
    elem.push_attribute(("xmlns:c", ns::CHART));
    elem.push_attribute(("xmlns:a", ns::DRAWING_ML));
    elem.push_attribute(("xmlns:r", ns::RELATIONSHIPS));

    writer
        .write_event(Event::Start(elem))
        .map_err(|e| format!("Failed to write chartSpace start: {e}"))?;

    // c:date1904
    if chart_space.date1904 {
        write_bool_val(writer, b"c:date1904", true)?;
    }

    // c:lang
    if let Some(ref lang) = chart_space.lang {
        write_empty_element(writer, b"c:lang", &[("val", lang)])?;
    }

    // c:roundedCorners (omitted unless authored)
    if let Some(rounded) = chart_space.rounded_corners {
        write_bool_val(writer, b"c:roundedCorners", rounded)?;
    }

    // c:chart
    serialize_chart(writer, &chart_space.chart)?;

    // c:spPr (shape properties)
    if let Some(ref sp_pr) = chart_space.shape_properties {
        super::style::serialize_shape_properties(writer, sp_pr)?;
    }

    // c:txPr (text properties)
    if let Some(ref tx_pr) = chart_space.text_properties {
        super::style::serialize_text_properties(writer, tx_pr)?;
    }

    // c:externalData
    if let Some(ref ext_data) = chart_space.external_data {
        let mut elem = BytesStart::new("c:externalData");
        elem.push_attribute(("r:id", ext_data.id.as_str()));
        writer
            .write_event(Event::Start(elem))
            .map_err(|e| format!("Failed to write externalData: {e}"))?;

        if ext_data.auto_update {
            write_bool_val(writer, b"c:autoUpdate", true)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("c:externalData")))
            .map_err(|e| format!("Failed to write externalData end: {e}"))?;
    }

    // End c:chartSpace
    writer
        .write_event(Event::End(BytesEnd::new("c:chartSpace")))
        .map_err(|e| format!("Failed to write chartSpace end: {e}"))?;

    Ok(())
}

/// Serialize the Chart element.
fn serialize_chart<W: Write>(
    writer: &mut Writer<W>,
    chart: &Chart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:chart")))
        .map_err(|e| format!("Failed to write chart start: {e}"))?;

    // c:title
    if let Some(ref title) = chart.title {
        serialize_chart_title(writer, title)?;
    }

    // c:autoTitleDeleted
    if chart.auto_title_deleted {
        write_bool_val(writer, b"c:autoTitleDeleted", true)?;
    }

    // c:plotArea
    serialize_plot_area(writer, &chart.plot_area)?;

    // c:legend
    if let Some(ref legend) = chart.legend {
        super::style::serialize_legend(writer, legend)?;
    }

    // c:plotVisOnly
    if chart.plot_vis_only {
        write_bool_val(writer, b"c:plotVisOnly", true)?;
    }

    // c:dispBlanksAs
    let blanks_val = match chart.disp_blanks_as {
        DisplayBlanksAs::Gap => "gap",
        DisplayBlanksAs::Zero => "zero",
        DisplayBlanksAs::Span => "span",
    };
    write_empty_element(writer, b"c:dispBlanksAs", &[("val", blanks_val)])?;

    // c:showDLblsOverMax
    if chart.show_dlbls_over_max {
        write_bool_val(writer, b"c:showDLblsOverMax", true)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:chart")))
        .map_err(|e| format!("Failed to write chart end: {e}"))?;

    Ok(())
}

/// Serialize chart title.
fn serialize_chart_title<W: Write>(
    writer: &mut Writer<W>,
    title: &ChartTitle,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:title")))
        .map_err(|e| format!("Failed to write title start: {e}"))?;

    // c:tx (title text)
    if let Some(ref text) = title.text {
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

        // a:t (text)
        super::write_element_with_text(writer, b"a:t", text)?;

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
    }

    // c:layout
    if let Some(ref layout) = title.layout {
        serialize_layout(writer, layout)?;
    }

    // c:overlay
    write_bool_val(writer, b"c:overlay", title.overlay)?;

    writer
        .write_event(Event::End(BytesEnd::new("c:title")))
        .map_err(|e| format!("Failed to write title end: {e}"))?;

    Ok(())
}

/// Serialize layout element.
pub fn serialize_layout<W: Write>(
    writer: &mut Writer<W>,
    layout: &Layout,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:layout")))
        .map_err(|e| format!("Failed to write layout start: {e}"))?;

    // c:manualLayout
    if layout.x.is_some()
        || layout.y.is_some()
        || layout.w.is_some()
        || layout.h.is_some()
    {
        writer
            .write_event(Event::Start(BytesStart::new("c:manualLayout")))
            .map_err(|e| format!("Failed to write manualLayout start: {e}"))?;

        // c:layoutTarget
        let mode_val = match layout.mode {
            LayoutMode::Factor => "inner",
            LayoutMode::Edge => "outer",
        };
        write_empty_element(writer, b"c:layoutTarget", &[("val", mode_val)])?;

        // c:xMode, c:yMode, c:wMode, c:hMode
        write_empty_element(writer, b"c:xMode", &[("val", "edge")])?;
        write_empty_element(writer, b"c:yMode", &[("val", "edge")])?;

        if let Some(x) = layout.x {
            super::write_float_val(writer, b"c:x", x)?;
        }
        if let Some(y) = layout.y {
            super::write_float_val(writer, b"c:y", y)?;
        }
        if let Some(w) = layout.w {
            super::write_float_val(writer, b"c:w", w)?;
        }
        if let Some(h) = layout.h {
            super::write_float_val(writer, b"c:h", h)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("c:manualLayout")))
            .map_err(|e| format!("Failed to write manualLayout end: {e}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:layout")))
        .map_err(|e| format!("Failed to write layout end: {e}"))?;

    Ok(())
}

/// Serialize plot area.
fn serialize_plot_area<W: Write>(
    writer: &mut Writer<W>,
    plot_area: &PlotArea,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:plotArea")))
        .map_err(|e| format!("Failed to write plotArea start: {e}"))?;

    // c:layout
    if let Some(ref layout) = plot_area.layout {
        serialize_layout(writer, layout)?;
    } else {
        // Empty layout element is often required
        writer
            .write_event(Event::Empty(BytesStart::new("c:layout")))
            .map_err(|e| format!("Failed to write empty layout: {e}"))?;
    }

    // Chart types
    for chart_kind in &plot_area.charts {
        match chart_kind {
            ChartKind::Bar(bar) => serialize_bar_chart(writer, bar)?,
            ChartKind::Line(line) => serialize_line_chart(writer, line)?,
            ChartKind::Pie(pie) => super::series::serialize_pie_chart(writer, pie)?,
            ChartKind::Area(area) => super::series::serialize_area_chart(writer, area)?,
            ChartKind::Scatter(scatter) => {
                super::series::serialize_scatter_chart(writer, scatter)?;
            }
            ChartKind::Doughnut(doughnut) => {
                super::series::serialize_doughnut_chart(writer, doughnut)?;
            }
            ChartKind::Bubble(bubble) => {
                super::series::serialize_bubble_chart(writer, bubble)?;
            }
            ChartKind::Radar(radar) => {
                super::series::serialize_radar_chart(writer, radar)?;
            }
            ChartKind::Stock(stock) => {
                super::series::serialize_stock_chart(writer, stock)?;
            }
            ChartKind::Surface(surface) => {
                super::series::serialize_surface_chart(writer, surface)?;
            }
        }
    }

    // Axes
    for axis in &plot_area.axes {
        super::axis::serialize_axis(writer, axis)?;
    }

    // c:spPr
    if let Some(ref sp_pr) = plot_area.shape_properties {
        super::style::serialize_shape_properties(writer, sp_pr)?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("c:plotArea")))
        .map_err(|e| format!("Failed to write plotArea end: {e}"))?;

    Ok(())
}

/// Serialize bar chart.
fn serialize_bar_chart<W: Write>(
    writer: &mut Writer<W>,
    bar: &BarChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:barChart")))
        .map_err(|e| format!("Failed to write barChart start: {e}"))?;

    // c:barDir
    let dir_val = match bar.direction {
        BarDirection::Column => "col",
        BarDirection::Bar => "bar",
    };
    write_empty_element(writer, b"c:barDir", &[("val", dir_val)])?;

    // c:grouping
    let grouping_val = match bar.grouping {
        Grouping::Clustered => "clustered",
        Grouping::Stacked => "stacked",
        Grouping::PercentStacked => "percentStacked",
        Grouping::Standard => "standard",
    };
    write_empty_element(writer, b"c:grouping", &[("val", grouping_val)])?;

    // c:varyColors
    write_bool_val(writer, b"c:varyColors", bar.vary_colors)?;

    // c:ser (series)
    for series in &bar.series {
        super::series::serialize_series(writer, series, SeriesKind::Bar)?;
    }

    // c:dLbls (data labels)
    if let Some(ref dlbls) = bar.data_labels {
        super::series::serialize_data_labels(writer, dlbls)?;
    }

    // c:gapWidth
    write_int_val(writer, b"c:gapWidth", i64::from(bar.gap_width))?;

    // c:overlap
    write_int_val(writer, b"c:overlap", i64::from(bar.overlap))?;

    // c:axId (axis references)
    write_int_val(writer, b"c:axId", i64::from(bar.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(bar.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:barChart")))
        .map_err(|e| format!("Failed to write barChart end: {e}"))?;

    Ok(())
}

/// Serialize line chart.
fn serialize_line_chart<W: Write>(
    writer: &mut Writer<W>,
    line: &LineChart,
) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new("c:lineChart")))
        .map_err(|e| format!("Failed to write lineChart start: {e}"))?;

    // c:grouping
    let grouping_val = match line.grouping {
        Grouping::Stacked => "stacked",
        Grouping::PercentStacked => "percentStacked",
        Grouping::Standard | Grouping::Clustered => "standard", // Line charts don't have clustered
    };
    write_empty_element(writer, b"c:grouping", &[("val", grouping_val)])?;

    // c:varyColors
    write_bool_val(writer, b"c:varyColors", line.vary_colors)?;

    // c:ser (series)
    for series in &line.series {
        super::series::serialize_series(writer, series, SeriesKind::Other)?;
    }

    // c:dLbls (data labels)
    if let Some(ref dlbls) = line.data_labels {
        super::series::serialize_data_labels(writer, dlbls)?;
    }

    // c:marker
    write_bool_val(writer, b"c:marker", line.marker)?;

    // c:smooth
    write_bool_val(writer, b"c:smooth", line.smooth)?;

    // c:axId (axis references)
    write_int_val(writer, b"c:axId", i64::from(line.axis_ids.0))?;
    write_int_val(writer, b"c:axId", i64::from(line.axis_ids.1))?;

    writer
        .write_event(Event::End(BytesEnd::new("c:lineChart")))
        .map_err(|e| format!("Failed to write lineChart end: {e}"))?;

    Ok(())
}
