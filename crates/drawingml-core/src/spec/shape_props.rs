//! Shape properties (spPr) for `DrawingML` elements.

use serde::{Deserialize, Serialize};

use super::{Extensions, SpecColorChoice};

/// Shape properties container.
///
/// Corresponds to `<a:spPr>` (shape properties) which appears on
/// many chart elements for fill, stroke, and effects.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecShapeProperties {
    /// Transform (position/size) - rarely used in charts
    pub xfrm: Option<SpecTransform2D>,

    /// Preset geometry
    pub prst_geom: Option<SpecPresetGeometry>,

    /// Fill
    pub fill: Option<SpecFill>,

    /// Line (stroke)
    pub ln: Option<SpecLineProperties>,

    /// Effect list
    pub effect_lst: Option<SpecEffectList>,

    /// Extension elements
    pub ext_lst: Extensions,
}

/// Transform 2D.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTransform2D {
    /// Rotation in 1/60000ths of a degree
    pub rot: Option<i32>,
    /// Flip horizontal
    pub flip_h: Option<bool>,
    /// Flip vertical
    pub flip_v: Option<bool>,
    /// Offset
    pub off: Option<SpecPoint2D>,
    /// Extent
    pub ext: Option<SpecPositiveSize2D>,
}

/// 2D point.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPoint2D {
    /// X coordinate in EMUs
    pub x: i64,
    /// Y coordinate in EMUs
    pub y: i64,
}

/// Positive 2D size.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPositiveSize2D {
    /// Width in EMUs
    pub cx: u64,
    /// Height in EMUs
    pub cy: u64,
}

/// Preset geometry.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPresetGeometry {
    /// Preset shape name
    pub prst: String,
    /// Adjustment values
    pub av_lst: Vec<SpecGeomGuide>,
}

/// Geometry guide (adjustment value).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecGeomGuide {
    /// Guide name
    pub name: String,
    /// Formula
    pub fmla: String,
}

/// Fill choice.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecFill {
    /// No fill
    #[default]
    NoFill,
    /// Solid color fill
    SolidFill(SpecSolidFill),
    /// Gradient fill
    GradFill(SpecGradientFill),
    /// Pattern fill
    PattFill(SpecPatternFill),
    /// Picture fill
    BlipFill(SpecBlipFill),
    /// Group fill (inherit from parent)
    GrpFill,
}

/// Solid fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecSolidFill {
    /// Fill color
    pub color: Option<SpecColorChoice>,
}

/// Gradient fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecGradientFill {
    /// Flip gradient
    pub flip: Option<GradientFlip>,
    /// Rotate with shape
    pub rotate_with_shape: Option<bool>,
    /// Gradient stops
    pub gs_lst: Vec<SpecGradientStop>,
    /// Linear gradient
    pub lin: Option<SpecLinearGradient>,
    /// Path gradient
    pub path: Option<SpecPathGradient>,
    /// Tile rectangle
    pub tile_rect: Option<SpecRelativeRect>,
}

/// Gradient flip mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum GradientFlip {
    /// `x`: alternate tiles are mirrored horizontally.
    X,
    /// `xy`: alternate tiles are mirrored both horizontally and vertically.
    Xy,
    /// `y`: alternate tiles are mirrored vertically.
    Y,
    /// `none`: tiles repeat without mirroring.
    None,
}

/// Gradient stop.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecGradientStop {
    /// Position (0-100000)
    pub pos: u32,
    /// Color
    pub color: SpecColorChoice,
}

/// Linear gradient direction.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecLinearGradient {
    /// Angle in 1/60000ths of a degree
    pub ang: i32,
    /// Scaled
    pub scaled: Option<bool>,
}

/// Path gradient.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPathGradient {
    /// Path type
    pub path: PathShadeType,
    /// Fill-to rectangle
    pub fill_to_rect: Option<SpecRelativeRect>,
}

/// Path shade type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PathShadeType {
    /// Circle/radial
    #[default]
    Circle,
    /// Rectangular
    Rect,
    /// Shape-based
    Shape,
}

/// Relative rectangle.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecRelativeRect {
    /// Left offset percentage
    pub l: Option<i32>,
    /// Top offset percentage
    pub t: Option<i32>,
    /// Right offset percentage
    pub r: Option<i32>,
    /// Bottom offset percentage
    pub b: Option<i32>,
}

/// Pattern fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPatternFill {
    /// Pattern preset
    pub prst: PatternPreset,
    /// Foreground color
    pub fg_clr: Option<SpecColorChoice>,
    /// Background color
    pub bg_clr: Option<SpecColorChoice>,
}

