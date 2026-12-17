//! Stage contracts round-trip through the JSON fixtures.

use crate::model::{
    AssetHandle, AssetKind, AssetRef, AssetStore, DeckItem, DeckModel, DeckSlide,
    DeckTextBox, Diagnostic, DiagnosticSeverity, FontFace, FragmentOwnership, LocatedDoc,
    LocatedFragment, LocatedFragmentKind, LocatedPage, LocatorConfidence, MarkupNode,
    MarkupNodeKind, NamedColor, NodeId, PackageArgument, PackageDirective,
    PackageDirectiveKind, PlannedItem, PlannedPlaceholderFill, PlannedSlide,
    PlanningFallback, Point, Rect, SemanticDoc, SemanticNode, Size, SlidePlan,
    SourceOrigin, SourceSpan, ThemeModel,
};

#[test]
#[allow(clippy::too_many_lines)]
fn stage_contracts_roundtrip_through_json_fixtures() {
    let semantic = SemanticDoc {
        root: MarkupNode {
            children: vec![SemanticNode {
                id: NodeId::from("node-1"),
                kind: MarkupNodeKind::Paragraph,
                children: vec![SemanticNode {
                    id: NodeId::from("node-2"),
                    kind: MarkupNodeKind::Text { text: "hello".to_string() },
                    children: Vec::new(),
                }],
            }],
        },
        directives: vec![PackageDirective {
            id: NodeId::from("directive-1"),
            kind: PackageDirectiveKind::Slide,
            arguments: vec![PackageArgument {
                name: Some("layout".to_string()),
                value: "\"Title and Content\"".to_string(),
            }],
            place_context: None,
            definition_site: false,
        }],
        assets: AssetStore {
            assets: vec![AssetRef {
                handle: AssetHandle::from("image-1"),
                kind: AssetKind::Image,
                source_path: Some("assets/logo.png".to_string()),
                resolved_source_path: None,
                embedded: None,
                chart_source: None,
            }],
        },
        diagnostics: vec![Diagnostic {
            severity: DiagnosticSeverity::Warning,
            message: "compat fallback".to_string(),
            node_id: Some(NodeId::from("node-1")),
            origin: Some(SourceOrigin {
                stage: "locator".to_string(),
                span: Some(SourceSpan {
                    path: Some("slides.typ".to_string()),
                    start: 10,
                    end: 20,
                }),
            }),
        }],
    };

    let located = LocatedDoc {
        semantic: semantic.clone(),
        pages: vec![LocatedPage {
            page: 1,
            fragments: vec![LocatedFragment {
                node_id: NodeId::from("node-1"),
                semantic_node_id: None,
                ownership: Some(FragmentOwnership::FreeContent),
                asset: None,
                shape: None,
                table: None,
                text: None,
                kind: LocatedFragmentKind::Block,
                bounds: Rect::from_origin_size(
                    Point { x_pt: 12.0, y_pt: 24.0 },
                    Size { w_pt: 300.0, h_pt: 40.0 },
                ),
                confidence: LocatorConfidence::Anchored,
                fallback_reason: Some("compat-anchor".to_string()),
            }],
        }],
        diagnostics: Vec::new(),
    };

    let plan = SlidePlan {
        slides: vec![PlannedSlide {
            source_page: 1,
            layout_name: Some("Title and Content".to_string()),
            fills: vec![PlannedPlaceholderFill {
                placeholder: "title".to_string(),
                node_ids: vec![NodeId::from("node-1")],
                content: None,
                autostyle: true,
                autofit: true,
                paginate: true,
                rows_per_slide: None,
            }],
            absolute_items: vec![
                PlannedItem::TextBox {
                    node_ids: vec![NodeId::from("node-2")],
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 10.0, y_pt: 20.0 },
                        Size { w_pt: 200.0, h_pt: 30.0 },
                    ),
                    paragraphs: Vec::new(),
                    wrap: None,
                    v_align: None,
                    autostyle: false,
                    autofit: false,
                },
                PlannedItem::Group {
                    items: vec![PlannedItem::Table {
                        node_id: Some(NodeId::from("node-3")),
                        bounds: Rect::from_origin_size(
                            Point { x_pt: 40.0, y_pt: 90.0 },
                            Size { w_pt: 240.0, h_pt: 120.0 },
                        ),
                        grid: Vec::new(),
                        col_widths_pt: Vec::new(),
                        row_heights_pt: Vec::new(),
                        header_rows: 1,
                    }],
                },
            ],
            fallbacks: vec![PlanningFallback {
                rule: "compat-layout".to_string(),
                reason: "legacy placeholder match".to_string(),
            }],
        }],
        diagnostics: semantic.diagnostics.clone(),
    };

    let deck = DeckModel {
        size: Size { w_pt: 960.0, h_pt: 540.0 },
        slides: vec![DeckSlide {
            name: Some("Slide 1".to_string()),
            layout_name: Some("Title and Content".to_string()),
            notes: None,
            fills: vec![PlannedPlaceholderFill {
                placeholder: "title".to_string(),
                node_ids: vec![NodeId::from("node-1")],
                content: None,
                autostyle: true,
                autofit: true,
                paginate: true,
                rows_per_slide: None,
            }],
            items: vec![
                DeckItem::TextBox(DeckTextBox {
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 10.0, y_pt: 20.0 },
                        Size { w_pt: 200.0, h_pt: 30.0 },
                    ),
                    node_ids: vec![NodeId::from("node-2")],
                    paragraphs: Vec::new(),
                    wrap: None,
                    v_align: None,
                    autostyle: false,
                    autofit: false,
                    insets: None,
                    fallback: None,
                    rotation_deg: 0.0,
                }),
                DeckItem::Picture {
                    asset: AssetHandle::from("image-1"),
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 300.0, y_pt: 40.0 },
                        Size { w_pt: 160.0, h_pt: 90.0 },
                    ),
                    fit: crate::model::ImageFit::Stretch,
                    embedded: None,
                    alt: None,
                    rotation_deg: 0.0,
                },
                DeckItem::Table {
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 40.0, y_pt: 90.0 },
                        Size { w_pt: 240.0, h_pt: 120.0 },
                    ),
                    grid: Vec::new(),
                    col_widths_pt: Vec::new(),
                    row_heights_pt: Vec::new(),
                    header_rows: 0,
                },
            ],
        }],
        assets: semantic.assets.clone(),
        theme: Some(ThemeModel {
            name: Some("brand".to_string()),
            colors: vec![NamedColor {
                name: "accent1".to_string(),
                rgb_hex: "112233".to_string(),
            }],
            fonts: vec![FontFace {
                role: "major".to_string(),
                family: "Aptos Display".to_string(),
            }],
        }),
        diagnostics: Vec::new(),
    };

    let semantic_json =
        serde_json::to_string_pretty(&semantic).expect("semantic should serialize");
    let located_json =
        serde_json::to_string_pretty(&located).expect("located should serialize");
    let plan_json = serde_json::to_string_pretty(&plan).expect("plan should serialize");
    let deck_json = serde_json::to_string_pretty(&deck).expect("deck should serialize");

    assert_eq!(
        serde_json::from_str::<SemanticDoc>(&semantic_json)
            .expect("semantic should deserialize"),
        semantic
    );
    assert_eq!(
        serde_json::from_str::<LocatedDoc>(&located_json)
            .expect("located should deserialize"),
        located
    );
    assert_eq!(
        serde_json::from_str::<SlidePlan>(&plan_json).expect("plan should deserialize"),
        plan
    );
    assert_eq!(
        serde_json::from_str::<DeckModel>(&deck_json).expect("deck should deserialize"),
        deck
    );
}
