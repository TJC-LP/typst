//! Draws a frame item the deck model has no shape for (a curve, a gradient,
//! a rotated image, an SVG) into a PNG with typst-render.

use typst::foundations::{Content, Smart};
use typst::layout::{Abs, Frame, FrameItem, GroupItem, Point, Sides, Size, Transform};
use typst::utils::Scalar;
use typst::visualize::{Color, Geometry, Gradient, Paint, RelativeTo, Shape};
use typst_layout::Page;
use typst_render::RenderOptions;

use crate::style::Rect;

/// Upper bound on pixels per picture (RGBA8, so about 160 MB), and on the
/// pixels typst-render fills to draw it.
const MAX_PIXELS: f64 = 40_000_000.0;

/// The lowest resolution a picture is drawn at, in pixels per point (72
/// dpi): below it, the item is left out.
const MIN_PIXEL_PER_PT: f64 = 1.0;

/// The part of `bbox` the slide shows: inside the page and inside `clip`
/// (the clip of the group it is drawn in, if any). `None` when none of it is.
///
/// A picture holds only this part: a shape far larger than the slide (an
/// arc of a huge circle) becomes a picture the size of what shows, not one
/// too large to draw.
pub fn visible(bbox: Rect, page: Rect, clip: Option<Rect>) -> Option<Rect> {
    let intersect = |a: Rect, b: Rect| {
        let (x, y) = (a.x.max(b.x), a.y.max(b.y));
        let (right, bottom) = (a.right().min(b.right()), a.bottom().min(b.bottom()));
        (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
    };
    let on_page = intersect(bbox.normalized(), page)?;
    match clip {
        Some(clip) => intersect(on_page, clip.normalized()),
        None => Some(on_page),
    }
}

/// Whether typst-render fills pixels for the item's whole extent, whatever
/// part of it the canvas shows: an image is resized to its full size first.
/// A shape's gradient it samples over the whole shape too, but [`render`]
/// draws a shape with a gradient of its own ([`own_gradient`]) itself, only
/// where the canvas shows it; only a rectangle drawn with a negative size
/// (which mirrors its gradient) is left to typst-render.
pub fn draws_whole(item: &FrameItem) -> bool {
    match item {
        FrameItem::Image(..) => true,
        FrameItem::Shape(shape, _) => {
            let gradient =
                |paint: Option<&Paint>| matches!(paint, Some(Paint::Gradient(_)));
            (gradient(shape.fill.as_ref())
                || gradient(shape.stroke.as_ref().map(|stroke| &stroke.paint)))
                && !own_gradient(shape)
        }
        _ => false,
    }
}

/// Whether [`render`] draws `shape`'s gradients itself: each is relative to
/// the shape, and the shape isn't a rectangle with a negative size.
fn own_gradient(shape: &Shape) -> bool {
    let own = |paint: Option<&Paint>| match paint {
        Some(Paint::Gradient(g)) => g.unwrap_relative(false) == RelativeTo::Self_,
        _ => true,
    };
    let mirrored = matches!(shape.geometry, Geometry::Rect(size) if size.x < Abs::zero() || size.y < Abs::zero());
    !mirrored
        && own(shape.fill.as_ref())
        && own(shape.stroke.as_ref().map(|stroke| &stroke.paint))
        && [shape.fill.as_ref(), shape.stroke.as_ref().map(|s| &s.paint)]
            .into_iter()
            .any(|paint| matches!(paint, Some(Paint::Gradient(_))))
}

/// The resolution to draw a picture of `visible` at, for an item whose full
/// extent is `full` (page coordinates): `pixel_per_pt`, or less where the
/// item is drawn whole (see [`draws_whole`]) and that would fill more than
/// [`MAX_PIXELS`]. An error when the picture is too large even so.
pub fn resolution(
    full: Rect,
    visible: Rect,
    whole: bool,
    pixel_per_pt: f64,
) -> Result<f64, String> {
    if !(visible.w.is_finite() && visible.h.is_finite()) || pixel_per_pt <= 0.0 {
        return Err(format!("a {}×{} pt box can't be drawn", visible.w, visible.h));
    }
    let pixels = visible.w * pixel_per_pt * visible.h * pixel_per_pt;
    if pixels > MAX_PIXELS {
        return Err(format!("{pixels:.0} pixels is too large a picture"));
    }
    let area = full.w.abs() * full.h.abs();
    if !whole || area * pixel_per_pt * pixel_per_pt <= MAX_PIXELS {
        return Ok(pixel_per_pt);
    }
    if !area.is_finite() {
        return Err(format!("a {}×{} pt item can't be drawn", full.w, full.h));
    }
    let lower = (MAX_PIXELS / area).sqrt();
    if lower < MIN_PIXEL_PER_PT {
        return Err(format!(
            "it is drawn whole, {:.0}×{:.0} pt, too large a picture even at 72 dpi",
            full.w, full.h
        ));
    }
    Ok(lower)
}

/// Renders `item`, which sits at `pos` in a frame placed on the page by
/// `ts`, onto a transparent canvas the size of `bbox` (page coordinates),
/// at `pixel_per_pt` (from [`resolution`]). `Ok(None)` when there is
/// nothing to draw (an empty box).
pub fn render(
    item: &FrameItem,
    pos: Point,
    ts: Transform,
    bbox: Rect,
    pixel_per_pt: f64,
) -> Result<Option<Vec<u8>>, String> {
    if !(bbox.w > 0.0 && bbox.h > 0.0) {
        return Ok(None);
    }
    if !(bbox.w.is_finite() && bbox.h.is_finite()) || pixel_per_pt <= 0.0 {
        return Err(format!("a {}×{} pt box can't be drawn", bbox.w, bbox.h));
    }
    let pixels = bbox.w * pixel_per_pt * bbox.h * pixel_per_pt;
    if pixels > MAX_PIXELS {
        return Err(format!("{pixels:.0} pixels is too large a picture"));
    }

    let ppp = pixel_per_pt;
    let pixmap = match item {
        FrameItem::Shape(shape, span) if own_gradient(shape) => {
            // The fill, then the stroke, each drawn on its own: a gradient
            // as a mask (the part in an opaque colour) coloured pixel by
            // pixel, a solid paint as typst-render draws it.
            let fill = shape.fill.as_ref().map(|paint| Shape {
                stroke: None,
                fill: Some(mask_paint(paint)),
                ..shape.clone()
            });
            let stroke = shape.stroke.as_ref().map(|stroke| Shape {
                fill: None,
                stroke: Some(typst::visualize::FixedStroke {
                    paint: mask_paint(&stroke.paint),
                    ..stroke.clone()
                }),
                ..shape.clone()
            });
            let mut out: Option<_> = None;
            for (part, paint, with_stroke) in [
                (fill, shape.fill.as_ref(), false),
                (stroke, shape.stroke.as_ref().map(|s| &s.paint), true),
            ] {
                let (Some(part), Some(paint)) = (part, paint) else { continue };
                let item = FrameItem::Shape(part, *span);
                let mut layer = draw(&item, pos, ts, bbox, ppp);
                if let Paint::Gradient(gradient) = paint {
                    let local =
                        ts.pre_concat(Transform::translate(pos.x, pos.y)).invert();
                    let Some(local) = local else {
                        return Err(
                            "a shape with a singular transform can't be drawn".into()
                        );
                    };
                    colour(
                        &mut layer,
                        gradient,
                        &shape.bbox(with_stroke),
                        local,
                        bbox,
                        ppp,
                    );
                }
                out = Some(match out {
                    None => layer,
                    Some(mut below) => {
                        over(&mut below, &layer);
                        below
                    }
                });
            }
            match out {
                Some(pixmap) => pixmap,
                None => draw(item, pos, ts, bbox, ppp),
            }
        }
        _ => draw(item, pos, ts, bbox, ppp),
    };
    pixmap
        .encode_png()
        .map(Some)
        .map_err(|err| format!("PNG encoding failed: {err}"))
}

/// Draws `item` with typst-render onto a transparent canvas the size of
/// `bbox`.
fn draw(
    item: &FrameItem,
    pos: Point,
    ts: Transform,
    bbox: Rect,
    pixel_per_pt: f64,
) -> tiny_skia::Pixmap {
    let mut inner = Frame::soft(Size::zero());
    inner.push(pos, item.clone());
    let mut group = GroupItem::new(inner);
    group.transform =
        Transform::translate(Abs::pt(-bbox.x), Abs::pt(-bbox.y)).pre_concat(ts);
    let mut frame = Frame::soft(Size::new(Abs::pt(bbox.w), Abs::pt(bbox.h)));
    frame.push(Point::zero(), FrameItem::Group(group));

    let page = Page {
        frame,
        bleed: Sides::default(),
        fill: Smart::Custom(None),
        numbering: None,
        supplement: Content::empty(),
        number: 1,
    };
    typst_render::render(
        &page,
        &RenderOptions {
            pixel_per_pt: Scalar::new(pixel_per_pt),
            render_bleed: false,
        },
    )
}

/// The paint a gradient's mask is drawn in: opaque black. A solid paint
/// stays itself.
fn mask_paint(paint: &Paint) -> Paint {
    match paint {
        Paint::Gradient(_) => Paint::Solid(Color::BLACK),
        other => other.clone(),
    }
}

/// Colours a mask `layer` (drawn in opaque black on a canvas the size of
/// `bbox` at `ppp`) with `gradient`, sampled as typst-render samples a
/// gradient relative to its shape: over `shape_box` (the shape's bounding
/// box in its own coordinates, which `local` maps page points to), at the
/// same resolution, but only at the pixels the mask covers.
fn colour(
    layer: &mut tiny_skia::Pixmap,
    gradient: &Gradient,
    shape_box: &typst::layout::Rect,
    local: Transform,
    bbox: Rect,
    ppp: f64,
) {
    let size = shape_box.size();
    // typst-render's texture: the shape's box at the canvas resolution.
    let texture =
        |extent: Abs| (extent.to_pt().abs() * ppp).ceil().max(ppp.ceil()) as f32;
    let (tw, th) = (texture(size.x), texture(size.y));
    let width = layer.width() as usize;
    let data = layer.data_mut();
    for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let coverage = px[3];
        if coverage == 0 {
            continue;
        }
        let (cx, cy) = ((i % width) as f64 + 0.5, (i / width) as f64 + 0.5);
        let page = Point::new(Abs::pt(bbox.x + cx / ppp), Abs::pt(bbox.y + cy / ppp));
        let at = page.transform(local);
        let u = ((at.x - shape_box.min.x).to_pt() * ppp).floor() as f32;
        let v = ((at.y - shape_box.min.y).to_pt() * ppp).floor() as f32;
        let (u, v) = (u.clamp(0.0, tw - 1.0), v.clamp(0.0, th - 1.0));
        let (r, g, b, a) =
            gradient.sample_at((u, v), (tw, th)).to_rgb().into_components();
        let alpha = a * f32::from(coverage) / 255.0;
        for (channel, value) in
            px.iter_mut().zip([r * alpha, g * alpha, b * alpha, alpha])
        {
            *channel = (value * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Draws `top` over `below` (premultiplied RGBA, the same size).
fn over(below: &mut tiny_skia::Pixmap, top: &tiny_skia::Pixmap) {
    for (d, s) in below
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(top.data().as_chunks::<4>().0)
    {
        let keep = 255 - u16::from(s[3]);
        for (dc, &sc) in d.iter_mut().zip(s) {
            *dc = (u16::from(sc) + (u16::from(*dc) * keep + 127) / 255).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDE: Rect = Rect::new(0.0, 0.0, 960.0, 540.0);

    #[test]
    fn visible_trims_to_the_slide() {
        // An arc's circle, 3600 pt across, past the bottom-right corner.
        let circle = Rect::new(600.0, 300.0, 3600.0, 3600.0);
        let visible = visible(circle, SLIDE, None).unwrap();
        assert_eq!(visible, Rect::new(600.0, 300.0, 360.0, 240.0));
    }

    #[test]
    fn visible_trims_to_the_clip() {
        let shape = Rect::new(-100.0, -100.0, 400.0, 400.0);
        let clip = Rect::new(50.0, 60.0, 100.0, 100.0);
        assert_eq!(visible(shape, SLIDE, Some(clip)), Some(clip));
    }

    #[test]
    fn visible_is_none_off_the_slide() {
        let off = Rect::new(1000.0, 10.0, 50.0, 50.0);
        assert_eq!(visible(off, SLIDE, None), None);
        let clip = Rect::new(0.0, 0.0, 10.0, 10.0);
        let elsewhere = Rect::new(100.0, 100.0, 10.0, 10.0);
        assert_eq!(visible(elsewhere, SLIDE, Some(clip)), None);
    }

    #[test]
    fn resolution_drops_for_what_is_drawn_whole() {
        let ppp = 192.0 / 72.0;
        // The showcase's arc: a gradient stroke on a circle 3600 pt across,
        // of which a corner of the slide shows.
        let full = Rect::new(320.0, -100.0, 3608.0, 3608.0);
        let visible = visible(full, SLIDE, None).unwrap();
        assert_eq!(resolution(full, visible, false, ppp), Ok(ppp));
        let lower = resolution(full, visible, true, ppp).unwrap();
        assert!(lower < ppp && lower >= MIN_PIXEL_PER_PT, "{lower}");
        assert!(full.w * full.h * lower * lower <= MAX_PIXELS + 1.0);
        // Small enough: the full resolution.
        let small = Rect::new(0.0, 0.0, 400.0, 300.0);
        assert_eq!(resolution(small, small, true, ppp), Ok(ppp));
        // Far too large even at 72 dpi.
        let huge = Rect::new(0.0, 0.0, 20_000.0, 20_000.0);
        assert!(resolution(huge, SLIDE, true, ppp).is_err());
        assert_eq!(resolution(huge, SLIDE, false, ppp), Ok(ppp));
    }

    /// A circle with a gradient stroke (and, with `fill`, a solid fill)
    /// `diameter` pt across, its top-left corner at the origin.
    fn gradient_circle(diameter: f64, fill: bool) -> FrameItem {
        use std::sync::Arc;
        use typst::foundations::Smart;
        use typst::layout::{Angle, Ratio};
        use typst::visualize::{
            ColorSpace, Curve, FixedStroke, LinearGradient, ProcessColorSpace,
        };
        let gradient = Gradient::Linear(Arc::new(LinearGradient {
            stops: vec![
                (Color::from_u8(0x85, 0xB6, 0xF2, 0xFF), Ratio::zero()),
                (Color::from_u8(0x01, 0x21, 0x69, 0xFF), Ratio::one()),
            ],
            angle: Angle::deg(30.0),
            space: ColorSpace::Process(ProcessColorSpace::Oklab),
            relative: Smart::Auto,
            anti_alias: true,
        }));
        let d = Abs::pt(diameter);
        let shape = Shape {
            geometry: Geometry::Curve(Curve::ellipse(Size::new(d, d))),
            fill: fill.then(|| Paint::Solid(Color::from_u8(0xFF, 0xEE, 0xDD, 0xFF))),
            fill_rule: typst::visualize::FillRule::default(),
            stroke: Some(FixedStroke {
                paint: Paint::Gradient(gradient),
                thickness: Abs::pt(8.0),
                ..FixedStroke::default()
            }),
        };
        FrameItem::Shape(shape, typst::syntax::Span::detached())
    }

    fn pixels(png: &[u8]) -> Vec<u8> {
        let pixmap = tiny_skia::Pixmap::decode_png(png).unwrap();
        pixmap.data().to_vec()
    }

    #[test]
    fn a_gradient_shape_is_drawn_as_typst_render_draws_it() {
        // Small enough for typst-render to draw whole: the picture matches
        // its own, pixel for pixel within rounding.
        for fill in [false, true] {
            let item = gradient_circle(200.0, fill);
            let FrameItem::Shape(shape, _) = &item else { unreachable!() };
            assert!(own_gradient(shape) && !draws_whole(&item));
            let bbox = Rect::new(-10.0, -10.0, 220.0, 220.0);
            let (pos, ts) =
                (Point::zero(), Transform::translate(Abs::pt(10.0), Abs::pt(10.0)));
            let ours = pixels(&render(&item, pos, ts, bbox, 2.0).unwrap().unwrap());
            let theirs = draw(&item, pos, ts, bbox, 2.0).data().to_vec();
            assert_eq!(ours.len(), theirs.len());
            let off =
                ours.iter().zip(&theirs).filter(|(a, b)| a.abs_diff(**b) > 3).count();
            assert!(off * 1000 < ours.len(), "{off} of {} channels differ", ours.len());
        }
    }

    #[test]
    fn a_huge_gradient_arc_draws_fast_at_full_resolution() {
        // The showcase deck's arc: a circle 3600 pt across, of which a slide
        // corner shows. Its gradient is sampled only where the slide shows
        // the stroke, at the full resolution.
        let item = gradient_circle(3600.0, false);
        let full = Rect::new(-4.0, -4.0, 3608.0, 3608.0);
        // Its centre 1800 pt from the slide's bottom-right corner, up and
        // left of it: the stroke crosses the corner.
        let ts = Transform::translate(Abs::pt(660.0), Abs::pt(-260.0));
        let shown =
            visible(Rect::new(656.0, -264.0, 3608.0, 3608.0), SLIDE, None).unwrap();
        let ppp = 192.0 / 72.0;
        assert_eq!(resolution(full, shown, draws_whole(&item), ppp), Ok(ppp));
        let png = render(&item, Point::zero(), ts, shown, ppp).unwrap().unwrap();
        let data = pixels(&png);
        assert!(data.as_chunks::<4>().0.iter().any(|px| px[3] == 255 && px[2] > 0x60));
    }

    #[test]
    fn a_huge_shape_draws_its_visible_part() {
        use typst::visualize::{Color, FillRule, Geometry, Paint, Shape};

        // A 4000 pt square drawn from the slide's corner: too large a picture
        // whole, a slide-sized one trimmed.
        let size = Size::new(Abs::pt(4000.0), Abs::pt(4000.0));
        let shape = Shape {
            geometry: Geometry::Rect(size),
            fill: Some(Paint::Solid(Color::BLACK)),
            fill_rule: FillRule::default(),
            stroke: None,
        };
        let item = FrameItem::Shape(shape, typst::syntax::Span::detached());
        assert!(!draws_whole(&item));
        let whole = Rect::new(0.0, 0.0, 4000.0, 4000.0);
        let ppp = 192.0 / 72.0;
        assert!(render(&item, Point::zero(), Transform::identity(), whole, ppp).is_err());
        let trimmed = visible(whole, SLIDE, None).unwrap();
        let png = render(&item, Point::zero(), Transform::identity(), trimmed, ppp)
            .unwrap()
            .unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }
}
