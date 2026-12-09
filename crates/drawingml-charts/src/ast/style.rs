//! Shape and text styling types

use crate::Color;
use serde::{Deserialize, Serialize};

/// Shape properties (fill, line, effects).
/// Corresponds to `<a:spPr>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShapeProperties {
    /// Fill
    pub fill: Option<Fill>,
    /// Outline/stroke
    pub line: Option<LineProperties>,
    /// Effects (shadow, glow, etc.)
    pub effect_list: Option<EffectList>,
}

/// Fill type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Fill {
    /// No fill
    NoFill,
    /// Solid color fill
    Solid(SolidFillDef),
    /// Gradient fill
    Gradient(GradientFill),
    /// Pattern fill
    Pattern(PatternFill),
    /// Picture fill
    Picture(PictureFill),
}

/// Solid fill definition.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SolidFillDef {
    /// Color specification
    pub color: ColorSpec,
}

/// Color specification (can be scheme or direct RGB).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ColorSpec {
    /// Scheme color (e.g., "accent1", "dk1")
    Scheme {
        /// Theme color slot name, the `a:schemeClr` `val` token (e.g. `accent1`, `dk1`, `tx1`, `bg1`).
        val: String,
        /// Color transforms applied in order, written as child elements of `a:schemeClr`.
        modifiers: Vec<ColorModifier>,
    },
    /// Direct sRGB color
    Srgb {
        /// Six hex digits `RRGGBB` with no `#` prefix, the `a:srgbClr` `val` attribute.
        val: String,
        /// Color transforms applied in order, written as child elements of `a:srgbClr`.
        modifiers: Vec<ColorModifier>,
    },
    /// System color
    System {
        /// Operating-system color name, the `a:sysClr` `val` token (e.g. `windowText`, `window`).
        val: String,
        /// RGB the system color last resolved to, as hex `RRGGBB` (`lastClr`); `None` omits the attribute.
        ///
        /// The renderers use this value in preference to resolving `val`.
        last_color: Option<String>,
    },
    /// Preset color (e.g., "red", "blue")
    Preset {
        /// Named preset color, the `a:prstClr` `val` token (e.g. `red`, `dkBlue`, `lightGray`).
        val: String,
    },
}

impl Default for ColorSpec {
    fn default() -> Self {
        Self::Srgb { val: "000000".to_string(), modifiers: vec![] }
    }
}

impl ColorSpec {
    /// Create a scheme color reference.
    #[must_use]
    pub fn scheme(name: &str) -> Self {
        Self::Scheme { val: name.to_string(), modifiers: vec![] }
    }

    /// Create a direct RGB color.
    #[must_use]
    pub fn rgb(color: Color) -> Self {
        Self::Srgb { val: color.to_hex(), modifiers: vec![] }
    }

    /// Get the color modifiers for this color spec.
    #[must_use]
    pub fn modifiers(&self) -> &[ColorModifier] {
        match self {
            Self::Scheme { modifiers, .. } | Self::Srgb { modifiers, .. } => modifiers,
            Self::System { .. } | Self::Preset { .. } => &[],
        }
    }
}

/// Color modifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ColorModifier {
    /// Tint (lighten toward white), value in 1/1000ths of a percent.
    /// The value is the retained fraction of the base color:
    /// 100000 = unchanged, 0 = white.
    Tint(u32),
    /// Shade (darken toward black). The value is the retained fraction of
    /// the base color: 100000 = unchanged, 0 = black.
    Shade(u32),
    /// Luminance modulation
    LumMod(u32),
    /// Luminance offset
    LumOff(u32),
    /// Saturation modulation
    SatMod(u32),
    /// Saturation offset
    SatOff(u32),
    /// Alpha (opacity)
    Alpha(u32),
    /// Hue modulation
    HueMod(u32),
    /// Hue offset
    HueOff(i32),
}

/// Gradient fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GradientFill {
    /// Gradient stops
    pub stops: Vec<GradientStop>,
    /// Linear gradient
    pub linear: Option<LinearGradient>,
    /// Path gradient (radial, etc.)
    pub path: Option<PathGradient>,
    /// Tile rectangle
    pub tile_rect: Option<TileRect>,
}

