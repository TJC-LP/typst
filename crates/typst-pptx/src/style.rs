//! Geometry, colours, fonts and run styles, from what typst drew.

use typst::text::{FontInstance, FontStretch, FontStyle, TextItem};
use typst::visualize::{Color, Curve, CurveItem, FixedStroke, Paint};

use crate::model::{DashStop, LineCap, LineDash, PresetDash, Rgb};

/// A rectangle in pt, from the page's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(self) -> f64 {
        self.y + self.h
    }

    /// The same rectangle with a non-negative width and height.
    pub fn normalized(self) -> Self {
        let (x, w) =
            if self.w < 0.0 { (self.x + self.w, -self.w) } else { (self.x, self.w) };
        let (y, h) =
            if self.h < 0.0 { (self.y + self.h, -self.h) } else { (self.y, self.h) };
        Self { x, y, w, h }
    }

    pub fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    /// Whether `other` lies inside, give or take `tolerance` pt.
    pub fn contains(self, other: Self, tolerance: f64) -> bool {
        other.x >= self.x - tolerance
            && other.y >= self.y - tolerance
            && other.right() <= self.right() + tolerance
            && other.bottom() <= self.bottom() + tolerance
    }
}

/// A run's baseline shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Sub,
    Super,
}

/// How a run looks, as far as the deck model can say it. Text items with
/// equal styles merge into one run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunStyle {
    /// The family `PowerPoint` knows the face by (see [`face_name`]).
    pub family: String,
    /// The drawn size in pt (a sub- or superscript gets its line's size when
    /// exported, and `PowerPoint` shrinks it).
    pub size: f64,
    /// The family's bold member, or drawn at weight 600 or more when the face
    /// has no such name.
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Rgb>,
    /// How opaque the colour is (255 is opaque).
    pub alpha: u8,
    pub underline: bool,
    pub strike: bool,
    pub script: Option<Script>,
    /// Where a link around the text goes.
    pub link: Option<Link>,
}

/// Where a link around text goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// A URL.
    Url(String),
    /// A page of the document, from 1.
    Page(usize),
}

/// A paint, as a colour the deck model can carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaintColor {
    /// A solid colour and its alpha (255 is opaque).
    Solid(Rgb, u8),
    /// A gradient, with its first stop's colour.
    Gradient(Rgb),
    /// A tiling.
    Other,
}

pub fn paint_color(paint: &Paint) -> PaintColor {
    match paint {
        Paint::Solid(color) => {
            let (rgb, alpha) = rgba(color);
            PaintColor::Solid(rgb, alpha)
        }
        Paint::Gradient(gradient) => gradient
            .stops_ref()
            .first()
            .map_or(PaintColor::Other, |(color, _)| PaintColor::Gradient(rgba(color).0)),
        Paint::Tiling(_) => PaintColor::Other,
    }
}

/// A typst colour in 8-bit sRGB, and its alpha.
pub fn rgba(color: &Color) -> (Rgb, u8) {
    let (r, g, b, a) = color.to_rgb().into_format::<u8, u8>().into_components();
    (Rgb { r, g, b }, a)
}

/// The weight the glyphs were drawn with: a variable font's `wght` setting,
/// else the face's own weight (Arial Bold is 700). This is the face typst
/// picked, which can differ from the weight asked for (900 falls back to 700
/// when the family has nothing heavier).
pub fn font_weight(font: &FontInstance) -> u16 {
    font.variations()
        .0
        .iter()
        .find(|(tag, _)| tag.to_bytes() == *b"wght")
        .map(|(_, value)| value.0.round() as u16)
        .unwrap_or_else(|| font.font().info().variant.weight.to_number())
}

/// Whether a family is one of typst's own default text faces, which typst
/// draws when a document names no font it has, or none at all. A deck
/// that named one would get it only where it is installed, which it rarely
/// is; such text names no font, and `PowerPoint` sets it in the deck's own
/// (the template's body font, on a template).
pub fn is_default_face(family: &str) -> bool {
    matches!(family, "Libertinus Serif" | "New Computer Modern")
}

pub fn is_italic(font: &FontInstance) -> bool {
    font.font().info().variant.style != FontStyle::Normal
}

