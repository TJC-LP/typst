//! Resolved output types with pre-computed values
//!
//! These types represent the final output format with:
//! - All scheme colors resolved to RGB hex strings
//! - All font schemes resolved to actual font names
//! - Placeholder styles merged with master styles (per OOXML spec)

use std::collections::HashMap;

use crate::util::emu_to_pt;
use crate::{
    ColorModifiers, ColorScheme, ColorTransform, FontSchemeRef, Frame, MasterTextStyles,
    ParsedLayout, ParsedPlaceholder, ParsedTemplate, ParsedTheme, PlaceholderColor,
    PlaceholderParaStyle, Rgb, lum_mod_fraction, lum_off_delta, shade_retained_fraction,
    tint_retained_fraction,
};

// =============================================================================
// Resolution Context
// =============================================================================

/// Context for resolving values during template processing
pub struct ResolutionContext<'a> {
    /// Theme whose color scheme resolves `Scheme` colors and whose font scheme resolves `+mj-lt`/`+mn-lt`.
    pub theme: &'a ParsedTheme,
    /// `p:txStyles` of the first master, the fallback layer under placeholder `lstStyle`; `None` if absent.
    pub master_styles: Option<&'a MasterTextStyles>,
    /// Media lookup: filename -> (base64 data, content-type)
    pub media_lookup: HashMap<String, (String, String)>,
    /// Master placeholders for frame inheritance (layout placeholders with empty frames inherit from master)
    pub master_placeholders: &'a [ParsedPlaceholder],
}

impl<'a> ResolutionContext<'a> {
    /// Build a context from a template's theme, first master, and media.
    ///
    /// Media are keyed by sanitized filename with base64-encoded bytes; masters after
    /// the first are ignored.
    #[must_use]
    pub fn new(template: &'a ParsedTemplate) -> Self {
        // Build media lookup: filename -> (base64 data, content-type)
        let media_lookup: HashMap<String, (String, String)> = template
            .media
            .iter()
            .filter_map(|m| {
                let filename = sanitize_media_filename(&m.path)?;
                let base64_data = base64_encode(&m.data);
                Some((filename, (base64_data, m.content_type.clone())))
            })
            .collect();

        let master = template.masters.first();
        let master_styles = master.and_then(|m| m.text_styles.as_ref());

        // Get master placeholders for frame inheritance
        // Layout placeholders with empty frames should inherit from master placeholders with same idx
        let master_placeholders: &[ParsedPlaceholder] =
            master.map_or(&[], |m| m.placeholders.as_slice());

        ResolutionContext {
            theme: &template.theme,
            master_styles,
            media_lookup,
            master_placeholders,
        }
    }

    /// Resolve a scheme color name to RGB
    #[must_use]
    pub fn resolve_scheme_color(&self, name: &str) -> Option<Rgb> {
        resolve_scheme_color(name, self.theme)
    }

    /// Resolve a font scheme reference to actual font name
    #[must_use]
    pub fn resolve_font_scheme(&self, scheme: &FontSchemeRef) -> String {
        match scheme {
            FontSchemeRef::Major => self.theme.font_scheme.major_latin.clone(),
            FontSchemeRef::Minor => self.theme.font_scheme.minor_latin.clone(),
        }
    }

    /// Resolve `PlaceholderColor` to RGB hex string
    #[must_use]
    pub fn resolve_placeholder_color(&self, color: &PlaceholderColor) -> String {
        match color {
            PlaceholderColor::Scheme(name, mods) => {
                self.resolve_scheme_color(name).map_or_else(
                    || format!("scheme:{name}"),
                    |rgb| apply_color_modifiers(rgb, mods).to_hex(),
                )
            }
            PlaceholderColor::Rgb(rgb) => rgb.to_hex(),
        }
    }

    /// Resolve placeholder frame with master inheritance.
    ///
    /// Per OOXML spec, layout placeholders with empty `<p:spPr/>` should inherit
    /// position/size from the corresponding master placeholder with the same `idx`.
    /// This returns the resolved frame (layout's own if non-empty, or master's if available).
    #[must_use]
    pub fn resolve_placeholder_frame(&self, ph: &ParsedPlaceholder) -> Frame {
        // Check if frame is empty (all zeros = default)
        let is_empty = ph.frame.x_pt == 0.0
            && ph.frame.y_pt == 0.0
            && ph.frame.w_pt == 0.0
            && ph.frame.h_pt == 0.0;

        if is_empty {
            // Try to inherit from master placeholder with same idx
            if let Some(master_ph) =
                self.master_placeholders.iter().find(|m| m.idx == ph.idx)
            {
                return master_ph.frame.clone();
            }
        }

        // Return the placeholder's own frame (whether empty or not)
        ph.frame.clone()
    }
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Sanitize a media path to extract just the filename, rejecting path traversal attempts.
#[must_use]
pub fn sanitize_media_filename(path: &str) -> Option<String> {
    // Extract just the filename (last component after / or \)
    let filename = path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();

    // Reject empty filenames
    if filename.is_empty() {
        return None;
    }

    // Reject filenames that are path traversal attempts
    if filename == ".." || filename == "." {
        return None;
    }

    // Reject filenames containing path separators
    if filename.contains('/') || filename.contains('\\') {
        return None;
    }

    Some(filename)
}

/// Simple base64 encoding (no external dependency needed)
#[must_use]
pub fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(data.len().div_ceil(3) * 4);

    for chunk in data.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;

        result.push(ALPHABET[b0 >> 2] as char);
        result.push(ALPHABET[((b0 & 0x03) << 4) | (b1 >> 4)] as char);

        if chunk.len() > 1 {
            result.push(ALPHABET[((b1 & 0x0f) << 2) | (b2 >> 6)] as char);
        } else {
            result.push('=');
        }

        if chunk.len() > 2 {
            result.push(ALPHABET[b2 & 0x3f] as char);
        } else {
            result.push('=');
        }
    }

    result
}

/// Resolve a scheme color name to RGB using the theme
#[must_use]
pub fn resolve_scheme_color(name: &str, theme: &ParsedTheme) -> Option<Rgb> {
    resolve_scheme_color_in(name, &theme.color_scheme)
}

