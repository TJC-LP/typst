//! `DrawingML` chart XML serialization.
//!
//! This module converts `ChartSpace` AST back to `DrawingML` XML format (ECMA-376 Part 1, Section 21.2).
//! This is the inverse operation of the parser module.
//!
//! ## Usage
//!
//! ```rust,ignore
//! use drawingml_charts::{ChartSpace, serializer};
//!
//! let chart = ChartSpace::default();
//! let xml_bytes = serializer::serialize_chart_xml(&chart)?;
//! ```

mod axis;
mod chart;
mod series;
mod style;

use crate::ast::ChartSpace;
use quick_xml::Writer;
use std::io::Cursor;

pub use chart::serialize_chart_space;

/// XML namespace constants for `DrawingML` charts.
pub mod ns {
    /// Chart namespace (c:)
    pub const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    /// `DrawingML` namespace (a:)
    pub const DRAWING_ML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    /// Relationships namespace (r:)
    pub const RELATIONSHIPS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    /// Chart 2014 extensions (c14:)
    pub const CHART_EX: &str = "http://schemas.microsoft.com/office/drawing/2014/chart";
}

/// Serialize a `ChartSpace` to `DrawingML` XML bytes.
///
/// # Arguments
/// * `chart` - The chart AST to serialize
///
/// # Returns
/// XML bytes representing the chart in `DrawingML` format
///
/// # Errors
///
/// Returns an error if writing XML into the output buffer fails.
pub fn serialize_chart_xml(chart: &ChartSpace) -> Result<Vec<u8>, String> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    // Write XML declaration
    writer
        .write_event(quick_xml::events::Event::Decl(quick_xml::events::BytesDecl::new(
            "1.0",
            Some("UTF-8"),
            Some("yes"),
        )))
        .map_err(|e| format!("Failed to write XML declaration: {e}"))?;

    // Serialize the chart space
    serialize_chart_space(&mut writer, chart)?;

    Ok(writer.into_inner().into_inner())
}

/// Helper to create an element with text content.
pub(crate) fn write_element_with_text<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &[u8],
    text: &str,
) -> Result<(), String> {
    use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

    writer
        .write_event(Event::Start(BytesStart::new(std::str::from_utf8(name).unwrap())))
        .map_err(|e| format!("Failed to write start element: {e}"))?;
    writer
        .write_event(Event::Text(BytesText::new(text)))
        .map_err(|e| format!("Failed to write text: {e}"))?;
    writer
        .write_event(Event::End(BytesEnd::new(std::str::from_utf8(name).unwrap())))
        .map_err(|e| format!("Failed to write end element: {e}"))?;

    Ok(())
}

/// Helper to create an empty element with attributes.
pub(crate) fn write_empty_element<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &[u8],
    attrs: &[(&str, &str)],
) -> Result<(), String> {
    use quick_xml::events::{BytesStart, Event};

    let mut elem = BytesStart::new(std::str::from_utf8(name).unwrap());
    for (key, value) in attrs {
        elem.push_attribute((*key, *value));
    }
    writer
        .write_event(Event::Empty(elem))
        .map_err(|e| format!("Failed to write empty element: {e}"))?;

    Ok(())
}

/// Helper to write a boolean value element (c:val="1" or c:val="0").
pub(crate) fn write_bool_val<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &[u8],
    value: bool,
) -> Result<(), String> {
    write_empty_element(writer, name, &[("val", if value { "1" } else { "0" })])
}

/// Helper to write an integer value element.
pub(crate) fn write_int_val<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &[u8],
    value: i64,
) -> Result<(), String> {
    let val_str = value.to_string();
    write_empty_element(writer, name, &[("val", &val_str)])
}

