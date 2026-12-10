//! Reads a direct text box from the label the deck template puts on the
//! `place` that draws it: `pptx:slide:<page>:dtb:<index>:<fields>`, its
//! geometry and switches as `key=value` fields joined by `;`:
//!
//! - `x`, `y`, `w`, `h`: the text box on the slide, insets included, in pt
//! - `tv`: where its text sits vertically (`top`, `middle`, `bottom`)
//! - `af`: shrink text on overflow (`1` or `0`)
//! - `as`: take the template's list style (its bullets, indents and
//!   spacing) for its lists (`1` or `0`)
//!
//! What it draws is the text box's text; the deck writes all of it into one
//! text box with this geometry, where `PowerPoint` wraps it.

use std::collections::HashMap;

use crate::model::VAlign;
use crate::style::Rect;

/// Start of a direct text box's label, after `pptx:slide:<page>:`.
const KIND: &str = "dtb:";

/// A direct text box, as its label says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DirectBox {
    /// The text box on the slide, insets included.
    pub rect: Rect,
    pub v_align: VAlign,
    pub autofit: bool,
    pub autostyle: bool,
}

/// The text box a label describes; `None` for a label that isn't a direct
/// text box's or has no geometry.
pub(crate) fn from_label(label: &str) -> Option<DirectBox> {
    let rest = label.strip_prefix(crate::walk::SLIDE_PREFIX)?;
    let (_page, rest) = rest.split_once(':')?;
    let rest = rest.strip_prefix(KIND)?;
    let (_index, fields) = rest.split_once(':')?;
    let fields: HashMap<&str, &str> =
        fields.split(';').filter_map(|field| field.split_once('=')).collect();
    let length = |key: &str| crate::chart::number(fields.get(key)?);
    let (x, y, w, h) = (length("x")?, length("y")?, length("w")?, length("h")?);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let switch = |key, default| match fields.get(key) {
        Some(&"1") => true,
        Some(&"0") => false,
        _ => default,
    };
    let v_align = match crate::chart::string(&fields, "tv").as_deref() {
        Some("middle" | "horizon") => VAlign::Middle,
        Some("bottom") => VAlign::Bottom,
        _ => VAlign::Top,
    };
    Some(DirectBox {
        rect: Rect::new(x, y, w, h),
        v_align,
        autofit: switch("af", true),
        autostyle: switch("as", true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_geometry_and_switches() {
        let label = "pptx:slide:2:dtb:0:x=16.0;y=108.0;w=753.0;h=418.0;fs=11.0;b=0;i=0;\
                     c=000000;ta=left;tv=middle;f=none;as=1;af=0";
        let found = from_label(label).unwrap();
        assert_eq!(found.rect, Rect::new(16.0, 108.0, 753.0, 418.0));
        assert_eq!(found.v_align, VAlign::Middle);
        assert!(!found.autofit);
        assert!(found.autostyle);
    }

    #[test]
    fn other_labels_and_bad_geometry_are_not_text_boxes() {
        assert_eq!(from_label("pptx:slide:2:ph:title"), None);
        assert_eq!(from_label("pptx:slide:2:dsh:0:k=rect;x=1;y=1;w=1;h=1"), None);
        assert_eq!(from_label("pptx:slide:2:dtb:0:x=1;y=1;w=0;h=1"), None);
        assert_eq!(from_label("pptx:slide:2:dtb:0:x=1;y=1;w=4"), None);
    }
}
