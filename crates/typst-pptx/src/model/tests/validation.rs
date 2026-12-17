//! `validate()` reports contract violations on directives, slide plans, and deck models.

use crate::model::{
    AssetHandle, DeckItem, DeckModel, DeckSlide, PageDirectives, PlannedItem,
    PlannedPlaceholderFill, PlannedSlide, Point, Rect, Size, SlidePlan, TemplateIdentity,
};

const fn sample_rect() -> Rect {
    Rect::from_origin_size(
        Point { x_pt: 12.0, y_pt: 24.0 },
        Size { w_pt: 320.0, h_pt: 180.0 },
    )
}

#[test]
fn page_directives_validate_reports_invalid_contract_fields() {
    let invalid = PageDirectives {
        page: 0,
        template_identity: Some(TemplateIdentity::default()),
        ooxml_charts: vec![crate::model::OoxmlChartTarget {
            chart_xml: Vec::new(),
            chart_path: None,
            x_pt: 0.0,
            y_pt: 0.0,
            width_pt: 0.0,
            height_pt: -1.0,
            has_explicit_position: false,
        }],
        ..PageDirectives::default()
    };

    let diagnostics = invalid.validate();
    assert!(diagnostics.iter().any(|d| d.message.contains("page must be > 0")));
    assert!(diagnostics.iter().any(|d| {
        d.message
            .contains("template_identity must carry source_path or template_hash")
    }));
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("chart_xml must not be empty"))
    );
}

#[test]
fn slide_plan_validate_reports_duplicate_pages_and_empty_fills() {
    let plan = SlidePlan {
        slides: vec![
            PlannedSlide {
                source_page: 1,
                layout_name: Some("Title".to_string()),
                fills: vec![PlannedPlaceholderFill {
                    placeholder: String::new(),
                    node_ids: Vec::new(),
                    content: None,
                    autostyle: true,
                    autofit: true,
                    paginate: true,
                    rows_per_slide: None,
                }],
                absolute_items: vec![PlannedItem::TextBox {
                    node_ids: Vec::new(),
                    bounds: sample_rect(),
                    paragraphs: Vec::new(),
                    wrap: None,
                    v_align: None,
                    autostyle: false,
                    autofit: false,
                }],
                fallbacks: Vec::new(),
            },
            PlannedSlide {
                source_page: 1,
                layout_name: None,
                fills: Vec::new(),
                absolute_items: Vec::new(),
                fallbacks: Vec::new(),
            },
        ],
        diagnostics: Vec::new(),
    };

    let diagnostics = plan.validate();
    assert!(diagnostics.iter().any(|d| d.message.contains("duplicates page 1")));
    assert!(
        diagnostics
            .iter()
            .any(|d| { d.message.contains("must carry node_ids or resolved content") })
    );
}

#[test]
fn deck_model_validate_reports_missing_asset_handles() {
    let deck = DeckModel {
        size: Size { w_pt: 960.0, h_pt: 540.0 },
        slides: vec![DeckSlide {
            name: Some("Slide 1".to_string()),
            layout_name: Some("Title and Content".to_string()),
            notes: None,
            fills: Vec::new(),
            items: vec![DeckItem::Picture {
                asset: AssetHandle::from("missing-asset"),
                bounds: sample_rect(),
                fit: crate::model::ImageFit::Stretch,
                embedded: None,
                alt: None,
                rotation_deg: 0.0,
            }],
        }],
        ..DeckModel::default()
    };

    let diagnostics = deck.validate();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("references missing asset handle"))
    );
}