/// Resolve a scheme color name to RGB against a bare [`ColorScheme`].
///
/// This match table is the single source of truth for scheme-name -> RGB
/// resolution: both [`resolve_scheme_color`] (CBOR/template-data path) and
/// typst-pptx's template `resolve_color` (template-build path) delegate to
/// it, so name and alias handling cannot diverge between the two paths.
#[must_use]
pub fn resolve_scheme_color_in(name: &str, cs: &ColorScheme) -> Option<Rgb> {
    match name {
        "dk1" | "tx1" => Some(cs.dk1),
        "lt1" | "bg1" => Some(cs.lt1),
        "dk2" | "tx2" => Some(cs.dk2),
        "lt2" | "bg2" => Some(cs.lt2),
        // phClr is what `background.rs` emits for `<p:bgRef/>` without an
        // explicit `<a:schemeClr val="..."/>` child. The pre-generated
        // codegen path (`scheme_color_to_theme_var`) treats it as accent1;
        // mirror that here so the CBOR template-data path stays consistent
        // with the direct render path.
        "accent1" | "phClr" => Some(cs.accent1),
        "accent2" => Some(cs.accent2),
        "accent3" => Some(cs.accent3),
        "accent4" => Some(cs.accent4),
        "accent5" => Some(cs.accent5),
        "accent6" => Some(cs.accent6),
        "hlink" => Some(cs.hlink),
        // `scheme_color_to_theme_var` also accepts the kebab-case `fol-hlink`
        // alias that the direct PDF path produces; accept it here too.
        "folHlink" | "fol-hlink" => Some(cs.fol_hlink),
        _ => None,
    }
}

/// Apply supported OOXML color modifiers to an RGB color.
///
/// Supported transforms are applied in source order when the parser captured
/// it. Manually-created modifier structs with no source-order data keep the
/// legacy field order for compatibility.
///
/// Two color models are used, both empirically validated against
/// `LibreOffice` rendering:
/// - `tint`/`shade` interpolate each channel in *linearized* sRGB
///   (tint: `lin' = lin*retained + (1 - retained)`, shade:
///   `lin' = lin*retained`), matching every observed swatch within RGB
///   distance 7.1 where the previous HSL-lightness model deviated
///   by up to d~36 at intermediate values;
/// - `lumMod`/`lumOff` scale/offset HSL lightness, matching every observed
///   swatch exactly (d = 0.0), including `PowerPoint`'s own palette chains
///   ("Lighter 40%/60%", "Darker 25%").
///
/// Consecutive luminance transforms accumulate on one *unclamped* HSL
/// lightness and convert back to sRGB only at a model boundary (a following
/// tint/shade) or at the end, so lum-only chains behave exactly as the
/// previous all-HSL resolver did (no mid-chain clipping).
#[must_use]
pub fn apply_color_modifiers(rgb: Rgb, mods: &ColorModifiers) -> Rgb {
    let mut channels =
        [f64::from(rgb.0) / 255.0, f64::from(rgb.1) / 255.0, f64::from(rgb.2) / 255.0];
    // Pending run of luminance transforms as (hue, saturation, lightness);
    // lightness is deliberately NOT clamped until the run is flushed.
    let mut lum_run: Option<(f64, f64, f64)> = None;

    for transform in mods.ordered_transforms() {
        match transform {
            ColorTransform::Tint(tint) => {
                // OOXML tint `val` is the retained fraction of the base
                // color: val=100000 leaves the color unchanged, val=0 yields
                // white. The unretained remainder is
                // mixed in as white in linear light.
                flush_lum_run(&mut channels, &mut lum_run);
                let retained = tint_retained_fraction(tint);
                apply_linear_retained_fraction(&mut channels, retained, 1.0 - retained);
            }
            ColorTransform::Shade(shade) => {
                // Shade retains a fraction of the base color toward black:
                // nothing is mixed in.
                flush_lum_run(&mut channels, &mut lum_run);
                let retained = shade_retained_fraction(shade);
                apply_linear_retained_fraction(&mut channels, retained, 0.0);
            }
            ColorTransform::LumMod(lum_mod) => {
                let run = lum_run.get_or_insert_with(|| rgb_to_hsl(channels));
                run.2 *= lum_mod_fraction(lum_mod);
            }
            ColorTransform::LumOff(lum_off) => {
                let run = lum_run.get_or_insert_with(|| rgb_to_hsl(channels));
                run.2 += lum_off_delta(lum_off);
            }
        }
    }
    flush_lum_run(&mut channels, &mut lum_run);

    Rgb(
        rounded_channel(channels[0] * 255.0),
        rounded_channel(channels[1] * 255.0),
        rounded_channel(channels[2] * 255.0),
    )
}

/// Convert a pending luminance run back to sRGB channels, clamping the
/// accumulated lightness only now (at the model boundary), so consecutive
/// luminance transforms whose intermediate lightness leaves `0..=1` are not
/// clipped mid-run.
fn flush_lum_run(channels: &mut [f64; 3], lum_run: &mut Option<(f64, f64, f64)>) {
    if let Some((hue, saturation, lightness)) = lum_run.take() {
        *channels = hsl_to_channels(hue, saturation, lightness.clamp(0.0, 1.0));
    }
}

/// Apply a retained-fraction interpolation to every channel in linear sRGB:
/// `lin' = lin * retained + mixed_white`, where `mixed_white` is
/// `1.0 - retained` for tint (mix toward white) and `0.0` for shade (scale
/// toward black). The linear value is clamped before the inverse transfer
/// function so out-of-range transform values (`val > 100000`) cannot reach
/// `pow` with a negative base (NaN).
fn apply_linear_retained_fraction(
    channels: &mut [f64; 3],
    retained: f64,
    mixed_white: f64,
) {
    for channel in channels {
        let mixed = srgb_channel_to_linear(*channel).mul_add(retained, mixed_white);
        *channel = linear_channel_to_srgb(mixed.clamp(0.0, 1.0));
    }
}

/// sRGB electro-optical transfer function for one gamma-encoded channel in
/// `0..=1` (IEC 61966-2-1 decoding to linear light).
fn srgb_channel_to_linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        libm::pow((channel + 0.055) / 1.055, 2.4)
    }
}