/// One gradient stop (`a:gs`): a color at a position along the gradient.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GradientStop {
    /// Position (0-100000, representing 0-100%)
    pub pos: u32,
    /// Color at this stop
    pub color: ColorSpec,
}

/// Linear gradient direction (`a:lin`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LinearGradient {
    /// Angle in 1/60000ths of a degree
    pub ang: i32,
    /// Whether to scale with shape
    pub scaled: bool,
}

/// Path gradient (`a:path`): the gradient radiates from a focus rectangle along a path shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PathGradient {
    /// Shape of the gradient path, the `a:path` `path` attribute.
    pub path: GradientPath,
    /// Focus rectangle the gradient radiates from (`a:fillToRect`); `None` writes `a:path` empty.
    pub fill_to_rect: Option<TileRect>,
}

/// Path shape of a path gradient (`ST_PathShadeType`, the `a:path` `path` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradientPath {
    /// `circle`: radiates outward in a circle from the focus rectangle.
    #[default]
    Circle,
    /// `rect`: radiates outward in a rectangle from the focus rectangle.
    Rect,
    /// `shape`: follows the outline of the filled shape.
    Shape,
}

/// Relative rectangle used by `a:tileRect`, `a:fillToRect`, and `a:fillRect`.
///
/// Each edge is an inset from the corresponding edge of the bounding box in thousandths of a
/// percent (`ST_Percentage`: 100000 = 100%); a negative value extends past the edge. `None`
/// omits the attribute (OOXML default 0).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TileRect {
    /// Inset from the left edge (`l`).
    pub l: Option<i32>,
    /// Inset from the top edge (`t`).
    pub t: Option<i32>,
    /// Inset from the right edge (`r`).
    pub r: Option<i32>,
    /// Inset from the bottom edge (`b`).
    pub b: Option<i32>,
}

/// Pattern fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PatternFill {
    /// Preset hatch pattern, the `a:pattFill` `prst` attribute.
    pub preset: PatternPreset,
    /// Color of the pattern strokes (`a:fgClr`); `None` omits the element.
    pub fg_color: Option<ColorSpec>,
    /// Color behind the pattern strokes (`a:bgClr`); `None` omits the element.
    pub bg_color: Option<ColorSpec>,
}

/// Preset hatch pattern (`ST_PresetPatternVal`, the `a:pattFill` `prst` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternPreset {
    /// `pct5`: 5% dotted fill.
    #[default]
    Pct5,
    /// `pct10`: 10% dotted fill.
    Pct10,
    /// `pct20`: 20% dotted fill.
    Pct20,
    /// `pct25`: 25% dotted fill.
    Pct25,
    /// `pct30`: 30% dotted fill.
    Pct30,
    /// `pct40`: 40% dotted fill.
    Pct40,
    /// `pct50`: 50% dotted fill.
    Pct50,
    /// `pct60`: 60% dotted fill.
    Pct60,
    /// `pct70`: 70% dotted fill.
    Pct70,
    /// `pct75`: 75% dotted fill.
    Pct75,
    /// `pct80`: 80% dotted fill.
    Pct80,
    /// `pct90`: 90% dotted fill.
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
    /// `cross`: horizontal and vertical lines crossing.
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
    /// `diagCross`: diagonal lines crossing in both directions.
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
    /// `zigZag`: zig zag.
    ZigZag,
}

/// Picture fill.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PictureFill {
    /// Relationship ID to the image
    pub embed: Option<String>,
    /// Stretch to fill
    pub stretch: Option<StretchFill>,
    /// Tile settings
    pub tile: Option<TileFill>,
}

/// Stretch mode of a picture fill (`a:stretch`): the image is scaled to fill the shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StretchFill {
    /// Rectangle the image is stretched into (`a:fillRect`); `None` still emits an empty `a:fillRect`.
    pub fill_rect: Option<TileRect>,
}

