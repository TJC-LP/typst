//! Type definitions for parsed PPTX/POTX templates
//!
//! These types are shared between the main CLI crate and the WASM plugin.

use std::collections::HashMap;

// =============================================================================
// Core Primitives (local definitions to avoid ir module dependency)
// =============================================================================

/// Point unit type (1 pt = 1/72 inch)
pub type Pt = f64;

/// Frame with position and size in points
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Left edge in points from the slide's left edge (`a:off x`, converted from EMU).
    pub x_pt: Pt,
    /// Top edge in points from the slide's top edge (`a:off y`, converted from EMU).
    pub y_pt: Pt,
    /// Width in points (`a:ext cx`, converted from EMU).
    pub w_pt: Pt,
    /// Height in points (`a:ext cy`, converted from EMU).
    pub h_pt: Pt,
}

/// RGB color
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Create RGB from hex string (e.g., "FF0000" or "#FF0000")
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        crate::util::parse_hex_color(hex)
    }

    /// Convert to hex string (e.g., "#FF0000")
    #[must_use]
    pub fn to_hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

// =============================================================================
// Parsed Template Structure
// =============================================================================

/// Parsed template from PPTX/POTX file
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedTemplate {
    /// Theme parsed from `ppt/theme/theme1.xml`.
    pub theme: ParsedTheme,
    /// Slide masters; the parser emits exactly one (`ppt/slideMasters/slideMaster1.xml`).
    ///
    /// Output resolution only ever consults the first entry.
    pub masters: Vec<ParsedMaster>,
    /// Every file under `ppt/media/` in the archive, in archive order.
    pub media: Vec<TemplateMedia>,
    /// Slide size as `(width_pt, height_pt)` from `p:sldSz` (`cx`/`cy` EMU converted to points).
    ///
    /// `None` when `ppt/presentation.xml` or its `p:sldSz` element is absent.
    pub slide_size: Option<(f64, f64)>, // (width_pt, height_pt)
    /// Raw tableStyles.xml content for passthrough (preserves template table styles)
    pub table_styles_xml: Option<String>,
    /// Default table style ID from tableStyles.xml (the `def` attribute GUID)
    pub default_table_style_id: Option<String>,
}

/// Raw template XML/media parts for passthrough-style exports.
///
/// This keeps source OOXML parts available when callers need fidelity-preserving
/// template passthrough behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTemplatePassthrough {
    /// Verbatim contents of `ppt/theme/theme1.xml`.
    pub theme_xml: String,
    /// Verbatim contents of `ppt/slideMasters/slideMaster1.xml`.
    pub master_xml: String,
    /// `ppt/slideMasters/_rels/slideMaster1.xml.rels`, without the relationships in `dropped`.
    pub master_rels: String,
    /// The first master's `ppt/slideLayouts/*.xml` parts as `(filename, xml)`.
    ///
    /// The filename is relative to `ppt/slideLayouts/` (e.g. `slideLayout1.xml`); archive order.
    pub layout_xmls: Vec<(String, String)>, // (filename, content)
    /// The `_rels` part of each of `layout_xmls` as `(filename, xml)`.
    ///
    /// The filename is relative to `ppt/slideLayouts/_rels/` (e.g. `slideLayout1.xml.rels`).
    pub layout_rels: Vec<(String, String)>, // (filename, rels content)
    /// Every file under `ppt/media/` as `(full archive path, bytes)`.
    pub media_files: Vec<(String, Vec<u8>)>, // (path, bytes)
    /// Every `ppt/tags/*.xml` part as `(full archive path, xml)`.
    pub tags_files: Vec<(String, String)>, // (path, content) - ppt/tags/*.xml
    /// Verbatim `ppt/tableStyles.xml`; `None` when the archive has none.
    pub table_styles_xml: Option<String>,
    /// The `def` attribute GUID of `a:tblStyleLst`; `None` when `tableStyles.xml` is absent or lacks it.
    pub default_table_style_id: Option<String>,
    /// Every other part the master's and its layouts' relationships reach
    /// (embedded objects, VML drawings, theme overrides, ...), with the rels
    /// parts of those, as `(full archive path, bytes)`, sorted by path.
    pub extra_parts: Vec<(String, Vec<u8>)>,
    /// The content type of each of `extra_parts` but the rels parts, as the
    /// template's `[Content_Types].xml` declares it
    /// (`application/octet-stream` when it doesn't).
    pub extra_content_types: Vec<(String, String)>,
    /// The relationships taken out of the master's, its layouts' and the
    /// extra parts' rels because the export doesn't carry their target,
    /// one line each.
    pub dropped: Vec<String>,
}

