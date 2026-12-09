//! `DrawingML` chart XML parser
//!
//! Parses chart XML from PPTX/XLSX files into the AST types.

use crate::ast::ChartSpace;

mod chart;
// mod series;
// mod axis;
// mod style;

/// Parse `DrawingML` chart XML into a `ChartSpace` AST.
///
/// # Arguments
/// * `xml_bytes` - Raw XML bytes from a chart file (e.g., `ppt/charts/chart1.xml`)
///
/// # Example
/// ```ignore
/// use drawingml_charts::parse_chart_xml;
///
/// let chart = parse_chart_xml(xml_bytes)?;
/// println!("Chart has {} series", chart.chart.plot_area.charts.len());
/// ```
///
/// # Errors
///
/// Returns an error if the XML stream cannot be parsed into a supported chart AST.
pub fn parse_chart_xml(xml_bytes: &[u8]) -> Result<ChartSpace, String> {
    chart::parse_chart_space(xml_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_empty_chart() {
        let xml = br#"<?xml version="1.0"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
  <c:chart>
    <c:plotArea>
      <c:barChart>
        <c:barDir val="col"/>
        <c:grouping val="clustered"/>
      </c:barChart>
    </c:plotArea>
  </c:chart>
</c:chartSpace>"#;

        let result = parse_chart_xml(xml);
        assert!(result.is_ok(), "Failed to parse: {:?}", result.err());
    }
}