/// How `PowerPoint` names a face: the family Windows groups it in (the font's
/// name ID 1) and whether it is that family's bold and italic member (name
/// ID 2). Arial Bold is ("Arial", bold); Arial Black and Arial Narrow have
/// families of their own ("Arial Black", "Arial Narrow"). typst's family is
/// the typographic one, which puts all of them in "Arial". `None` when the
/// face isn't a regular, bold, italic or bold italic member of a family, or
/// is an instance of a variable font: nothing in a deck names it exactly.
pub fn face_name(font: &FontInstance) -> Option<(String, bool, bool)> {
    if !font.variations().0.is_empty() {
        return None;
    }
    let family = font_name(font, 1)?;
    let (bold, italic) = match font_name(font, 2)?.to_ascii_lowercase().as_str() {
        "regular" | "normal" | "roman" => (false, false),
        "bold" => (true, false),
        "italic" | "oblique" => (false, true),
        "bold italic" | "bold oblique" => (true, true),
        _ => return None,
    };
    Some((family, bold, italic))
}

/// A Unicode name record of the font, in US English when there is one.
fn font_name(font: &FontInstance, id: u16) -> Option<String> {
    let mut found = None;
    for entry in font.ttf().names() {
        if entry.name_id != id {
            continue;
        }
        let Some(name) = entry.to_string() else {
            continue;
        };
        if entry.language_id == 0x0409 {
            return Some(name);
        }
        found.get_or_insert(name);
    }
    found
}

/// Whether the face is of normal width (not condensed or expanded).
pub fn is_normal_width(font: &FontInstance) -> bool {
    font.font().info().variant.stretch == FontStretch::NORMAL
}

/// The font's space advance in em, or a quarter em if it has no space.
pub fn space_advance(font: &FontInstance) -> f64 {
    font.ttf()
        .glyph_index(' ')
        .and_then(|glyph| font.x_advance(glyph.0))
        .map_or(0.25, |em| em.get())
}

/// Where typst draws a text item's underline, strikethrough and overline by
/// default, as (offset below the baseline, thickness) in pt: the font's own
/// metrics at the item's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecoMetrics {
    pub underline: (f64, f64),
    pub strike: (f64, f64),
    pub overline: (f64, f64),
}

pub fn deco_metrics(font: &FontInstance, size: f64) -> DecoMetrics {
    let metrics = font.metrics();
    let line = |m: typst::text::LineMetrics| {
        (-m.position.get() * size, m.thickness.get() * size)
    };
    DecoMetrics {
        underline: line(metrics.underline),
        strike: line(metrics.strikethrough),
        overline: line(metrics.overline),
    }
}

/// The median of some values; `None` if there are none.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// The ascent and descent `PowerPoint` lays a line out with, in em: the font's
/// Windows metrics (`usWinAscent`, `usWinDescent`), as measured against
/// `PowerPoint`'s own PDFs. typst's typographic ascender when the font
/// has no OS/2 table.
pub fn line_metrics(font: &FontInstance) -> (f64, f64) {
    let upem = font.units_per_em();
    if let Some(os2) = font.ttf().tables().os2 {
        let ascent = f64::from(os2.windows_ascender()) / upem;
        let descent = f64::from(os2.windows_descender()).abs() / upem;
        if ascent > 0.0 {
            return (ascent, descent);
        }
    }
    let metrics = font.metrics();
    (metrics.ascender.get(), metrics.descender.get().abs())
}

/// Widths of a text item in pt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Widths {
    pub total: f64,
    /// The width without kerning, tracking or justification: the glyphs'
    /// own advances. `PowerPoint` can't shrink spaces, nor kerns below 12 pt.
    pub natural: f64,
    pub leading_whitespace: f64,
    pub trailing_whitespace: f64,
    /// The letter spacing typst added to every glyph (tracking), when the
    /// glyphs' advances agree on one.
    pub tracking: f64,
    /// What typst added to each space's own advance beyond the tracking, in
    /// order: justification stretches or shrinks the spaces of a line, and
    /// `text(spacing: ..)` widens them. Kerning rarely touches a space.
    pub spaces: Vec<f64>,
    /// How many of `spaces` are the trailing whitespace's.
    pub trailing_spaces: usize,
    /// How far typst lets the last visible glyph hang past the end of its
    /// line when it ends one (`text(overhang: true)`, the default): a share
    /// of its advance for dashes, hyphens and punctuation.
    pub hang: f64,
}