/// Theme extracted from theme1.xml
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTheme {
    /// Theme name from the `name` attribute of `a:theme`; empty when absent.
    pub name: String,
    /// The 12 scheme colors from `a:clrScheme`.
    pub color_scheme: ColorScheme,
    /// Major and minor Latin typefaces from `a:fontScheme`.
    pub font_scheme: FontScheme,
    /// Verbatim `theme1.xml` source kept for passthrough export; the parser always sets it.
    pub raw_xml: Option<String>, // For passthrough mode
}

/// 12 theme colors from `<a:clrScheme>`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColorScheme {
    /// `a:dk1`: dark 1, the default text color (also resolved for the alias `tx1`).
    pub dk1: Rgb,
    /// `a:lt1`: light 1, the default background color (also resolved for the alias `bg1`).
    pub lt1: Rgb,
    /// `a:dk2`: dark 2 (alias `tx2`).
    pub dk2: Rgb,
    /// `a:lt2`: light 2 (alias `bg2`).
    pub lt2: Rgb,
    /// `a:accent1`: first accent color.
    pub accent1: Rgb,
    /// `a:accent2`: second accent color.
    pub accent2: Rgb,
    /// `a:accent3`: third accent color.
    pub accent3: Rgb,
    /// `a:accent4`: fourth accent color.
    pub accent4: Rgb,
    /// `a:accent5`: fifth accent color.
    pub accent5: Rgb,
    /// `a:accent6`: sixth accent color.
    pub accent6: Rgb,
    /// `a:hlink`: hyperlink color.
    pub hlink: Rgb,
    /// `a:folHlink`: followed-hyperlink color.
    pub fol_hlink: Rgb,
}

/// Font scheme from `<a:fontScheme>`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontScheme {
    /// Heading typeface from `a:majorFont/a:latin typeface`; what `+mj-lt` resolves to.
    pub major_latin: String,
    /// Body typeface from `a:minorFont/a:latin typeface`; what `+mn-lt` resolves to.
    pub minor_latin: String,
}

// =============================================================================
// Master Slide Types
// =============================================================================

/// Master slide with layouts
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedMaster {
    /// Master name from `p:cSld name`; empty when absent.
    pub name: String,
    /// Master background from `p:bg`; `None` when the master declares none.
    pub background: Option<ParsedBackground>,
    /// Layouts in `p:sldLayoutIdLst` order; entries whose part is missing or fails to parse are skipped
    /// and listed in `skipped_layouts`.
    pub layouts: Vec<ParsedLayout>,
    /// Why each layout the master lists isn't in `layouts`, one line each.
    pub skipped_layouts: Vec<String>,
    /// Text styles from `<p:txStyles>` (titleStyle, bodyStyle, otherStyle)
    pub text_styles: Option<MasterTextStyles>,
    /// Fixed shapes on master (logos, decorative elements, lines)
    pub fixed_shapes: Vec<ParsedMasterShape>,
    /// Footer template from sldNum placeholder (e.g., "Page ‹#› | Terms")
    /// The ‹#› will be replaced with actual page number at render time
    pub footer: Option<FooterTemplate>,
    /// Media relationships: rId -> target path (e.g., "rId15" -> "../media/image1.png")
    pub media_rels: HashMap<String, String>,
    /// Master slide placeholders (for layout frame inheritance)
    pub placeholders: Vec<ParsedPlaceholder>,
}

/// Footer template extracted from sldNum placeholder
#[derive(Clone, Debug, PartialEq)]
pub struct FooterTemplate {
    /// Text template with ‹#› as page number placeholder
    pub text_template: String,
    /// Position and size in points
    pub frame: Frame,
    /// Text styling (size, color, font)
    pub style: Option<PlaceholderListStyle>,
}

/// Text styles from master slide's `<p:txStyles>`
///
/// These define default styling for title, body, and other placeholders
/// when not overridden by layout-level lstStyle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MasterTextStyles {
    /// Default styling for title placeholders
    pub title_style: Option<PlaceholderListStyle>,
    /// Default styling for body/content placeholders
    pub body_style: Option<PlaceholderListStyle>,
    /// Default styling for other placeholders
    pub other_style: Option<PlaceholderListStyle>,
}

// =============================================================================
// Background Types
// =============================================================================