/// Tile mode of a picture fill (`a:tile`): the image is repeated across the shape.
///
/// `None` in any field omits the corresponding attribute.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TileFill {
    /// Horizontal offset of the first tile in EMU (`tx`).
    pub tx: Option<i64>,
    /// Vertical offset of the first tile in EMU (`ty`).
    pub ty: Option<i64>,
    /// Horizontal scale of each tile in thousandths of a percent (`sx`; 100000 = 100%).
    pub sx: Option<i32>,
    /// Vertical scale of each tile in thousandths of a percent (`sy`; 100000 = 100%).
    pub sy: Option<i32>,
    /// Mirroring applied to alternate tiles (`flip`).
    pub flip: Option<TileFlip>,
    /// Point of the shape the first tile is aligned to (`algn`).
    pub algn: Option<RectAlign>,
}

/// Tile mirroring mode (`ST_TileFlipMode`, the `a:tile` `flip` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileFlip {
    /// `none`: tiles are not mirrored.
    #[default]
    None,
    /// `x`: alternate tiles are mirrored horizontally.
    X,
    /// `y`: alternate tiles are mirrored vertically.
    Y,
    /// `xy`: alternate tiles are mirrored both horizontally and vertically.
    XY,
}

/// Rectangle alignment (`ST_RectAlignment`): the point of a bounding box an element is anchored to.
///
/// Used for the `algn` attribute of `a:tile`, `a:outerShdw`, and `a:reflection`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RectAlign {
    /// `tl`: top-left.
    #[default]
    Tl,
    /// `t`: top-center.
    T,
    /// `tr`: top-right.
    Tr,
    /// `l`: middle-left.
    L,
    /// `ctr`: center.
    Ctr,
    /// `r`: middle-right.
    R,
    /// `bl`: bottom-left.
    Bl,
    /// `b`: bottom-center.
    B,
    /// `br`: bottom-right.
    Br,
}

/// Line (outline) properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LineProperties {
    /// Width in EMUs (1pt = 12700 EMUs)
    pub w: Option<u32>,
    /// Line cap style
    pub cap: Option<LineCap>,
    /// Compound line type
    pub cmpd: Option<CompoundLine>,
    /// Pen alignment
    pub algn: Option<PenAlignment>,
    /// Fill for the line
    pub fill: Option<Fill>,
    /// Dash style
    pub dash: Option<LineDash>,
    /// Join style
    pub join: Option<LineJoin>,
    /// Head end style
    pub head_end: Option<LineEnd>,
    /// Tail end style
    pub tail_end: Option<LineEnd>,
}

/// Line end cap (`ST_LineCap`, the `a:ln` `cap` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineCap {
    /// `flat`: the line stops exactly at its endpoint.
    #[default]
    Flat,
    /// `rnd`: a semicircular cap extends past the endpoint by half the line width.
    Round,
    /// `sq`: a square cap extends past the endpoint by half the line width.
    Square,
}

/// Compound line type (`ST_CompoundLine`, the `a:ln` `cmpd` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompoundLine {
    /// `sng`: a single line.
    #[default]
    Single,
    /// `dbl`: two parallel lines of equal weight.
    Double,
    /// `thickThin`: two parallel lines, a thick one paired with a thin one.
    ThickThin,
    /// `thinThick`: two parallel lines, a thin one paired with a thick one.
    ThinThick,
    /// `tri`: three parallel lines, thin-thick-thin.
    Triple,
}

/// Pen alignment relative to the shape outline (`ST_PenAlignment`, the `a:ln` `algn` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PenAlignment {
    /// `ctr`: the stroke is centered on the outline.
    #[default]
    Center,
    /// `in`: the stroke is drawn inside the outline.
    Inset,
}

/// Preset dash pattern (`ST_PresetLineDashVal`, the `a:prstDash` `val` attribute).
///
/// Dash and gap lengths are relative to the line width; the `sys*` variants use the shorter
/// system patterns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineDash {
    /// `solid`: continuous line.
    #[default]
    Solid,
    /// `dot`: dots.
    Dot,
    /// `dash`: dashes.
    Dash,
    /// `lgDash`: long dashes.
    LgDash,
    /// `dashDot`: alternating dash and dot.
    DashDot,
    /// `lgDashDot`: alternating long dash and dot.
    LgDashDot,
    /// `lgDashDotDot`: repeating long dash, dot, dot.
    LgDashDotDot,
    /// `sysDash`: system dashes.
    SysDash,
    /// `sysDot`: system dots.
    SysDot,
    /// `sysDashDot`: system dash-dot.
    SysDashDot,
    /// `sysDashDotDot`: system dash-dot-dot.
    SysDashDotDot,
}