/// Inverse sRGB transfer function for one linear-light channel in `0..=1`
/// (encoding back to gamma). Callers must clamp the input into `0.0..=1.0`
/// first: `pow` on a negative base returns NaN.
fn linear_channel_to_srgb(linear: f64) -> f64 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055_f64.mul_add(libm::pow(linear, 1.0 / 2.4), -0.055)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
const fn rounded_channel(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// Convert gamma-encoded sRGB channels (each `0..=1`) to HSL
/// `(hue_degrees, saturation, lightness)`.
fn rgb_to_hsl(channels: [f64; 3]) -> (f64, f64, f64) {
    let [red, green, blue] = channels;

    let max_channel = red.max(green).max(blue);
    let min_channel = red.min(green).min(blue);
    let lightness = f64::midpoint(max_channel, min_channel);

    if (max_channel - min_channel).abs() < f64::EPSILON {
        return (0.0, 0.0, lightness);
    }

    let chroma = max_channel - min_channel;
    let saturation = if lightness > 0.5 {
        chroma / (2.0 - max_channel - min_channel)
    } else {
        chroma / (max_channel + min_channel)
    };

    let hue_sector = if (max_channel - red).abs() < f64::EPSILON {
        (green - blue) / chroma + if green < blue { 6.0 } else { 0.0 }
    } else if (max_channel - green).abs() < f64::EPSILON {
        (blue - red) / chroma + 2.0
    } else {
        (red - green) / chroma + 4.0
    };

    (hue_sector * 60.0, saturation, lightness)
}

fn hue_to_rgb_component(lower: f64, upper: f64, mut offset: f64) -> f64 {
    if offset < 0.0 {
        offset += 1.0;
    }
    if offset > 1.0 {
        offset -= 1.0;
    }
    if offset < 1.0 / 6.0 {
        return ((upper - lower) * 6.0).mul_add(offset, lower);
    }
    if offset < 0.5 {
        return upper;
    }
    if offset < 2.0 / 3.0 {
        return ((upper - lower) * (2.0 / 3.0 - offset)).mul_add(6.0, lower);
    }

    lower
}

/// Convert HSL back to gamma-encoded sRGB channels (each `0..=1`).
fn hsl_to_channels(hue_degrees: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    if saturation.abs() < f64::EPSILON {
        return [lightness; 3];
    }

    let hue = hue_degrees.rem_euclid(360.0) / 360.0;
    let upper = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness.mul_add(-saturation, lightness + saturation)
    };
    let lower = 2.0_f64.mul_add(lightness, -upper);

    [
        hue_to_rgb_component(lower, upper, hue + 1.0 / 3.0),
        hue_to_rgb_component(lower, upper, hue),
        hue_to_rgb_component(lower, upper, hue - 1.0 / 3.0),
    ]
}

/// Get the placeholder type name for use as dictionary key
#[must_use]
pub fn placeholder_type_name(ph_type: &Option<String>) -> String {
    match ph_type.as_deref() {
        Some("title") => "title".to_string(),
        Some("ctrTitle") => "ctrTitle".to_string(),
        Some("subTitle") => "subTitle".to_string(),
        Some("body") => "body".to_string(),
        Some("obj") => "obj".to_string(),
        Some("dt") => "dt".to_string(),
        Some("ftr") => "ftr".to_string(),
        Some("sldNum") => "sldNum".to_string(),
        Some(other) => other.to_string(),
        None => "content".to_string(),
    }
}

/// Fill keys for a layout's placeholders, in placeholder order.
///
/// Single source of truth for the keys the Typst package exposes as
/// `template.layouts.<layout>.placeholders.keys()` — the keys `slide(fills:
/// (..))` must use — shared by the CBOR serializer and the CLI's
/// `--list-layouts` so both print the same names:
///
/// - untyped (content/object) placeholders are keyed by their OOXML `idx`:
///   `content_1`, `content_11`, …
/// - typed placeholders use the type name (`title`, `body`, `ftr`, …); a
///   second placeholder of the same type in one layout gets `_2`, then `_3`, …
#[must_use]
pub fn placeholder_keys(layout: &ParsedLayout) -> Vec<String> {
    let mut type_counts: HashMap<String, usize> = HashMap::new();
    layout
        .placeholders
        .iter()
        .map(|ph| {
            let base_type = placeholder_type_name(&ph.ph_type);
            if base_type == "content" {
                return format!("content_{}", ph.idx);
            }
            let count = type_counts.entry(base_type.clone()).or_insert(0);
            *count += 1;
            if *count == 1 { base_type } else { format!("{base_type}_{count}") }
        })
        .collect()
}

/// Compute the canonical fill key for a placeholder from type and idx.
///
/// This is shared between import/export paths so placeholder routing is consistent.
/// For content placeholders:
/// - idx=1 maps to `"content"`
/// - idx>1 maps to `"content_<idx>"`
#[must_use]
pub fn placeholder_fill_key(
    ph_type: Option<&str>,
    ph_idx: Option<u32>,
) -> Option<String> {
    match ph_type {
        Some("title") => Some("title".to_string()),
        Some("ctrTitle") => Some("ctrTitle".to_string()),
        Some("subTitle") => Some("subTitle".to_string()),
        Some("body" | "obj") => Some("body".to_string()),
        Some("ftr") => Some("ftr".to_string()),
        Some("dt") => Some("dt".to_string()),
        Some("sldNum") => Some("sldNum".to_string()),
        Some("pic") => ph_idx
            .map_or_else(|| Some("pic".to_string()), |idx| Some(format!("pic_{idx}"))),
        _ => match ph_idx {
            Some(1) => Some("content".to_string()),
            Some(idx) => Some(format!("content_{idx}")),
            None => None,
        },
    }
}

/// Returns true if a fill key should inherit content-placeholder list behavior.
#[must_use]
pub fn is_content_fill_key(fill_key: &str) -> bool {
    if fill_key == "body" || fill_key == "content" {
        return true;
    }
    fill_key.strip_prefix("content_").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit())
    })
}

/// Normalize semantic placeholder names for matching.
///
/// Maps variants like `ctr-title`, `sub_title`, `content_2` to canonical groups.
#[must_use]
pub fn normalize_placeholder_semantic_name(name: &str) -> &'static str {
    let lower = name.to_lowercase();

    // Handle indexed content placeholders (content_2, content-3, etc.)
    if lower.starts_with("content_") || lower.starts_with("content-") {
        return "content";
    }

    match lower.as_str() {
        "title" | "ctrtitle" | "ctr-title" | "ctr_title" => "title",
        "subtitle" | "sub-title" | "sub_title" => "subtitle",
        "body" => "body",
        "content" => "content",
        "pic" | "picture" | "image" => "pic",
        "chart" => "chart",
        "table" | "tbl" => "tbl",
        "footer" | "ftr" => "ftr",
        "date" | "dt" => "dt",
        "sldnum" | "slide-number" | "slide_number" => "sldNum",
        _ => "other",
    }
}

/// Check if a placeholder matches a semantic placeholder name.
///
/// `placeholder_name` is the template placeholder key, and `placeholder_type`
/// is the optional OOXML `p:ph@type` value.
#[must_use]
pub fn placeholder_matches_semantic_name(
    placeholder_name: &str,
    placeholder_type: Option<&str>,
    semantic_name: &str,
) -> bool {
    // Indexed content placeholders require exact key matching.
    if semantic_name.starts_with("content_") || semantic_name.starts_with("content-") {
        if placeholder_name == semantic_name {
            return true;
        }
        return placeholder_name.eq_ignore_ascii_case(semantic_name);
    }

    let normalized = normalize_placeholder_semantic_name(semantic_name);

    if normalize_placeholder_semantic_name(placeholder_name) == normalized {
        return true;
    }

    if let Some(ph_type) = placeholder_type {
        let type_normalized = match ph_type {
            "ctrTitle" | "title" => "title",
            "subTitle" => "subtitle",
            "body" => "body",
            "pic" => "pic",
            "chart" => "chart",
            "tbl" => "tbl",
            "ftr" => "ftr",
            "dt" => "dt",
            "sldNum" => "sldNum",
            _ => "other",
        };
        if type_normalized == normalized {
            return true;
        }
    }

    false
}