/// Background fill type
#[derive(Clone, Debug, PartialEq)]
pub enum ParsedBackground {
    /// Direct solid color fill
    Solid(Rgb),
    /// Reference to theme background fill style (via `<p:bgRef>`)
    SchemeRef {
        /// Index into bgFillStyleLst (1001 = first, 1002 = second, etc.)
        idx: u32,
        /// Scheme color to use as placeholder color (e.g., "bg1", "dk1")
        scheme_color: String,
    },
    /// Linear gradient fill
    Gradient {
        /// Gradient angle in degrees (0 = right, 90 = down)
        angle_deg: f64,
        /// Gradient stops: (position 0.0-1.0, color)
        stops: Vec<(f64, GradientColor)>,
    },
    /// Image background
    Image {
        /// Relationship ID for the embedded image
        rel_id: String,
    },
}

/// Color in a gradient stop
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GradientColor {
    /// Scheme color reference with optional modifiers
    Scheme {
        /// Scheme color token from `a:schemeClr val` (e.g. `accent1`, `bg1`).
        name: String,
        /// Color modifiers in parsed OOXML source order.
        modifiers: ColorModifiers,
    },
    /// Direct RGB color
    Rgb(Rgb),
}

// =============================================================================
// Layout Types
// =============================================================================

/// Layout with placeholders
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedLayout {
    /// Layout name from `p:cSld name` (e.g. `Title and Content`); empty when absent.
    pub name: String,
    /// `ST_SlideLayoutType` token from `p:sldLayout type` (e.g. `title`, `obj`, `blank`); empty when absent.
    pub layout_type: String, // "titleAndTx", "blank", etc.
    /// Placeholder shapes (`p:sp` with a `p:ph` child) in the layout's `p:spTree`, in document order.
    pub placeholders: Vec<ParsedPlaceholder>,
    /// Fixed shapes specific to this layout (background rectangles, lines, images)
    pub fixed_shapes: Vec<ParsedMasterShape>,
    /// Layout-specific background override (if different from master)
    pub background: Option<ParsedBackground>,
    /// Media relationships: rId -> target path (e.g., "rId2" -> "../media/image1.png")
    pub media_rels: HashMap<String, String>,
    /// Whether to show footer on this layout (from `<p:hf>` element)
    pub show_footer: bool,
    /// The layout's part, relative to `ppt/slideLayouts/` (e.g.
    /// `slideLayout2.xml`); empty when the layout wasn't read from a
    /// package. The part's number needn't match the layout's position.
    pub part: String,
}

/// Placeholder definition
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedPlaceholder {
    /// OOXML placeholder type attribute. None = no type attribute (content/object placeholder)
    pub ph_type: Option<String>, // "title", "body", "ftr", etc. or None
    /// `idx` attribute of `p:ph`; 0 when absent.
    ///
    /// Layout and master placeholders with the same `idx` correspond (frame inheritance,
    /// `content_{idx}` naming).
    pub idx: u32,
    /// Position and size in points from `a:xfrm`; all zeros when omitted (inherit from master by `idx`).
    pub frame: Frame, // Position in points
    /// Text styling from `<a:lstStyle>` (None if not present)
    pub list_style: Option<PlaceholderListStyle>,
    /// Text color from shape's defRPr (may be scheme or direct)
    pub color: Option<PlaceholderColor>,
    /// Left text-body inset in points from `a:bodyPr lIns`; 7.2 pt (91,440 EMU) when absent.
    ///
    /// The four insets are the internal padding between the placeholder frame and its text.
    pub inset_left_pt: f64,
    /// Top text-body inset in points from `a:bodyPr tIns`; 3.6 pt (45,720 EMU) when absent.
    pub inset_top_pt: f64,
    /// Right text-body inset in points from `a:bodyPr rIns`; 7.2 pt (91,440 EMU) when absent.
    pub inset_right_pt: f64,
    /// Bottom text-body inset in points from `a:bodyPr bIns`; 3.6 pt (45,720 EMU) when absent.
    pub inset_bottom_pt: f64,
    /// Vertical anchor from `<a:bodyPr anchor="...">`: "t" (top), "ctr" (center), "b" (bottom)
    pub vertical_anchor: Option<String>,
}

// =============================================================================
// Placeholder Styling Types (from `<a:lstStyle>`)
// =============================================================================

/// Complete list style with up to 9 outline levels from `<a:lstStyle>`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceholderListStyle {
    /// Level 1-9 paragraph styles (index 0 = level 1)
    pub levels: Vec<PlaceholderParaStyle>,
}