/// Helper to write a float value element.
pub(crate) fn write_float_val<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &[u8],
    value: f64,
) -> Result<(), String> {
    let val_str = value.to_string();
    write_empty_element(writer, name, &[("val", &val_str)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{
        Axis, AxisPosition, BarChart, BarDirection, CategoryAxis, Chart, ChartKind,
        ColorSpec, DataLabel, DataLabelPosition, DataLabels, DataPoint, Fill, Grouping,
        LineChart, NumericCache, NumericData, NumericPoint, NumericReference,
        ParagraphProperties, PlotArea, RunProperties, Series, ShapeProperties,
        SolidFillDef, StringCache, StringLiteral, StringPoint, StringReference,
        TextParagraph, TextProperties, ValueAxis,
    };

    #[test]
    fn test_serialize_empty_chart() {
        let chart = ChartSpace::default();
        let result = serialize_chart_xml(&chart);
        assert!(result.is_ok());

        let xml = String::from_utf8(result.unwrap()).unwrap();
        assert!(xml.contains("c:chartSpace"));
        assert!(xml.contains("xmlns:c="));
    }

    #[test]
    fn test_serialize_bar_chart() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let result = serialize_chart_xml(&chart);
        assert!(result.is_ok());

        let xml = String::from_utf8(result.unwrap()).unwrap();
        assert!(xml.contains("c:barChart"));
        assert!(xml.contains("c:barDir"));
    }

    /// Build a sample bar chart with category and numeric data for round-trip testing.
    fn build_sample_bar_chart() -> ChartSpace {
        let series = Series {
            idx: 0,
            order: 0,
            cat: Some(crate::ast::AxisData::StringRef(StringReference {
                formula: "Sheet1!$A$2:$A$4".to_string(),
                cache: StringCache {
                    pt_count: 3,
                    points: vec![
                        StringPoint { idx: 0, value: "Q1".to_string() },
                        StringPoint { idx: 1, value: "Q2".to_string() },
                        StringPoint { idx: 2, value: "Q3".to_string() },
                    ],
                },
            })),
            val: Some(NumericData::Reference(NumericReference {
                formula: "Sheet1!$B$2:$B$4".to_string(),
                cache: NumericCache {
                    format_code: Some("General".to_string()),
                    pt_count: 3,
                    points: vec![
                        NumericPoint { idx: 0, value: 100.0, format_code: None },
                        NumericPoint { idx: 1, value: 150.0, format_code: None },
                        NumericPoint { idx: 2, value: 125.0, format_code: None },
                    ],
                },
            })),
            ..Default::default()
        };

        ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        series: vec![series],
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        ..Default::default()
                    })],
                    axes: vec![
                        Axis::Category(CategoryAxis {
                            id: 1,
                            position: AxisPosition::Bottom,
                            cross_ax: 2,
                            ..Default::default()
                        }),
                        Axis::Value(Box::new(ValueAxis {
                            id: 2,
                            position: AxisPosition::Left,
                            cross_ax: 1,
                            ..Default::default()
                        })),
                    ],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Verify that serialized XML contains required chart elements.
    fn verify_bar_chart_xml_elements(xml: &str) {
        assert!(xml.contains("c:chartSpace"), "Missing chartSpace element");
        assert!(xml.contains("c:barChart"), "Missing barChart element");
        assert!(xml.contains("c:ser"), "Missing series element");
        assert!(xml.contains("c:cat"), "Missing category element");
        assert!(xml.contains("c:val"), "Missing value element");
        assert!(xml.contains("c:catAx"), "Missing category axis");
        assert!(xml.contains("c:valAx"), "Missing value axis");
        assert!(xml.contains("Q1"), "Missing category data");
        assert!(xml.contains("100"), "Missing value data");
    }

    /// Verify that a parsed bar chart has the expected structure and data.
    fn verify_parsed_bar_chart_structure(parsed: &ChartSpace) {
        assert_eq!(parsed.chart.plot_area.charts.len(), 1);
        if let ChartKind::Bar(bar) = &parsed.chart.plot_area.charts[0] {
            assert_eq!(bar.direction, BarDirection::Column);
            assert_eq!(bar.grouping, Grouping::Clustered);
            assert_eq!(bar.series.len(), 1);

            let series = &bar.series[0];
            if let Some(crate::ast::AxisData::StringRef(cat)) = &series.cat {
                assert_eq!(cat.cache.points.len(), 3);
                assert_eq!(cat.cache.points[0].value, "Q1");
            } else {
                panic!("Expected StringRef category data");
            }

            if let Some(NumericData::Reference(val)) = &series.val {
                assert_eq!(val.cache.points.len(), 3);
                assert!((val.cache.points[0].value - 100.0).abs() < 0.01);
            } else {
                panic!("Expected NumericReference value data");
            }
        } else {
            panic!("Expected bar chart");
        }
    }

    /// Regression test: `dLblPos val="bestFit"` is only valid for pie/doughnut
    /// charts. Emitting it on bar charts triggers a repair dialog.
    /// The serializer must omit `dLblPos` when the position is `BestFit` (the
    /// default), letting the host choose the chart-type-appropriate default.
    #[test]
    fn bar_chart_with_default_data_labels_omits_best_fit_position() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        series: vec![Series { idx: 0, order: 0, ..Default::default() }],
                        data_labels: Some(DataLabels {
                            position: DataLabelPosition::BestFit,
                            show_val: true,
                            ..Default::default()
                        }),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let xml_bytes = serialize_chart_xml(&chart).expect("serialize should succeed");
        let xml = String::from_utf8(xml_bytes).unwrap();

        assert!(
            !xml.contains("dLblPos"),
            "bar chart must not emit dLblPos for BestFit default — \
             bestFit is invalid for bar charts and triggers PowerPoint repair:\n{xml}"
        );
        assert!(
            xml.contains("<c:showVal val=\"1\""),
            "data labels should still be emitted even without dLblPos"
        );
    }

    /// Regression test: `c:txPr` must precede `c:dLblPos` and `c:show*`
    /// children inside `c:dLbls`. `PowerPoint` can repair or ignore data label
    /// text styling when `txPr` is serialized after the show flags.
    #[test]
    fn data_labels_serialize_text_properties_before_position_and_show_flags() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Line(LineChart {
                        grouping: Grouping::Standard,
                        axis_ids: (1, 2),
                        series: vec![Series { idx: 0, order: 0, ..Default::default() }],
                        data_labels: Some(DataLabels {
                            position: DataLabelPosition::Top,
                            show_val: true,
                            text_properties: Some(TextProperties {
                                paragraphs: vec![TextParagraph {
                                    properties: Some(ParagraphProperties {
                                        def_rpr: Some(RunProperties {
                                            sz: Some(800),
                                            ..Default::default()
                                        }),
                                        ..Default::default()
                                    }),
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let xml_bytes = serialize_chart_xml(&chart).expect("serialize should succeed");
        let xml = String::from_utf8(xml_bytes).unwrap();
        let dlbls_start = xml.find("<c:dLbls>").expect("expected data labels");
        let dlbls_end = xml[dlbls_start..]
            .find("</c:dLbls>")
            .map(|idx| dlbls_start + idx)
            .expect("expected data labels end");
        let dlbls = &xml[dlbls_start..dlbls_end];

        let tx_pr = dlbls.find("<c:txPr>").expect("expected text properties");
        let pos = dlbls.find("<c:dLblPos").expect("expected data label position");
        let show_val = dlbls.find("<c:showVal").expect("expected showVal");

        assert!(tx_pr < pos, "data label text properties must precede dLblPos:\n{dlbls}");
        assert!(
            tx_pr < show_val,
            "data label text properties must precede show flags:\n{dlbls}"
        );
    }

    /// Schema-order test: per-point `c:dLbl` overrides (deleted
    /// labels from `label-skip`) must serialize as the FIRST children of
    /// `c:dLbls` — the `CT_DLbls` sequence requires every `c:dLbl` before
    /// `numFmt`/`txPr`/`dLblPos`/`show*`, and a deleted label carries only
    /// idx + delete.
    #[test]
    fn data_labels_serialize_deleted_dlbl_overrides_first() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        series: vec![Series { idx: 0, order: 0, ..Default::default() }],
                        data_labels: Some(DataLabels {
                            position: DataLabelPosition::OutsideEnd,
                            show_val: true,
                            number_format: Some(crate::ast::DataLabelNumberFormat {
                                format_code: "#,##0".to_string(),
                                source_linked: false,
                            }),
                            text_properties: Some(TextProperties {
                                paragraphs: vec![TextParagraph {
                                    properties: Some(ParagraphProperties {
                                        def_rpr: Some(RunProperties {
                                            sz: Some(800),
                                            ..Default::default()
                                        }),
                                        ..Default::default()
                                    }),
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }),
                            data_label: vec![DataLabel {
                                idx: 2,
                                delete: Some(true),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let xml_bytes = serialize_chart_xml(&chart).expect("serialize should succeed");
        let xml = String::from_utf8(xml_bytes).unwrap();
        let dlbls_start = xml.find("<c:dLbls>").expect("expected data labels");
        let dlbls_end = xml[dlbls_start..]
            .find("</c:dLbls>")
            .map(|idx| dlbls_start + idx)
            .expect("expected data labels end");
        let dlbls = &xml[dlbls_start..dlbls_end];

        let dlbl = dlbls.find("<c:dLbl>").expect("expected deleted dLbl override");
        assert!(
            dlbls.contains("<c:dLbl><c:idx val=\"2\"/><c:delete val=\"1\"/></c:dLbl>"),
            "deleted dLbl must carry only idx + delete:\n{dlbls}"
        );
        for later in ["<c:numFmt", "<c:txPr>", "<c:dLblPos", "<c:showVal"] {
            let pos = dlbls
                .find(later)
                .unwrap_or_else(|| panic!("expected {later} inside dLbls:\n{dlbls}"));
            assert!(dlbl < pos, "c:dLbl overrides must precede {later}:\n{dlbls}");
        }
    }

    /// A `c:dLbl` override that neither deletes the label nor sets any
    /// property must fail loudly instead of emitting an empty override group.
    #[test]
    fn empty_dlbl_override_is_rejected() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        series: vec![Series { idx: 0, order: 0, ..Default::default() }],
                        data_labels: Some(DataLabels {
                            show_val: true,
                            data_label: vec![DataLabel {
                                idx: 1,
                                delete: None,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }),
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let err =
            serialize_chart_xml(&chart).expect_err("empty override must be rejected");
        assert!(
            err.contains("Empty c:dLbl override for data point 1"),
            "error should name the empty override: {err}"
        );
    }

    /// A single-series column chart whose series carries `data_labels`.
    fn chart_with_series_labels(data_labels: DataLabels) -> ChartSpace {
        bar_chart_space(vec![Series {
            idx: 0,
            order: 0,
            data_labels: Some(data_labels),
            val: Some(single_point_values(7.6)),
            ..Default::default()
        }])
    }

    /// Run properties for a 12pt #262626 Arial label run.
    fn label_run_properties() -> RunProperties {
        RunProperties {
            sz: Some(1200),
            solid_fill: Some(SolidFillDef {
                color: ColorSpec::Srgb { val: "262626".to_string(), modifiers: vec![] },
            }),
            latin: Some(crate::ast::FontReference {
                typeface: Some("Arial".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// A static-text `c:dLbl` writes the override group in
    /// `CT_DLbl` order (`tx`, `dLblPos`, the `show*` flags) with the exact
    /// typed string in a `c:rich` run, while a deleted label keeps its
    /// byte-identical idx + delete shape.
    #[test]
    fn static_text_dlbl_writes_rich_text_in_schema_order() {
        let chart = chart_with_series_labels(DataLabels {
            show_val: true,
            position: DataLabelPosition::OutsideEnd,
            data_label: vec![
                DataLabel {
                    idx: 0,
                    tx: Some(crate::ast::DataLabelText::Rich(TextProperties {
                        paragraphs: vec![TextParagraph {
                            runs: vec![crate::ast::TextRun {
                                properties: Some(label_run_properties()),
                                text: "$7.1\u{2013}7.6M".to_string(),
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    })),
                    position: Some(DataLabelPosition::OutsideEnd),
                    show_legend_key: Some(false),
                    show_val: Some(true),
                    show_cat_name: Some(false),
                    show_ser_name: Some(false),
                    show_percent: Some(false),
                    show_bubble_size: Some(false),
                    ..Default::default()
                },
                DataLabel {
                    idx: 1,
                    delete: Some(true),
                    // Ignored: a deleted label carries only idx + delete.
                    show_val: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });

        let xml =
            String::from_utf8(serialize_chart_xml(&chart).expect("serialize")).unwrap();
        assert!(
            xml.contains(
                "<c:dLbl><c:idx val=\"0\"/><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r>\
                 <a:rPr sz=\"1200\"><a:solidFill><a:srgbClr val=\"262626\"/></a:solidFill>\
                 <a:latin typeface=\"Arial\"/></a:rPr><a:t>$7.1\u{2013}7.6M</a:t></a:r></a:p>\
                 </c:rich></c:tx><c:dLblPos val=\"outEnd\"/><c:showLegendKey val=\"0\"/>\
                 <c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/>\
                 <c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbl>"
            ),
            "static label must write the override group in schema order:\n{xml}"
        );
        assert!(
            xml.contains("<c:dLbl><c:idx val=\"1\"/><c:delete val=\"1\"/></c:dLbl>"),
            "deleted label must stay idx + delete only:\n{xml}"
        );
    }

    /// An override without a position omits `c:dLblPos`, and a `BestFit`
    /// position is omitted too (it is invalid on bar charts).
    #[test]
    fn dlbl_override_omits_unset_and_best_fit_positions() {
        let chart = chart_with_series_labels(DataLabels {
            show_val: true,
            data_label: vec![
                DataLabel { idx: 0, show_val: Some(true), ..Default::default() },
                DataLabel {
                    idx: 1,
                    position: Some(DataLabelPosition::BestFit),
                    show_val: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let xml =
            String::from_utf8(serialize_chart_xml(&chart).expect("serialize")).unwrap();
        assert!(
            xml.contains("<c:dLbl><c:idx val=\"0\"/><c:showVal val=\"1\"/></c:dLbl>")
        );
        assert!(
            xml.contains("<c:dLbl><c:idx val=\"1\"/><c:showVal val=\"1\"/></c:dLbl>")
        );
    }

    /// A bar data point with `invert_if_negative` writes it right
    /// after `c:idx` and before `c:spPr` (`CT_DPt` order); `None` omits it,
    /// keeping pie data points byte-identical.
    #[test]
    fn data_point_invert_if_negative_precedes_sp_pr() {
        let fill = ShapeProperties {
            fill: Some(Fill::Solid(SolidFillDef {
                color: ColorSpec::Srgb { val: "A6A6A6".to_string(), modifiers: vec![] },
            })),
            ..Default::default()
        };
        let chart = bar_chart_space(vec![Series {
            idx: 0,
            order: 0,
            data_points: vec![
                DataPoint {
                    idx: 0,
                    invert_if_negative: Some(false),
                    shape_properties: Some(fill.clone()),
                    ..Default::default()
                },
                DataPoint {
                    idx: 1,
                    shape_properties: Some(fill),
                    ..Default::default()
                },
            ],
            val: Some(single_point_values(-3.0)),
            ..Default::default()
        }]);
        let xml =
            String::from_utf8(serialize_chart_xml(&chart).expect("serialize")).unwrap();
        assert!(
            xml.contains(
                "<c:dPt><c:idx val=\"0\"/><c:invertIfNegative val=\"0\"/><c:spPr>\
                 <a:solidFill><a:srgbClr val=\"A6A6A6\"/></a:solidFill></c:spPr></c:dPt>"
            ),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<c:dPt><c:idx val=\"1\"/><c:spPr><a:solidFill><a:srgbClr val=\"A6A6A6\"/>\
                 </a:solidFill></c:spPr></c:dPt>"
            ),
            "{xml}"
        );
    }

    /// `c:roundedCorners` is omitted unless authored, and an authored
    /// `false` writes `val="0"` before `c:chart` (`CT_ChartSpace` order).
    #[test]
    fn rounded_corners_is_written_only_when_authored() {
        let default_xml = String::from_utf8(
            serialize_chart_xml(&ChartSpace::default()).expect("serialize"),
        )
        .unwrap();
        assert!(!default_xml.contains("roundedCorners"));

        let square = ChartSpace { rounded_corners: Some(false), ..Default::default() };
        let xml =
            String::from_utf8(serialize_chart_xml(&square).expect("serialize")).unwrap();
        let rounded = xml.find("<c:roundedCorners val=\"0\"/>").expect("roundedCorners");
        assert!(rounded < xml.find("<c:chart>").expect("chart"), "{xml}");
    }

    /// The shared text-body writer keeps `c:txPr` bytes unchanged.
    #[test]
    fn text_properties_bytes_are_unchanged_by_the_shared_body_writer() {
        let chart = chart_with_series_labels(DataLabels {
            show_val: true,
            text_properties: Some(TextProperties {
                paragraphs: vec![TextParagraph {
                    properties: Some(ParagraphProperties {
                        def_rpr: Some(RunProperties {
                            sz: Some(800),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        });
        let xml =
            String::from_utf8(serialize_chart_xml(&chart).expect("serialize")).unwrap();
        assert!(xml.contains(
            "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"800\"/></a:pPr></a:p></c:txPr>"
        ));
    }

    /// Slice serialized chart XML into its `<c:ser>...</c:ser>` sections.
    fn ser_sections(xml: &str) -> Vec<&str> {
        let mut sections = Vec::new();
        let mut rest = xml;
        while let Some(start) = rest.find("<c:ser>") {
            let after = &rest[start..];
            let end =
                after.find("</c:ser>").expect("ser should close") + "</c:ser>".len();
            sections.push(&after[..end]);
            rest = &after[end..];
        }
        sections
    }

    /// A single-point `c:val` payload so the series carries a `c:val` element
    /// to position against.
    fn single_point_values(value: f64) -> NumericData {
        NumericData::Reference(NumericReference {
            formula: "Sheet1!$B$2".to_string(),
            cache: NumericCache {
                format_code: None,
                pt_count: 1,
                points: vec![NumericPoint { idx: 0, value, format_code: None }],
            },
        })
    }

    /// Wrap a list of series in a clustered column chart.
    fn bar_chart_space(series: Vec<Series>) -> ChartSpace {
        ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Bar(BarChart {
                        direction: BarDirection::Column,
                        grouping: Grouping::Clustered,
                        gap_width: 150,
                        overlap: 0,
                        axis_ids: (1, 2),
                        series,
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Regression test: `PowerPoint` treats a bar series with no
    /// `c:invertIfNegative` as "invert", so negative bars render white with a
    /// black outline. Excel always writes an explicit value on every bar series;
    /// so must we — `val="0"` even when the flag is off — in the `CT_BarSer`
    /// position (after `c:spPr`, before `c:dPt`/`c:dLbls`/`c:cat`).
    #[test]
    fn bar_series_always_emit_invert_if_negative_after_sp_pr_before_cat() {
        let styled = Series {
            idx: 0,
            order: 0,
            tx: Some(crate::ast::SeriesText::Value("Net Revenue".to_string())),
            shape_properties: Some(ShapeProperties {
                fill: Some(Fill::Solid(SolidFillDef {
                    color: ColorSpec::Srgb {
                        val: "4472C4".to_string(),
                        modifiers: vec![],
                    },
                })),
                ..Default::default()
            }),
            data_points: vec![DataPoint { idx: 0, ..Default::default() }],
            cat: Some(crate::ast::AxisData::StringLit(StringLiteral {
                pt_count: 1,
                points: vec![StringPoint { idx: 0, value: "FY23".to_string() }],
            })),
            val: Some(single_point_values(-120.0)),
            ..Default::default()
        };
        // No spPr: the element must then follow c:tx directly.
        let unstyled = Series {
            idx: 1,
            order: 1,
            tx: Some(crate::ast::SeriesText::Value("Gross Profit".to_string())),
            val: Some(single_point_values(340.0)),
            ..Default::default()
        };

        let xml_bytes = serialize_chart_xml(&bar_chart_space(vec![styled, unstyled]))
            .expect("serialize");
        let xml = String::from_utf8(xml_bytes).unwrap();
        let sers = ser_sections(&xml);
        assert_eq!(sers.len(), 2, "expected two series:\n{xml}");

        for ser in &sers {
            assert_eq!(
                ser.matches("<c:invertIfNegative val=\"0\"/>").count(),
                1,
                "each bar series must carry exactly one explicit invertIfNegative:\n{ser}"
            );
        }

        let invert = sers[0].find("<c:invertIfNegative").unwrap();
        let sp_pr_end = sers[0].find("</c:spPr>").expect("expected spPr");
        let d_pt = sers[0].find("<c:dPt>").expect("expected dPt");
        let cat = sers[0].find("<c:cat>").expect("expected cat");
        assert!(sp_pr_end < invert, "invertIfNegative must follow c:spPr:\n{}", sers[0]);
        assert!(
            invert < d_pt && invert < cat,
            "invertIfNegative must precede c:dPt and c:cat:\n{}",
            sers[0]
        );

        let invert = sers[1].find("<c:invertIfNegative").unwrap();
        let tx_end = sers[1].find("</c:tx>").expect("expected tx");
        let val = sers[1].find("<c:val>").expect("expected val");
        assert!(
            tx_end < invert && invert < val,
            "without spPr, invertIfNegative must sit between c:tx and c:val:\n{}",
            sers[1]
        );
    }

    /// A bar series that opts into inversion serializes `val="1"`.
    #[test]
    fn bar_series_invert_if_negative_true_serializes_as_one() {
        let series = Series {
            idx: 0,
            order: 0,
            invert_if_negative: true,
            ..Default::default()
        };
        let xml_bytes =
            serialize_chart_xml(&bar_chart_space(vec![series])).expect("serialize");
        let xml = String::from_utf8(xml_bytes).unwrap();
        assert_eq!(xml.matches("<c:invertIfNegative val=\"1\"/>").count(), 1);
        assert!(!xml.contains("<c:invertIfNegative val=\"0\"/>"));
    }

    /// `c:invertIfNegative` is not part of `CT_LineSer` — line series must not
    /// emit it even though they share the `Series` AST with bar series.
    #[test]
    fn line_series_never_emit_invert_if_negative() {
        let chart = ChartSpace {
            chart: Chart {
                plot_area: PlotArea {
                    charts: vec![ChartKind::Line(LineChart {
                        grouping: Grouping::Standard,
                        axis_ids: (1, 2),
                        series: vec![
                            Series {
                                idx: 0,
                                order: 0,
                                val: Some(single_point_values(-1.0)),
                                ..Default::default()
                            },
                            Series {
                                idx: 1,
                                order: 1,
                                invert_if_negative: true,
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    })],
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let xml_bytes = serialize_chart_xml(&chart).expect("serialize");
        let xml = String::from_utf8(xml_bytes).unwrap();
        assert_eq!(ser_sections(&xml).len(), 2);
        assert!(
            !xml.contains("invertIfNegative"),
            "line series must not emit invertIfNegative:\n{xml}"
        );
    }

    #[test]
    fn test_roundtrip_bar_chart_with_data() {
        let chart = build_sample_bar_chart();

        // Serialize
        let xml_bytes = serialize_chart_xml(&chart).expect("Failed to serialize chart");
        let xml = String::from_utf8(xml_bytes.clone()).unwrap();

        verify_bar_chart_xml_elements(&xml);

        // Round-trip: parse the serialized XML
        let parsed = crate::parser::parse_chart_xml(&xml_bytes)
            .expect("Failed to parse serialized chart");

        verify_parsed_bar_chart_structure(&parsed);
    }
}
