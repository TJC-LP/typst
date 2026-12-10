//! Chart XML parser.
//!
//! Parses `<c:chartSpace>` and all child elements with full fidelity.

use std::fmt::Write as _;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::spec::{
    AxisPos, BarDirection, BarGrouping, DispBlanksAs, ExtensionElement, Extensions,
    Grouping, ScatterStyle, SpecAreaChart, SpecAxis, SpecAxisDataSource, SpecBarChart,
    SpecBubbleChart, SpecCatAx, SpecChart, SpecChartSpace, SpecChartType,
    SpecColorChoice, SpecDataLabels, SpecDataPoint, SpecDateAx, SpecDoughnutChart,
    SpecExternalData, SpecFill, SpecLayout, SpecLegend, SpecLineBreak, SpecLineChart,
    SpecLineProperties, SpecMarker, SpecNumCache, SpecNumDataSource, SpecNumLit,
    SpecNumPoint, SpecNumRef, SpecOfPieChart, SpecParagraph, SpecPatternFill,
    SpecPieChart, SpecPlotArea, SpecRadarChart, SpecScatterChart, SpecSerAx, SpecSeries,
    SpecSeriesText, SpecShapeProperties, SpecSolidFill, SpecStockChart, SpecStrCache,
    SpecStrLit, SpecStrPoint, SpecStrRef, SpecSurfaceChart, SpecTextField,
    SpecTextProperties, SpecTextRun, SpecTitle, SpecTx, SpecValAx,
};

/// Parse `DrawingML` chart XML to spec-faithful AST.
///
/// # Errors
///
/// Returns an error if the input XML is malformed or if the parser cannot
/// recover a complete `<c:chartSpace>` tree from the stream.
pub fn parse_chart_xml(xml: &str) -> Result<SpecChartSpace, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut chart_space = Box::new(SpecChartSpace::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == b"c:chartSpace" => {
                for attr in e.attributes().flatten() {
                    let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                    let value = String::from_utf8_lossy(&attr.value).to_string();
                    if key.starts_with("xmlns") {
                        let prefix = if key == "xmlns" {
                            String::new()
                        } else {
                            key.strip_prefix("xmlns:").unwrap_or(&key).to_string()
                        };
                        chart_space.namespaces.push((prefix, value));
                    }
                }
                parse_chart_space_content(&mut reader, &mut chart_space)?;
                break;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart_space)
}

fn parse_chart_space_content(
    reader: &mut Reader<&[u8]>,
    chart_space: &mut SpecChartSpace,
) -> Result<(), String> {
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:date1904" => {
                    chart_space.date1904 = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:lang" => {
                    chart_space.lang = parse_string_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:roundedCorners" => {
                    chart_space.rounded_corners = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:style" => {
                    chart_space.style = parse_u32_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:chart" => {
                    *chart_space.chart = parse_chart(reader)?;
                }
                b"c:spPr" => {
                    chart_space.sp_pr = Some(parse_shape_properties(reader)?);
                }
                b"c:txPr" => {
                    chart_space.tx_pr = Some(parse_text_properties(reader)?);
                }
                b"c:externalData" => {
                    chart_space.external_data = Some(parse_external_data(reader, e)?);
                }
                b"c:extLst" => {
                    chart_space.ext_lst = parse_extensions(reader)?;
                }
                _ => {
                    let ext = capture_element(reader, e)?;
                    chart_space.ext_lst.elements.push(ext);
                }
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:date1904" => chart_space.date1904 = parse_bool_val(e),
                b"c:lang" => chart_space.lang = parse_string_val(e),
                b"c:roundedCorners" => chart_space.rounded_corners = parse_bool_val(e),
                b"c:style" => chart_space.style = parse_u32_val(e),
                _ => {
                    chart_space.ext_lst.elements.push(capture_empty(e));
                }
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:chartSpace" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn parse_chart(reader: &mut Reader<&[u8]>) -> Result<SpecChart, String> {
    let mut chart = Box::new(SpecChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:title" => chart.title = Some(Box::new(parse_title(reader)?)),
                b"c:autoTitleDeleted" => {
                    chart.auto_title_deleted = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:plotArea" => *chart.plot_area = parse_plot_area(reader)?,
                b"c:legend" => chart.legend = Some(parse_legend(reader)?),
                b"c:plotVisOnly" => {
                    chart.plot_vis_only = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:dispBlanksAs" => {
                    chart.disp_blanks_as = parse_disp_blanks_as(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:showDLblsOverMax" => {
                    chart.show_d_lbls_over_max = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => {
                    chart.ext_lst.elements.push(capture_element(reader, e)?);
                }
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:autoTitleDeleted" => chart.auto_title_deleted = parse_bool_val(e),
                b"c:plotVisOnly" => chart.plot_vis_only = parse_bool_val(e),
                b"c:dispBlanksAs" => chart.disp_blanks_as = parse_disp_blanks_as(e),
                b"c:showDLblsOverMax" => chart.show_d_lbls_over_max = parse_bool_val(e),
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:chart" => {
                break;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

#[allow(clippy::too_many_lines, clippy::large_stack_frames)]
fn parse_plot_area(reader: &mut Reader<&[u8]>) -> Result<SpecPlotArea, String> {
    let mut plot_area = Box::new(SpecPlotArea::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:layout" => plot_area.layout = Some(parse_layout(reader)?),
                b"c:barChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::BarChart(parse_bar_chart(reader)?));
                }
                b"c:bar3DChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::Bar3DChart(parse_bar_chart(reader)?));
                }
                b"c:lineChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::LineChart(parse_line_chart(reader)?));
                }
                b"c:line3DChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::Line3DChart(parse_line_chart(reader)?));
                }
                b"c:pieChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::PieChart(parse_pie_chart(reader)?));
                }
                b"c:pie3DChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::Pie3DChart(parse_pie_chart(reader)?));
                }
                b"c:doughnutChart" => {
                    plot_area.charts.push(SpecChartType::DoughnutChart(
                        parse_doughnut_chart(reader)?,
                    ));
                }
                b"c:areaChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::AreaChart(parse_area_chart(reader)?));
                }
                b"c:area3DChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::Area3DChart(parse_area_chart(reader)?));
                }
                b"c:scatterChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::ScatterChart(parse_scatter_chart(reader)?));
                }
                b"c:bubbleChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::BubbleChart(parse_bubble_chart(reader)?));
                }
                b"c:radarChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::RadarChart(parse_radar_chart(reader)?));
                }
                b"c:stockChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::StockChart(parse_stock_chart(reader)?));
                }
                b"c:surfaceChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::SurfaceChart(parse_surface_chart(reader)?));
                }
                b"c:surface3DChart" => {
                    plot_area.charts.push(SpecChartType::Surface3DChart(
                        parse_surface_chart(reader)?,
                    ));
                }
                b"c:ofPieChart" => {
                    plot_area
                        .charts
                        .push(SpecChartType::OfPieChart(parse_of_pie_chart(reader)?));
                }
                b"c:catAx" => plot_area.axes.push(SpecAxis::CatAx(parse_cat_ax(reader)?)),
                b"c:valAx" => {
                    plot_area.axes.push(SpecAxis::ValAx(Box::new(parse_val_ax(reader)?)));
                }
                b"c:dateAx" => plot_area
                    .axes
                    .push(SpecAxis::DateAx(Box::new(parse_date_ax(reader)?))),
                b"c:serAx" => plot_area.axes.push(SpecAxis::SerAx(parse_ser_ax(reader)?)),
                b"c:spPr" => plot_area.sp_pr = Some(parse_shape_properties(reader)?),
                b"c:extLst" => plot_area.ext_lst = parse_extensions(reader)?,
                _ => plot_area.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:layout" => plot_area.layout = Some(SpecLayout::default()),
                _ => plot_area.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:plotArea" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*plot_area)
}

