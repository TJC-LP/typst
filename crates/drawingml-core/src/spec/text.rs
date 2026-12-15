//! Text properties (txPr) for `DrawingML` elements.

use serde::{Deserialize, Serialize};

use super::{Extensions, SpecColorChoice, SpecFill};

/// Text properties container.
///
/// Corresponds to `<a:txPr>` which specifies text formatting
/// for chart elements like axis labels, data labels, and titles.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTextProperties {
    /// Body properties
    pub body_pr: Option<SpecBodyProperties>,
    /// List style
    pub lst_style: Option<SpecListStyle>,
    /// Paragraphs
    pub p: Vec<SpecParagraph>,
}

/// Body properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBodyProperties {
    /// Rotation in 1/60000ths of degree
    pub rot: Option<i32>,
    /// Spellcheck
    pub spc_first_last_para: Option<bool>,
    /// Vertical overflow
    pub vert_overflow: Option<TextOverflow>,
    /// Horizontal overflow
    pub horz_overflow: Option<TextOverflow>,
    /// Vertical text direction
    pub vert: Option<TextVertical>,
    /// Text wrapping
    pub wrap: Option<TextWrap>,
    /// Left inset in EMUs
    pub l_ins: Option<u32>,
    /// Top inset in EMUs
    pub t_ins: Option<u32>,
    /// Right inset in EMUs
    pub r_ins: Option<u32>,
    /// Bottom inset in EMUs
    pub b_ins: Option<u32>,
    /// Number of columns
    pub num_col: Option<u32>,
    /// Space between columns in EMUs
    pub spc_col: Option<u32>,
    /// Right-to-left columns
    pub rtl_col: Option<bool>,
    /// From word art
    pub from_word_art: Option<bool>,
    /// Anchor (vertical alignment)
    pub anchor: Option<TextAnchor>,
    /// Anchor center
    pub anchor_ctr: Option<bool>,
    /// Force anti-alias
    pub force_aa: Option<bool>,
    /// Upright (ignore rotation)
    pub upright: Option<bool>,
    /// Compatible line spacing
    pub compat_ln_spc: Option<bool>,
    /// Preset text shape
    pub prst_tx_warp: Option<SpecPresetTextWarp>,
    /// Auto-fit
    pub auto_fit: Option<TextAutoFit>,
    /// Scene 3D
    pub scene_3d: Option<SpecScene3D>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Text overflow.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextOverflow {
    /// `overflow`: text may extend beyond the body's bounds.
    #[default]
    Overflow,
    /// `ellipsis`: text is clipped and an ellipsis drawn (valid for `vertOverflow` only).
    Ellipsis,
    /// `clip`: text is clipped at the body's bounds.
    Clip,
}

/// Vertical text direction.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextVertical {
    /// `eaVert`: East Asian vertical; Latin glyphs rotated 90 degrees, East Asian glyphs upright.
    EaVert,
    /// `horz`: normal horizontal text.
    #[default]
    Horz,
    /// `mongolianVert`: vertical text read top to bottom with columns ordered left to right.
    MongolianVert,
    /// `vert`: text rotated 90 degrees clockwise (reads top to bottom).
    Vert,
    /// `vert270`: text rotated 270 degrees clockwise (reads bottom to top).
    Vert270,
    /// `wordArtVert`: upright glyphs stacked one per line, top to bottom.
    WordArtVert,
    /// `wordArtVertRtl`: like `wordArtVert` but with columns ordered right to left.
    WordArtVertRtl,
}

/// Text wrapping.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextWrap {
    /// `square`: lines wrap within the body's bounds.
    #[default]
    Square,
    /// `none`: no wrapping; a line ends only at an explicit break.
    None,
}

/// Text anchor (vertical alignment).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextAnchor {
    /// `b`: anchor text to the bottom of the body.
    B,
    /// `ctr`: center text vertically in the body.
    #[default]
    Ctr,
    /// `dist`: distribute lines evenly over the full height, including space at the top and bottom.
    Dist,
    /// `just`: justify vertically; first line at the top, last line at the bottom.
    Just,
    /// `t`: anchor text to the top of the body.
    T,
}

/// Text auto-fit.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextAutoFit {
    /// No auto-fit
    #[default]
    NoAutoFit,
    /// Normal auto-fit
    NormAutoFit {
        /// `fontScale` attribute: font scale in thousandths of a percent (100000 = 100%).
        ///
        /// `None` when the attribute is absent, which the spec treats as 100%.
        font_scale: Option<u32>,
        /// `lnSpcReduction` attribute: line-spacing reduction in thousandths of a percent.
        ///
        /// 20000 reduces line spacing by 20%. `None` when absent, which the spec treats as 0%.
        ln_spc_reduction: Option<u32>,
    },
    /// Shrink text to fit
    SpAutoFit,
}