/// Paragraph properties from `<a:lvlNpPr>` (e.g., `<a:lvl1pPr>`)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaceholderParaStyle {
    /// Text alignment: "l" (left), "ctr" (center), "r" (right), "just" (justify)
    pub align: Option<String>,
    /// Default run properties for this level
    pub def_run: PlaceholderRunStyle,
    /// Bullet character from `<a:buChar char="..."/>`
    pub bullet_char: Option<char>,
    /// Bullet font from `<a:buFont typeface="..."/>`
    pub bullet_font: Option<String>,
    /// Auto-numbering type from `<a:buAutoNum type="..."/>`
    pub bullet_auto_num: Option<String>,
    /// Explicit no bullet from `<a:buNone/>`
    pub bullet_none: bool,
    /// Space before paragraph in points (from `<a:spcBef><a:spcPts val="..."/>`)
    pub space_before_pt: Option<f64>,
    /// Space after paragraph in points (from `<a:spcAft><a:spcPts val="..."/>`)
    pub space_after_pt: Option<f64>,
    /// Left margin in EMU (from `marL` attribute on `<a:lvlNpPr>`)
    pub mar_l_emu: Option<i64>,
    /// Hanging indent in EMU (from `indent` attribute on `<a:lvlNpPr>`)
    pub indent_emu: Option<i64>,
}

/// Text run properties from `<a:defRPr>` within lstStyle
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceholderRunStyle {
    /// Font size in hundredths of a point (e.g., 3600 = 36pt)
    pub size_hundredths: Option<i32>,
    /// Bold flag
    pub bold: Option<bool>,
    /// Italic flag
    pub italic: Option<bool>,
    /// Direct font typeface name (if not a scheme reference)
    pub font: Option<String>,
    /// Font scheme reference (+mj-lt = major, +mn-lt = minor)
    pub font_scheme: Option<FontSchemeRef>,
    /// Color (scheme reference or direct RGB)
    pub color: Option<PlaceholderColor>,
    /// Letter spacing in hundredths of a point (e.g., 100 = 1pt)
    pub spc: Option<i32>,
    /// Kerning threshold in hundredths of a point (e.g., 800 = 8pt)
    pub kern: Option<i32>,
    /// Capitalization: "all", "small", "none"
    pub cap: Option<String>,
}

/// Font scheme reference type
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontSchemeRef {
    /// Major font (+mj-lt, +mj-ea, +mj-cs)
    Major,
    /// Minor font (+mn-lt, +mn-ea, +mn-cs)
    Minor,
}

/// OOXML color transform applied to a scheme color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTransform {
    /// Tint: lighten toward white. `val` is the retained fraction of the
    /// base color (0-100000): 100000 = unchanged, 0 = white, e.g.
    /// 25000 = 75% of the way toward white. The shared resolver mixes the
    /// unretained remainder in as white per channel in *linearized* sRGB.
    /// Direction and interpolation curve validated
    /// against `LibreOffice` rendering.
    Tint(u32),
    /// Shade: darken toward black. `val` is the retained fraction of the
    /// base color (0-100000): 100000 = unchanged, 0 = black. Like tint,
    /// applied per channel in linearized sRGB.
    Shade(u32),
    /// Luminance modulation (0-100000, e.g., 85000 = 85% brightness).
    /// Applied to HSL lightness (fixture-validated at d=0.0).
    LumMod(u32),
    /// Luminance offset (-100000-100000). Applied as an absolute HSL
    /// lightness delta (fixture-validated at d=0.0).
    LumOff(i32),
}

// =============================================================================
// Shared color-transform value semantics
// =============================================================================
//
// The numeric meaning of each OOXML transform value is defined once, here,
// next to `ColorTransform`. Every consumer derives its math from these
// helpers so the interpretations cannot drift apart:
// - `output::apply_color_modifiers` (shared resolver): renderer-accurate
//   resolution to concrete RGB — tint/shade fractions interpolate each
//   channel in *linearized* sRGB, lumMod/lumOff apply to HSL lightness
//   (both models validated against LibreOffice rendering).
// - the editable-gradient Typst codegen in the main crate: turns the same
//   fractions into `.lighten()`/`.darken()` percentages (gamma-space by
//   Typst API design; see `gradient_transform_parity` there for the
//   documented divergence).
// When adding support for a new modifier, start by adding its value helper
// here and use it from both paths.