/// Line join style, written as an empty child element of `a:ln`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineJoin {
    /// `a:round`: corners are rounded.
    Round,
    /// `a:bevel`: corners are cut off flat.
    Bevel,
    /// `a:miter`: corners come to a sharp point.
    #[default]
    Miter,
}

/// Arrowhead decoration at one end of a line (`a:headEnd` or `a:tailEnd`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LineEnd {
    /// Arrowhead shape, the `type` attribute.
    pub end_type: LineEndType,
    /// Arrowhead width relative to the line width (`w`); `None` omits the attribute (OOXML default `med`).
    pub w: Option<LineEndSize>,
    /// Arrowhead length relative to the line width (`len`); `None` omits the attribute (OOXML default `med`).
    pub len: Option<LineEndSize>,
}

/// Arrowhead shape (`ST_LineEndType`, the `type` attribute of `a:headEnd`/`a:tailEnd`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEndType {
    /// `none`: no arrowhead.
    #[default]
    None,
    /// `triangle`: filled triangular arrowhead.
    Triangle,
    /// `stealth`: filled arrowhead with a notched, swept-back base.
    Stealth,
    /// `diamond`: filled diamond.
    Diamond,
    /// `oval`: filled oval.
    Oval,
    /// `arrow`: open (unfilled) line arrowhead.
    Arrow,
}

/// Arrowhead size relative to the line width (`ST_LineEndWidth` / `ST_LineEndLength`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEndSize {
    /// `med`: medium.
    #[default]
    Med,
    /// `sm`: small.
    Sm,
    /// `lg`: large.
    Lg,
}

/// Effect list (shadows, glows, etc.).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectList {
    /// Blur (`a:blur`).
    pub blur: Option<BlurEffect>,
    /// Fill overlay (`a:fillOverlay`); not emitted by the serializer.
    pub fill_overlay: Option<FillOverlay>,
    /// Glow (`a:glow`).
    pub glow: Option<GlowEffect>,
    /// Inner shadow (`a:innerShdw`).
    pub inner_shadow: Option<InnerShadow>,
    /// Outer shadow (`a:outerShdw`).
    pub outer_shadow: Option<OuterShadow>,
    /// Preset shadow (`a:prstShdw`); not emitted by the serializer.
    pub preset_shadow: Option<PresetShadow>,
    /// Reflection (`a:reflection`).
    pub reflection: Option<Reflection>,
    /// Soft edge (`a:softEdge`).
    pub soft_edge: Option<SoftEdge>,
}

/// Blur effect (`a:blur`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlurEffect {
    /// Blur radius in EMU (`rad`).
    pub rad: u64,
    /// Whether the blur may extend beyond the shape bounds (`grow`); written only when `true`.
    pub grow: bool,
}

/// Fill overlay effect (`a:fillOverlay`): a second fill blended over the shape's own fill.
///
/// Not emitted by the serializer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FillOverlay {
    /// How the overlay is composited with the underlying fill (`blend`).
    pub blend: BlendMode,
    /// The fill to lay over the shape; `None` means no overlay fill.
    pub fill: Option<Fill>,
}

/// Blend mode of a fill overlay (`ST_BlendMode`, the `a:fillOverlay` `blend` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendMode {
    /// `over`: the overlay is painted on top of the base (normal compositing).
    #[default]
    Over,
    /// `mult`: the overlay and base colors are multiplied.
    Mult,
    /// `screen`: the inverted colors are multiplied, lightening the result.
    Screen,
    /// `darken`: the darker of the two colors is kept.
    Darken,
    /// `lighten`: the lighter of the two colors is kept.
    Lighten,
}

/// Glow effect (`a:glow`): a blurred color halo outside the shape edges.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlowEffect {
    /// Glow radius in EMU (`rad`).
    pub rad: u64,
    /// Glow color, written as a child color element; `None` writes `a:glow` as an empty element.
    pub color: Option<ColorSpec>,
}