/// Preset text warp.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecPresetTextWarp {
    /// Preset name
    pub prst: String,
    /// Adjustment values
    pub av_lst: Vec<SpecTextWarpGuide>,
}

/// Text warp guide.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTextWarpGuide {
    /// Guide name
    pub name: String,
    /// Formula
    pub fmla: String,
}

/// Scene 3D (placeholder).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecScene3D {
    // Simplified - full 3D is complex
    /// The `a:extLst` child of `a:scene3d`.
    ///
    /// The `a:camera`, `a:lightRig` and `a:backdrop` children are not modelled.
    pub ext_lst: Extensions,
}

/// List style.
/// All paragraph properties are boxed to reduce stack usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecListStyle {
    /// Default paragraph properties
    pub def_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl1pPr`: paragraph properties for list level 1 (the outermost level).
    pub lvl1_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl2pPr`: paragraph properties for list level 2.
    pub lvl2_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl3pPr`: paragraph properties for list level 3.
    pub lvl3_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl4pPr`: paragraph properties for list level 4.
    pub lvl4_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl5pPr`: paragraph properties for list level 5.
    pub lvl5_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl6pPr`: paragraph properties for list level 6.
    pub lvl6_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl7pPr`: paragraph properties for list level 7.
    pub lvl7_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl8pPr`: paragraph properties for list level 8.
    pub lvl8_p_pr: Option<Box<SpecParagraphProperties>>,
    /// `a:lvl9pPr`: paragraph properties for list level 9 (the innermost level).
    pub lvl9_p_pr: Option<Box<SpecParagraphProperties>>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Paragraph.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecParagraph {
    /// Paragraph properties
    pub p_pr: Option<SpecParagraphProperties>,
    /// Text runs
    pub r: Vec<SpecTextRun>,
    /// Field elements
    pub fld: Vec<SpecTextField>,
    /// Line break
    pub br: Vec<SpecLineBreak>,
    /// End paragraph run properties
    pub end_para_r_pr: Option<SpecRunProperties>,
}

/// Paragraph properties.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecParagraphProperties {
    /// Left margin in EMUs
    pub mar_l: Option<u32>,
    /// Right margin in EMUs
    pub mar_r: Option<u32>,
    /// Indent in EMUs
    pub indent: Option<i32>,
    /// Alignment
    pub algn: Option<TextAlign>,
    /// Default tab size in EMUs
    pub def_tab_sz: Option<u32>,
    /// Right-to-left
    pub rtl: Option<bool>,
    /// East Asian line break
    pub ea_ln_brk: Option<bool>,
    /// Font alignment
    pub font_algn: Option<FontAlign>,
    /// Latin line break
    pub latin_ln_brk: Option<bool>,
    /// Hanging punctuation
    pub hang_punc: Option<bool>,
    /// Line spacing
    pub ln_spc: Option<SpecSpacing>,
    /// Space before
    pub spc_bef: Option<SpecSpacing>,
    /// Space after
    pub spc_aft: Option<SpecSpacing>,
    /// Bullet color
    pub bu_clr: Option<SpecBulletColor>,
    /// Bullet size
    pub bu_sz: Option<SpecBulletSize>,
    /// Bullet font
    pub bu_font: Option<SpecBulletFont>,
    /// Bullet none
    pub bu_none: Option<bool>,
    /// Bullet auto-number
    pub bu_auto_num: Option<SpecBulletAutoNum>,
    /// Bullet character
    pub bu_char: Option<SpecBulletChar>,
    /// Bullet picture
    pub bu_blip: Option<SpecBulletBlip>,
    /// Tab stops
    pub tab_lst: Vec<SpecTabStop>,
    /// Default run properties
    pub def_r_pr: Option<SpecRunProperties>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Text alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextAlign {
    /// `l`: left-aligned.
    #[default]
    L,
    /// `ctr`: centered.
    Ctr,
    /// `r`: right-aligned.
    R,
    /// `just`: justified; the last line stays left-aligned.
    Just,
    /// `justLow`: justified using kashida lengthening (Arabic script).
    JustLow,
    /// `dist`: distributed; inter-character space is added so every line, including the last, fills the width.
    Dist,
    /// `thaiDist`: distributed alignment for Thai text.
    ThaiDist,
}

