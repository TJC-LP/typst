//! Master slide creation utilities.

use crate::core::config::default_layout_tuning;
use crate::model::Size;
use crate::output::pptx::{
    Frame, LayoutSpec, MasterSpec, PlaceholderKind, PlaceholderSpec,
};

/// Create a smart master slide with Title+Body and Blank layouts.
pub fn create_smart_master(size_pt: Size) -> MasterSpec {
    let tuning = default_layout_tuning();
    let margin = tuning.side_margin_pt;

    MasterSpec {
        name: "Smart Master".to_string(),
        background: None,
        fixed: vec![],
        body_style_levels: None,
        layouts: vec![
            // Layout 0: Title + Body
            LayoutSpec {
                name: "Title and Content".to_string(),
                placeholders: vec![
                    PlaceholderSpec {
                        name: "title".to_string(),
                        ph_type: Some("title".to_string()),
                        kind: PlaceholderKind::Title,
                        idx: 0,
                        frame: Frame {
                            x_pt: margin,
                            y_pt: 60.0,
                            w_pt: 2.0_f64.mul_add(-margin, size_pt.w_pt),
                            h_pt: 80.0,
                        },
                        default_style: None,
                        // OOXML defaults: 7.2pt L/R, 3.6pt T/B
                        levels: vec![],
                        inset_left_pt: 7.2,
                        inset_top_pt: 3.6,
                        inset_right_pt: 7.2,
                        inset_bottom_pt: 3.6,
                    },
                    PlaceholderSpec {
                        name: "body".to_string(),
                        ph_type: Some("body".to_string()),
                        kind: PlaceholderKind::Body,
                        idx: 1,
                        frame: Frame {
                            x_pt: margin,
                            y_pt: 160.0,
                            w_pt: 2.0_f64.mul_add(-margin, size_pt.w_pt),
                            h_pt: size_pt.h_pt - 160.0 - margin,
                        },
                        default_style: None,
                        // OOXML defaults: 7.2pt L/R, 3.6pt T/B
                        levels: vec![],
                        inset_left_pt: 7.2,
                        inset_top_pt: 3.6,
                        inset_right_pt: 7.2,
                        inset_bottom_pt: 3.6,
                    },
                ],
            },
            // Layout 1: Blank (content only)
            LayoutSpec { name: "Blank".to_string(), placeholders: vec![] },
        ],
    }
}