/// Pattern preset.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PatternPreset {
    /// `pct5`: 5% foreground dot density.
    #[default]
    Pct5,
    /// `pct10`: 10% foreground dot density.
    Pct10,
    /// `pct20`: 20% foreground dot density.
    Pct20,
    /// `pct25`: 25% foreground dot density.
    Pct25,
    /// `pct30`: 30% foreground dot density.
    Pct30,
    /// `pct40`: 40% foreground dot density.
    Pct40,
    /// `pct50`: 50% foreground dot density.
    Pct50,
    /// `pct60`: 60% foreground dot density.
    Pct60,
    /// `pct70`: 70% foreground dot density.
    Pct70,
    /// `pct75`: 75% foreground dot density.
    Pct75,
    /// `pct80`: 80% foreground dot density.
    Pct80,
    /// `pct90`: 90% foreground dot density.
    Pct90,
    /// `horz`: horizontal lines.
    Horz,
    /// `vert`: vertical lines.
    Vert,
    /// `ltHorz`: light (thin) horizontal lines.
    LtHorz,
    /// `ltVert`: light (thin) vertical lines.
    LtVert,
    /// `dkHorz`: dark (thick) horizontal lines.
    DkHorz,
    /// `dkVert`: dark (thick) vertical lines.
    DkVert,
    /// `narHorz`: narrow (closely spaced) horizontal lines.
    NarHorz,
    /// `narVert`: narrow (closely spaced) vertical lines.
    NarVert,
    /// `dashHorz`: dashed horizontal lines.
    DashHorz,
    /// `dashVert`: dashed vertical lines.
    DashVert,
    /// `cross`: horizontal and vertical lines forming a cross-hatch.
    Cross,
    /// `dnDiag`: downward diagonal lines.
    DnDiag,
    /// `upDiag`: upward diagonal lines.
    UpDiag,
    /// `ltDnDiag`: light (thin) downward diagonal lines.
    LtDnDiag,
    /// `ltUpDiag`: light (thin) upward diagonal lines.
    LtUpDiag,
    /// `dkDnDiag`: dark (thick) downward diagonal lines.
    DkDnDiag,
    /// `dkUpDiag`: dark (thick) upward diagonal lines.
    DkUpDiag,
    /// `wdDnDiag`: wide downward diagonal lines.
    WdDnDiag,
    /// `wdUpDiag`: wide upward diagonal lines.
    WdUpDiag,
    /// `dashDnDiag`: dashed downward diagonal lines.
    DashDnDiag,
    /// `dashUpDiag`: dashed upward diagonal lines.
    DashUpDiag,
    /// `diagCross`: diagonal cross-hatch.
    DiagCross,
    /// `smCheck`: small checkerboard.
    SmCheck,
    /// `lgCheck`: large checkerboard.
    LgCheck,
    /// `smGrid`: small grid.
    SmGrid,
    /// `lgGrid`: large grid.
    LgGrid,
    /// `dotGrid`: dotted grid.
    DotGrid,
    /// `smConfetti`: small confetti.
    SmConfetti,
    /// `lgConfetti`: large confetti.
    LgConfetti,
    /// `horzBrick`: horizontal brick.
    HorzBrick,
    /// `diagBrick`: diagonal brick.
    DiagBrick,
    /// `solidDmnd`: solid diamond.
    SolidDmnd,
    /// `openDmnd`: open (outlined) diamond.
    OpenDmnd,
    /// `dotDmnd`: dotted diamond.
    DotDmnd,
    /// `plaid`: plaid.
    Plaid,
    /// `sphere`: sphere.
    Sphere,
    /// `weave`: weave.
    Weave,
    /// `divot`: divot.
    Divot,
    /// `shingle`: shingle.
    Shingle,
    /// `wave`: wave.
    Wave,
    /// `trellis`: trellis.
    Trellis,
    /// `zigZag`: zig-zag.
    ZigZag,
}

/// Picture fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBlipFill {
    /// DPI
    pub dpi: Option<u32>,
    /// Rotate with shape
    pub rotate_with_shape: Option<bool>,
    /// Image reference
    pub blip: Option<SpecBlip>,
    /// Source rectangle
    pub src_rect: Option<SpecRelativeRect>,
    /// Tile mode
    pub tile: Option<SpecTile>,
    /// Stretch mode
    pub stretch: Option<SpecStretch>,
}

/// Image reference.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBlip {
    /// Embed relationship ID
    pub embed: Option<String>,
    /// Link relationship ID
    pub link: Option<String>,
    /// Compression state
    pub cstate: Option<BlipCompression>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Blip compression state.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BlipCompression {
    /// `email`: compressed to a size suitable for sending by email.
    Email,
    /// `hqprint`: compressed to a size suitable for high-quality printing.
    Hqprint,
    /// `none`: no compression.
    #[default]
    None,
    /// `print`: compressed to a size suitable for printing.
    Print,
    /// `screen`: compressed to a size suitable for on-screen viewing.
    Screen,
}