/// Font alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum FontAlign {
    /// `auto`: the renderer picks the baseline alignment appropriate to the script.
    #[default]
    Auto,
    /// `t`: align glyphs to the top of the line.
    T,
    /// `ctr`: align glyphs to the vertical center of the line.
    Ctr,
    /// `base`: align glyphs on the baseline.
    Base,
    /// `b`: align glyphs to the bottom of the line.
    B,
}

/// Spacing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecSpacing {
    /// Spacing by percentage (100000 = 100%)
    SpcPct(i32),
    /// Spacing by points
    SpcPts(i32),
}

/// Bullet color.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecBulletColor {
    /// Follow text color
    BuClrTx,
    /// Specific color
    BuClr(SpecColorChoice),
}

/// Bullet size.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpecBulletSize {
    /// Follow text size
    BuSzTx,
    /// Percentage of text size
    BuSzPct(i32),
    /// Points
    BuSzPts(i32),
}

/// Bullet font.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBulletFont {
    /// Typeface
    pub typeface: String,
    /// Panose
    pub panose: Option<String>,
    /// Pitch family
    pub pitch_family: Option<u8>,
    /// Charset
    pub charset: Option<u8>,
}

/// Bullet auto-number.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBulletAutoNum {
    /// Type
    pub r#type: AutoNumType,
    /// Start at
    pub start_at: Option<u32>,
}

/// Auto-number type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AutoNumType {
    /// `arabicPlain`: 1, 2, 3, ...
    #[default]
    ArabicPlain,
    /// `arabicPeriod`: 1., 2., 3., ...
    ArabicPeriod,
    /// `romanUcPeriod`: I., II., III., ...
    RomanUcPeriod,
    /// `romanLcPeriod`: i., ii., iii., ...
    RomanLcPeriod,
    /// `alphaUcPeriod`: A., B., C., ...
    AlphaUcPeriod,
    /// `alphaLcPeriod`: a., b., c., ...
    AlphaLcPeriod,
    /// `arabicParenBoth`: (1), (2), (3), ...
    ArabicParenBoth,
    /// `arabicParenR`: 1), 2), 3), ...
    ArabicParenR,
    /// `romanUcParenBoth`: (I), (II), (III), ...
    RomanUcParenBoth,
    /// `romanUcParenR`: I), II), III), ...
    RomanUcParenR,
    /// `romanLcParenBoth`: (i), (ii), (iii), ...
    RomanLcParenBoth,
    /// `romanLcParenR`: i), ii), iii), ...
    RomanLcParenR,
    /// `alphaUcParenBoth`: (A), (B), (C), ...
    AlphaUcParenBoth,
    /// `alphaUcParenR`: A), B), C), ...
    AlphaUcParenR,
    /// `alphaLcParenBoth`: (a), (b), (c), ...
    AlphaLcParenBoth,
    /// `alphaLcParenR`: a), b), c), ...
    AlphaLcParenR,
    // Many more...
}

/// Bullet character.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBulletChar {
    /// Character
    pub char: String,
}

/// Bullet picture.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecBulletBlip {
    /// Blip reference
    pub blip: Option<super::SpecBlip>,
}

/// Tab stop.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTabStop {
    /// Position in EMUs
    pub pos: Option<i32>,
    /// Alignment
    pub algn: Option<TabAlign>,
}

/// Tab alignment.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TabAlign {
    /// `l`: text starts at the tab stop.
    #[default]
    L,
    /// `ctr`: text is centered on the tab stop.
    Ctr,
    /// `r`: text ends at the tab stop.
    R,
    /// `dec`: the decimal separator sits at the tab stop.
    Dec,
}

/// Text run.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTextRun {
    /// Run properties
    pub r_pr: Option<SpecRunProperties>,
    /// Text content
    pub t: String,
}

/// Text field.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTextField {
    /// Field ID
    pub id: String,
    /// Field type
    pub r#type: Option<String>,
    /// Run properties
    pub r_pr: Option<SpecRunProperties>,
    /// Paragraph properties
    pub p_pr: Option<SpecParagraphProperties>,
    /// Text content
    pub t: Option<String>,
}

/// Line break.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecLineBreak {
    /// Run properties
    pub r_pr: Option<SpecRunProperties>,
}