/// Determine master style type for a placeholder per OOXML spec.
///
/// Per ISO/IEC 29500-1:2016 section 19.3.1.37:
/// - titleStyle: title, ctrTitle
/// - bodyStyle: body, subTitle, obj, clipArt, chart, dgm, media, pic, tbl
/// - otherStyle: dt, ftr, hdr, sldNum
#[must_use]
pub fn get_master_style_for_placeholder<'a>(
    ph_type: &Option<String>,
    master_styles: Option<&'a MasterTextStyles>,
) -> Option<&'a PlaceholderParaStyle> {
    let styles = master_styles?;

    let is_title = matches!(ph_type.as_deref(), Some("title" | "ctrTitle"));
    let is_body = matches!(
        ph_type.as_deref(),
        Some(
            "body"
                | "subTitle"
                | "obj"
                | "clipArt"
                | "chart"
                | "dgm"
                | "media"
                | "pic"
                | "tbl"
        ) | None // None = content placeholder, defaults to body
    );

    let list_style = if is_title {
        styles.title_style.as_ref()
    } else if is_body {
        styles.body_style.as_ref()
    } else {
        styles.other_style.as_ref()
    }?;
    list_style.levels.first()
}

// =============================================================================
// Resolved Style Helpers
// =============================================================================

/// Resolve merged placeholder style (placeholder overrides master)
pub struct ResolvedPlaceholderStyle {
    /// Font size in points (`a:defRPr sz` / 100); level 1 of the placeholder `lstStyle`, else master.
    pub size: Option<f64>,
    /// Resolved typeface name; a direct `a:latin typeface` wins over a `+mj-lt`/`+mn-lt` scheme reference.
    pub font: Option<String>,
    /// Text color as `#RRGGBB` hex, or `scheme:<name>` when the scheme name is not in the theme.
    ///
    /// Precedence: the shape's own `a:defRPr` color, then placeholder `lstStyle`, then master `txStyles`.
    pub color: Option<String>,
    /// `"bold"` when the effective `b` flag is set; `None` otherwise (never `"regular"`).
    pub weight: Option<String>,
    /// Effective `i` flag; `None` when neither placeholder nor master sets it.
    pub italic: Option<bool>,
    /// `a:defRPr cap` token: `all`, `small`, or `none`.
    pub capitalization: Option<String>,
    /// `a:lvl1pPr algn` token: `l`, `ctr`, `r`, or `just`.
    pub align: Option<String>,
    /// Space before each paragraph in points (`a:spcBef/a:spcPts`).
    pub space_before_pt: Option<f64>,
    /// Space after each paragraph in points (`a:spcAft/a:spcPts`).
    pub space_after_pt: Option<f64>,
}

impl ResolvedPlaceholderStyle {
    /// Create resolved style by merging placeholder and master styles
    #[must_use]
    pub fn from_placeholder(ph: &ParsedPlaceholder, ctx: &ResolutionContext) -> Self {
        let master_lvl1 =
            get_master_style_for_placeholder(&ph.ph_type, ctx.master_styles);
        let ph_lvl1 = ph.list_style.as_ref().and_then(|s| s.levels.first());

        // Size: placeholder overrides master
        let size = ph_lvl1
            .and_then(|s| s.def_run.size_hundredths)
            .or_else(|| {
                let s = master_lvl1?;
                s.def_run.size_hundredths
            })
            .map(|s| f64::from(s) / 100.0);

        // Bold: placeholder overrides master
        let bold = ph_lvl1.and_then(|s| s.def_run.bold).or_else(|| {
            let s = master_lvl1?;
            s.def_run.bold
        });
        let weight = if bold == Some(true) { Some("bold".to_string()) } else { None };

        // Italic: placeholder overrides master
        let italic = ph_lvl1.and_then(|s| s.def_run.italic).or_else(|| {
            let s = master_lvl1?;
            s.def_run.italic
        });

        // Capitalization: placeholder overrides master
        let capitalization = ph_lvl1.and_then(|s| s.def_run.cap.clone()).or_else(|| {
            let s = master_lvl1?;
            s.def_run.cap.clone()
        });

        // Align: placeholder overrides master
        let align = ph_lvl1.and_then(|s| s.align.clone()).or_else(|| {
            let s = master_lvl1?;
            s.align.clone()
        });

        // Font: placeholder direct -> placeholder scheme -> master direct -> master scheme
        let font = Self::resolve_font(ph_lvl1, master_lvl1, ctx);

        // Color: direct -> placeholder lstStyle -> master lstStyle
        let color = Self::resolve_color(ph, ph_lvl1, master_lvl1, ctx);

        // Space before: placeholder overrides master
        let space_before_pt = ph_lvl1.and_then(|s| s.space_before_pt).or_else(|| {
            let s = master_lvl1?;
            s.space_before_pt
        });

        // Space after: placeholder overrides master
        let space_after_pt = ph_lvl1.and_then(|s| s.space_after_pt).or_else(|| {
            let s = master_lvl1?;
            s.space_after_pt
        });

        Self {
            size,
            font,
            color,
            weight,
            italic,
            capitalization,
            align,
            space_before_pt,
            space_after_pt,
        }
    }

    fn resolve_font(
        ph_lvl1: Option<&PlaceholderParaStyle>,
        master_lvl1: Option<&PlaceholderParaStyle>,
        ctx: &ResolutionContext,
    ) -> Option<String> {
        // First try placeholder's direct font
        if let Some(font) = ph_lvl1.and_then(|s| s.def_run.font.clone()) {
            return Some(font);
        }
        // Then placeholder's font scheme
        if let Some(scheme) = ph_lvl1.and_then(|s| s.def_run.font_scheme.as_ref()) {
            return Some(ctx.resolve_font_scheme(scheme));
        }
        // Then master's direct font
        if let Some(font) = master_lvl1.and_then(|s| s.def_run.font.clone()) {
            return Some(font);
        }
        // Then master's font scheme
        if let Some(scheme) = master_lvl1.and_then(|s| s.def_run.font_scheme.as_ref()) {
            return Some(ctx.resolve_font_scheme(scheme));
        }
        None
    }

    fn resolve_color(
        ph: &ParsedPlaceholder,
        ph_lvl1: Option<&PlaceholderParaStyle>,
        master_lvl1: Option<&PlaceholderParaStyle>,
        ctx: &ResolutionContext,
    ) -> Option<String> {
        let color_ref = ph.color.as_ref().or_else(|| {
            ph_lvl1.and_then(|s| s.def_run.color.as_ref()).or_else(|| {
                let s = master_lvl1?;
                s.def_run.color.as_ref()
            })
        });

        color_ref.map(|c| ctx.resolve_placeholder_color(c))
    }
}

