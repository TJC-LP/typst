use serde::{Deserialize, Serialize};

/// Length in typographic points (1/72 in); 1 pt = 12,700 EMU.
pub type Pt = f64;

/// A position on the slide in points, measured from the top-left corner.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Point {
    /// Distance from the left edge, in points.
    pub x_pt: Pt,
    /// Distance from the top edge, in points.
    pub y_pt: Pt,
}

/// Width and height in points.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Size {
    /// Width in points.
    pub w_pt: Pt,
    /// Height in points.
    pub h_pt: Pt,
}

/// Axis-aligned rectangle on the slide: top-left origin plus size, in points.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    /// Top-left corner.
    pub origin: Point,
    /// Width and height.
    pub size: Size,
}

/// Slide-area share a filled, textless rectangle must cover to be a page background.
///
/// Coverage is measured after clipping to the slide. The planner and the
/// writer order such a shape below the placeholders, and the verifier's
/// occlusion check reports one ordered after content.
pub const PAGE_BACKGROUND_COVERAGE: f64 = 0.90;

impl Rect {
    /// Build a rectangle from its top-left corner and size.
    #[must_use]
    pub const fn from_origin_size(origin: Point, size: Size) -> Self {
        Self { origin, size }
    }

    /// Fraction of `page` this rectangle covers, clipped to the page: 0.0
    /// when the two do not overlap or the page has no area, 1.0 when the
    /// rectangle contains the whole page.
    #[must_use]
    pub fn coverage_of(self, page: Size) -> f64 {
        let page_area = page.w_pt * page.h_pt;
        if page_area <= 0.0 {
            return 0.0;
        }
        let left = self.origin.x_pt.max(0.0);
        let top = self.origin.y_pt.max(0.0);
        let right = (self.origin.x_pt + self.size.w_pt).min(page.w_pt);
        let bottom = (self.origin.y_pt + self.size.h_pt).min(page.h_pt);
        let clipped_w = (right - left).max(0.0);
        let clipped_h = (bottom - top).max(0.0);
        clipped_w * clipped_h / page_area
    }

    /// Whether this rectangle covers at least [`PAGE_BACKGROUND_COVERAGE`]
    /// of `page`.
    #[must_use]
    pub fn covers_page(self, page: Size) -> bool {
        self.coverage_of(page) >= PAGE_BACKGROUND_COVERAGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Size = Size { w_pt: 960.0, h_pt: 540.0 };

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::from_origin_size(Point { x_pt: x, y_pt: y }, Size { w_pt: w, h_pt: h })
    }

    #[test]
    fn full_page_rect_covers_the_page() {
        assert!((rect(0.0, 0.0, 960.0, 540.0).coverage_of(PAGE) - 1.0).abs() < 1e-9);
        assert!(rect(0.0, 0.0, 960.0, 540.0).covers_page(PAGE));
    }

    #[test]
    fn coverage_is_clipped_to_the_page() {
        // Twice the page, offset off the top-left corner: the clipped part
        // is still the whole page.
        assert!(rect(-960.0, -540.0, 1920.0, 1080.0).covers_page(PAGE));
        // A rectangle entirely outside the page covers nothing.
        assert!(rect(960.0, 0.0, 100.0, 100.0).coverage_of(PAGE).abs() < 1e-9);
    }

    #[test]
    fn placeholder_sized_rect_is_not_a_background() {
        let body = rect(72.0, 160.0, 816.0, 308.0);
        assert!(body.coverage_of(PAGE) < PAGE_BACKGROUND_COVERAGE);
        assert!(!body.covers_page(PAGE));
    }

    #[test]
    fn empty_page_has_no_coverage() {
        let empty = Size { w_pt: 0.0, h_pt: 540.0 };
        assert!(rect(0.0, 0.0, 10.0, 10.0).coverage_of(empty).abs() < 1e-9);
    }
}