pub fn glyph_widths(text: &TextItem) -> Widths {
    let size = text.size.to_pt();
    let space: Vec<bool> = text
        .glyphs
        .iter()
        .map(|g| {
            let cluster = text.text.get(g.range()).unwrap_or_default();
            !cluster.is_empty() && cluster.chars().all(char::is_whitespace)
        })
        .collect();
    let advance = |i: usize| text.glyphs[i].x_advance.get() * size;
    let total = (0..text.glyphs.len()).map(advance).sum();
    let natural = text
        .glyphs
        .iter()
        .map(|g| text.font.x_advance(g.id).unwrap_or(g.x_advance).get() * size)
        .sum();
    let leading_whitespace =
        (0..text.glyphs.len()).take_while(|&i| space[i]).map(advance).sum();
    let trailing_whitespace = (0..text.glyphs.len())
        .rev()
        .take_while(|&i| space[i])
        .map(advance)
        .sum();
    // Tracking: what each glyph's advance adds to the font's own, in em. The
    // last glyph and spaces (stretched by justification) don't count;
    // kerning moves a few pairs, so take the median and ask most to agree.
    let mut extra: Vec<f64> = text
        .glyphs
        .iter()
        .enumerate()
        .take(text.glyphs.len().saturating_sub(1))
        .filter(|(i, _)| !space[*i])
        .filter_map(|(_, g)| {
            text.font
                .x_advance(g.id)
                .map(|natural| g.x_advance.get() - natural.get())
        })
        .collect();
    let tracking = tracking_em(&mut extra) * size;
    let spaces: Vec<f64> = text
        .glyphs
        .iter()
        .zip(&space)
        .filter(|(_, is_space)| **is_space)
        .filter_map(|(g, _)| {
            text.font
                .x_advance(g.id)
                .map(|natural| (g.x_advance.get() - natural.get()) * size - tracking)
        })
        .collect();
    let trailing_spaces = space.iter().rev().take_while(|s| **s).count();
    let hang = (0..text.glyphs.len()).rev().find(|&i| !space[i]).map_or(0.0, |i| {
        let c = text.text[text.glyphs[i].range()].chars().next();
        c.map_or(0.0, overhang) * advance(i)
    });
    Widths {
        total,
        natural,
        leading_whitespace,
        trailing_whitespace,
        tracking,
        trailing_spaces: trailing_spaces.min(spaces.len()),
        spaces,
        hang,
    }
}

/// How much of a character's advance typst lets hang past the end of a
/// line (typst-layout's `overhang`).
fn overhang(c: char) -> f64 {
    match c {
        '–' | '—' => 0.2,
        '-' | '\u{ad}' => 0.55,
        '.' | ',' => 0.8,
        ':' | ';' => 0.3,
        '\u{60C}' | '\u{6D4}' => 0.4,
        _ => 0.0,
    }
}

/// The tracking (in em) a set of per-glyph advance additions agree on: their
/// median, when at least three glyphs and two thirds of them are within
/// 0.003 em of it and it is at least 0.005 em; else 0.
pub fn tracking_em(extra: &mut [f64]) -> f64 {
    if extra.len() < 3 {
        return 0.0;
    }
    extra.sort_by(f64::total_cmp);
    let median = extra[extra.len() / 2];
    let agree = extra.iter().filter(|e| (*e - median).abs() <= 0.003).count();
    if median.abs() >= 0.005 && agree * 3 >= extra.len() * 2 { median } else { 0.0 }
}

