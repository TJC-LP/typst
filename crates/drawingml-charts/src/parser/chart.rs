//! Chart XML parsing
//!
//! Parses `PowerPoint` chart XML files (`ppt/charts/*.xml`) into a structured AST.
//! Supports bar charts, line charts, and combo charts (bar + line overlay).

use crate::ast::{
    Axis, AxisCrosses, AxisData, AxisPosition, BarChart, BarDirection, CategoryAxis,
    ChartKind, ChartSpace, ColorSpec, Fill, Grouping, LineChart, LineProperties,
    NumericCache, NumericData, NumericPoint, NumericReference, Series, SeriesText,
    ShapeProperties, SolidFillDef, StringCache, StringPoint, StringReference, ValueAxis,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Parse a complete `<c:chartSpace>` element from XML bytes.
///
/// # Errors
///
/// Returns an error if the XML stream cannot be read or unescaped.
pub fn parse_chart_space(xml_bytes: &[u8]) -> Result<ChartSpace, String> {
    // Text is trimmed below, once a whole text node is collected: the
    // reader reports each `&...;` reference as its own event, and trimming
    // the pieces would drop the spaces next to a reference.
    let mut reader = Reader::from_reader(xml_bytes);
    reader.config_mut().trim_text(false);

    let mut parser = ChartParser::default();
    let mut text = String::new();
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| format!("Failed to read XML event: {e}"))?;
        match &event {
            Event::Text(e) => {
                text.push_str(&e.decode().map_err(unescape_error)?);
                continue;
            }
            Event::GeneralRef(e) => {
                text.push('&');
                text.push_str(&e.decode().map_err(unescape_error)?);
                text.push(';');
                continue;
            }
            _ => {}
        }
        let trimmed = text.trim_matches([' ', '\t', '\r', '\n']);
        if !trimmed.is_empty() {
            let unescaped =
                quick_xml::escape::unescape(trimmed).map_err(unescape_error)?;
            parser.on_text(&unescaped);
        }
        text.clear();
        match event {
            Event::Start(e) => parser.on_start(&e),
            Event::End(e) => parser.on_end(e.local_name().as_ref()),
            Event::Empty(e) => parser.on_empty(&e),
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(parser.finish())
}

fn unescape_error(err: impl std::fmt::Display) -> String {
    format!("Failed to unescape text: {err}")
}

// ---------------------------------------------------------------------------
// Attribute helper
// ---------------------------------------------------------------------------

/// Extract the `val` attribute from an element event, returning the value as a string.
fn val_attr(e: &BytesStart<'_>) -> Option<String> {
    e.attributes()
        .filter_map(Result::ok)
        .find(|a| a.key.local_name().as_ref() == b"val")
        .map(|a| String::from_utf8_lossy(&a.value).to_string())
}

// ---------------------------------------------------------------------------
// Parser state machine
// ---------------------------------------------------------------------------

#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct ChartParser {
    chart_space: ChartSpace,

    // Chart hierarchy
    in_chart: bool,
    in_plot_area: bool,
    in_bar_chart: bool,
    in_line_chart: bool,

    // Series hierarchy
    in_series: bool,
    in_tx: bool,
    in_cat: bool,
    in_val: bool,
    in_str_ref: bool,
    in_str_cache: bool,
    in_num_ref: bool,
    in_num_cache: bool,
    in_pt: bool,
    in_v: bool,
    in_format_code: bool,
    current_pt_idx: u32,

    // Shape properties
    in_sp_pr: bool,
    in_solid_fill: bool,
    in_ln: bool,

    // Axes
    in_cat_ax: bool,
    in_val_ax: bool,
    in_scaling: bool,

    // Current objects being built
    current_bar: BarChart,
    current_line: LineChart,
    current_series: Series,
    current_str_cache: StringCache,
    current_num_cache: NumericCache,
    current_str_points: Vec<StringPoint>,
    current_num_points: Vec<NumericPoint>,
    current_color_spec: Option<ColorSpec>,
    current_is_line_fill: bool,

    // Current axes
    current_cat_ax: CategoryAxis,
    current_val_ax: ValueAxis,

    // Axis IDs collected from barChart/lineChart
    bar_axis_ids: Vec<u32>,
    line_axis_ids: Vec<u32>,
}