/// Resolve paragraph style to output values
pub struct ResolvedParaStyle {
    /// `algn` token of the level's `a:lvlNpPr`: `l`, `ctr`, `r`, or `just`. CBOR key `align`.
    pub align: Option<String>,
    /// Font size in points (`a:defRPr sz` / 100). CBOR key `size`.
    pub size: Option<f64>,
    /// `"bold"` when `a:defRPr b` is set; `None` otherwise. CBOR key `weight`.
    pub weight: Option<String>,
    /// `a:defRPr i` flag. CBOR key `italic`.
    pub italic: Option<bool>,
    /// Resolved typeface: a direct `a:latin typeface`, else the theme font named by `font_scheme`. CBOR key `font`.
    pub font: Option<String>,
    /// Scheme font token the level referenced, `+mj-lt` or `+mn-lt`; `None` for a direct typeface. CBOR key `font-scheme`.
    pub font_scheme: Option<String>,
    /// Text color as `#RRGGBB` hex, or `scheme:<name>` when the scheme name is not in the theme. CBOR key `fill`.
    pub fill: Option<String>,
    /// Letter spacing in points (`a:defRPr spc` / 100). CBOR key `letter-spacing`.
    pub letter_spacing: Option<f64>,
    /// Kerning threshold in points (`a:defRPr kern` / 100). CBOR key `kerning`.
    pub kerning: Option<f64>,
    /// `a:defRPr cap` token: `all`, `small`, or `none`. CBOR key `capitalization`.
    pub capitalization: Option<String>,
    /// Space before the paragraph in points (`a:spcBef/a:spcPts`). CBOR key `space-before`.
    pub space_before_pt: Option<f64>,
    /// Space after the paragraph in points (`a:spcAft/a:spcPts`). CBOR key `space-after`.
    pub space_after_pt: Option<f64>,
    /// Left margin in points (`marL`, converted from EMU). CBOR key `mar-l`.
    pub mar_l_pt: Option<f64>,
    /// First-line indent in points (`indent`, converted from EMU); negative means hanging. CBOR key `indent`.
    pub indent_pt: Option<f64>,
    /// Bullet glyph from `a:buChar char`. CBOR key `bullet-char`.
    pub bullet_char: Option<char>,
    /// Bullet typeface from `a:buFont typeface`. CBOR key `bullet-font`.
    pub bullet_font: Option<String>,
    /// `a:buAutoNum type` token (e.g. `arabicPeriod`). CBOR key `bullet-auto-num`.
    pub bullet_auto_num: Option<String>,
    /// `true` when the level has `a:buNone`. CBOR key `bullet-none`, emitted only when `true`.
    pub bullet_none: bool,
}