/// When a curve is the one typst draws for an ellipse (`Curve::ellipse`),
/// its box relative to the shape's origin, in pt.
pub fn ellipse_size(curve: &Curve) -> Option<(f64, f64, f64, f64)> {
    if !matches!(curve.0.as_slice(), [CurveItem::Move(_), CurveItem::Cubic(..), CurveItem::Cubic(..), CurveItem::Cubic(..), CurveItem::Cubic(..), rest @ ..] if rest.iter().all(|i| matches!(i, CurveItem::Close)))
    {
        return None;
    }
    let points: Vec<(f64, f64)> = curve
        .0
        .iter()
        .flat_map(|item| match item {
            CurveItem::Move(p) | CurveItem::Line(p) => vec![*p],
            CurveItem::Cubic(a, b, c) => vec![*a, *b, *c],
            CurveItem::Close => vec![],
        })
        .map(|p| (p.x.to_pt(), p.y.to_pt()))
        .collect();
    let x0 = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let x1 = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let y1 = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let size = typst::layout::Size::new(
        typst::layout::Abs::pt(x1 - x0),
        typst::layout::Abs::pt(y1 - y0),
    );
    let mut expected = Curve::ellipse(size);
    expected.translate(typst::layout::Point::new(
        typst::layout::Abs::pt(x0),
        typst::layout::Abs::pt(y0),
    ));
    let close = |a: &typst::layout::Point, b: &typst::layout::Point| {
        (a.x - b.x).to_pt().abs() < 0.01 && (a.y - b.y).to_pt().abs() < 0.01
    };
    let same = curve.0.iter().zip(&expected.0).all(|(a, b)| match (a, b) {
        (CurveItem::Move(a), CurveItem::Move(b)) => close(a, b),
        (CurveItem::Cubic(a1, a2, a3), CurveItem::Cubic(b1, b2, b3)) => {
            close(a1, b1) && close(a2, b2) && close(a3, b3)
        }
        _ => false,
    });
    (same && x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// When a curve is a rectangle with four alike rounded corners, as typst
/// draws `rect(radius: ..)`'s fill and stroke (four quarter circles joined
/// by straight sides), its box relative to the shape's origin and the
/// corners' radius, in pt.
pub fn round_rect_size(curve: &Curve) -> Option<(f64, f64, f64, f64, f64)> {
    type P = (f64, f64);
    let pt = |p: &typst::layout::Point| (p.x.to_pt(), p.y.to_pt());
    let mut arcs: Vec<(P, P, P, P)> = vec![];
    let mut sides: Vec<(P, P)> = vec![];
    let (mut at, mut start): (Option<P>, Option<P>) = (None, None);
    for (i, item) in curve.0.iter().enumerate() {
        match item {
            CurveItem::Move(p) if i == 0 => {
                at = Some(pt(p));
                start = at;
            }
            CurveItem::Line(p) => {
                sides.push((at?, pt(p)));
                at = Some(pt(p));
            }
            CurveItem::Cubic(a, b, c) => {
                arcs.push((at?, pt(a), pt(b), pt(c)));
                at = Some(pt(c));
            }
            CurveItem::Close => sides.push((at?, start?)),
            CurveItem::Move(_) => return None,
        }
    }
    if arcs.len() != 4 {
        return None;
    }
    let ends: Vec<P> = arcs.iter().flat_map(|a| [a.0, a.3]).collect();
    let x0 = ends.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = ends.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let x1 = ends.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let y1 = ends.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let close = |a: f64, b: f64| (a - b).abs() < 0.01;
    let vertical = |p: P| close(p.0, x0) || close(p.0, x1);
    let horizontal = |p: P| close(p.1, y0) || close(p.1, y1);
    // typst's quarter circle (`bezier_arc_control`): each control point is
    // this far from its end towards the corner.
    let k = 4.0 / 3.0 * (2_f64.sqrt() - 1.0);
    let r = (arcs[0].3.0 - arcs[0].0.0).abs();
    let mut corners: Vec<P> = vec![];
    for &(s, c1, c2, e) in &arcs {
        let corner = if vertical(s) && horizontal(e) {
            (s.0, e.1)
        } else if vertical(e) && horizontal(s) {
            (e.0, s.1)
        } else {
            return None;
        };
        let toward = |from: P, by: f64| {
            (from.0 + by * (corner.0 - from.0), from.1 + by * (corner.1 - from.1))
        };
        let near = |a: P, b: P| close(a.0, b.0) && close(a.1, b.1);
        let quarter = close((e.0 - s.0).abs(), r) && close((e.1 - s.1).abs(), r);
        if !quarter || !near(c1, toward(s, k)) || !near(c2, toward(e, k)) {
            return None;
        }
        if corners.iter().any(|&c| near(c, corner)) {
            return None;
        }
        corners.push(corner);
    }
    let straight = sides.iter().all(|&(a, b)| {
        close(a.0, b.0) && vertical(a) || close(a.1, b.1) && horizontal(a)
    });
    (straight && r > 0.0 && x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0, r))
}

/// `PowerPoint`'s preset dash patterns, in multiples of the line width.
const PRESET_DASHES: [(&[f64], PresetDash); 8] = [
    (&[1.0, 1.0], PresetDash::SysDot),
    (&[1.0, 3.0], PresetDash::Dot),
    (&[3.0, 1.0], PresetDash::SysDash),
    (&[4.0, 3.0], PresetDash::Dash),
    (&[8.0, 3.0], PresetDash::LgDash),
    (&[3.0, 1.0, 1.0, 1.0], PresetDash::SysDashDot),
    (&[4.0, 3.0, 1.0, 3.0], PresetDash::DashDot),
    (&[8.0, 3.0, 1.0, 3.0], PresetDash::LgDashDot),
];

/// How far a preset's lengths may be from the pattern's, each a share of
/// the pattern's own, for the preset to draw it.
const PRESET_TOLERANCE: f64 = 0.15;

/// A dashed stroke's pattern and cap, or `None` for a solid one. typst
/// draws its dashes in lengths of their own (a named pattern such as
/// `"dashed"` in fixed pt, its dots as long as the line is wide), while a
/// preset's lengths grow with the line's width: a pattern is written as a
/// preset only where that draws its lengths, and as it is otherwise, in
/// line widths. `PowerPoint` has no dash phase: the pattern starts at the
/// line's start.
///
/// A round or square cap reaches half the line's width past each end of a
/// typst dash, into the gap after it and the one before, so a dash of no
/// length is a dot as wide as the line. `PowerPoint` draws both kinds of
/// cap inside a preset's lengths, and a round cap inside a custom dash's
/// length, but a square cap past a custom dash's ends, as typst does. So
/// presets are matched against the lengths as drawn, each dash one width
/// longer and each gap one width shorter, and a round-capped custom
/// pattern is written that way too, while a square-capped one keeps
/// typst's lengths.
///
/// A gap the caps close joins the dashes around it into one, so no gap of
/// almost no length is written for `PowerPoint` to draw as it likes; where
/// that is every gap, the line is solid. A pattern whose last gap closes
/// starts with the joined dash, so it runs that dash's first part ahead of
/// typst's.
pub fn line_dash(stroke: &FixedStroke) -> Option<(LineDash, LineCap)> {
    let dash = stroke.dash.as_ref()?;
    let width = stroke.thickness.to_pt();
    let array: Vec<f64> = dash.array.iter().map(|l| l.to_pt().max(0.0)).collect();
    if width <= 0.0 || array.iter().sum::<f64>() <= 0.0 {
        return None;
    }
    let cap = match stroke.cap {
        typst::visualize::LineCap::Butt => LineCap::Flat,
        typst::visualize::LineCap::Round => LineCap::Round,
        typst::visualize::LineCap::Square => LineCap::Square,
    };
    // Dash, gap, dash, gap ...: an odd-length pattern runs twice, so its
    // second round starts with a gap.
    let repeat = if array.len() % 2 == 1 { 2 } else { 1 };
    let lengths: Vec<DashStop> = array
        .iter()
        .cycle()
        .take(array.len() * repeat)
        .map(|l| l / width)
        .collect::<Vec<_>>()
        .chunks_exact(2)
        .map(|pair| DashStop { dash: pair[0], space: pair[1] })
        .collect();
    let drawn: Vec<DashStop> = if cap == LineCap::Flat {
        lengths.clone()
    } else {
        lengths
            .iter()
            .map(|stop| {
                let caps = stop.space.min(1.0);
                DashStop { dash: stop.dash + caps, space: stop.space - caps }
            })
            .collect()
    };
    let drawn = join_closed_gaps(&drawn)?;
    let preset = PRESET_DASHES.iter().find(|(preset, _)| {
        preset.len() == drawn.len() * 2
            && preset.chunks_exact(2).zip(&drawn).all(|(p, stop)| {
                (p[0] - stop.dash).abs() <= PRESET_TOLERANCE * stop.dash
                    && (p[1] - stop.space).abs() <= PRESET_TOLERANCE * stop.space
            })
    });
    if let Some(&(_, preset)) = preset {
        return Some((LineDash::Preset(preset), cap));
    }
    let stops = if cap == LineCap::Square { join_closed_gaps(&lengths)? } else { drawn };
    Some((LineDash::Custom(stops), cap))
}

/// A dash pattern with each gap of no length dropped and the dashes on
/// either side joined, a last gap's dash joining the first; `None` where
/// no gap is left.
fn join_closed_gaps(stops: &[DashStop]) -> Option<Vec<DashStop>> {
    const NONE: f64 = 1e-6;
    let mut joined: Vec<DashStop> = Vec::with_capacity(stops.len());
    let mut dash = 0.0;
    for stop in stops {
        dash += stop.dash;
        if stop.space > NONE {
            joined.push(DashStop { dash, space: stop.space });
            dash = 0.0;
        }
    }
    joined.first_mut()?.dash += dash;
    Some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use typst::layout::{Abs, Size};
    use typst::visualize::DashPattern;

    fn stroke(width: f64, array: &[f64]) -> FixedStroke {
        FixedStroke {
            thickness: Abs::pt(width),
            dash: Some(DashPattern {
                array: array.iter().map(|&l| Abs::pt(l)).collect(),
                phase: Abs::zero(),
            }),
            ..FixedStroke::default()
        }
    }

    fn written(width: f64, array: &[f64]) -> LineDash {
        line_dash(&stroke(width, array)).expect("dashed").0
    }

    fn custom(stops: &[(f64, f64)]) -> LineDash {
        LineDash::Custom(
            stops.iter().map(|&(dash, space)| DashStop { dash, space }).collect(),
        )
    }

    #[test]
    fn presets_where_they_draw_the_pattern() {
        // "densely-dotted" (a dot, 1 pt) and "densely-dash-dotted" (3 pt,
        // 1 pt, a dot, 1 pt) at 1 pt: exactly sysDot and sysDashDot.
        assert_eq!(written(1.0, &[1.0, 1.0]), LineDash::Preset(PresetDash::SysDot));
        assert_eq!(
            written(1.0, &[3.0, 1.0, 1.0, 1.0]),
            LineDash::Preset(PresetDash::SysDashDot)
        );
        // "dotted" (a dot, 2 pt) at 2 pt: sysDot.
        assert_eq!(written(2.0, &[2.0, 2.0]), LineDash::Preset(PresetDash::SysDot));
        // Within the tolerance: dash (4, 3).
        assert_eq!(written(1.0, &[4.4, 3.2]), LineDash::Preset(PresetDash::Dash));
        // A pattern of the same shape at another width: (8, 3) widths.
        assert_eq!(written(0.5, &[4.0, 1.5]), LineDash::Preset(PresetDash::LgDash));
    }

    #[test]
    fn thin_and_thick_named_dashes_keep_their_lengths() {
        // "dashed" (3 pt, 3 pt): not dash's (4, 3) widths at 1 pt, nor its
        // 24 pt dashes at 6 pt.
        assert_eq!(written(1.0, &[3.0, 3.0]), custom(&[(3.0, 3.0)]));
        assert_eq!(written(6.0, &[3.0, 3.0]), custom(&[(0.5, 0.5)]));
        assert_eq!(written(30.0, &[3.0, 3.0]), custom(&[(0.1, 0.1)]));
        // "dotted" 3 pt wide: 3 pt dots 2 pt apart, not sysDash.
        assert_eq!(written(3.0, &[3.0, 2.0]), custom(&[(1.0, 2.0 / 3.0)]));
        // "dotted" and "loosely-dotted" at 1 pt and 0.5 pt.
        assert_eq!(written(1.0, &[1.0, 2.0]), custom(&[(1.0, 2.0)]));
        assert_eq!(written(0.5, &[0.5, 4.0]), custom(&[(1.0, 8.0)]));
        // "dash-dotted" at 1 pt.
        assert_eq!(
            written(1.0, &[3.0, 2.0, 1.0, 2.0]),
            custom(&[(3.0, 2.0), (1.0, 2.0)])
        );
    }

    #[test]
    fn other_dashes_are_kept_in_line_widths() {
        let Some((LineDash::Custom(stops), LineCap::Flat)) =
            line_dash(&stroke(2.0, &[8.0, 2.0]))
        else {
            panic!("a custom dash");
        };
        assert_eq!(stops, [DashStop { dash: 4.0, space: 1.0 }]);
        // An odd-length pattern runs twice.
        let Some((LineDash::Custom(stops), _)) =
            line_dash(&stroke(1.0, &[4.0, 1.0, 2.0]))
        else {
            panic!("a custom dash");
        };
        assert_eq!(
            stops,
            [
                DashStop { dash: 4.0, space: 1.0 },
                DashStop { dash: 2.0, space: 4.0 },
                DashStop { dash: 1.0, space: 2.0 }
            ]
        );
        // No dashes at all: solid.
        assert!(line_dash(&stroke(1.0, &[])).is_none());
        assert!(line_dash(&FixedStroke::default()).is_none());
    }

    fn capped(width: f64, array: &[f64], cap: typst::visualize::LineCap) -> LineDash {
        let mut stroke = stroke(width, array);
        stroke.cap = cap;
        let (dash, written_cap) = line_dash(&stroke).expect("dashed");
        assert_ne!(written_cap, LineCap::Flat);
        dash
    }

    #[test]
    fn round_dots_are_a_width_long() {
        use typst::visualize::LineCap::Round;
        // Dots 4 pt wide, 8 pt apart: a dot, then a gap of one width, the
        // preset PowerPoint calls round dot.
        assert_eq!(capped(4.0, &[0.0, 8.0], Round), LineDash::Preset(PresetDash::SysDot));
        // 2 pt wide, 6 pt apart: a dot and two widths of gap.
        assert_eq!(capped(2.0, &[0.0, 6.0], Round), custom(&[(1.0, 2.0)]));
    }

    fn capped_line(
        width: f64,
        array: &[f64],
        cap: typst::visualize::LineCap,
    ) -> Option<LineDash> {
        let mut stroke = stroke(width, array);
        stroke.cap = cap;
        line_dash(&stroke).map(|(dash, _)| dash)
    }

    #[test]
    fn gaps_the_caps_close_join_the_dashes() {
        use typst::visualize::LineCap::{Butt, Round, Square};
        // Dots as far apart as they are wide touch, and closer still they
        // overlap: no gap is left, so the line is solid.
        assert_eq!(capped_line(3.0, &[0.0, 3.0], Round), None);
        assert_eq!(capped_line(4.0, &[0.0, 2.0], Round), None);
        // "dotted" with round caps 3 pt wide: 3 pt dots 2 pt apart, the
        // caps overlapping.
        assert_eq!(capped_line(3.0, &[3.0, 2.0], Round), None);
        // Square caps close the gaps alike, and so does a gap of none.
        assert_eq!(capped_line(3.0, &[3.0, 2.0], Square), None);
        assert_eq!(capped_line(1.0, &[3.0, 0.0], Butt), None);
        // A dot whose gap closes joins the dash after it.
        assert_eq!(
            capped_line(1.0, &[0.0, 0.5, 0.0, 3.0], Round),
            Some(custom(&[(1.5, 2.0)]))
        );
        // The last gap's dash joins the first.
        assert_eq!(
            capped_line(2.0, &[8.0, 6.0, 0.0, 1.0], Round),
            Some(custom(&[(5.5, 2.0)]))
        );
        // Square caps join the lengths as drawn to match a preset, and are
        // otherwise drawn past typst's dashes, whose gaps stay open.
        assert_eq!(
            capped_line(1.0, &[1.0, 0.5, 0.5, 2.0], Square),
            Some(LineDash::Preset(PresetDash::SysDash))
        );
        assert_eq!(
            capped_line(1.0, &[2.0, 0.5, 2.0, 3.0], Square),
            Some(custom(&[(2.0, 0.5), (2.0, 3.0)]))
        );
    }

    #[test]
    fn round_caps_lengthen_the_dashes() {
        use typst::visualize::LineCap::{Round, Square};
        // 6 pt dashes 9 pt apart, 3 pt wide: 9 pt drawn, 6 pt between.
        // PowerPoint draws a round cap inside a custom dash and a square one
        // past it, as typst does.
        assert_eq!(capped(3.0, &[6.0, 9.0], Round), custom(&[(3.0, 2.0)]));
        assert_eq!(capped(3.0, &[6.0, 9.0], Square), custom(&[(2.0, 3.0)]));
        // "dotted" with round caps: dots a width long, two widths drawn,
        // and a 2 pt gap of which the caps take one width.
        assert_eq!(capped(1.0, &[1.0, 2.0], Round), custom(&[(2.0, 1.0)]));
        // A dash and a dot, each cap taking from both gaps around it.
        assert_eq!(
            capped(2.0, &[8.0, 6.0, 0.0, 6.0], Round),
            custom(&[(5.0, 2.0), (1.0, 2.0)])
        );
        // Presets match the lengths as drawn: 2 on, 2 off with round or
        // square caps is 3 and 1, sysDash.
        assert_eq!(
            capped(1.0, &[2.0, 2.0], Round),
            LineDash::Preset(PresetDash::SysDash)
        );
        assert_eq!(
            capped(1.0, &[2.0, 2.0], Square),
            LineDash::Preset(PresetDash::SysDash)
        );
        // Flat caps are drawn as they are.
        assert_eq!(written(3.0, &[6.0, 9.0]), custom(&[(2.0, 3.0)]));
    }

    #[test]
    fn tracking_needs_agreement() {
        // Every glyph 0.02 em wider: tracking.
        assert!((tracking_em(&mut [0.02, 0.02, 0.021, 0.02]) - 0.02).abs() < 1e-9);
        // Kerning on one pair of four: no tracking.
        assert_eq!(tracking_em(&mut [0.0, -0.05, 0.0, 0.0]), 0.0);
        // Too few glyphs to tell.
        assert_eq!(tracking_em(&mut [0.02, 0.02]), 0.0);
        // Below the threshold.
        assert_eq!(tracking_em(&mut [0.001, 0.001, 0.001]), 0.0);
    }

    #[test]
    fn ellipses_are_recognised() {
        let size = Size::new(Abs::pt(40.0), Abs::pt(20.0));
        let mut curve = Curve::ellipse(size);
        curve.translate(typst::layout::Point::new(Abs::pt(5.0), Abs::pt(7.0)));
        let (x, y, w, h) = ellipse_size(&curve).expect("an ellipse");
        assert!((x - 5.0).abs() < 1e-6 && (y - 7.0).abs() < 1e-6);
        assert!((w - 40.0).abs() < 1e-6 && (h - 20.0).abs() < 1e-6);
        // A rectangle drawn as a curve is not an ellipse.
        assert!(ellipse_size(&Curve::rect(size)).is_none());
    }

    /// A rectangle's outline with corners of radius `r`, built as typst's
    /// `segmented_rect` builds its fill: a quarter circle at each corner.
    fn rounded(w: f64, h: f64, r: f64) -> Curve {
        let k = 4.0 / 3.0 * (2_f64.sqrt() - 1.0);
        let p = |x: f64, y: f64| typst::layout::Point::new(Abs::pt(x), Abs::pt(y));
        let mut curve = Curve::new();
        // (start, corner, end) of each corner, clockwise from the top left.
        let corners = [
            ((0.0, r), (0.0, 0.0), (r, 0.0)),
            ((w - r, 0.0), (w, 0.0), (w, r)),
            ((w, h - r), (w, h), (w - r, h)),
            ((r, h), (0.0, h), (0.0, h - r)),
        ];
        for (i, (s, c, e)) in corners.into_iter().enumerate() {
            if i == 0 {
                curve.move_(p(s.0, s.1));
            } else {
                curve.line(p(s.0, s.1));
            }
            curve.cubic(
                p(s.0 + k * (c.0 - s.0), s.1 + k * (c.1 - s.1)),
                p(e.0 + k * (c.0 - e.0), e.1 + k * (c.1 - e.1)),
                p(e.0, e.1),
            );
        }
        curve.close();
        curve
    }

    #[test]
    fn rounded_rectangles_are_recognised() {
        let (x, y, w, h, r) =
            round_rect_size(&rounded(300.0, 80.0, 10.0)).expect("rounded");
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6);
        assert!((w - 300.0).abs() < 1e-6 && (h - 80.0).abs() < 1e-6);
        assert!((r - 10.0).abs() < 1e-6);
        // A pill: the short sides are all corner.
        assert!(round_rect_size(&rounded(100.0, 40.0, 20.0)).is_some());
        // An ellipse and a plain rectangle are not rounded rectangles.
        let size = Size::new(Abs::pt(40.0), Abs::pt(20.0));
        assert!(round_rect_size(&Curve::ellipse(size)).is_none());
        assert!(round_rect_size(&Curve::rect(size)).is_none());
    }

    #[test]
    fn colours_convert_to_srgb() {
        let (rgb, alpha) = rgba(&Color::from_u8(0x44, 0x72, 0xc4, 0xff));
        assert_eq!((rgb.r, rgb.g, rgb.b, alpha), (0x44, 0x72, 0xc4, 0xff));
        let (rgb, alpha) = rgba(&Color::from_u8(255, 0, 0, 128));
        assert_eq!((rgb.r, rgb.g, rgb.b, alpha), (255, 0, 0, 128));
        // Grey (luma) converts to its sRGB equivalent.
        let (rgb, _) = rgba(&Color::BLACK);
        assert_eq!((rgb.r, rgb.g, rgb.b), (0, 0, 0));
    }

    #[test]
    fn rect_union_and_containment() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, -5.0, 10.0, 10.0);
        assert_eq!(a.union(b), Rect::new(0.0, -5.0, 15.0, 15.0));
        assert!(a.contains(Rect::new(1.0, 1.0, 9.2, 9.0), 0.5));
        assert!(!a.contains(b, 0.5));
        assert_eq!(
            Rect::new(10.0, 10.0, -4.0, -2.0).normalized(),
            Rect::new(6.0, 8.0, 4.0, 2.0)
        );
    }
}