impl ChartParser {
    fn finish(self) -> ChartSpace {
        self.chart_space
    }

    fn start_chart_hierarchy(&mut self, name: &[u8]) -> bool {
        match name {
            b"chart" => self.in_chart = true,
            b"plotArea" if self.in_chart => self.in_plot_area = true,
            b"barChart" if self.in_plot_area => {
                self.in_bar_chart = true;
                self.current_bar = BarChart::default();
                self.bar_axis_ids.clear();
            }
            b"lineChart" if self.in_plot_area => {
                self.in_line_chart = true;
                self.current_line = LineChart::default();
                self.line_axis_ids.clear();
            }
            _ => return false,
        }
        true
    }

    fn start_series_hierarchy(&mut self, e: &BytesStart<'_>, name: &[u8]) -> bool {
        match name {
            b"ser" if self.in_bar_chart || self.in_line_chart => {
                self.in_series = true;
                self.current_series = Series::default();
            }
            b"tx" if self.in_series => self.in_tx = true,
            b"cat" if self.in_series => self.in_cat = true,
            b"val" if self.in_series => self.in_val = true,
            b"strRef" if self.in_tx || self.in_cat => self.in_str_ref = true,
            b"strCache" if self.in_str_ref => {
                self.in_str_cache = true;
                self.current_str_cache = StringCache::default();
                self.current_str_points.clear();
            }
            b"numRef" if self.in_cat || self.in_val => self.in_num_ref = true,
            b"numCache" if self.in_num_ref => {
                self.in_num_cache = true;
                self.current_num_cache = NumericCache::default();
                self.current_num_points.clear();
            }
            b"pt" if self.in_str_cache || self.in_num_cache => {
                self.in_pt = true;
                self.current_pt_idx =
                    val_attr(e).and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            b"v" if self.in_pt => self.in_v = true,
            b"formatCode" if self.in_num_cache => self.in_format_code = true,
            _ => return false,
        }
        true
    }

    fn start_shape_properties(&mut self, name: &[u8]) -> bool {
        match name {
            b"spPr" if self.in_series => {
                self.in_sp_pr = true;
                self.current_color_spec = None;
            }
            b"solidFill" if self.in_sp_pr => {
                self.in_solid_fill = true;
                self.current_is_line_fill = self.in_ln;
            }
            b"ln" if self.in_sp_pr => self.in_ln = true,
            _ => return false,
        }
        true
    }

    fn start_axis_hierarchy(&mut self, name: &[u8]) -> bool {
        match name {
            b"catAx" if self.in_plot_area => {
                self.in_cat_ax = true;
                self.current_cat_ax = CategoryAxis::default();
            }
            b"valAx" if self.in_plot_area => {
                self.in_val_ax = true;
                self.current_val_ax = ValueAxis::default();
            }
            b"scaling" if self.in_cat_ax || self.in_val_ax => self.in_scaling = true,
            _ => return false,
        }
        true
    }

    // -----------------------------------------------------------------------
    // Event::Start
    // -----------------------------------------------------------------------

    fn on_start(&mut self, e: &BytesStart<'_>) {
        let local_name = e.local_name();
        let name = local_name.as_ref();
        if self.start_chart_hierarchy(name) {
            return;
        }
        if self.start_series_hierarchy(e, name) {
            return;
        }
        if self.start_shape_properties(name) {
            return;
        }
        let _ = self.start_axis_hierarchy(name);
    }

    // -----------------------------------------------------------------------
    // Event::End
    // -----------------------------------------------------------------------

    fn on_end(&mut self, name: &[u8]) {
        match name {
            b"chart" => self.in_chart = false,
            b"plotArea" => self.in_plot_area = false,
            b"barChart" if self.in_bar_chart => self.finish_bar_chart(),
            b"lineChart" if self.in_line_chart => self.finish_line_chart(),
            b"ser" if self.in_series => self.finish_series(),
            b"tx" => self.in_tx = false,
            b"cat" => self.in_cat = false,
            b"val" => self.in_val = false,
            b"strRef" if self.in_str_ref => self.finish_str_ref(),
            b"strCache" => self.in_str_cache = false,
            b"numRef" if self.in_num_ref => self.finish_num_ref(),
            b"numCache" => self.in_num_cache = false,
            b"pt" => self.in_pt = false,
            b"v" => self.in_v = false,
            b"formatCode" => self.in_format_code = false,
            b"spPr" if self.in_sp_pr => self.finish_shape_props(),
            b"solidFill" => self.in_solid_fill = false,
            b"ln" => self.in_ln = false,
            b"catAx" if self.in_cat_ax => self.finish_cat_ax(),
            b"valAx" if self.in_val_ax => self.finish_val_ax(),
            b"scaling" => self.in_scaling = false,
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Event::Empty (self-closing tags)
    // -----------------------------------------------------------------------

    fn on_empty(&mut self, e: &BytesStart<'_>) {
        let name = e.local_name();
        match name.as_ref() {
            b"barDir" | b"gapWidth" | b"overlap" if self.in_bar_chart => {
                self.on_empty_bar_props(e, name.as_ref());
            }
            b"grouping" if self.in_bar_chart || self.in_line_chart => {
                self.on_empty_grouping(e);
            }
            b"idx" | b"order" if self.in_series => {
                self.on_empty_series_props(e, name.as_ref());
            }
            b"schemeClr" | b"srgbClr" if self.in_solid_fill => {
                self.on_empty_color(e, name.as_ref());
            }
            b"axId" => self.on_empty_ax_id(e),
            b"delete" | b"axPos" | b"crossAx" | b"crosses" => {
                self.on_empty_axis_props(e, name.as_ref());
            }
            b"min" | b"max" if self.in_scaling => self.on_empty_scaling(e, name.as_ref()),
            b"majorUnit" if self.in_val_ax => {
                if let Some(v) = val_attr(e) {
                    self.current_val_ax.major_unit = v.parse().ok();
                }
            }
            _ => {}
        }
    }

    fn on_empty_bar_props(&mut self, e: &BytesStart<'_>, name: &[u8]) {
        match name {
            b"barDir" => {
                if let Some(v) = val_attr(e) {
                    self.current_bar.direction = match v.as_str() {
                        "bar" => BarDirection::Bar,
                        _ => BarDirection::Column,
                    };
                }
            }
            b"gapWidth" => {
                if let Some(v) = val_attr(e) {
                    self.current_bar.gap_width = v.parse().unwrap_or(150);
                }
            }
            b"overlap" => {
                if let Some(v) = val_attr(e) {
                    self.current_bar.overlap = v.parse().unwrap_or(0);
                }
            }
            _ => {}
        }
    }

    fn on_empty_grouping(&mut self, e: &BytesStart<'_>) {
        if let Some(v) = val_attr(e) {
            let grouping = match v.as_str() {
                "stacked" => Grouping::Stacked,
                "percentStacked" => Grouping::PercentStacked,
                "standard" => Grouping::Standard,
                _ => Grouping::Clustered,
            };
            if self.in_bar_chart {
                self.current_bar.grouping = grouping;
            } else {
                self.current_line.grouping = grouping;
            }
        }
    }

    fn on_empty_series_props(&mut self, e: &BytesStart<'_>, name: &[u8]) {
        match name {
            b"idx" => {
                if let Some(v) = val_attr(e) {
                    self.current_series.idx = v.parse().unwrap_or(0);
                }
            }
            b"order" => {
                if let Some(v) = val_attr(e) {
                    self.current_series.order = v.parse().unwrap_or(0);
                }
            }
            _ => {}
        }
    }

    fn on_empty_color(&mut self, e: &BytesStart<'_>, name: &[u8]) {
        match name {
            b"schemeClr" => {
                if let Some(v) = val_attr(e) {
                    self.current_color_spec = Some(ColorSpec::scheme(&v));
                }
            }
            b"srgbClr" => {
                if let Some(v) = val_attr(e) {
                    self.current_color_spec =
                        Some(ColorSpec::Srgb { val: v, modifiers: vec![] });
                }
            }
            _ => {}
        }
    }

    fn on_empty_axis_props(&mut self, e: &BytesStart<'_>, name: &[u8]) {
        match name {
            b"delete" => self.on_empty_axis_prop(e, |cat, val, v| {
                let deleted = v == "1";
                if let Some(c) = cat {
                    c.delete = deleted;
                }
                if let Some(a) = val {
                    a.delete = deleted;
                }
            }),
            b"axPos" => self.on_empty_axis_prop(e, |cat, val, v| {
                if let Some(c) = cat {
                    c.position = parse_axis_position(&v, AxisPosition::Bottom);
                }
                if let Some(a) = val {
                    a.position = parse_axis_position(&v, AxisPosition::Left);
                }
            }),
            b"crossAx" => self.on_empty_axis_prop(e, |cat, val, v| {
                let id = v.parse().unwrap_or(0);
                if let Some(c) = cat {
                    c.cross_ax = id;
                }
                if let Some(a) = val {
                    a.cross_ax = id;
                }
            }),
            b"crosses" => self.on_empty_axis_prop(e, |cat, val, v| {
                let crosses = match v.as_str() {
                    "min" => AxisCrosses::Min,
                    "max" => AxisCrosses::Max,
                    _ => AxisCrosses::AutoZero,
                };
                if let Some(c) = cat {
                    c.crosses = crosses;
                }
                if let Some(a) = val {
                    a.crosses = crosses;
                }
            }),
            _ => {}
        }
    }

    fn on_empty_scaling(&mut self, e: &BytesStart<'_>, name: &[u8]) {
        if let Some(v) = val_attr(e) {
            let parsed = v.parse().ok();
            match name {
                b"min" => {
                    if self.in_val_ax {
                        self.current_val_ax.scaling.min = parsed;
                    }
                    if self.in_cat_ax {
                        self.current_cat_ax.scaling.min = parsed;
                    }
                }
                b"max" => {
                    if self.in_val_ax {
                        self.current_val_ax.scaling.max = parsed;
                    }
                    if self.in_cat_ax {
                        self.current_cat_ax.scaling.max = parsed;
                    }
                }
                _ => {}
            }
        }
    }

    // -----------------------------------------------------------------------
    // Event::Text
    // -----------------------------------------------------------------------

    fn on_text(&mut self, text: &str) {
        if self.in_format_code {
            self.current_num_cache.format_code = Some(text.to_string());
        } else if self.in_v {
            if self.in_str_cache {
                self.current_str_points.push(StringPoint {
                    idx: self.current_pt_idx,
                    value: text.to_string(),
                });
            } else if self.in_num_cache
                && let Ok(val) = text.parse::<f64>()
            {
                self.current_num_points.push(NumericPoint {
                    idx: self.current_pt_idx,
                    value: val,
                    format_code: None,
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // Completion helpers
    // -----------------------------------------------------------------------

    fn finish_bar_chart(&mut self) {
        if self.bar_axis_ids.len() >= 2 {
            self.current_bar.axis_ids = (self.bar_axis_ids[0], self.bar_axis_ids[1]);
        }
        self.chart_space
            .chart
            .plot_area
            .charts
            .push(ChartKind::Bar(std::mem::take(&mut self.current_bar)));
        self.in_bar_chart = false;
    }

    fn finish_line_chart(&mut self) {
        if self.line_axis_ids.len() >= 2 {
            self.current_line.axis_ids = (self.line_axis_ids[0], self.line_axis_ids[1]);
        }
        self.chart_space
            .chart
            .plot_area
            .charts
            .push(ChartKind::Line(std::mem::take(&mut self.current_line)));
        self.in_line_chart = false;
    }

    fn finish_series(&mut self) {
        if self.in_bar_chart {
            self.current_bar.series.push(std::mem::take(&mut self.current_series));
        } else if self.in_line_chart {
            self.current_line
                .series
                .push(std::mem::take(&mut self.current_series));
        }
        self.in_series = false;
    }

    fn finish_str_ref(&mut self) {
        self.current_str_cache.points = std::mem::take(&mut self.current_str_points);
        self.current_str_cache.pt_count =
            u32::try_from(self.current_str_cache.points.len())
                .expect("string point count should fit in u32");

        let str_ref = StringReference {
            formula: String::new(),
            cache: std::mem::take(&mut self.current_str_cache),
        };

        if self.in_tx {
            self.current_series.tx = Some(SeriesText::Reference(str_ref));
        } else if self.in_cat {
            self.current_series.cat = Some(AxisData::StringRef(str_ref));
        }
        self.in_str_ref = false;
    }

    fn finish_num_ref(&mut self) {
        self.current_num_cache.points = std::mem::take(&mut self.current_num_points);
        self.current_num_cache.pt_count =
            u32::try_from(self.current_num_cache.points.len())
                .expect("numeric point count should fit in u32");

        let num_ref = NumericReference {
            formula: String::new(),
            cache: std::mem::take(&mut self.current_num_cache),
        };

        if self.in_cat {
            self.current_series.cat = Some(AxisData::NumRef(num_ref));
        } else if self.in_val {
            self.current_series.val = Some(NumericData::Reference(num_ref));
        }
        self.in_num_ref = false;
    }

    fn finish_shape_props(&mut self) {
        if let Some(color) = self.current_color_spec.take() {
            let fill = Fill::Solid(SolidFillDef { color });

            if self.in_line_chart && self.current_is_line_fill {
                let line_props =
                    LineProperties { fill: Some(fill), ..Default::default() };
                self.current_series.shape_properties = Some(ShapeProperties {
                    line: Some(line_props),
                    ..Default::default()
                });
            } else {
                self.current_series.shape_properties =
                    Some(ShapeProperties { fill: Some(fill), ..Default::default() });
            }
        }
        self.in_sp_pr = false;
        self.current_is_line_fill = false;
    }

    fn finish_cat_ax(&mut self) {
        self.chart_space
            .chart
            .plot_area
            .axes
            .push(Axis::Category(self.current_cat_ax.clone()));
        self.in_cat_ax = false;
    }

    fn finish_val_ax(&mut self) {
        self.chart_space
            .chart
            .plot_area
            .axes
            .push(Axis::Value(Box::new(self.current_val_ax.clone())));
        self.in_val_ax = false;
    }

    // -----------------------------------------------------------------------
    // Axis helpers (shared catAx/valAx property dispatch)
    // -----------------------------------------------------------------------

    fn on_empty_ax_id(&mut self, e: &BytesStart<'_>) {
        if let Some(v) = val_attr(e)
            && let Ok(id) = v.parse::<u32>()
        {
            if self.in_bar_chart && !self.in_series {
                self.bar_axis_ids.push(id);
            } else if self.in_line_chart && !self.in_series {
                self.line_axis_ids.push(id);
            } else if self.in_cat_ax {
                self.current_cat_ax.id = id;
            } else if self.in_val_ax {
                self.current_val_ax.id = id;
            }
        }
    }

    /// Dispatch an axis property to the active axis (catAx or valAx).
    fn on_empty_axis_prop(
        &mut self,
        e: &BytesStart<'_>,
        apply: impl FnOnce(Option<&mut CategoryAxis>, Option<&mut ValueAxis>, String),
    ) {
        if let Some(v) = val_attr(e) {
            let cat = if self.in_cat_ax { Some(&mut self.current_cat_ax) } else { None };
            let val = if self.in_val_ax { Some(&mut self.current_val_ax) } else { None };
            apply(cat, val, v);
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing helpers
// ---------------------------------------------------------------------------

fn parse_axis_position(val: &str, default: AxisPosition) -> AxisPosition {
    match val {
        "l" => AxisPosition::Left,
        "r" => AxisPosition::Right,
        "t" => AxisPosition::Top,
        "b" => AxisPosition::Bottom,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_bar_chart() {
        let chart_xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart>
    <c:plotArea>
      <c:barChart>
        <c:barDir val="col"/>
        <c:grouping val="clustered"/>
        <c:ser>
          <c:idx val="0"/>
          <c:order val="0"/>
          <c:tx>
            <c:strRef>
              <c:strCache>
                <c:pt idx="0"><c:v>Revenue</c:v></c:pt>
              </c:strCache>
            </c:strRef>
          </c:tx>
          <c:cat>
            <c:strRef>
              <c:strCache>
                <c:pt idx="0"><c:v>Q1</c:v></c:pt>
                <c:pt idx="1"><c:v>Q2</c:v></c:pt>
              </c:strCache>
            </c:strRef>
          </c:cat>
          <c:val>
            <c:numRef>
              <c:numCache>
                <c:formatCode>$#,##0</c:formatCode>
                <c:pt idx="0"><c:v>100</c:v></c:pt>
                <c:pt idx="1"><c:v>150</c:v></c:pt>
              </c:numCache>
            </c:numRef>
          </c:val>
        </c:ser>
        <c:axId val="100"/>
        <c:axId val="200"/>
      </c:barChart>
      <c:catAx>
        <c:axId val="100"/>
        <c:scaling><c:orientation val="minMax"/></c:scaling>
        <c:delete val="0"/>
        <c:axPos val="b"/>
        <c:crossAx val="200"/>
        <c:crosses val="autoZero"/>
      </c:catAx>
      <c:valAx>
        <c:axId val="200"/>
        <c:scaling>
          <c:orientation val="minMax"/>
          <c:min val="0"/>
          <c:max val="200"/>
        </c:scaling>
        <c:delete val="0"/>
        <c:axPos val="l"/>
        <c:crossAx val="100"/>
        <c:crosses val="autoZero"/>
      </c:valAx>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"#;

        let chart =
            parse_chart_space(chart_xml.as_bytes()).expect("Failed to parse chart XML");

        // Verify we got a bar chart
        assert_eq!(chart.chart.plot_area.charts.len(), 1);
        let ChartKind::Bar(bar_chart) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected bar chart");
        };

        assert_eq!(bar_chart.direction, BarDirection::Column);
        assert_eq!(bar_chart.grouping, Grouping::Clustered);
        assert_eq!(bar_chart.series.len(), 1);
        assert_eq!(bar_chart.axis_ids, (100, 200));

        // Verify axes were parsed
        assert_eq!(chart.chart.plot_area.axes.len(), 2);

        // Check category axis
        let cat_ax = chart
            .chart
            .plot_area
            .axes
            .iter()
            .find(|a| matches!(a, Axis::Category(_)))
            .expect("Should have category axis");
        assert_eq!(cat_ax.id(), 100);

        // Check value axis
        let val_ax = chart
            .chart
            .plot_area
            .axes
            .iter()
            .find(|a| matches!(a, Axis::Value(_)))
            .expect("Should have value axis");
        assert_eq!(val_ax.id(), 200);
        if let Axis::Value(v) = val_ax {
            assert_eq!(v.scaling.min, Some(0.0));
            assert_eq!(v.scaling.max, Some(200.0));
            assert_eq!(v.position, AxisPosition::Left);
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn test_parse_combo_chart_with_dual_axes() {
        // Simplified combo chart with bar + line series and dual Y-axes
        let chart_xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart>
    <c:plotArea>
      <c:barChart>
        <c:barDir val="col"/>
        <c:grouping val="clustered"/>
        <c:ser>
          <c:idx val="0"/>
          <c:order val="0"/>
          <c:tx>
            <c:strRef>
              <c:strCache>
                <c:pt idx="0"><c:v>Amount</c:v></c:pt>
              </c:strCache>
            </c:strRef>
          </c:tx>
          <c:spPr>
            <a:solidFill><a:schemeClr val="tx2"/></a:solidFill>
          </c:spPr>
          <c:val>
            <c:numRef>
              <c:numCache>
                <c:pt idx="0"><c:v>500</c:v></c:pt>
                <c:pt idx="1"><c:v>400</c:v></c:pt>
              </c:numCache>
            </c:numRef>
          </c:val>
        </c:ser>
        <c:axId val="100"/>
        <c:axId val="200"/>
      </c:barChart>
      <c:lineChart>
        <c:grouping val="standard"/>
        <c:ser>
          <c:idx val="1"/>
          <c:order val="1"/>
          <c:tx>
            <c:strRef>
              <c:strCache>
                <c:pt idx="0"><c:v>Count</c:v></c:pt>
              </c:strCache>
            </c:strRef>
          </c:tx>
          <c:spPr>
            <a:ln><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln>
          </c:spPr>
          <c:val>
            <c:numRef>
              <c:numCache>
                <c:pt idx="0"><c:v>4500</c:v></c:pt>
                <c:pt idx="1"><c:v>3500</c:v></c:pt>
              </c:numCache>
            </c:numRef>
          </c:val>
        </c:ser>
        <c:axId val="101"/>
        <c:axId val="201"/>
      </c:lineChart>
      <c:catAx>
        <c:axId val="100"/>
        <c:scaling><c:orientation val="minMax"/></c:scaling>
        <c:delete val="0"/>
        <c:axPos val="b"/>
        <c:crossAx val="200"/>
      </c:catAx>
      <c:valAx>
        <c:axId val="200"/>
        <c:scaling>
          <c:orientation val="minMax"/>
          <c:min val="0"/>
          <c:max val="550"/>
        </c:scaling>
        <c:delete val="0"/>
        <c:axPos val="l"/>
        <c:crossAx val="100"/>
      </c:valAx>
      <c:valAx>
        <c:axId val="201"/>
        <c:scaling>
          <c:orientation val="minMax"/>
          <c:min val="2000"/>
          <c:max val="5000"/>
        </c:scaling>
        <c:delete val="0"/>
        <c:axPos val="r"/>
        <c:crossAx val="101"/>
      </c:valAx>
      <c:catAx>
        <c:axId val="101"/>
        <c:scaling><c:orientation val="minMax"/></c:scaling>
        <c:delete val="1"/>
        <c:axPos val="b"/>
        <c:crossAx val="201"/>
      </c:catAx>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"#;

        let chart =
            parse_chart_space(chart_xml.as_bytes()).expect("Failed to parse chart XML");

        // Verify we got both bar and line charts
        assert_eq!(chart.chart.plot_area.charts.len(), 2);

        // Bar chart should use primary axes
        let ChartKind::Bar(bar_chart) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected bar chart first");
        };
        assert_eq!(bar_chart.axis_ids, (100, 200));

        // Line chart should use secondary axes
        let ChartKind::Line(line_chart) = &chart.chart.plot_area.charts[1] else {
            panic!("Expected line chart second");
        };
        assert_eq!(line_chart.axis_ids, (101, 201));

        // Verify we have 4 axes (2 catAx + 2 valAx)
        assert_eq!(chart.chart.plot_area.axes.len(), 4);

        // Check primary value axis (left, 0-550)
        let primary_val_ax = chart
            .chart
            .plot_area
            .axes
            .iter()
            .find_map(|a| match a {
                Axis::Value(v) if v.id == 200 => Some(v),
                _ => None,
            })
            .expect("Should have primary value axis");
        assert_eq!(primary_val_ax.position, AxisPosition::Left);
        assert_eq!(primary_val_ax.scaling.min, Some(0.0));
        assert_eq!(primary_val_ax.scaling.max, Some(550.0));

        // Check secondary value axis (right, 2000-5000)
        let secondary_val_ax = chart
            .chart
            .plot_area
            .axes
            .iter()
            .find_map(|a| match a {
                Axis::Value(v) if v.id == 201 => Some(v),
                _ => None,
            })
            .expect("Should have secondary value axis");
        assert_eq!(secondary_val_ax.position, AxisPosition::Right);
        assert_eq!(secondary_val_ax.scaling.min, Some(2000.0));
        assert_eq!(secondary_val_ax.scaling.max, Some(5000.0));

        // Check secondary category axis is marked as deleted
        let secondary_cat_ax = chart
            .chart
            .plot_area
            .axes
            .iter()
            .find_map(|a| match a {
                Axis::Category(c) if c.id == 101 => Some(c),
                _ => None,
            })
            .expect("Should have secondary category axis");
        assert!(secondary_cat_ax.delete);
    }

    #[test]
    fn test_parse_rgb_color() {
        let chart_xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"
              xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart>
    <c:plotArea>
      <c:barChart>
        <c:barDir val="col"/>
        <c:grouping val="clustered"/>
        <c:ser>
          <c:idx val="0"/>
          <c:spPr>
            <a:solidFill><a:srgbClr val="FF5733"/></a:solidFill>
          </c:spPr>
          <c:val>
            <c:numRef>
              <c:numCache>
                <c:pt idx="0"><c:v>100</c:v></c:pt>
              </c:numCache>
            </c:numRef>
          </c:val>
        </c:ser>
      </c:barChart>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_space(chart_xml.as_bytes()).expect("Failed to parse");
        let ChartKind::Bar(bar_chart) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected bar chart");
        };

        let series = &bar_chart.series[0];
        if let Some(sp) = &series.shape_properties {
            if let Some(Fill::Solid(solid)) = &sp.fill {
                match &solid.color {
                    ColorSpec::Srgb { val, .. } => assert_eq!(val, "FF5733"),
                    _ => panic!("Expected sRGB color"),
                }
            } else {
                panic!("Expected solid fill");
            }
        } else {
            panic!("Expected shape properties");
        }
    }

    #[test]
    fn test_series_helper_methods() {
        let chart_xml = r#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
  <c:chart>
    <c:plotArea>
      <c:barChart>
        <c:barDir val="col"/>
        <c:grouping val="clustered"/>
        <c:ser>
          <c:idx val="0"/>
          <c:cat>
            <c:strRef>
              <c:strCache>
                <c:pt idx="0"><c:v>Jan</c:v></c:pt>
                <c:pt idx="1"><c:v>Feb</c:v></c:pt>
              </c:strCache>
            </c:strRef>
          </c:cat>
          <c:val>
            <c:numRef>
              <c:numCache>
                <c:pt idx="0"><c:v>10</c:v></c:pt>
                <c:pt idx="1"><c:v>20</c:v></c:pt>
              </c:numCache>
            </c:numRef>
          </c:val>
        </c:ser>
      </c:barChart>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"#;

        let chart = parse_chart_space(chart_xml.as_bytes()).expect("Failed to parse");
        let ChartKind::Bar(bar_chart) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected bar chart");
        };

        let series = &bar_chart.series[0];

        // Test categories() helper
        let cats = series.categories().expect("Should have categories");
        assert_eq!(cats.pts.len(), 2);
        assert_eq!(cats.pts[0].v, "Jan");
        assert_eq!(cats.pts[1].v, "Feb");

        // Test values() helper
        let vals = series.values().expect("Should have values");
        assert_eq!(vals.pts.len(), 2);
        assert!((vals.pts[0].v - 10.0).abs() < f64::EPSILON);
        assert!((vals.pts[1].v - 20.0).abs() < f64::EPSILON);
    }

    #[test]
    fn text_with_references_is_read_whole() {
        let chart_xml = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
  <c:chart><c:plotArea><c:barChart>
    <c:ser>
      <c:tx><c:strRef><c:strCache>
        <c:pt idx="0"><c:v> R &amp; D &#8211; &lt;2026&gt; </c:v></c:pt>
      </c:strCache></c:strRef></c:tx>
    </c:ser>
  </c:barChart></c:plotArea></c:chart>
</c:chartSpace>"#;

        let chart =
            parse_chart_space(chart_xml.as_bytes()).expect("Failed to parse chart XML");
        let ChartKind::Bar(bar_chart) = &chart.chart.plot_area.charts[0] else {
            panic!("Expected bar chart");
        };
        let Some(SeriesText::Reference(reference)) = &bar_chart.series[0].tx else {
            panic!("Expected a series name reference");
        };
        assert_eq!(reference.cache.points[0].value, "R & D \u{2013} <2026>");
    }
}