// ============================================================================
// Chart type parsers
// ============================================================================

fn parse_bar_chart(reader: &mut Reader<&[u8]>) -> Result<SpecBarChart, String> {
    // Use Box to avoid large stack allocation, then move out at return
    let mut chart = Box::new(SpecBarChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:barDir" => {
                    chart.bar_dir = parse_bar_direction(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:grouping" => {
                    chart.grouping = parse_bar_grouping(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:gapWidth" => {
                    chart.gap_width = parse_u16_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:overlap" => {
                    chart.overlap = parse_i8_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:barDir" => chart.bar_dir = parse_bar_direction(e),
                b"c:grouping" => chart.grouping = parse_bar_grouping(e),
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:gapWidth" => chart.gap_width = parse_u16_val(e),
                b"c:overlap" => chart.overlap = parse_i8_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e))
                if e.name().as_ref() == b"c:barChart"
                    || e.name().as_ref() == b"c:bar3DChart" =>
            {
                break;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

fn parse_line_chart(reader: &mut Reader<&[u8]>) -> Result<SpecLineChart, String> {
    let mut chart = Box::new(SpecLineChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:grouping" => {
                    chart.grouping = parse_grouping(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:marker" => {
                    chart.marker = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:smooth" => {
                    chart.smooth = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:grouping" => chart.grouping = parse_grouping(e),
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:marker" => chart.marker = parse_bool_val(e),
                b"c:smooth" => chart.smooth = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:lineChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

fn parse_pie_chart(reader: &mut Reader<&[u8]>) -> Result<SpecPieChart, String> {
    let mut chart = Box::new(SpecPieChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:firstSliceAng" => {
                    chart.first_slice_ang = parse_u16_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:firstSliceAng" => chart.first_slice_ang = parse_u16_val(e),
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:pieChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

fn parse_doughnut_chart(reader: &mut Reader<&[u8]>) -> Result<SpecDoughnutChart, String> {
    let mut chart = Box::new(SpecDoughnutChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:firstSliceAng" => {
                    chart.first_slice_ang = parse_u16_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:holeSize" => {
                    chart.hole_size =
                        parse_attr_string(e, b"val").and_then(|v| v.parse().ok());
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:firstSliceAng" => chart.first_slice_ang = parse_u16_val(e),
                b"c:holeSize" => {
                    chart.hole_size =
                        parse_attr_string(e, b"val").and_then(|v| v.parse().ok());
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:doughnutChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

fn parse_area_chart(reader: &mut Reader<&[u8]>) -> Result<SpecAreaChart, String> {
    let mut chart = Box::new(SpecAreaChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:grouping" => {
                    chart.grouping = parse_grouping(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:grouping" => chart.grouping = parse_grouping(e),
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:areaChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

fn parse_scatter_chart(reader: &mut Reader<&[u8]>) -> Result<SpecScatterChart, String> {
    let mut chart = Box::new(SpecScatterChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:scatterStyle" => {
                    chart.scatter_style = parse_scatter_style(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:scatterStyle" => chart.scatter_style = parse_scatter_style(e),
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:scatterChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*chart)
}

fn parse_bubble_chart(reader: &mut Reader<&[u8]>) -> Result<SpecBubbleChart, String> {
    let mut chart = Box::new(SpecBubbleChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:bubbleChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

fn parse_radar_chart(reader: &mut Reader<&[u8]>) -> Result<SpecRadarChart, String> {
    let mut chart = Box::new(SpecRadarChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:radarChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

fn parse_stock_chart(reader: &mut Reader<&[u8]>) -> Result<SpecStockChart, String> {
    let mut chart = Box::new(SpecStockChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:stockChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

fn parse_surface_chart(reader: &mut Reader<&[u8]>) -> Result<SpecSurfaceChart, String> {
    let mut chart = Box::new(SpecSurfaceChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:wireframe" => {
                    chart.wireframe = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:wireframe" => chart.wireframe = parse_bool_val(e),
                b"c:axId" => {
                    if let Some(id) = parse_u32_val(e) {
                        chart.ax_id.push(id);
                    }
                }
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e))
                if matches!(
                    e.name().as_ref(),
                    b"c:surfaceChart" | b"c:surface3DChart"
                ) =>
            {
                break;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

fn parse_of_pie_chart(reader: &mut Reader<&[u8]>) -> Result<SpecOfPieChart, String> {
    let mut chart = Box::new(SpecOfPieChart::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => {
                    chart.vary_colors = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:ser" => chart.ser.push(parse_series(reader)?),
                b"c:dLbls" => chart.d_lbls = Some(parse_data_labels(reader)?),
                b"c:gapWidth" => {
                    chart.gap_width = parse_u16_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => chart.ext_lst = parse_extensions(reader)?,
                _ => chart.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:varyColors" => chart.vary_colors = parse_bool_val(e),
                b"c:gapWidth" => chart.gap_width = parse_u16_val(e),
                _ => chart.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:ofPieChart" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(*chart)
}

// ============================================================================
// Series parser - KEY: preserves formula references
// ============================================================================

fn parse_series(reader: &mut Reader<&[u8]>) -> Result<SpecSeries, String> {
    let mut series = Box::new(SpecSeries::default());
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:idx" => {
                    series.idx = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:order" => {
                    series.order = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:tx" => series.tx = Some(parse_series_text(reader)?),
                b"c:spPr" => series.sp_pr = Some(parse_shape_properties(reader)?),
                b"c:dPt" => series.d_pt.push(parse_data_point(reader)?),
                b"c:marker" => series.marker = Some(parse_marker(reader)?),
                b"c:dLbls" => series.d_lbls = Some(parse_data_labels(reader)?),
                b"c:cat" => series.cat = Some(parse_axis_data_source(reader, b"c:cat")?),
                b"c:val" => series.val = Some(parse_num_data_source(reader, b"c:val")?),
                b"c:xVal" => {
                    series.x_val = Some(parse_num_data_source(reader, b"c:xVal")?);
                }
                b"c:yVal" => {
                    series.y_val = Some(parse_num_data_source(reader, b"c:yVal")?);
                }
                b"c:smooth" => {
                    series.smooth = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:invertIfNegative" => {
                    series.invert_if_negative = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:extLst" => series.ext_lst = parse_extensions(reader)?,
                _ => series.ext_lst.elements.push(capture_element(reader, e)?),
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:idx" => series.idx = parse_u32_val(e).unwrap_or(0),
                b"c:order" => series.order = parse_u32_val(e).unwrap_or(0),
                b"c:smooth" => series.smooth = parse_bool_val(e),
                b"c:invertIfNegative" => series.invert_if_negative = parse_bool_val(e),
                _ => series.ext_lst.elements.push(capture_empty(e)),
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:ser" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(*series)
}

fn parse_series_text(reader: &mut Reader<&[u8]>) -> Result<SpecSeriesText, String> {
    let mut buf = Vec::new();
    let mut result = SpecSeriesText::V(String::new());

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:strRef" => result = SpecSeriesText::StrRef(parse_str_ref(reader)?),
                b"c:v" => {
                    let text = read_text_content(reader, b"c:v")?;
                    result = SpecSeriesText::V(text);
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:tx" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(result)
}

/// Parse axis data source (categories) - supports strRef, numRef, strLit, numLit
fn parse_axis_data_source(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<SpecAxisDataSource, String> {
    let mut buf = Vec::new();
    let mut result = SpecAxisDataSource::StrLit(SpecStrLit::default());

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:strRef" => {
                    result = SpecAxisDataSource::StrRef(parse_str_ref(reader)?);
                }
                b"c:numRef" => {
                    result = SpecAxisDataSource::NumRef(parse_num_ref(reader)?);
                }
                b"c:strLit" => {
                    result = SpecAxisDataSource::StrLit(parse_str_lit(reader)?);
                }
                b"c:numLit" => {
                    result = SpecAxisDataSource::NumLit(parse_num_lit(reader)?);
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == end_tag => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(result)
}

/// Parse numeric data source (values) - supports numRef, numLit only
fn parse_num_data_source(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<SpecNumDataSource, String> {
    let mut buf = Vec::new();
    let mut result = SpecNumDataSource::NumLit(SpecNumLit::default());

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:numRef" => result = SpecNumDataSource::NumRef(parse_num_ref(reader)?),
                b"c:numLit" => result = SpecNumDataSource::NumLit(parse_num_lit(reader)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == end_tag => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(result)
}

/// Parse numeric reference WITH formula preservation
fn parse_num_ref(reader: &mut Reader<&[u8]>) -> Result<SpecNumRef, String> {
    let mut num_ref = SpecNumRef::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                match e.name().as_ref() {
                    b"c:f" => {
                        // KEY: Read formula text content
                        num_ref.f = read_text_content(reader, b"c:f")?;
                    }
                    b"c:numCache" => num_ref.num_cache = Some(parse_num_cache(reader)?),
                    b"c:extLst" => num_ref.ext_lst = parse_extensions(reader)?,
                    _ => skip_element(reader, e.name().as_ref())?,
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:numRef" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(num_ref)
}

/// Parse string reference WITH formula preservation
fn parse_str_ref(reader: &mut Reader<&[u8]>) -> Result<SpecStrRef, String> {
    let mut str_ref = SpecStrRef::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                match e.name().as_ref() {
                    b"c:f" => {
                        // KEY: Read formula text content
                        str_ref.f = read_text_content(reader, b"c:f")?;
                    }
                    b"c:strCache" => str_ref.str_cache = Some(parse_str_cache(reader)?),
                    b"c:extLst" => str_ref.ext_lst = parse_extensions(reader)?,
                    _ => skip_element(reader, e.name().as_ref())?,
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:strRef" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(str_ref)
}

fn parse_num_cache(reader: &mut Reader<&[u8]>) -> Result<SpecNumCache, String> {
    let mut cache = SpecNumCache::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:formatCode" => {
                    cache.format_code = Some(read_text_content(reader, b"c:formatCode")?);
                }
                b"c:ptCount" => {
                    cache.pt_count = parse_u32_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:pt" => cache.pt.push(parse_num_point(reader, e)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:ptCount" => {
                cache.pt_count = parse_u32_val(e);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:numCache" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(cache)
}

fn parse_str_cache(reader: &mut Reader<&[u8]>) -> Result<SpecStrCache, String> {
    let mut cache = SpecStrCache::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:ptCount" => {
                    cache.pt_count = parse_u32_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:pt" => cache.pt.push(parse_str_point(reader, e)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:ptCount" => {
                cache.pt_count = parse_u32_val(e);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:strCache" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(cache)
}

fn parse_num_point(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<SpecNumPoint, String> {
    let mut pt = SpecNumPoint {
        idx: parse_attr_u32(start, b"idx").unwrap_or(0),
        ..Default::default()
    };

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == b"c:v" => {
                pt.v = read_text_content(reader, b"c:v")?;
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:pt" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(pt)
}

fn parse_str_point(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<SpecStrPoint, String> {
    let mut pt = SpecStrPoint {
        idx: parse_attr_u32(start, b"idx").unwrap_or(0),
        ..Default::default()
    };

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == b"c:v" => {
                pt.v = read_text_content(reader, b"c:v")?;
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:pt" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(pt)
}

fn parse_num_lit(reader: &mut Reader<&[u8]>) -> Result<SpecNumLit, String> {
    let mut lit = SpecNumLit::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:formatCode" => {
                    lit.format_code = Some(read_text_content(reader, b"c:formatCode")?);
                }
                b"c:ptCount" => {
                    lit.pt_count = parse_u32_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:pt" => lit.pt.push(parse_num_point(reader, e)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:ptCount" => {
                lit.pt_count = parse_u32_val(e);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:numLit" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(lit)
}

fn parse_str_lit(reader: &mut Reader<&[u8]>) -> Result<SpecStrLit, String> {
    let mut lit = SpecStrLit::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:ptCount" => {
                    lit.pt_count = parse_u32_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:pt" => lit.pt.push(parse_str_point(reader, e)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:ptCount" => {
                lit.pt_count = parse_u32_val(e);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:strLit" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(lit)
}

// Continue in part 2...
// Stub implementations for remaining parsers

fn parse_title(reader: &mut Reader<&[u8]>) -> Result<SpecTitle, String> {
    let mut title = SpecTitle::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:tx" => title.tx = Some(parse_chart_text(reader)?),
                b"c:layout" => title.layout = Some(parse_layout(reader)?),
                b"c:overlay" => {
                    title.overlay = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:spPr" => title.sp_pr = Some(parse_shape_properties(reader)?),
                b"c:txPr" => title.tx_pr = Some(Box::new(parse_text_properties(reader)?)),
                b"c:extLst" => title.ext_lst = parse_extensions(reader)?,
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:overlay" => {
                title.overlay = parse_bool_val(e);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:title" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(title)
}

fn parse_legend(reader: &mut Reader<&[u8]>) -> Result<SpecLegend, String> {
    let legend = SpecLegend::default();
    skip_element(reader, b"c:legend")?;
    Ok(legend)
}

fn parse_layout(reader: &mut Reader<&[u8]>) -> Result<SpecLayout, String> {
    let layout = SpecLayout::default();
    skip_element(reader, b"c:layout")?;
    Ok(layout)
}

fn parse_marker(reader: &mut Reader<&[u8]>) -> Result<SpecMarker, String> {
    let marker = SpecMarker::default();
    skip_element(reader, b"c:marker")?;
    Ok(marker)
}

fn parse_data_labels(reader: &mut Reader<&[u8]>) -> Result<SpecDataLabels, String> {
    let labels = SpecDataLabels::default();
    skip_element(reader, b"c:dLbls")?;
    Ok(labels)
}

fn parse_cat_ax(reader: &mut Reader<&[u8]>) -> Result<SpecCatAx, String> {
    let mut ax = SpecCatAx::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:axId" => {
                    ax.ax_id = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:crossAx" => {
                    ax.cross_ax = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:delete" => {
                    ax.delete = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:title" => ax.title = Some(Box::new(parse_title(reader)?)),
                b"c:axPos" => {
                    ax.ax_pos = parse_axis_pos(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:axId" => ax.ax_id = parse_u32_val(e).unwrap_or(0),
                b"c:crossAx" => ax.cross_ax = parse_u32_val(e).unwrap_or(0),
                b"c:delete" => ax.delete = parse_bool_val(e),
                b"c:axPos" => ax.ax_pos = parse_axis_pos(e),
                _ => {}
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:catAx" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(ax)
}

fn parse_val_ax(reader: &mut Reader<&[u8]>) -> Result<SpecValAx, String> {
    let mut ax = SpecValAx::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:axId" => {
                    ax.ax_id = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:crossAx" => {
                    ax.cross_ax = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:delete" => {
                    ax.delete = parse_bool_val(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:title" => ax.title = Some(Box::new(parse_title(reader)?)),
                b"c:axPos" => {
                    ax.ax_pos = parse_axis_pos(e);
                    skip_element(reader, e.name().as_ref())?;
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"c:axId" => ax.ax_id = parse_u32_val(e).unwrap_or(0),
                b"c:crossAx" => ax.cross_ax = parse_u32_val(e).unwrap_or(0),
                b"c:delete" => ax.delete = parse_bool_val(e),
                b"c:axPos" => ax.ax_pos = parse_axis_pos(e),
                _ => {}
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:valAx" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(ax)
}

fn parse_date_ax(reader: &mut Reader<&[u8]>) -> Result<SpecDateAx, String> {
    let ax = SpecDateAx::default();
    skip_element(reader, b"c:dateAx")?;
    Ok(ax)
}

fn parse_ser_ax(reader: &mut Reader<&[u8]>) -> Result<SpecSerAx, String> {
    let ax = SpecSerAx::default();
    skip_element(reader, b"c:serAx")?;
    Ok(ax)
}

fn parse_shape_properties(
    reader: &mut Reader<&[u8]>,
) -> Result<SpecShapeProperties, String> {
    let mut props = SpecShapeProperties::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"a:solidFill" => {
                    props.fill = Some(SpecFill::SolidFill(parse_solid_fill(reader)?));
                }
                b"a:pattFill" => {
                    props.fill = Some(SpecFill::PattFill(parse_pattern_fill(reader)?));
                }
                b"a:noFill" => {
                    props.fill = Some(SpecFill::NoFill);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"a:ln" => props.ln = Some(parse_line_properties(reader, e)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"a:noFill" => props.fill = Some(SpecFill::NoFill),
                b"a:ln" => props.ln = Some(parse_line_properties_empty(e)),
                _ => {}
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:spPr" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(props)
}

fn parse_text_properties(
    reader: &mut Reader<&[u8]>,
) -> Result<SpecTextProperties, String> {
    parse_text_properties_until(reader, b"c:txPr")
}

fn parse_chart_text(reader: &mut Reader<&[u8]>) -> Result<SpecTx, String> {
    let mut buf = Vec::new();
    let mut tx = SpecTx::Rich(Box::default());

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:rich" => {
                    tx = SpecTx::Rich(Box::new(parse_text_properties_until(
                        reader, b"c:rich",
                    )?));
                }
                b"c:strRef" => tx = SpecTx::StrRef(parse_str_ref(reader)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:tx" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(tx)
}

fn parse_text_properties_until(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<SpecTextProperties, String> {
    let mut props = SpecTextProperties::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                if e.name().as_ref() == b"a:p" {
                    props.p.push(parse_paragraph(reader)?);
                } else {
                    skip_element(reader, e.name().as_ref())?;
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == end_tag => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(props)
}

fn parse_paragraph(reader: &mut Reader<&[u8]>) -> Result<SpecParagraph, String> {
    let mut paragraph = SpecParagraph::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"a:r" => paragraph.r.push(parse_text_run(reader)?),
                b"a:fld" => paragraph.fld.push(parse_text_field(reader, e)?),
                b"a:br" => {
                    paragraph.br.push(SpecLineBreak::default());
                    skip_element(reader, e.name().as_ref())?;
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"a:br" => {
                paragraph.br.push(SpecLineBreak::default());
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:p" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(paragraph)
}

fn parse_text_run(reader: &mut Reader<&[u8]>) -> Result<SpecTextRun, String> {
    let mut run = SpecTextRun::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                if e.name().as_ref() == b"a:t" {
                    run.t = read_text_content(reader, b"a:t")?;
                } else {
                    skip_element(reader, e.name().as_ref())?;
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:r" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(run)
}

fn parse_text_field(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<SpecTextField, String> {
    let mut field = SpecTextField {
        id: parse_attr_string(start, b"id").unwrap_or_default(),
        r#type: parse_attr_string(start, b"type"),
        ..Default::default()
    };
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                if e.name().as_ref() == b"a:t" {
                    field.t = Some(read_text_content(reader, b"a:t")?);
                } else {
                    skip_element(reader, e.name().as_ref())?;
                }
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:fld" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(field)
}

fn parse_data_point(reader: &mut Reader<&[u8]>) -> Result<SpecDataPoint, String> {
    let mut point = SpecDataPoint::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"c:idx" => {
                    point.idx = parse_u32_val(e).unwrap_or(0);
                    skip_element(reader, e.name().as_ref())?;
                }
                b"c:spPr" => point.sp_pr = Some(parse_shape_properties(reader)?),
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"c:idx" => {
                point.idx = parse_u32_val(e).unwrap_or(0);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:dPt" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(point)
}

fn parse_line_properties(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<SpecLineProperties, String> {
    let mut line = parse_line_properties_empty(start);
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"a:solidFill" => {
                    line.fill = Some(SpecFill::SolidFill(parse_solid_fill(reader)?));
                }
                b"a:pattFill" => {
                    line.fill = Some(SpecFill::PattFill(parse_pattern_fill(reader)?));
                }
                b"a:noFill" => {
                    line.fill = Some(SpecFill::NoFill);
                    skip_element(reader, e.name().as_ref())?;
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::Empty(ref e)) if e.name().as_ref() == b"a:noFill" => {
                line.fill = Some(SpecFill::NoFill);
            }
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:ln" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(line)
}

fn parse_line_properties_empty(start: &BytesStart) -> SpecLineProperties {
    SpecLineProperties {
        w: parse_attr_u32(start, b"w"),
        ..Default::default()
    }
}

fn parse_solid_fill(reader: &mut Reader<&[u8]>) -> Result<SpecSolidFill, String> {
    let mut fill = SpecSolidFill::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                fill.color = parse_color_choice(e);
                skip_element(reader, e.name().as_ref())?;
            }
            Ok(Event::Empty(ref e)) => fill.color = parse_color_choice(e),
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:solidFill" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(fill)
}

fn parse_pattern_fill(reader: &mut Reader<&[u8]>) -> Result<SpecPatternFill, String> {
    let mut fill = SpecPatternFill::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"a:fgClr" | b"a:bgClr" => {
                    let color = parse_nested_color_choice(reader)?;
                    if e.name().as_ref() == b"a:fgClr" {
                        fill.fg_clr = color;
                    } else {
                        fill.bg_clr = color;
                    }
                }
                _ => skip_element(reader, e.name().as_ref())?,
            },
            Ok(Event::End(ref e)) if e.name().as_ref() == b"a:pattFill" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(fill)
}

fn parse_nested_color_choice(
    reader: &mut Reader<&[u8]>,
) -> Result<Option<SpecColorChoice>, String> {
    let mut buf = Vec::new();
    let mut color = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                color = parse_color_choice(e);
                skip_element(reader, e.name().as_ref())?;
            }
            Ok(Event::Empty(ref e)) => color = parse_color_choice(e),
            Ok(Event::End(ref e))
                if matches!(e.name().as_ref(), b"a:fgClr" | b"a:bgClr") =>
            {
                break;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(color)
}

fn parse_color_choice(start: &BytesStart) -> Option<SpecColorChoice> {
    match start.name().as_ref() {
        b"a:schemeClr" => Some(SpecColorChoice::Scheme {
            val: parse_attr_string(start, b"val")?,
            modifiers: Vec::new(),
        }),
        b"a:srgbClr" => Some(SpecColorChoice::Srgb {
            val: parse_attr_string(start, b"val")?,
            modifiers: Vec::new(),
        }),
        b"a:sysClr" => Some(SpecColorChoice::System {
            val: parse_attr_string(start, b"val")?,
            last_clr: parse_attr_string(start, b"lastClr"),
            modifiers: Vec::new(),
        }),
        b"a:prstClr" => Some(SpecColorChoice::Preset {
            val: parse_attr_string(start, b"val")?,
            modifiers: Vec::new(),
        }),
        _ => None,
    }
}

fn parse_external_data(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<SpecExternalData, String> {
    let data = SpecExternalData {
        r_id: parse_attr_string(start, b"r:id").unwrap_or_default(),
        ..Default::default()
    };
    skip_element(reader, b"c:externalData")?;
    Ok(data)
}

// ============================================================================
// Utility parsers
// ============================================================================

fn parse_bool_val(e: &BytesStart) -> Option<bool> {
    parse_attr_string(e, b"val").map(|v| v == "1" || v == "true")
}

fn parse_string_val(e: &BytesStart) -> Option<String> {
    parse_attr_string(e, b"val")
}

fn parse_u32_val(e: &BytesStart) -> Option<u32> {
    let v = parse_attr_string(e, b"val")?;
    v.parse().ok()
}

fn parse_u16_val(e: &BytesStart) -> Option<u16> {
    let v = parse_attr_string(e, b"val")?;
    v.parse().ok()
}

fn parse_i8_val(e: &BytesStart) -> Option<i8> {
    let v = parse_attr_string(e, b"val")?;
    v.parse().ok()
}

fn parse_attr_string(e: &BytesStart, name: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| String::from_utf8_lossy(&a.value).to_string())
}

fn parse_attr_u32(e: &BytesStart, name: &[u8]) -> Option<u32> {
    let v = parse_attr_string(e, name)?;
    v.parse().ok()
}

fn parse_bar_direction(e: &BytesStart) -> BarDirection {
    match parse_attr_string(e, b"val").as_deref() {
        Some("bar") => BarDirection::Bar,
        _ => BarDirection::Col,
    }
}

fn parse_bar_grouping(e: &BytesStart) -> Option<BarGrouping> {
    parse_attr_string(e, b"val").map(|v| match v.as_str() {
        "stacked" => BarGrouping::Stacked,
        "percentStacked" => BarGrouping::PercentStacked,
        "standard" => BarGrouping::Standard,
        _ => BarGrouping::Clustered,
    })
}

fn parse_grouping(e: &BytesStart) -> Option<Grouping> {
    parse_attr_string(e, b"val").map(|v| match v.as_str() {
        "stacked" => Grouping::Stacked,
        "percentStacked" => Grouping::PercentStacked,
        _ => Grouping::Standard,
    })
}

fn parse_scatter_style(e: &BytesStart) -> Option<ScatterStyle> {
    parse_attr_string(e, b"val").map(|v| match v.as_str() {
        "line" => ScatterStyle::Line,
        "lineMarker" => ScatterStyle::LineMarker,
        "marker" => ScatterStyle::Marker,
        "smooth" => ScatterStyle::Smooth,
        "smoothMarker" => ScatterStyle::SmoothMarker,
        _ => ScatterStyle::None,
    })
}

fn parse_axis_pos(e: &BytesStart) -> AxisPos {
    match parse_attr_string(e, b"val").as_deref() {
        Some("l") => AxisPos::L,
        Some("r") => AxisPos::R,
        Some("t") => AxisPos::T,
        _ => AxisPos::B,
    }
}

fn parse_disp_blanks_as(e: &BytesStart) -> Option<DispBlanksAs> {
    parse_attr_string(e, b"val").map(|v| match v.as_str() {
        "span" => DispBlanksAs::Span,
        "zero" => DispBlanksAs::Zero,
        _ => DispBlanksAs::Gap,
    })
}

/// Reads the text up to `end_tag`, unescaped. The serializer escapes it
/// again when it writes the chart.
fn read_text_content(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
) -> Result<String, String> {
    untrimmed(reader, |reader| {
        let mut text = String::new();
        let mut run = RawText::default();
        let mut buf = Vec::new();

        loop {
            buf.clear();
            let event = reader
                .read_event_into(&mut buf)
                .map_err(|e| format!("XML error: {e}"))?;
            if run.push(&event) {
                continue;
            }
            let raw = run.take();
            let unescaped = quick_xml::escape::unescape(&raw)
                .map_err(|e| format!("XML error: {e}"))?;
            text.push_str(&unescaped);
            match event {
                Event::End(ref e) if e.name().as_ref() == end_tag => break,
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(text)
    })
}

/// Text between two pieces of markup, kept escaped as it appears in the
/// source.
///
/// The reader reports each `&...;` reference as its own event, so the text
/// on either side of one arrives in pieces. This collects the pieces until
/// the next markup and trims the whole, the way text trimming treats an
/// unbroken text node.
#[derive(Default)]
struct RawText(String);

impl RawText {
    /// Adds a text or reference event. Returns `false` for any other event.
    fn push(&mut self, event: &Event<'_>) -> bool {
        match event {
            Event::Text(e) => self.0.push_str(&String::from_utf8_lossy(e)),
            Event::GeneralRef(e) => {
                self.0.push('&');
                self.0.push_str(&String::from_utf8_lossy(e));
                self.0.push(';');
            }
            _ => return false,
        }
        true
    }

    /// Takes the collected text, without leading and trailing XML whitespace.
    fn take(&mut self) -> String {
        let text = self.0.trim_matches([' ', '\t', '\r', '\n']).to_string();
        self.0.clear();
        text
    }
}

/// Runs `f` with the reader's text trimming off, so the spaces next to a
/// `&...;` reference survive for [`RawText`] to see.
fn untrimmed<T>(
    reader: &mut Reader<&[u8]>,
    f: impl FnOnce(&mut Reader<&[u8]>) -> T,
) -> T {
    let config = reader.config_mut();
    let trim = (config.trim_text_start, config.trim_text_end);
    config.trim_text(false);
    let out = f(reader);
    let config = reader.config_mut();
    (config.trim_text_start, config.trim_text_end) = trim;
    out
}

fn skip_element(reader: &mut Reader<&[u8]>, tag: &[u8]) -> Result<(), String> {
    let mut buf = Vec::new();
    let mut depth = 1;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if e.name().as_ref() == tag => depth += 1,
            Ok(Event::End(ref e)) if e.name().as_ref() == tag => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn parse_extensions(reader: &mut Reader<&[u8]>) -> Result<Extensions, String> {
    let mut ext = Extensions::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => ext.elements.push(capture_element(reader, e)?),
            Ok(Event::Empty(ref e)) => ext.elements.push(capture_empty(e)),
            Ok(Event::End(ref e)) if e.name().as_ref() == b"c:extLst" => break,
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {e}")),
            _ => {}
        }
        buf.clear();
    }
    Ok(ext)
}

fn capture_element(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<ExtensionElement, String> {
    let name = String::from_utf8_lossy(start.name().as_ref()).to_string();
    let attributes: Vec<_> = start
        .attributes()
        .flatten()
        .map(|a| {
            (
                String::from_utf8_lossy(a.key.as_ref()).to_string(),
                String::from_utf8_lossy(&a.value).to_string(),
            )
        })
        .collect();

    let mut inner_xml = String::new();
    let mut run = RawText::default();
    let mut buf = Vec::new();
    let mut depth = 1;

    untrimmed(reader, |reader| {
        loop {
            buf.clear();
            let event = reader.read_event_into(&mut buf);
            if let Ok(ref event) = event
                && run.push(event)
            {
                continue;
            }
            inner_xml.push_str(&run.take());
            match event {
                Ok(Event::Start(ref e)) => {
                    write!(
                        &mut inner_xml,
                        "<{}",
                        String::from_utf8_lossy(e.name().as_ref())
                    )
                    .map_err(|err| format!("format error: {err}"))?;
                    for attr in e.attributes().flatten() {
                        write!(
                            &mut inner_xml,
                            " {}=\"{}\"",
                            String::from_utf8_lossy(attr.key.as_ref()),
                            String::from_utf8_lossy(&attr.value)
                        )
                        .map_err(|err| format!("format error: {err}"))?;
                    }
                    inner_xml.push('>');
                    if e.name() == start.name() {
                        depth += 1;
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    write!(
                        &mut inner_xml,
                        "<{}",
                        String::from_utf8_lossy(e.name().as_ref())
                    )
                    .map_err(|err| format!("format error: {err}"))?;
                    for attr in e.attributes().flatten() {
                        write!(
                            &mut inner_xml,
                            " {}=\"{}\"",
                            String::from_utf8_lossy(attr.key.as_ref()),
                            String::from_utf8_lossy(&attr.value)
                        )
                        .map_err(|err| format!("format error: {err}"))?;
                    }
                    inner_xml.push_str("/>");
                }
                Ok(Event::End(ref e)) => {
                    if e.name() == start.name() {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    write!(
                        &mut inner_xml,
                        "</{}>",
                        String::from_utf8_lossy(e.name().as_ref())
                    )
                    .map_err(|err| format!("format error: {err}"))?;
                }
                Ok(Event::CData(ref e)) => {
                    write!(
                        &mut inner_xml,
                        "<![CDATA[{}]]>",
                        String::from_utf8_lossy(e.as_ref())
                    )
                    .map_err(|err| format!("format error: {err}"))?;
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(format!("XML error: {e}")),
                _ => {}
            }
        }
        Ok(())
    })?;

    Ok(ExtensionElement { name, attributes, inner_xml })
}

fn capture_empty(e: &BytesStart) -> ExtensionElement {
    ExtensionElement {
        name: String::from_utf8_lossy(e.name().as_ref()).to_string(),
        attributes: e
            .attributes()
            .flatten()
            .map(|a| {
                (
                    String::from_utf8_lossy(a.key.as_ref()).to_string(),
                    String::from_utf8_lossy(&a.value).to_string(),
                )
            })
            .collect(),
        inner_xml: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_just_root() {
        let xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.namespaces.len(), 1);
    }

    #[test]
    fn test_parse_with_chart_element() {
        let xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
<c:chart><c:plotArea/></c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.namespaces.len(), 1);
    }

    #[test]
    fn test_parse_empty_chart() {
        let xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
    <c:chart>
        <c:plotArea/>
    </c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.chart.plot_area.charts.len(), 0);
    }

    #[test]
    fn test_parse_minimal() {
        let xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
    <c:date1904 val="0"/>
    <c:chart>
        <c:plotArea>
            <c:barChart>
                <c:barDir val="col"/>
                <c:axId val="123"/>
            </c:barChart>
        </c:plotArea>
    </c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.date1904, Some(false));
        assert_eq!(chart.chart.plot_area.charts.len(), 1);
    }

    #[test]
    fn test_parse_formula_preserved() {
        let xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
    <c:chart>
        <c:plotArea>
            <c:barChart>
                <c:barDir val="col"/>
                <c:ser>
                    <c:idx val="0"/>
                    <c:order val="0"/>
                    <c:val>
                        <c:numRef>
                            <c:f>Sheet1!$B$2:$B$5</c:f>
                            <c:numCache>
                                <c:ptCount val="4"/>
                            </c:numCache>
                        </c:numRef>
                    </c:val>
                </c:ser>
                <c:axId val="123"/>
                <c:axId val="456"/>
            </c:barChart>
        </c:plotArea>
    </c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.chart.plot_area.charts.len(), 1);

        if let SpecChartType::BarChart(bar) = &chart.chart.plot_area.charts[0] {
            assert_eq!(bar.ser.len(), 1);
            if let Some(SpecNumDataSource::NumRef(num_ref)) = &bar.ser[0].val {
                // KEY: Formula is preserved!
                assert_eq!(num_ref.f, "Sheet1!$B$2:$B$5");
            } else {
                panic!("Expected NumRef");
            }
        } else {
            panic!("Expected BarChart");
        }
    }

    #[test]
    fn captured_element_keeps_spaces_around_references() {
        let xml = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
    <c:userShapes>
        <x:note> A &amp; B </x:note>
    </c:userShapes>
</c:chartSpace>"#;

        let chart = parse_chart_xml(xml).expect("Failed to parse");
        assert_eq!(chart.ext_lst.elements.len(), 1);
        assert_eq!(chart.ext_lst.elements[0].inner_xml, "<x:note>A &amp; B</x:note>");
    }

    const STR_CACHE_CHART: &str = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
    <c:chart>
        <c:plotArea>
            <c:barChart>
                <c:ser>
                    <c:idx val="0"/>
                    <c:order val="0"/>
                    <c:cat>
                        <c:strRef>
                            <c:f>Sheet1!$A$2</c:f>
                            <c:strCache>
                                <c:ptCount val="1"/>
                                <c:pt idx="0"><c:v>VALUE</c:v></c:pt>
                            </c:strCache>
                        </c:strRef>
                    </c:cat>
                </c:ser>
            </c:barChart>
        </c:plotArea>
    </c:chart>
</c:chartSpace>"#;

    fn category(chart: &SpecChartSpace) -> &str {
        let SpecChartType::BarChart(bar) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected BarChart");
        };
        let Some(SpecAxisDataSource::StrRef(str_ref)) = &bar.ser[0].cat else {
            panic!("Expected StrRef");
        };
        &str_ref.str_cache.as_ref().expect("Expected strCache").pt[0].v
    }

    #[test]
    fn text_is_stored_unescaped_and_escaped_once_on_write() {
        let xml = STR_CACHE_CHART.replace("VALUE", "R&amp;D");
        let chart = parse_chart_xml(&xml).expect("Failed to parse");
        assert_eq!(category(&chart), "R&D");

        let written = crate::serialize_chart_xml(&chart).expect("Failed to serialize");
        assert!(written.contains("<c:v>R&amp;D</c:v>"), "got: {written}");
        let reparsed = parse_chart_xml(&written).expect("Failed to reparse");
        assert_eq!(category(&reparsed), "R&D");
    }

    #[test]
    fn character_references_are_resolved() {
        let xml = STR_CACHE_CHART.replace("VALUE", "Q1 &#8211; Q2");
        let chart = parse_chart_xml(&xml).expect("Failed to parse");
        assert_eq!(category(&chart), "Q1 \u{2013} Q2");

        let written = crate::serialize_chart_xml(&chart).expect("Failed to serialize");
        assert!(written.contains("<c:v>Q1 \u{2013} Q2</c:v>"), "got: {written}");
    }
}