/// Fraction of the base color retained by an OOXML `<a:tint val="..."/>`.
///
/// Tint lightens toward white: `val=100000` returns `1.0` (color unchanged)
/// and `val=0` returns `0.0` (fully white). The lighten amount is the
/// complement, `1.0 - fraction`. Retained-fraction semantics were
/// checked against `LibreOffice`'s rendering; the shared resolver applies the
/// fraction per channel in linearized sRGB.
#[must_use]
pub fn tint_retained_fraction(val: u32) -> f64 {
    f64::from(val) / 100_000.0
}

/// Fraction of the base color retained by an OOXML `<a:shade val="..."/>`.
///
/// Shade darkens toward black: `val=100000` returns `1.0` (color unchanged)
/// and `val=0` returns `0.0` (fully black). The darken amount is the
/// complement, `1.0 - fraction`. Applied per channel in linearized sRGB by
/// the shared resolver.
#[must_use]
pub fn shade_retained_fraction(val: u32) -> f64 {
    f64::from(val) / 100_000.0
}

/// Luminance multiplier encoded by an OOXML `<a:lumMod val="..."/>`.
///
/// `val=100000` returns `1.0` (luminance unchanged); `val=50000` returns
/// `0.5` (half luminance). Multiplicative on lightness, so the darken
/// amount is the complement, `1.0 - fraction`.
#[must_use]
pub fn lum_mod_fraction(val: u32) -> f64 {
    f64::from(val) / 100_000.0
}

/// Absolute lightness delta encoded by an OOXML `<a:lumOff val="..."/>`.
///
/// Returns a value in `-1.0..=1.0` that is *added* to HSL lightness:
/// `val=0` returns `0.0` (unchanged), `val=100000` returns `1.0` (drives any
/// color to white), `val=-100000` returns `-1.0` (drives any color to
/// black). Unlike tint/shade this is an absolute offset, not a retained
/// fraction; relative-interpolation representations (such as Typst's
/// `lighten`/`darken`) can only match it at the endpoints.
#[must_use]
pub fn lum_off_delta(val: i32) -> f64 {
    f64::from(val) / 100_000.0
}

/// OOXML color modifiers for scheme colors (tint, lumMod, etc.)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColorModifiers {
    /// Tint: lighten toward white. `val` is the retained fraction of the
    /// base color (0-100000): 100000 = unchanged, 0 = white.
    pub tint: Option<u32>,
    /// Shade: darken toward black. `val` is the retained fraction of the
    /// base color (0-100000): 100000 = unchanged, 0 = black.
    pub shade: Option<u32>,
    /// Luminance modulation (0-100000, e.g., 85000 = 85% brightness)
    pub lum_mod: Option<u32>,
    /// Luminance offset (-100000-100000)
    pub lum_off: Option<i32>,
    /// Supported transforms in source order. Manually-created instances may
    /// leave this empty, in which case consumers use the legacy field order.
    pub transforms: Vec<ColorTransform>,
}

impl ColorModifiers {
    /// Transforms to apply, in OOXML source order.
    ///
    /// Returns `transforms` when it is non-empty; otherwise synthesizes the legacy fixed
    /// order tint, shade, `lumMod`, `lumOff` from whichever of those fields are set.
    #[must_use]
    pub fn ordered_transforms(&self) -> Vec<ColorTransform> {
        if !self.transforms.is_empty() {
            return self.transforms.clone();
        }

        let mut transforms = Vec::new();
        if let Some(tint) = self.tint {
            transforms.push(ColorTransform::Tint(tint));
        }
        if let Some(shade) = self.shade {
            transforms.push(ColorTransform::Shade(shade));
        }
        if let Some(lum_mod) = self.lum_mod {
            transforms.push(ColorTransform::LumMod(lum_mod));
        }
        if let Some(lum_off) = self.lum_off {
            transforms.push(ColorTransform::LumOff(lum_off));
        }
        transforms
    }
}

/// A text color: a theme scheme reference or a literal RGB value.
///
/// Parsed from `a:schemeClr`/`a:srgbClr` under `a:defRPr`, a shape's `a:solidFill`, or a
/// table `a:tcTxStyle`. `Scheme` is resolved against the theme's `ColorScheme` at output time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceholderColor {
    /// Theme scheme color reference with optional modifiers
    Scheme(String, ColorModifiers),
    /// Direct RGB color
    Rgb(Rgb),
}

// =============================================================================
// Media Types
// =============================================================================