/// Inner shadow (`a:innerShdw`): a shadow cast inside the shape edges.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InnerShadow {
    /// Blur radius in EMU (`blurRad`).
    pub blur_rad: u64,
    /// Shadow offset distance in EMU (`dist`).
    pub dist: u64,
    /// Shadow offset direction in 60,000ths of a degree, clockwise from the positive x-axis (`dir`).
    pub dir: i32,
    /// Shadow color, written as a child color element; `None` writes `a:innerShdw` as an empty element.
    pub color: Option<ColorSpec>,
}

/// Outer shadow (`a:outerShdw`): a shadow cast outside the shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OuterShadow {
    /// Blur radius in EMU (`blurRad`).
    pub blur_rad: u64,
    /// Shadow offset distance in EMU (`dist`).
    pub dist: u64,
    /// Shadow offset direction in 60,000ths of a degree, clockwise from the positive x-axis (`dir`).
    pub dir: i32,
    /// Horizontal scale of the shadow in thousandths of a percent (`sx`; 100000 = 100%); `None` omits it.
    pub sx: Option<i32>,
    /// Vertical scale of the shadow in thousandths of a percent (`sy`; 100000 = 100%); `None` omits it.
    pub sy: Option<i32>,
    /// Horizontal skew angle in 60,000ths of a degree (`kx`); `None` omits it.
    pub kx: Option<i32>,
    /// Vertical skew angle in 60,000ths of a degree (`ky`); `None` omits it.
    pub ky: Option<i32>,
    /// Point of the shape the shadow stays anchored to when scaled or skewed (`algn`); `None` omits it.
    pub algn: Option<RectAlign>,
    /// Whether the shadow rotates with the shape (`rotWithShape`); written only when `true`.
    pub rotate_with_shape: bool,
    /// Shadow color, written as a child color element; `None` writes `a:outerShdw` as an empty element.
    pub color: Option<ColorSpec>,
}

/// Preset shadow (`a:prstShdw`): one of the built-in shadow presets.
///
/// Not emitted by the serializer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PresetShadow {
    /// Preset name (`ST_PresetShadowVal`, `shdw1` through `shdw20`), the `prst` attribute.
    pub prst: String,
    /// Shadow offset distance in EMU (`dist`).
    pub dist: u64,
    /// Shadow offset direction in 60,000ths of a degree, clockwise from the positive x-axis (`dir`).
    pub dir: i32,
    /// Shadow color, written as a child color element.
    pub color: Option<ColorSpec>,
}

/// Reflection effect (`a:reflection`): a faded mirror image of the shape.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reflection {
    /// Blur radius in EMU (`blurRad`).
    pub blur_rad: u64,
    /// Opacity at the start of the reflection in thousandths of a percent (100000 = opaque); written as `stA`.
    pub start_pos: u32,
    /// Opacity at the end of the reflection in thousandths of a percent (100000 = opaque); written as `endA`.
    pub end_pos: u32,
    /// Offset distance of the reflection in EMU (`dist`).
    pub dist: u64,
    /// Offset direction in 60,000ths of a degree, clockwise from the positive x-axis (`dir`).
    pub dir: i32,
    /// Direction of the opacity fade in 60,000ths of a degree (`fadeDir`).
    pub fade_dir: i32,
    /// Horizontal scale in thousandths of a percent (`sx`; 100000 = 100%).
    pub sx: i32,
    /// Vertical scale in thousandths of a percent (`sy`; 100000 = 100%, negative mirrors).
    pub sy: i32,
    /// Horizontal skew angle in 60,000ths of a degree (`kx`).
    pub kx: i32,
    /// Vertical skew angle in 60,000ths of a degree (`ky`).
    pub ky: i32,
    /// Point of the shape the reflection stays anchored to (`algn`); `None` omits the attribute.
    pub algn: Option<RectAlign>,
    /// Whether the reflection rotates with the shape (`rotWithShape`); written only when `true`.
    pub rotate_with_shape: bool,
}

/// Soft edge effect (`a:softEdge`): feathers the shape edges.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SoftEdge {
    /// Feather radius in EMU (`rad`).
    pub rad: u64,
}

