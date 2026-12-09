//! Spec-faithful color types for `DrawingML`.
//!
//! `DrawingML` supports multiple color specification methods (scheme, RGB, HSL, etc.)
//! with a rich set of color modifiers (tint, shade, luminance, saturation, etc.).
//! This module captures all of them for round-trip fidelity.

use serde::{Deserialize, Serialize};

/// Color choice - all `DrawingML` color specification methods.
///
/// Each variant corresponds to a different `<a:*Clr>` element type.
/// Modifiers are child elements that transform the base color.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecColorChoice {
    /// `<a:schemeClr val="...">` - Reference to theme color scheme
    Scheme {
        /// Scheme color name (e.g., "accent1", "dk1", "tx1", "bg1")
        val: String,
        /// Color transformation modifiers in document order
        modifiers: Vec<SpecColorModifier>,
    },

    /// `<a:srgbClr val="RRGGBB">` - Direct RGB specification
    Srgb {
        /// RGB hex value without # (e.g., "FF0000" for red)
        val: String,
        /// Color transformation modifiers
        modifiers: Vec<SpecColorModifier>,
    },

    /// `<a:hslClr hue="..." sat="..." lum="...">` - HSL color
    Hsl {
        /// Hue in 1/60000ths of a degree (0-21600000)
        hue: u32,
        /// Saturation percentage (0-100000 = 0-100%)
        sat: u32,
        /// Luminance percentage (0-100000 = 0-100%)
        lum: u32,
        /// Color transformation modifiers
        modifiers: Vec<SpecColorModifier>,
    },

    /// `<a:sysClr val="..." lastClr="...">` - System color
    System {
        /// System color name (e.g., "windowText", "window")
        val: String,
        /// Last computed RGB value for fallback
        last_clr: Option<String>,
        /// Color transformation modifiers
        modifiers: Vec<SpecColorModifier>,
    },

    /// `<a:prstClr val="...">` - Preset named color
    Preset {
        /// Preset color name (e.g., "red", "blue", "darkBlue")
        val: String,
        /// Color transformation modifiers
        modifiers: Vec<SpecColorModifier>,
    },

    /// `<a:scrgbClr r="..." g="..." b="...">` - scRGB color (linear RGB)
    ScRgb {
        /// Red component (0-100000 = 0-100%)
        r: u32,
        /// Green component (0-100000 = 0-100%)
        g: u32,
        /// Blue component (0-100000 = 0-100%)
        b: u32,
        /// Color transformation modifiers
        modifiers: Vec<SpecColorModifier>,
    },
}

impl Default for SpecColorChoice {
    fn default() -> Self {
        Self::Srgb { val: "000000".to_string(), modifiers: Vec::new() }
    }
}

/// Color transformation modifiers.
///
/// These are child elements of color specifications that transform
/// the base color. Order matters - they are applied sequentially.
///
/// Values are in "percentage" units where 100000 = 100%.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecColorModifier {
    // === Tint/Shade (lightness) ===
    /// `<a:tint val="..."/>` - Lighten color (0-100000)
    Tint(u32),
    /// `<a:shade val="..."/>` - Darken color (0-100000)
    Shade(u32),

    // === Color transforms ===
    /// `<a:comp/>` - Complement (opposite hue)
    Comp,
    /// `<a:inv/>` - Inverse (RGB inversion)
    Inv,
    /// `<a:gray/>` - Convert to grayscale
    Gray,
    /// `<a:gamma/>` - Apply gamma correction
    Gamma,
    /// `<a:invGamma/>` - Apply inverse gamma correction
    InvGamma,

    // === Alpha (transparency) ===
    /// `<a:alpha val="..."/>` - Set absolute alpha (0-100000)
    Alpha(u32),
    /// `<a:alphaMod val="..."/>` - Multiply alpha by percentage
    AlphaMod(u32),
    /// `<a:alphaOff val="..."/>` - Add/subtract from alpha (can be negative)
    AlphaOff(i32),

    // === Hue ===
    /// `<a:hue val="..."/>` - Set absolute hue (0-21600000)
    Hue(u32),
    /// `<a:hueMod val="..."/>` - Multiply hue by percentage
    HueMod(u32),
    /// `<a:hueOff val="..."/>` - Add/subtract from hue
    HueOff(i32),

    // === Saturation ===
    /// `<a:sat val="..."/>` - Set absolute saturation (0-100000)
    Sat(u32),
    /// `<a:satMod val="..."/>` - Multiply saturation by percentage
    SatMod(u32),
    /// `<a:satOff val="..."/>` - Add/subtract from saturation
    SatOff(i32),

    // === Luminance ===
    /// `<a:lum val="..."/>` - Set absolute luminance (0-100000)
    Lum(u32),
    /// `<a:lumMod val="..."/>` - Multiply luminance by percentage
    LumMod(u32),
    /// `<a:lumOff val="..."/>` - Add/subtract from luminance
    LumOff(i32),

    // === Red channel ===
    /// `<a:red val="..."/>` - Set absolute red (0-100000)
    Red(u32),
    /// `<a:redMod val="..."/>` - Multiply red by percentage
    RedMod(u32),
    /// `<a:redOff val="..."/>` - Add/subtract from red
    RedOff(i32),

    // === Green channel ===
    /// `<a:green val="..."/>` - Set absolute green (0-100000)
    Green(u32),
    /// `<a:greenMod val="..."/>` - Multiply green by percentage
    GreenMod(u32),
    /// `<a:greenOff val="..."/>` - Add/subtract from green
    GreenOff(i32),

    // === Blue channel ===
    /// `<a:blue val="..."/>` - Set absolute blue (0-100000)
    Blue(u32),
    /// `<a:blueMod val="..."/>` - Multiply blue by percentage
    BlueMod(u32),
    /// `<a:blueOff val="..."/>` - Add/subtract from blue
    BlueOff(i32),
}

impl SpecColorChoice {
    /// Create a scheme color reference.
    pub fn scheme(val: impl Into<String>) -> Self {
        Self::Scheme { val: val.into(), modifiers: Vec::new() }
    }

    /// Create an sRGB color.
    pub fn srgb(val: impl Into<String>) -> Self {
        Self::Srgb { val: val.into(), modifiers: Vec::new() }
    }

    /// Add a modifier to this color.
    #[must_use]
    pub fn with_modifier(mut self, modifier: SpecColorModifier) -> Self {
        match &mut self {
            Self::Scheme { modifiers, .. }
            | Self::Srgb { modifiers, .. }
            | Self::Hsl { modifiers, .. }
            | Self::System { modifiers, .. }
            | Self::Preset { modifiers, .. }
            | Self::ScRgb { modifiers, .. } => {
                modifiers.push(modifier);
            }
        }
        self
    }

    /// Get the modifiers for this color.
    #[must_use]
    pub fn modifiers(&self) -> &[SpecColorModifier] {
        match self {
            Self::Scheme { modifiers, .. }
            | Self::Srgb { modifiers, .. }
            | Self::Hsl { modifiers, .. }
            | Self::System { modifiers, .. }
            | Self::Preset { modifiers, .. }
            | Self::ScRgb { modifiers, .. } => modifiers,
        }
    }
}