/// Media file from template
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateMedia {
    /// Relationship id of the media part; left empty by the parser, which keys media by `path`.
    pub rel_id: String,
    /// MIME type inferred from the file extension.
    ///
    /// One of `image/png`, `image/jpeg`, `image/gif`, `image/svg+xml`, or
    /// `application/octet-stream` for anything else.
    pub content_type: String,
    /// Raw file bytes.
    pub data: Vec<u8>,
    /// Full archive path (e.g. `ppt/media/image1.png`), the target that `media_rels` entries resolve to.
    pub path: String,
}

// =============================================================================
// Master Fixed Shapes (non-placeholder elements on master slide)
// =============================================================================

/// A fixed shape on the master slide (logo, decorative element, line, etc.)
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedMasterShape {
    /// Shape ID from the XML
    pub id: u32,
    /// Shape name (e.g., "Picture 7", "Straight Connector 4")
    pub name: String,
    /// Shape type
    pub shape_type: MasterShapeType,
    /// Position and size in points
    pub frame: Frame,
}

/// Types of shapes that can appear on master slides
#[derive(Clone, Debug, PartialEq)]
pub enum MasterShapeType {
    /// Picture/image with embedded media reference
    Picture {
        /// Relationship ID for the embedded image (e.g., "rId15")
        rel_id: String,
    },
    /// Connector/line shape
    Line {
        /// Preset geometry (e.g., "line", "straightConnector1")
        preset: String,
        /// Line stroke style (width and color)
        stroke: Option<LineStroke>,
    },
    /// Generic shape (rectangle, etc.)
    Shape {
        /// Preset geometry (e.g., "rect", "ellipse")
        preset: String,
        /// Fill color if solid
        fill: Option<ShapeFill>,
    },
    /// `TextBox` with text content and styling
    TextBox {
        /// Text content
        text: String,
        /// Text styling
        style: TextBoxStyle,
    },
}

/// Text styling for master slide textboxes
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBoxStyle {
    /// Font size in points
    pub size_pt: Option<f64>,
    /// Font family name
    pub font: Option<String>,
    /// Text color as hex string (e.g., "#FF0000")
    pub color: Option<String>,
    /// Bold flag
    pub bold: bool,
    /// Italic flag
    pub italic: bool,
    /// Text alignment: "l" (left), "ctr" (center), "r" (right)
    pub align: Option<String>,
}

/// Line stroke attributes
#[derive(Clone, Debug, PartialEq)]
pub struct LineStroke {
    /// Width in points (from EMU: 1 pt = 12700 EMU)
    pub width_pt: f64,
    /// Stroke color
    pub color: ShapeFill,
}

/// Fill type for shapes
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeFill {
    /// Solid color fill
    Solid(Rgb),
    /// Scheme color reference with optional color modifiers
    Scheme(String, ColorModifiers),
    /// Linear gradient fill
    Gradient {
        /// Gradient angle in degrees (0 = right, 90 = down)
        angle_deg: f64,
        /// Gradient stops: (position 0.0-1.0, color)
        stops: Vec<(f64, GradientColor)>,
    },
    /// No fill
    None,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pin the shared value semantics of each OOXML color transform at its
    /// definition site. All probed values are exactly representable in f64
    /// (multiples of 1/4), so exact comparison is sound.
    #[test]
    #[allow(clippy::float_cmp)]
    fn color_transform_fraction_helpers_pin_endpoint_semantics() {
        // Tint: retained fraction of the base color (100000 = identity, 0 = white).
        assert_eq!(tint_retained_fraction(100_000), 1.0);
        assert_eq!(tint_retained_fraction(25_000), 0.25);
        assert_eq!(tint_retained_fraction(0), 0.0);

        // Shade: retained fraction of the base color (100000 = identity, 0 = black).
        assert_eq!(shade_retained_fraction(100_000), 1.0);
        assert_eq!(shade_retained_fraction(25_000), 0.25);
        assert_eq!(shade_retained_fraction(0), 0.0);

        // lumMod: luminance multiplier (100000 = identity).
        assert_eq!(lum_mod_fraction(100_000), 1.0);
        assert_eq!(lum_mod_fraction(50_000), 0.5);
        assert_eq!(lum_mod_fraction(0), 0.0);

        // lumOff: signed absolute lightness delta (0 = identity).
        assert_eq!(lum_off_delta(0), 0.0);
        assert_eq!(lum_off_delta(25_000), 0.25);
        assert_eq!(lum_off_delta(-25_000), -0.25);
        assert_eq!(lum_off_delta(100_000), 1.0);
        assert_eq!(lum_off_delta(-100_000), -1.0);
    }
}