/// Text properties.
/// Corresponds to `<a:txPr>` in OOXML.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextProperties {
    /// Text body settings (`a:bodyPr`); `None` still emits an empty `a:bodyPr`.
    pub body_properties: Option<BodyProperties>,
    /// Per-level default paragraph styles (`a:lstStyle`); `None` still emits an empty `a:lstStyle`.
    pub list_style: Option<ListStyle>,
    /// Paragraphs (`a:p`); when empty, one empty paragraph carrying only `a:endParaRPr` is emitted.
    pub paragraphs: Vec<TextParagraph>,
}

/// Text body properties (`a:bodyPr`): rotation, flow direction, wrapping, insets, and anchoring.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BodyProperties {
    /// Rotation in 1/60000ths of a degree
    pub rot: Option<i32>,
    /// Vertical text type
    pub vert: Option<TextVerticalType>,
    /// Text wrapping
    pub wrap: Option<TextWrap>,
    /// Left inset in EMUs
    pub l_ins: Option<u32>,
    /// Top inset
    pub t_ins: Option<u32>,
    /// Right inset
    pub r_ins: Option<u32>,
    /// Bottom inset
    pub b_ins: Option<u32>,
    /// Anchor (vertical alignment)
    pub anchor: Option<TextAnchor>,
    /// Anchor centered
    pub anchor_ctr: bool,
}

/// Text flow direction (`ST_TextVerticalType`, the `a:bodyPr` `vert` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextVerticalType {
    /// `horz`: horizontal text.
    #[default]
    Horz,
    /// `vert`: text rotated 90 degrees clockwise, reading top to bottom.
    Vert,
    /// `vert270`: text rotated 270 degrees clockwise, reading bottom to top.
    Vert270,
    /// `wordArtVert`: upright characters stacked vertically.
    WordArtVert,
    /// `eaVert`: East Asian vertical text; Latin characters are rotated.
    EaVert,
    /// `mongolianVert`: Mongolian vertical text, columns flowing left to right.
    MongolianVert,
    /// `wordArtVertRtl`: stacked vertical text, columns flowing right to left.
    WordArtVertRtl,
}

/// Text wrapping mode (`ST_TextWrappingType`, the `a:bodyPr` `wrap` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextWrap {
    /// `square`: text wraps within the bounding box.
    #[default]
    Square,
    /// `none`: text does not wrap and may overflow the box.
    None,
}

/// Vertical text anchoring (`ST_TextAnchoringType`, the `a:bodyPr` `anchor` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAnchor {
    /// `t`: anchored to the top of the box.
    T,
    /// `ctr`: vertically centered.
    #[default]
    Ctr,
    /// `b`: anchored to the bottom of the box.
    B,
}

/// List style (`a:lstStyle`): default paragraph properties per indent level.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListStyle {
    /// Level definitions, each written as an `a:lvl1pPr` through `a:lvl9pPr` element.
    ///
    /// When empty, `a:lstStyle` is written as an empty element.
    pub levels: Vec<ListLevel>,
}

/// Default paragraph properties for one indent level (`a:lvl1pPr` through `a:lvl9pPr`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListLevel {
    /// Zero-based indent level; `0` is written as `a:lvl1pPr`, `8` as `a:lvl9pPr`.
    pub level: u8,
    /// Default run properties for the level (`a:defRPr`); `None` writes the level element empty.
    pub default_run_properties: Option<RunProperties>,
}

/// One paragraph of text (`a:p`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextParagraph {
    /// Paragraph-level properties (`a:pPr`); `None` omits the element.
    pub properties: Option<ParagraphProperties>,
    /// Text runs in order (`a:r`).
    pub runs: Vec<TextRun>,
    /// Run properties of the paragraph mark (`a:endParaRPr`); `None` omits the element.
    pub end_para_rpr: Option<RunProperties>,
}

/// Paragraph properties (`a:pPr`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParagraphProperties {
    /// Horizontal alignment (`algn`); `None` omits the attribute.
    pub algn: Option<TextAlign>,
    /// Default run properties for the paragraph (`a:defRPr`); `None` writes `a:pPr` as an empty element.
    ///
    /// Chart text formatting such as data-label color and size is carried here, since a
    /// `c:txPr` usually has no runs.
    pub def_rpr: Option<RunProperties>,
}