/// Tile mode.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTile {
    /// Horizontal offset
    pub tx: Option<i64>,
    /// Vertical offset
    pub ty: Option<i64>,
    /// Horizontal scale
    pub sx: Option<i32>,
    /// Vertical scale
    pub sy: Option<i32>,
    /// Flip mode
    pub flip: Option<TileFlip>,
    /// Alignment
    pub algn: Option<RectAlignment>,
}

/// Tile flip mode.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TileFlip {
    /// `none`: tiles repeat without mirroring.
    #[default]
    None,
    /// `x`: alternate tiles are mirrored horizontally.
    X,
    /// `xy`: alternate tiles are mirrored both horizontally and vertically.
    Xy,
    /// `y`: alternate tiles are mirrored vertically.
    Y,
}

/// Rectangle alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum RectAlignment {
    /// `b`: bottom center.
    B,
    /// `bl`: bottom left.
    Bl,
    /// `br`: bottom right.
    Br,
    /// `ctr`: center.
    #[default]
    Ctr,
    /// `l`: middle left.
    L,
    /// `r`: middle right.
    R,
    /// `t`: top center.
    T,
    /// `tl`: top left.
    Tl,
    /// `tr`: top right.
    Tr,
}

/// Stretch mode.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecStretch {
    /// Fill rectangle
    pub fill_rect: Option<SpecRelativeRect>,
}

/// Line properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecLineProperties {
    /// Width in EMUs
    pub w: Option<u32>,
    /// Line cap
    pub cap: Option<LineCap>,
    /// Compound line type
    pub cmpd: Option<CompoundLine>,
    /// Pen alignment
    pub algn: Option<PenAlignment>,
    /// Fill
    pub fill: Option<SpecFill>,
    /// Dash style
    pub prst_dash: Option<PresetDash>,
    /// Custom dash
    pub cust_dash: Option<SpecCustomDash>,
    /// Round join
    pub round: Option<bool>,
    /// Bevel join
    pub bevel: Option<bool>,
    /// Miter join
    pub miter: Option<SpecMiterJoin>,
    /// Head end
    pub head_end: Option<SpecLineEnd>,
    /// Tail end
    pub tail_end: Option<SpecLineEnd>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Line cap style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LineCap {
    /// `flat`: the stroke ends exactly at the end point.
    #[default]
    Flat,
    /// `rnd`: rounded end protruding half the line width past the end point.
    Rnd,
    /// `sq`: square end protruding half the line width past the end point.
    Sq,
}

/// Compound line type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum CompoundLine {
    /// `dbl`: two parallel lines of equal width.
    Dbl,
    /// `sng`: a single line.
    #[default]
    Sng,
    /// `thickThin`: double line, a thick stroke paired with a thin stroke.
    ThickThin,
    /// `thinThick`: double line, a thin stroke paired with a thick stroke.
    ThinThick,
    /// `tri`: triple line, thin, thick, thin.
    Tri,
}

/// Pen alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PenAlignment {
    /// `ctr`: stroke centered on the path.
    #[default]
    Ctr,
    /// `in`: stroke drawn inside the path edge (inset pen).
    In,
}

/// Preset dash style.
///
/// Each variant's pattern is written as ECMA-376 `ST_PresetLineDashVal` does:
/// a run of `1` (pen down) and `0` (pen up) digits, each one line width long.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PresetDash {
    /// `dash`: pattern `1111000`.
    Dash,
    /// `dashDot`: pattern `11110001000`.
    DashDot,
    /// `dot`: pattern `1000`.
    Dot,
    /// `lgDash`: pattern `11111111000`.
    LgDash,
    /// `lgDashDot`: pattern `111111110001000`.
    LgDashDot,
    /// `lgDashDotDot`: pattern `1111111100010001000`.
    LgDashDotDot,
    /// `solid`: continuous line (pattern `1`).
    #[default]
    Solid,
    /// `sysDash`: pattern `1110`.
    SysDash,
    /// `sysDashDot`: pattern `111010`.
    SysDashDot,
    /// `sysDashDotDot`: pattern `11101010`.
    SysDashDotDot,
    /// `sysDot`: pattern `10`.
    SysDot,
}

/// Custom dash.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecCustomDash {
    /// Dash elements
    pub ds: Vec<SpecDashStop>,
}

/// Dash stop.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecDashStop {
    /// Dash length
    pub d: u32,
    /// Space length
    pub sp: u32,
}

/// Miter join.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecMiterJoin {
    /// Miter limit
    pub lim: Option<i32>,
}