impl ResolvedParaStyle {
    /// Resolve one `a:lvlNpPr` level: convert `sz`/`spc`/`kern` and EMU values to points and resolve colors and scheme fonts via `ctx`.
    #[must_use]
    pub fn from_para_style(
        style: &PlaceholderParaStyle,
        ctx: &ResolutionContext,
    ) -> Self {
        let size = style.def_run.size_hundredths.map(|s| f64::from(s) / 100.0);
        let weight = if style.def_run.bold == Some(true) {
            Some("bold".to_string())
        } else {
            None
        };

        // Resolve font
        let font = if style.def_run.font.is_some() {
            style.def_run.font.clone()
        } else {
            style
                .def_run
                .font_scheme
                .as_ref()
                .map(|scheme| ctx.resolve_font_scheme(scheme))
        };

        let font_scheme = style.def_run.font_scheme.as_ref().map(|s| {
            match s {
                FontSchemeRef::Major => "+mj-lt",
                FontSchemeRef::Minor => "+mn-lt",
            }
            .to_string()
        });

        let fill = style.def_run.color.as_ref().map(|c| ctx.resolve_placeholder_color(c));

        let letter_spacing = style.def_run.spc.map(|s| f64::from(s) / 100.0);
        let kerning = style.def_run.kern.map(|k| f64::from(k) / 100.0);

        Self {
            align: style.align.clone(),
            size,
            weight,
            italic: style.def_run.italic,
            font,
            font_scheme,
            fill,
            letter_spacing,
            kerning,
            capitalization: style.def_run.cap.clone(),
            space_before_pt: style.space_before_pt,
            space_after_pt: style.space_after_pt,
            mar_l_pt: style.mar_l_emu.map(emu_to_pt),
            indent_pt: style.indent_emu.map(emu_to_pt),
            bullet_char: style.bullet_char,
            bullet_font: style.bullet_font.clone(),
            bullet_auto_num: style.bullet_auto_num.clone(),
            bullet_none: style.bullet_none,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ColorScheme, FontScheme, MasterTextStyles, PlaceholderListStyle,
        PlaceholderParaStyle, PlaceholderRunStyle, Rgb,
    };

    // Helper to create a minimal theme for tests
    fn test_theme(dk1: Rgb, accent1: Rgb) -> ParsedTheme {
        ParsedTheme {
            name: "Test Theme".to_string(),
            raw_xml: None,
            color_scheme: ColorScheme {
                dk1,
                lt1: Rgb(255, 255, 255),
                dk2: Rgb(0, 0, 0),
                lt2: Rgb(200, 200, 200),
                accent1,
                accent2: Rgb(100, 100, 100),
                accent3: Rgb(100, 100, 100),
                accent4: Rgb(100, 100, 100),
                accent5: Rgb(100, 100, 100),
                accent6: Rgb(100, 100, 100),
                hlink: Rgb(0, 0, 255),
                fol_hlink: Rgb(128, 0, 128),
            },
            font_scheme: FontScheme {
                major_latin: "Arial".to_string(),
                minor_latin: "Calibri".to_string(),
            },
        }
    }

    // =========================================================================
    // sanitize_media_filename tests
    // =========================================================================

    #[test]
    fn test_sanitize_media_filename_normal_path() {
        assert_eq!(
            sanitize_media_filename("ppt/media/image1.png"),
            Some("image1.png".to_string())
        );
    }

    #[test]
    fn test_sanitize_media_filename_just_filename() {
        assert_eq!(sanitize_media_filename("image1.png"), Some("image1.png".to_string()));
    }

    #[test]
    fn test_sanitize_media_filename_strips_path_traversal() {
        // Path traversal attempts are sanitized by extracting just the filename
        assert_eq!(sanitize_media_filename("../etc/passwd"), Some("passwd".to_string()));
        assert_eq!(
            sanitize_media_filename("ppt/../../../etc/passwd"),
            Some("passwd".to_string())
        );
        // Pure ".." is rejected entirely
        assert_eq!(sanitize_media_filename(".."), None);
    }

    #[test]
    fn test_sanitize_media_filename_strips_absolute_unix() {
        // Absolute paths are sanitized by extracting just the filename
        assert_eq!(sanitize_media_filename("/etc/passwd"), Some("passwd".to_string()));
        assert_eq!(
            sanitize_media_filename("/var/log/syslog"),
            Some("syslog".to_string())
        );
    }

    #[test]
    fn test_sanitize_media_filename_strips_absolute_windows() {
        // Windows paths are sanitized by extracting just the filename
        assert_eq!(
            sanitize_media_filename("C:\\Windows\\system32"),
            Some("system32".to_string())
        );
        assert_eq!(sanitize_media_filename("D:\\Users\\test"), Some("test".to_string()));
    }

    #[test]
    fn test_sanitize_media_filename_empty() {
        assert_eq!(sanitize_media_filename(""), None);
    }

    // =========================================================================
    // base64_encode tests
    // =========================================================================

    #[test]
    fn test_base64_encode_empty() {
        assert_eq!(base64_encode(&[]), "");
    }

    #[test]
    fn test_base64_encode_hello() {
        assert_eq!(base64_encode(b"Hello"), "SGVsbG8=");
    }

    #[test]
    fn test_base64_encode_hello_world() {
        assert_eq!(base64_encode(b"Hello, World!"), "SGVsbG8sIFdvcmxkIQ==");
    }

    #[test]
    fn test_base64_encode_binary() {
        assert_eq!(base64_encode(&[0x00, 0xFF, 0x10, 0x20]), "AP8QIA==");
    }

    // =========================================================================
    // resolve_scheme_color tests
    // =========================================================================

    #[test]
    fn test_resolve_scheme_color_dk1() {
        let theme = test_theme(Rgb(1, 2, 3), Rgb(100, 100, 100));
        assert_eq!(resolve_scheme_color("dk1", &theme), Some(Rgb(1, 2, 3)));
    }

    #[test]
    fn test_resolve_scheme_color_accent1() {
        let theme = test_theme(Rgb(0, 0, 0), Rgb(68, 114, 196));
        assert_eq!(resolve_scheme_color("accent1", &theme), Some(Rgb(68, 114, 196)));
    }

    #[test]
    fn test_resolve_scheme_color_unknown() {
        let theme = test_theme(Rgb(0, 0, 0), Rgb(100, 100, 100));
        assert_eq!(resolve_scheme_color("unknown", &theme), None);
    }

    /// Regression: phClr (the value `background.rs` emits for `<p:bgRef/>`
    /// without an explicit schemeClr child) must resolve to accent1, matching
    /// the codegen `scheme_color_to_theme_var` mapping. Previously this fell
    /// through to None and the CBOR template-data path emitted "none" for
    /// such backgrounds.
    #[test]
    fn test_resolve_scheme_color_phclr_maps_to_accent1() {
        let theme = test_theme(Rgb(0, 0, 0), Rgb(68, 114, 196));
        assert_eq!(resolve_scheme_color("phClr", &theme), Some(Rgb(68, 114, 196)),);
        assert_eq!(
            resolve_scheme_color("phClr", &theme),
            resolve_scheme_color("accent1", &theme),
        );
    }

    /// Regression: the direct Typst PDF path produces the kebab-case
    /// `fol-hlink` alias, which now maps to the same color as the OOXML
    /// `folHlink` so both code paths resolve consistently.
    #[test]
    fn test_resolve_scheme_color_fol_hlink_alias() {
        let theme = test_theme(Rgb(0, 0, 0), Rgb(50, 50, 50));
        assert_eq!(
            resolve_scheme_color("fol-hlink", &theme),
            resolve_scheme_color("folHlink", &theme),
        );
    }

    #[test]
    fn apply_color_modifiers_supports_shade() {
        let mods = ColorModifiers { shade: Some(40000), ..ColorModifiers::default() };

        // Per-channel linear sRGB: lin(100/255 = 0.392157) =
        // 0.128438, retained 40% -> 0.051375, back to sRGB 0.250247 ->
        // 63.81 -> 64.
        assert_eq!(apply_color_modifiers(Rgb(100, 100, 100), &mods), Rgb(64, 64, 64));

        let identity =
            ColorModifiers { shade: Some(100_000), ..ColorModifiers::default() };
        assert_eq!(
            apply_color_modifiers(Rgb(100, 100, 100), &identity),
            Rgb(100, 100, 100)
        );
    }

    /// OOXML tint `val` is the retained fraction of the base color
    /// (100000 = unchanged, 0 = white), matching the shade semantics above.
    /// Direction and per-channel linear-sRGB interpolation were checked
    /// against `LibreOffice`'s rendering.
    #[test]
    fn apply_color_modifiers_supports_tint() {
        // Full tint retains the full base color: identity.
        let identity =
            ColorModifiers { tint: Some(100_000), ..ColorModifiers::default() };
        assert_eq!(
            apply_color_modifiers(Rgb(100, 100, 100), &identity),
            Rgb(100, 100, 100)
        );

        // Zero tint retains none of the base color: white.
        let zero = ColorModifiers { tint: Some(0), ..ColorModifiers::default() };
        assert_eq!(apply_color_modifiers(Rgb(100, 100, 100), &zero), Rgb(255, 255, 255));

        // tint 25000 keeps 25% of the base in linear light:
        // lin(0.392157) = 0.128438, lin' = 0.128438 * 0.25 + 0.75 =
        // 0.782110, back to sRGB 0.897188 -> 228.78 -> 229.
        let partial = ColorModifiers { tint: Some(25_000), ..ColorModifiers::default() };
        assert_eq!(
            apply_color_modifiers(Rgb(100, 100, 100), &partial),
            Rgb(229, 229, 229)
        );
    }

    #[test]
    fn apply_color_modifiers_preserves_tint_lum_mod_lum_off_source_order() {
        // Tint first (linear model): lin(0) = 0, lin' = 0.6 -> sRGB
        // 0.797738; then HSL lightness ops: lumMod 50% -> 0.398869,
        // lumOff +0.1 -> 0.498869 -> 127.21 -> 127.
        let tint_first = ColorModifiers {
            tint: Some(40_000),
            lum_mod: Some(50_000),
            lum_off: Some(10_000),
            transforms: vec![
                ColorTransform::Tint(40_000),
                ColorTransform::LumMod(50_000),
                ColorTransform::LumOff(10_000),
            ],
            ..ColorModifiers::default()
        };
        assert_eq!(apply_color_modifiers(Rgb(0, 0, 0), &tint_first), Rgb(127, 127, 127));

        // Tint last: HSL lightness 0.0 +0.1 -> 0.1, lumMod 50% -> 0.05
        // (sRGB channel 0.05); then linear tint: lin(0.05) = 0.003936,
        // lin' = 0.003936 * 0.4 + 0.6 = 0.601575 -> sRGB 0.798669 ->
        // 203.66 -> 204.
        let tint_last = ColorModifiers {
            tint: Some(40_000),
            lum_mod: Some(50_000),
            lum_off: Some(10_000),
            transforms: vec![
                ColorTransform::LumOff(10_000),
                ColorTransform::LumMod(50_000),
                ColorTransform::Tint(40_000),
            ],
            ..ColorModifiers::default()
        };
        assert_eq!(apply_color_modifiers(Rgb(0, 0, 0), &tint_last), Rgb(204, 204, 204));
    }

    #[test]
    fn apply_color_modifiers_supports_lum_off() {
        let mods = ColorModifiers { lum_off: Some(35000), ..ColorModifiers::default() };

        assert_eq!(apply_color_modifiers(Rgb(0, 0, 0), &mods), Rgb(89, 89, 89));
    }

    #[test]
    fn apply_color_modifiers_preserves_lum_mod_lum_off_source_order() {
        let mod_then_off = ColorModifiers {
            lum_mod: Some(50_000),
            lum_off: Some(50_000),
            transforms: vec![
                ColorTransform::LumMod(50_000),
                ColorTransform::LumOff(50_000),
            ],
            ..ColorModifiers::default()
        };

        let off_then_mod = ColorModifiers {
            lum_mod: Some(50_000),
            lum_off: Some(50_000),
            transforms: vec![
                ColorTransform::LumOff(50_000),
                ColorTransform::LumMod(50_000),
            ],
            ..ColorModifiers::default()
        };

        assert_eq!(
            apply_color_modifiers(Rgb(0, 0, 0), &mod_then_off),
            Rgb(128, 128, 128)
        );
        assert_eq!(apply_color_modifiers(Rgb(0, 0, 0), &off_then_mod), Rgb(64, 64, 64));
    }

    fn apply_transforms(rgb: Rgb, transforms: &[ColorTransform]) -> Rgb {
        apply_color_modifiers(
            rgb,
            &ColorModifiers {
                transforms: transforms.to_vec(),
                ..ColorModifiers::default()
            },
        )
    }

    /// Anchor the resolver to `LibreOffice` renders of Office's default
    /// accent1 (`#4472C4`). Expected values are this implementation's own
    /// math; they matched the rendered pixels
    /// within RGB distance 7.1 for tint/shade (mostly <= 1.7) and exactly
    /// (d = 0.0) for lumMod/lumOff.
    #[test]
    fn apply_color_modifiers_matches_libreoffice_rendered_evidence() {
        let accent1 = Rgb(0x44, 0x72, 0xC4);

        // Tint sweep. Observed: #4371C3, #93A5D4, #C0C8E3, #E2E6F1, #FFFFFF.
        assert_eq!(apply_transforms(accent1, &[ColorTransform::Tint(100_000)]), accent1);
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Tint(75_000)]),
            Rgb(0x93, 0xA5, 0xD5)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Tint(50_000)]),
            Rgb(0xC0, 0xC9, 0xE4)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Tint(25_000)]),
            Rgb(0xE3, 0xE6, 0xF2)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Tint(0)]),
            Rgb(0xFF, 0xFF, 0xFF)
        );

        // Shade sweep. Observed: #3C64AC (d=1.0), #253E6B (d=7.1).
        assert_eq!(apply_transforms(accent1, &[ColorTransform::Shade(100_000)]), accent1);
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Shade(75_000)]),
            Rgb(0x3B, 0x64, 0xAC)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::Shade(25_000)]),
            Rgb(0x20, 0x3A, 0x68)
        );

        // Luminance swatches, all observed at d = 0.0. #2F5597 and #8FAADC
        // are PowerPoint's own "Darker 25%" / "Lighter 40%" palette values
        // for accent1.
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::LumMod(75_000)]),
            Rgb(0x2F, 0x55, 0x97)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::LumMod(50_000)]),
            Rgb(0x20, 0x38, 0x64)
        );
        assert_eq!(
            apply_transforms(accent1, &[ColorTransform::LumOff(20_000)]),
            Rgb(0x92, 0xAC, 0xDC)
        );
        assert_eq!(
            apply_transforms(
                accent1,
                &[ColorTransform::LumMod(60_000), ColorTransform::LumOff(40_000)]
            ),
            Rgb(0x8F, 0xAA, 0xDC)
        );
    }

    /// Pins the sRGB transfer-function pair (including the 0.04045 /
    /// 0.0031308 branch points): a full-retained tint or shade must be an
    /// exact identity for every representable channel value.
    #[test]
    fn srgb_transfer_pair_round_trips_all_u8_channels() {
        for n in 0..=255_u8 {
            let gray = Rgb(n, n, n);
            assert_eq!(
                apply_transforms(gray, &[ColorTransform::Tint(100_000)]),
                gray,
                "tint identity must round-trip channel {n}"
            );
            assert_eq!(
                apply_transforms(gray, &[ColorTransform::Shade(100_000)]),
                gray,
                "shade identity must round-trip channel {n}"
            );
        }
    }

    /// Direction semantics are exact: tint only ever moves channels toward
    /// white and shade only ever toward black, for every value.
    #[test]
    fn tint_and_shade_move_channels_monotonically() {
        let accent1 = Rgb(0x44, 0x72, 0xC4);
        for val in [0, 25_000, 50_000, 75_000, 100_000] {
            let tinted = apply_transforms(accent1, &[ColorTransform::Tint(val)]);
            let shaded = apply_transforms(accent1, &[ColorTransform::Shade(val)]);
            assert!(
                tinted.0 >= accent1.0 && tinted.1 >= accent1.1 && tinted.2 >= accent1.2,
                "tint({val}) moved a channel away from white: {tinted:?}"
            );
            assert!(
                shaded.0 <= accent1.0 && shaded.1 <= accent1.1 && shaded.2 <= accent1.2,
                "shade({val}) moved a channel away from black: {shaded:?}"
            );
        }
    }

    // =========================================================================
    // placeholder_type_name tests
    // =========================================================================

    #[test]
    fn test_placeholder_type_name_title() {
        assert_eq!(placeholder_type_name(&Some("title".to_string())), "title");
    }

    #[test]
    fn test_placeholder_type_name_ctr_title() {
        assert_eq!(placeholder_type_name(&Some("ctrTitle".to_string())), "ctrTitle");
    }

    #[test]
    fn test_placeholder_type_name_body() {
        assert_eq!(placeholder_type_name(&Some("body".to_string())), "body");
    }

    #[test]
    fn test_placeholder_type_name_none_defaults_to_content() {
        assert_eq!(placeholder_type_name(&None), "content");
    }

    // =========================================================================
    // placeholder_fill_key / is_content_fill_key tests
    // =========================================================================

    #[test]
    fn test_placeholder_fill_key_typed_and_content() {
        assert_eq!(
            placeholder_fill_key(Some("title"), Some(1)),
            Some("title".to_string())
        );
        assert_eq!(placeholder_fill_key(Some("obj"), Some(1)), Some("body".to_string()));
        assert_eq!(placeholder_fill_key(None, Some(1)), Some("content".to_string()));
        assert_eq!(placeholder_fill_key(None, Some(11)), Some("content_11".to_string()));
    }

    #[test]
    fn test_is_content_fill_key() {
        assert!(is_content_fill_key("body"));
        assert!(is_content_fill_key("content"));
        assert!(is_content_fill_key("content_2"));
        assert!(is_content_fill_key("content_11"));
        assert!(!is_content_fill_key("title"));
        assert!(!is_content_fill_key("content_x"));
    }

    #[test]
    fn test_normalize_placeholder_semantic_name() {
        assert_eq!(normalize_placeholder_semantic_name("title"), "title");
        assert_eq!(normalize_placeholder_semantic_name("ctr_title"), "title");
        assert_eq!(normalize_placeholder_semantic_name("sub-title"), "subtitle");
        assert_eq!(normalize_placeholder_semantic_name("content_7"), "content");
        assert_eq!(normalize_placeholder_semantic_name("picture"), "pic");
    }

    #[test]
    fn test_placeholder_matches_semantic_name() {
        assert!(placeholder_matches_semantic_name("ctrTitle", Some("ctrTitle"), "title"));
        assert!(placeholder_matches_semantic_name("content_11", None, "content_11"));
        assert!(!placeholder_matches_semantic_name("content_2", None, "content_11"));
        assert!(placeholder_matches_semantic_name(
            "Body Placeholder",
            Some("body"),
            "body"
        ));
        assert!(!placeholder_matches_semantic_name("ftr", Some("ftr"), "title"));
    }

    // =========================================================================
    // get_master_style_for_placeholder tests (OOXML spec compliance)
    // =========================================================================

    #[test]
    fn test_master_style_title_uses_title_style() {
        // Per OOXML spec: title, ctrTitle → titleStyle
        let title_level = PlaceholderParaStyle {
            align: Some("ctr".to_string()),
            def_run: PlaceholderRunStyle {
                size_hundredths: Some(4400),
                bold: Some(false),
                ..Default::default()
            },
            ..Default::default()
        };
        let body_level = PlaceholderParaStyle {
            align: Some("l".to_string()),
            def_run: PlaceholderRunStyle {
                size_hundredths: Some(1800),
                bold: Some(true),
                ..Default::default()
            },
            ..Default::default()
        };

        let styles = MasterTextStyles {
            title_style: Some(PlaceholderListStyle { levels: vec![title_level] }),
            body_style: Some(PlaceholderListStyle { levels: vec![body_level] }),
            other_style: None,
        };

        // title should get titleStyle
        let result =
            get_master_style_for_placeholder(&Some("title".to_string()), Some(&styles));
        assert!(result.is_some());
        assert_eq!(result.unwrap().def_run.size_hundredths, Some(4400));
        assert_eq!(result.unwrap().def_run.bold, Some(false));

        // ctrTitle should also get titleStyle
        let result = get_master_style_for_placeholder(
            &Some("ctrTitle".to_string()),
            Some(&styles),
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().def_run.size_hundredths, Some(4400));
    }

    #[test]
    fn test_master_style_subtitle_uses_body_style() {
        // Per OOXML spec: subTitle → bodyStyle (NOT titleStyle!)
        let title_level = PlaceholderParaStyle {
            def_run: PlaceholderRunStyle { bold: Some(false), ..Default::default() },
            ..Default::default()
        };
        let body_level = PlaceholderParaStyle {
            def_run: PlaceholderRunStyle {
                bold: Some(true), // bodyStyle has bold
                ..Default::default()
            },
            ..Default::default()
        };

        let styles = MasterTextStyles {
            title_style: Some(PlaceholderListStyle { levels: vec![title_level] }),
            body_style: Some(PlaceholderListStyle { levels: vec![body_level] }),
            other_style: None,
        };

        // subTitle should get bodyStyle (with bold)
        let result = get_master_style_for_placeholder(
            &Some("subTitle".to_string()),
            Some(&styles),
        );
        assert!(result.is_some());
        assert_eq!(result.unwrap().def_run.bold, Some(true));
    }

    #[test]
    fn test_master_style_body_placeholders_use_body_style() {
        // Per OOXML spec: body, obj, chart, tbl, etc. → bodyStyle
        let body_level = PlaceholderParaStyle {
            def_run: PlaceholderRunStyle {
                size_hundredths: Some(1800),
                ..Default::default()
            },
            ..Default::default()
        };

        let styles = MasterTextStyles {
            title_style: None,
            body_style: Some(PlaceholderListStyle { levels: vec![body_level] }),
            other_style: None,
        };

        for ph_type in &["body", "obj", "chart", "tbl", "pic", "clipArt", "dgm", "media"]
        {
            let result = get_master_style_for_placeholder(
                &Some(ph_type.to_string()),
                Some(&styles),
            );
            assert!(result.is_some(), "{ph_type} should use bodyStyle");
            assert_eq!(result.unwrap().def_run.size_hundredths, Some(1800));
        }
    }

    #[test]
    fn test_master_style_none_defaults_to_body_style() {
        // None (content placeholder) should default to bodyStyle
        let body_level = PlaceholderParaStyle {
            def_run: PlaceholderRunStyle {
                size_hundredths: Some(1700),
                ..Default::default()
            },
            ..Default::default()
        };

        let styles = MasterTextStyles {
            title_style: None,
            body_style: Some(PlaceholderListStyle { levels: vec![body_level] }),
            other_style: None,
        };

        let result = get_master_style_for_placeholder(&None, Some(&styles));
        assert!(result.is_some());
        assert_eq!(result.unwrap().def_run.size_hundredths, Some(1700));
    }

    #[test]
    fn test_master_style_footer_uses_other_style() {
        // Per OOXML spec: ftr, hdr, dt, sldNum → otherStyle
        let other_level = PlaceholderParaStyle {
            def_run: PlaceholderRunStyle {
                size_hundredths: Some(1000),
                ..Default::default()
            },
            ..Default::default()
        };

        let styles = MasterTextStyles {
            title_style: None,
            body_style: None,
            other_style: Some(PlaceholderListStyle { levels: vec![other_level] }),
        };

        for ph_type in &["ftr", "hdr", "dt", "sldNum"] {
            let result = get_master_style_for_placeholder(
                &Some(ph_type.to_string()),
                Some(&styles),
            );
            assert!(result.is_some(), "{ph_type} should use otherStyle");
            assert_eq!(result.unwrap().def_run.size_hundredths, Some(1000));
        }
    }
}