/// Horizontal paragraph alignment (`ST_TextAlignType`, the `a:pPr` `algn` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    /// `l`: left-aligned.
    L,
    /// `ctr`: centered.
    #[default]
    Ctr,
    /// `r`: right-aligned.
    R,
    /// `just`: justified; the last line is left-aligned.
    Just,
    /// `dist`: distributed; every line, including the last, is stretched to the full width.
    Dist,
}

/// One run of uniformly formatted text (`a:r`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextRun {
    /// Run formatting (`a:rPr`); `None` omits the element.
    pub properties: Option<RunProperties>,
    /// The run's text (`a:t`).
    pub text: String,
}

/// Character run properties, written as `a:rPr`, `a:defRPr`, or `a:endParaRPr` depending on context.
///
/// `None` in any field omits the attribute or child element so the value is inherited.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RunProperties {
    /// Font size in 100ths of a point
    pub sz: Option<u32>,
    /// Bold
    pub b: Option<bool>,
    /// Italic
    pub i: Option<bool>,
    /// Underline
    pub u: Option<TextUnderline>,
    /// Strikethrough
    pub strike: Option<TextStrike>,
    /// Kerning
    pub kern: Option<u32>,
    /// Baseline offset (superscript/subscript)
    pub baseline: Option<i32>,
    /// Fill
    pub solid_fill: Option<SolidFillDef>,
    /// Latin font
    pub latin: Option<FontReference>,
    /// East Asian font
    pub ea: Option<FontReference>,
    /// Complex script font
    pub cs: Option<FontReference>,
}

/// Underline style (`ST_TextUnderlineType`, the `a:rPr` `u` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextUnderline {
    /// `none`: no underline.
    #[default]
    None,
    /// `sng`: single line.
    Sng,
    /// `dbl`: double line.
    Dbl,
    /// `heavy`: single thick line.
    Heavy,
    /// `dotted`: dotted line.
    Dotted,
    /// `dottedHeavy`: thick dotted line.
    DottedHeavy,
    /// `dash`: dashed line.
    Dash,
    /// `dashHeavy`: thick dashed line.
    DashHeavy,
    /// `dashLong`: long-dashed line.
    DashLong,
    /// `dashLongHeavy`: thick long-dashed line.
    DashLongHeavy,
    /// `dotDash`: dot-dash line.
    DotDash,
    /// `dotDashHeavy`: thick dot-dash line.
    DotDashHeavy,
    /// `dotDotDash`: dot-dot-dash line.
    DotDotDash,
    /// `dotDotDashHeavy`: thick dot-dot-dash line.
    DotDotDashHeavy,
    /// `wavy`: wavy line.
    Wavy,
    /// `wavyHeavy`: thick wavy line.
    WavyHeavy,
    /// `wavyDbl`: double wavy line.
    WavyDbl,
    /// `words`: single line under words only, not under the spaces between them.
    Words,
}

/// Strikethrough style (`ST_TextStrikeType`, the `a:rPr` `strike` attribute).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextStrike {
    /// `noStrike`: no strikethrough.
    #[default]
    NoStrike,
    /// `sngStrike`: single strikethrough line.
    SngStrike,
    /// `dblStrike`: double strikethrough line.
    DblStrike,
}

/// Font reference for one script class (`a:latin`, `a:ea`, or `a:cs`).
///
/// `None` in any field omits the attribute.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FontReference {
    /// Font family name, the `typeface` attribute (e.g. `Calibri`, or `+mn-lt` for the theme minor Latin font).
    pub typeface: Option<String>,
    /// PANOSE font classification as 20 hex digits (10 bytes), the `panose` attribute.
    pub panose: Option<String>,
    /// Windows pitch-and-family byte, the `pitchFamily` attribute: low nibble pitch, high nibble family.
    pub pitch_family: Option<u8>,
    /// Windows character set code (`charset`, e.g. `0` = ANSI, `2` = Symbol), stored as a signed byte.
    pub charset: Option<i8>,
}