/// Line end (arrow).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecLineEnd {
    /// End type
    pub r#type: Option<LineEndType>,
    /// Width
    pub w: Option<LineEndSize>,
    /// Length
    pub len: Option<LineEndSize>,
}

/// Line end type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LineEndType {
    /// `arrow`: open (line) arrowhead.
    Arrow,
    /// `diamond`: diamond head.
    Diamond,
    /// `none`: no decoration at this end.
    #[default]
    None,
    /// `oval`: oval head.
    Oval,
    /// `stealth`: stealth (notched) arrowhead.
    Stealth,
    /// `triangle`: filled triangular arrowhead.
    Triangle,
}

/// Line end size.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LineEndSize {
    /// `lg`: large, relative to the line width.
    Lg,
    /// `med`: medium, relative to the line width.
    #[default]
    Med,
    /// `sm`: small, relative to the line width.
    Sm,
}

/// Effect list.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecEffectList {
    /// Blur
    pub blur: Option<SpecBlurEffect>,
    /// Fill overlay
    pub fill_overlay: Option<SpecFillOverlay>,
    /// Glow
    pub glow: Option<SpecGlowEffect>,
    /// Inner shadow
    pub inner_shdw: Option<SpecInnerShadow>,
    /// Outer shadow
    pub outer_shdw: Option<SpecOuterShadow>,
    /// Preset shadow
    pub prst_shdw: Option<SpecPresetShadow>,
    /// Reflection
    pub reflection: Option<SpecReflection>,
    /// Soft edge
    pub soft_edge: Option<SpecSoftEdge>,
}

/// Blur effect.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBlurEffect {
    /// Blur radius
    pub rad: u64,
    /// Grow bounds
    pub grow: Option<bool>,
}

/// Fill overlay.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecFillOverlay {
    /// Blend mode
    pub blend: BlendMode,
    /// Fill
    pub fill: Option<SpecFill>,
}

/// Blend mode.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BlendMode {
    /// `darken`: keep the darker of overlay and base.
    Darken,
    /// `lighten`: keep the lighter of overlay and base.
    Lighten,
    /// `mult`: multiply the overlay with the base.
    Mult,
    /// `over`: paint the overlay over the base (normal compositing).
    #[default]
    Over,
    /// `screen`: screen the overlay with the base.
    Screen,
}

/// Glow effect.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecGlowEffect {
    /// Glow radius
    pub rad: u64,
    /// Glow color
    pub color: Option<SpecColorChoice>,
}

/// Inner shadow.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecInnerShadow {
    /// Blur radius
    pub blur_rad: Option<u64>,
    /// Distance
    pub dist: Option<u64>,
    /// Direction
    pub dir: Option<i32>,
    /// Shadow color
    pub color: Option<SpecColorChoice>,
}

/// Outer shadow.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecOuterShadow {
    /// Blur radius
    pub blur_rad: Option<u64>,
    /// Distance
    pub dist: Option<u64>,
    /// Direction
    pub dir: Option<i32>,
    /// Scale X
    pub sx: Option<i32>,
    /// Scale Y
    pub sy: Option<i32>,
    /// Skew X
    pub kx: Option<i32>,
    /// Skew Y
    pub ky: Option<i32>,
    /// Alignment
    pub algn: Option<RectAlignment>,
    /// Rotate with shape
    pub rotate_with_shape: Option<bool>,
    /// Shadow color
    pub color: Option<SpecColorChoice>,
}

/// Preset shadow.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPresetShadow {
    /// Preset name
    pub prst: String,
    /// Distance
    pub dist: Option<u64>,
    /// Direction
    pub dir: Option<i32>,
    /// Shadow color
    pub color: Option<SpecColorChoice>,
}

/// Reflection.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecReflection {
    /// Blur radius
    pub blur_rad: Option<u64>,
    /// Start alpha
    pub st_a: Option<u32>,
    /// Start position
    pub st_pos: Option<u32>,
    /// End alpha
    pub end_a: Option<u32>,
    /// End position
    pub end_pos: Option<u32>,
    /// Distance
    pub dist: Option<u64>,
    /// Direction
    pub dir: Option<i32>,
    /// Fade direction
    pub fade_dir: Option<i32>,
    /// Scale X
    pub sx: Option<i32>,
    /// Scale Y
    pub sy: Option<i32>,
    /// Skew X
    pub kx: Option<i32>,
    /// Skew Y
    pub ky: Option<i32>,
    /// Alignment
    pub algn: Option<RectAlignment>,
    /// Rotate with shape
    pub rotate_with_shape: Option<bool>,
}

/// Soft edge.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecSoftEdge {
    /// Radius
    pub rad: u64,
}