/// Run properties (character formatting).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecRunProperties {
    /// Kumimoji
    pub kumimoji: Option<bool>,
    /// Language
    pub lang: Option<String>,
    /// Alt language
    pub alt_lang: Option<String>,
    /// Font size in 100ths of point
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
    /// Capitals
    pub cap: Option<TextCaps>,
    /// Spacing
    pub spc: Option<i32>,
    /// Normalize heights
    pub normalize_h: Option<bool>,
    /// Baseline offset (positive=superscript, negative=subscript)
    pub baseline: Option<i32>,
    /// No proofing
    pub no_proof: Option<bool>,
    /// Dirty
    pub dirty: Option<bool>,
    /// Spelling error
    pub err: Option<bool>,
    /// Smart tag clean
    pub smtclean: Option<bool>,
    /// Smart tag ID
    pub smtid: Option<u32>,
    /// Bookmark link target
    pub bmk: Option<String>,
    /// Line
    pub ln: Option<super::SpecLineProperties>,
    /// Fill
    pub fill: Option<SpecFill>,
    /// Effect list
    pub effect_lst: Option<super::SpecEffectList>,
    /// Effect DAG (complex effects)
    pub effect_dag: Option<SpecEffectDag>,
    /// Highlight
    pub highlight: Option<SpecColorChoice>,
    /// Underline line properties
    pub u_ln: Option<super::SpecLineProperties>,
    /// Underline fill
    pub u_fill: Option<SpecFill>,
    /// Latin font
    pub latin: Option<SpecTextFont>,
    /// East Asian font
    pub ea: Option<SpecTextFont>,
    /// Complex script font
    pub cs: Option<SpecTextFont>,
    /// Symbol font
    pub sym: Option<SpecTextFont>,
    /// Hyperlink click
    pub hlink_click: Option<SpecHyperlink>,
    /// Hyperlink mouse over
    pub hlink_mouse_over: Option<SpecHyperlink>,
    /// Right-to-left run
    pub rtl: Option<bool>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Text underline style.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextUnderline {
    /// `dash`: dashed line.
    Dash,
    /// `dashHeavy`: heavy dashed line.
    DashHeavy,
    /// `dashLong`: long-dashed line.
    DashLong,
    /// `dashLongHeavy`: heavy long-dashed line.
    DashLongHeavy,
    /// `dbl`: double line.
    Dbl,
    /// `dotDash`: dot-dash line.
    DotDash,
    /// `dotDashHeavy`: heavy dot-dash line.
    DotDashHeavy,
    /// `dotDotDash`: dot-dot-dash line.
    DotDotDash,
    /// `dotDotDashHeavy`: heavy dot-dot-dash line.
    DotDotDashHeavy,
    /// `dotted`: dotted line.
    Dotted,
    /// `dottedHeavy`: heavy dotted line.
    DottedHeavy,
    /// `heavy`: single heavy (thick) line.
    Heavy,
    /// `none`: no underline.
    #[default]
    None,
    /// `sng`: single line.
    Sng,
    /// `wavy`: wavy line.
    Wavy,
    /// `wavyDbl`: double wavy line.
    WavyDbl,
    /// `wavyHeavy`: heavy wavy line.
    WavyHeavy,
    /// `words`: single line under words only; spaces are not underlined.
    Words,
}

/// Text strikethrough.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextStrike {
    /// `dblStrike`: double strikethrough.
    DblStrike,
    /// `noStrike`: no strikethrough.
    #[default]
    NoStrike,
    /// `sngStrike`: single strikethrough.
    SngStrike,
}

/// Text capitals.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextCaps {
    /// `all`: render every letter as a capital.
    All,
    /// `none`: render letters as typed.
    #[default]
    None,
    /// `small`: render lowercase letters as small capitals.
    Small,
}

/// Effect DAG (directed acyclic graph).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecEffectDag {
    // Complex - placeholder
    /// Placeholder for the `a:effectDag` content.
    ///
    /// The effect tree is not modelled and this crate's parser never populates this field.
    pub ext_lst: Extensions,
}

/// Text font reference.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecTextFont {
    /// Typeface name
    pub typeface: String,
    /// Panose-1 classification
    pub panose: Option<String>,
    /// Pitch family
    pub pitch_family: Option<u8>,
    /// Charset
    pub charset: Option<u8>,
}

/// Hyperlink.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecHyperlink {
    /// Relationship ID
    pub r_id: Option<String>,
    /// Invalid URL flag
    pub invalid_url: Option<String>,
    /// Action
    pub action: Option<String>,
    /// Target frame
    pub tgt_frame: Option<String>,
    /// Tooltip
    pub tooltip: Option<String>,
    /// History
    pub history: Option<bool>,
    /// Highlight click
    pub highlight_click: Option<bool>,
    /// End sound
    pub end_snd: Option<bool>,
    /// Sound
    pub snd: Option<SpecEmbeddedWav>,
    /// Extension elements
    pub ext_lst: Extensions,
}

/// Embedded WAV sound.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpecEmbeddedWav {
    /// Embed relationship ID
    pub embed: Option<String>,
    /// Name
    pub name: Option<String>,
}
