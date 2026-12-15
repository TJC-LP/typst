//! Template loading and placeholder style resolution utilities.

use anyhow::{Context, Result};
use tracing::debug;

use crate::input::DeckBuildOptions;
use crate::input::builders::master::create_smart_master;
use crate::input::template_compat::{frame_to_rect, rgb_to_model};
use crate::model::{ParaAlign, Rect as ModelRect, Rgb, Size};
use crate::output::pptx::{
    Background, BodyLevelStyle, ColorSchemeSpec, LayoutSpec, MasterSpec,
    PlaceholderDefaultStyle, PlaceholderKind, PlaceholderSpec, TemplatePassthrough,
    TemplateSource, ThemeSpec,
};
use pptx_parser_core::{
    self as template, ColorScheme, FontSchemeRef, ParsedBackground, ParsedTemplate,
    ParsedTheme, PlaceholderColor, PlaceholderListStyle, PlaceholderParaStyle,
    output::{
        ResolutionContext, apply_color_modifiers, get_master_style_for_placeholder,
        placeholder_keys, resolve_scheme_color_in,
    },
};

/// Load master, template source, theme, and optional slide size from template config or defaults.
/// Returns (master, `template_source`, theme, `template_slide_size`).
pub fn load_master_and_theme(
    opts: &DeckBuildOptions,
    default_size: Size,
) -> Result<(MasterSpec, Option<TemplateSource>, ThemeSpec, Option<Size>)> {
    let Some(ref cfg) = opts.template else {
        return Ok((create_smart_master(default_size), None, ThemeSpec::default(), None));
    };

    debug!("Loading template from {:?}", cfg.path);
    let bytes = std::fs::read(&cfg.path)
        .with_context(|| format!("Failed to read template: {}", cfg.path.display()))?;
    let TemplateArtifacts { master, template_source, theme, template_size, .. } =
        TemplateArtifacts::from_bytes(&bytes)?;
    Ok((master, template_source, theme, template_size))
}

/// The layout file a slide without a layout uses: the first layout of type
/// `blank`, else the first whose only placeholders are a date, footer or
/// slide number. `None` when the template has neither.
fn default_layout_file(layout_xmls: &[(String, String)]) -> Option<String> {
    let layouts: Vec<(&String, template::ParsedLayout)> = layout_xmls
        .iter()
        .filter_map(|(name, xml)| Some((name, template::parse_layout_xml(xml).ok()?)))
        .collect();
    let footer_only = |layout: &template::ParsedLayout| {
        layout
            .placeholders
            .iter()
            .all(|ph| matches!(ph.ph_type.as_deref(), Some("dt" | "ftr" | "sldNum")))
    };
    layouts
        .iter()
        .find(|(_, layout)| layout.layout_type == "blank")
        .or_else(|| layouts.iter().find(|(_, layout)| footer_only(layout)))
        .map(|(name, _)| (*name).clone())
}

/// Convert `ParsedTemplate` to `MasterSpec`.
pub fn convert_parsed_master(parsed: &ParsedTemplate) -> Result<MasterSpec> {
    let parsed_master =
        parsed.masters.first().context("Template has no master slides")?;

    let background = parsed_master.background.as_ref().and_then(|bg| match bg {
        ParsedBackground::Solid(rgb) => Some(Background::Solid(rgb_to_model(rgb))),
        ParsedBackground::SchemeRef { .. }
        | ParsedBackground::Gradient { .. }
        | ParsedBackground::Image { .. } => None,
    });

    let theme = &parsed.theme;
    let ctx = ResolutionContext::new(parsed);

    let layouts = parsed_master
        .layouts
        .iter()
        .map(|layout| LayoutSpec {
            name: layout.name.clone(),
            // The keys the Typst package names the placeholders by: a
            // second placeholder of a type is `body_2`, not `body` again.
            placeholders: layout
                .placeholders
                .iter()
                .zip(placeholder_keys(layout))
                .map(|(ph, key)| {
                    let master_style =
                        get_master_style_for_placeholder(&ph.ph_type, ctx.master_styles);
                    let default_style = resolve_placeholder_style_merged(
                        ph.list_style.as_ref(),
                        master_style,
                        theme,
                    );
                    PlaceholderSpec {
                        name: key,
                        ph_type: ph.ph_type.clone(),
                        kind: map_placeholder_type(ph.ph_type.as_deref()),
                        idx: ph.idx,
                        frame: frame_from_rect(frame_to_rect(
                            &ctx.resolve_placeholder_frame(ph),
                        )),
                        default_style,
                        levels: resolve_body_style_levels(ph.list_style.as_ref(), theme)
                            .unwrap_or_default(),
                        inset_left_pt: ph.inset_left_pt,
                        inset_top_pt: ph.inset_top_pt,
                        inset_right_pt: ph.inset_right_pt,
                        inset_bottom_pt: ph.inset_bottom_pt,
                    }
                })
                .collect(),
        })
        .collect();

    Ok(MasterSpec {
        name: parsed_master.name.clone(),
        background,
        fixed: vec![],
        layouts,
        body_style_levels: resolve_body_style_levels(
            parsed_master
                .text_styles
                .as_ref()
                .and_then(|styles| styles.body_style.as_ref()),
            theme,
        ),
    })
}

/// Convert `ParsedTheme` to `ThemeSpec`.
pub fn convert_parsed_theme(parsed: &ParsedTheme) -> ThemeSpec {
    let color_scheme = ColorSchemeSpec {
        dk1: rgb_to_model(&parsed.color_scheme.dk1),
        lt1: rgb_to_model(&parsed.color_scheme.lt1),
        dk2: rgb_to_model(&parsed.color_scheme.dk2),
        lt2: rgb_to_model(&parsed.color_scheme.lt2),
        accent1: rgb_to_model(&parsed.color_scheme.accent1),
        accent2: rgb_to_model(&parsed.color_scheme.accent2),
        accent3: rgb_to_model(&parsed.color_scheme.accent3),
        accent4: rgb_to_model(&parsed.color_scheme.accent4),
        accent5: rgb_to_model(&parsed.color_scheme.accent5),
        accent6: rgb_to_model(&parsed.color_scheme.accent6),
        hlink: rgb_to_model(&parsed.color_scheme.hlink),
        fol_hlink: rgb_to_model(&parsed.color_scheme.fol_hlink),
    };

    ThemeSpec {
        name: parsed.name.clone(),
        major_font: parsed.font_scheme.major_latin.clone(),
        minor_font: parsed.font_scheme.minor_latin.clone(),
        color_scheme: Some(color_scheme),
        raw_theme_xml: parsed.raw_xml.clone(),
    }
}

/// Map placeholder type string to `PlaceholderKind` enum.
pub fn map_placeholder_type(ph_type: Option<&str>) -> PlaceholderKind {
    match ph_type.map(str::to_lowercase).as_deref() {
        Some("title" | "ctrtitle") => PlaceholderKind::Title,
        Some("body") => PlaceholderKind::Body,
        Some("subtitle") => PlaceholderKind::Subtitle,
        Some("pic" | "picture") => PlaceholderKind::Picture,
        Some("tbl" | "table") => PlaceholderKind::Table,
        Some("ftr") => PlaceholderKind::Ftr,
        Some("dt") => PlaceholderKind::Dt,
        Some("sldnum") => PlaceholderKind::SldNum,
        None => PlaceholderKind::Content,
        Some(other) => PlaceholderKind::Custom(other.to_string()),
    }
}

/// Resolve placeholder styling by merging layout lstStyle with master txStyles.
pub fn resolve_placeholder_style_merged(
    layout_style: Option<&PlaceholderListStyle>,
    master_style: Option<&PlaceholderParaStyle>,
    theme: &template::ParsedTheme,
) -> Option<PlaceholderDefaultStyle> {
    let layout_level = layout_style.and_then(|lst| lst.levels.first());
    let master_level = master_style;

    if layout_level.is_none() && master_level.is_none() {
        return None;
    }

    let layout_run = layout_level.map(|l| &l.def_run);
    let master_run = master_level.map(|l| &l.def_run);

    let font = layout_run
        .and_then(|r| resolve_font(r.font_scheme.as_ref(), r.font.as_deref(), theme))
        .or_else(|| {
            let r = master_run?;
            resolve_font(r.font_scheme.as_ref(), r.font.as_deref(), theme)
        });

    let size_pt = layout_run
        .and_then(|r| r.size_hundredths)
        .or_else(|| {
            let r = master_run?;
            r.size_hundredths
        })
        .map(|h| f64::from(h) / 100.0);

    let bold = layout_run.and_then(|r| r.bold).or_else(|| {
        let r = master_run?;
        r.bold
    });

    let italic = layout_run.and_then(|r| r.italic).or_else(|| {
        let r = master_run?;
        r.italic
    });

    let color = layout_run
        .and_then(|r| resolve_color(r.color.as_ref(), &theme.color_scheme))
        .or_else(|| {
            let r = master_run?;
            resolve_color(r.color.as_ref(), &theme.color_scheme)
        });

    let align = layout_level
        .and_then(|l| l.align.as_deref())
        .or_else(|| {
            let l = master_level?;
            l.align.as_deref()
        })
        .map(parse_alignment);

    let bullet_char = layout_level.and_then(|l| l.bullet_char).or_else(|| {
        let l = master_level?;
        l.bullet_char
    });

    let bullet_font = layout_level.and_then(|l| l.bullet_font.clone()).or_else(|| {
        let l = master_level?;
        l.bullet_font.clone()
    });

    let bullet_auto_num =
        layout_level.and_then(|l| l.bullet_auto_num.clone()).or_else(|| {
            let l = master_level?;
            l.bullet_auto_num.clone()
        });

    Some(PlaceholderDefaultStyle {
        font,
        size_pt,
        bold,
        italic,
        color,
        align,
        bullet_char,
        bullet_font,
        bullet_auto_num,
    })
}

/// Resolve font scheme reference to actual font name.
pub fn resolve_font(
    font_scheme: Option<&FontSchemeRef>,
    direct_font: Option<&str>,
    theme: &template::ParsedTheme,
) -> Option<String> {
    font_scheme.map_or_else(
        || direct_font.map(std::string::ToString::to_string),
        |scheme_ref| match scheme_ref {
            FontSchemeRef::Major => Some(theme.font_scheme.major_latin.clone()),
            FontSchemeRef::Minor => Some(theme.font_scheme.minor_latin.clone()),
        },
    )
}

/// Resolve color to RGB (theme scheme colors resolved via `ColorScheme`).
///
/// Scheme names are resolved through the shared parser-core
/// [`resolve_scheme_color_in`] table, so the template path supports the exact
/// same names and aliases (including `phClr` and `fol-hlink`) as the
/// CBOR/template-data path.
pub fn resolve_color(
    color: Option<&PlaceholderColor>,
    color_scheme: &ColorScheme,
) -> Option<Rgb> {
    match color? {
        PlaceholderColor::Rgb(rgb) => Some(rgb_to_model(rgb)),
        PlaceholderColor::Scheme(name, mods) => {
            resolve_scheme_color_in(name, color_scheme)
                .map(|rgb| rgb_to_model(&apply_color_modifiers(rgb, mods)))
        }
    }
}

const fn frame_from_rect(bounds: ModelRect) -> crate::output::pptx::Frame {
    crate::output::pptx::Frame {
        x_pt: bounds.origin.x_pt,
        y_pt: bounds.origin.y_pt,
        w_pt: bounds.size.w_pt,
        h_pt: bounds.size.h_pt,
    }
}

/// Parse alignment string to `ParaAlign` enum.
pub fn parse_alignment(algn: &str) -> ParaAlign {
    match algn {
        "ctr" => ParaAlign::Center,
        "r" => ParaAlign::Right,
        "just" => ParaAlign::Justify,
        _ => ParaAlign::Left,
    }
}

/// Resolve all body-style levels from the master `<p:txStyles><p:bodyStyle>`.
pub fn resolve_body_style_levels(
    body_style: Option<&PlaceholderListStyle>,
    theme: &template::ParsedTheme,
) -> Option<Vec<BodyLevelStyle>> {
    let list_style = body_style?;
    if list_style.levels.is_empty() {
        return None;
    }

    Some(
        list_style
            .levels
            .iter()
            .map(|level| BodyLevelStyle {
                font: resolve_font(
                    level.def_run.font_scheme.as_ref(),
                    level.def_run.font.as_deref(),
                    theme,
                ),
                size_pt: level.def_run.size_hundredths.map(|h| f64::from(h) / 100.0),
                bold: level.def_run.bold,
                italic: level.def_run.italic,
                color: resolve_color(level.def_run.color.as_ref(), &theme.color_scheme),
                align: level.align.as_deref().map(parse_alignment),
                bullet_char: level.bullet_char,
                bullet_font: level.bullet_font.clone(),
                bullet_auto_num: level.bullet_auto_num.clone(),
                bullet_none: level.bullet_none,
                mar_l_emu: level.mar_l_emu,
                indent_emu: level.indent_emu,
                space_before_pt: level.space_before_pt,
                space_after_pt: level.space_after_pt,
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// Pre-loaded template artifacts
// ---------------------------------------------------------------------------

/// Pre-loaded template artifacts, allowing callers to load once and pass
/// to both the planner (via [`crate::model::TemplateContext`]) and the
/// deck builder.
pub struct TemplateArtifacts {
    pub master: MasterSpec,
    pub template_source: Option<TemplateSource>,
    pub theme: ThemeSpec,
    pub template_size: Option<Size>,
    /// What of the template the deck doesn't carry, one line each: layouts
    /// that can't be read, relationships to parts the deck doesn't have.
    pub notes: Vec<String>,
}

impl TemplateArtifacts {
    /// Load template artifacts from build options, or create defaults.
    pub fn load(opts: &DeckBuildOptions, default_size: Size) -> Result<Self> {
        let (master, template_source, theme, template_size) =
            load_master_and_theme(opts, default_size)?;
        Ok(Self {
            master,
            template_source,
            theme,
            template_size,
            notes: Vec::new(),
        })
    }

    /// Read a `.potx` or `.pptx` template file's bytes: its master and
    /// layouts, theme and slide size, and the raw parts the writer copies
    /// into the deck as they are.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let parsed = template::parse_template_from_bytes(bytes)
            .map_err(|e| anyhow::anyhow!("Failed to parse template: {e}"))?;

        let passthrough_raw = template::parse_template_passthrough_from_bytes(bytes)
            .map_err(|e| {
                anyhow::anyhow!("Failed to parse template passthrough data: {e}")
            })?;
        let default_layout = default_layout_file(&passthrough_raw.layout_xmls);
        let parsed_layouts = parsed.masters.first().map(|m| m.layouts.as_slice());
        let layout_files = parsed_layouts
            .unwrap_or_default()
            .iter()
            .map(|l| l.part.clone())
            .collect();
        let mut notes: Vec<String> = parsed
            .masters
            .first()
            .map(|m| m.skipped_layouts.clone())
            .unwrap_or_default();
        notes.extend(passthrough_raw.dropped);
        let passthrough = TemplatePassthrough {
            theme_xml: passthrough_raw.theme_xml,
            master_xml: passthrough_raw.master_xml,
            master_rels: passthrough_raw.master_rels,
            layout_xmls: passthrough_raw.layout_xmls,
            layout_rels: passthrough_raw.layout_rels,
            media_files: passthrough_raw.media_files,
            tags_files: passthrough_raw.tags_files,
            table_styles_xml: passthrough_raw.table_styles_xml,
            default_table_style_id: passthrough_raw.default_table_style_id,
            default_layout,
            layout_files,
            extra_parts: passthrough_raw.extra_parts,
            extra_content_types: passthrough_raw.extra_content_types,
        };
        let master = convert_parsed_master(&parsed)?;
        let theme = ThemeSpec {
            raw_theme_xml: Some(passthrough.theme_xml.clone()),
            ..convert_parsed_theme(&parsed.theme)
        };
        let template_size = parsed.slide_size.map(|(w, h)| Size { w_pt: w, h_pt: h });
        debug!("Template loaded in passthrough mode (size: {:?})", template_size);
        Ok(Self {
            master,
            template_source: Some(TemplateSource::Passthrough(Box::new(passthrough))),
            theme,
            template_size,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use pptx_parser_core::{
        ColorModifiers, ColorScheme, FontScheme, ParsedLayout, ParsedMaster,
        ParsedPlaceholder, ParsedTemplate, ParsedTheme, Rgb as ParserRgb,
    };

    #[test]
    fn default_layout_is_the_blank_one() {
        let layout = |kind: &str, phs: &[&str]| {
            let phs: String = phs
                .iter()
                .map(|ph| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="x"/><p:cNvSpPr/><p:nvPr><p:ph type="{ph}"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#))
                .collect();
            format!(
                r#"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="{kind}"><p:cSld name="{kind}"><p:spTree>{phs}</p:spTree></p:cSld></p:sldLayout>"#
            )
        };
        let files = |layouts: &[String]| -> Vec<(String, String)> {
            layouts
                .iter()
                .enumerate()
                .map(|(i, xml)| (format!("slideLayout{}.xml", i + 1), xml.clone()))
                .collect()
        };
        let title = layout("title", &["ctrTitle", "subTitle"]);
        let footer_only = layout("titleOnly", &["dt", "ftr", "sldNum"]);
        let blank = layout("blank", &["sldNum"]);
        assert_eq!(
            default_layout_file(&files(&[title.clone(), footer_only.clone(), blank])),
            Some("slideLayout3.xml".to_string())
        );
        assert_eq!(
            default_layout_file(&files(&[title.clone(), footer_only])),
            Some("slideLayout2.xml".to_string())
        );
        assert_eq!(default_layout_file(&files(&[title])), None);
    }

    #[test]
    fn resolve_color_applies_scheme_color_modifiers() {
        let color_scheme =
            ColorScheme { accent1: ParserRgb(0, 0, 0), ..Default::default() };
        let color = PlaceholderColor::Scheme(
            "accent1".to_string(),
            ColorModifiers {
                tint: Some(40000),
                lum_mod: Some(75000),
                ..ColorModifiers::default()
            },
        );

        // tint 40000 retains 40% of black in linear sRGB (lin 0.0 -> 0.6,
        // back to sRGB 0.797738), then lumMod 75% scales HSL lightness to
        // 0.598303 -> 153 (retained-fraction direction,
        // linear-sRGB tint curve).
        assert_eq!(
            resolve_color(Some(&color), &color_scheme),
            Some(Rgb { r: 153, g: 153, b: 153 })
        );
    }

    #[test]
    fn resolve_color_applies_shade_and_lum_off_scheme_color_modifiers() {
        let color_scheme = ColorScheme {
            accent1: ParserRgb(100, 100, 100),
            accent2: ParserRgb(0, 0, 0),
            ..Default::default()
        };
        let shaded = PlaceholderColor::Scheme(
            "accent1".to_string(),
            ColorModifiers { shade: Some(40000), ..ColorModifiers::default() },
        );
        let lum_offset = PlaceholderColor::Scheme(
            "accent2".to_string(),
            ColorModifiers { lum_off: Some(35000), ..ColorModifiers::default() },
        );

        // shade 40000 retains 40% in linear sRGB: lin(100/255) = 0.128438
        // -> 0.051375 -> sRGB 0.250247 -> 64.
        assert_eq!(
            resolve_color(Some(&shaded), &color_scheme),
            Some(Rgb { r: 64, g: 64, b: 64 })
        );
        assert_eq!(
            resolve_color(Some(&lum_offset), &color_scheme),
            Some(Rgb { r: 89, g: 89, b: 89 })
        );
    }

    /// Regression: the template path resolves scheme names via the
    /// shared parser-core table, so every name and alias that table supports —
    /// including `phClr` (-> accent1) and the kebab-case `fol-hlink` alias,
    /// which the old private table silently dropped — must resolve here too.
    #[test]
    fn resolve_color_resolves_all_scheme_names_and_aliases() {
        // Grayscale sentinels: `apply_color_modifiers` round-trips
        // RGB -> HSL -> RGB even with default (empty) modifiers, and grayscale
        // survives that round-trip exactly, so assertions can be exact.
        let color_scheme = ColorScheme {
            dk1: ParserRgb(10, 10, 10),
            lt1: ParserRgb(20, 20, 20),
            dk2: ParserRgb(30, 30, 30),
            lt2: ParserRgb(40, 40, 40),
            accent1: ParserRgb(50, 50, 50),
            accent2: ParserRgb(60, 60, 60),
            accent3: ParserRgb(70, 70, 70),
            accent4: ParserRgb(80, 80, 80),
            accent5: ParserRgb(90, 90, 90),
            accent6: ParserRgb(100, 100, 100),
            hlink: ParserRgb(110, 110, 110),
            fol_hlink: ParserRgb(120, 120, 120),
        };

        let cases = [
            ("dk1", 10),
            ("tx1", 10),
            ("lt1", 20),
            ("bg1", 20),
            ("dk2", 30),
            ("tx2", 30),
            ("lt2", 40),
            ("bg2", 40),
            ("accent1", 50),
            // phClr maps to accent1, mirroring the shared resolver contract
            // (codegen's `scheme_color_to_theme_var` mapping).
            ("phClr", 50),
            ("accent2", 60),
            ("accent3", 70),
            ("accent4", 80),
            ("accent5", 90),
            ("accent6", 100),
            ("hlink", 110),
            ("folHlink", 120),
            // Kebab-case alias produced by the direct PDF path.
            ("fol-hlink", 120),
        ];

        for (name, v) in cases {
            let color =
                PlaceholderColor::Scheme(name.to_string(), ColorModifiers::default());
            assert_eq!(
                resolve_color(Some(&color), &color_scheme),
                Some(Rgb { r: v, g: v, b: v }),
                "scheme name {name:?} did not resolve to sentinel {v}",
            );
        }

        // Unknown names still fall through to None.
        let unknown = PlaceholderColor::Scheme(
            "noSuchScheme".to_string(),
            ColorModifiers::default(),
        );
        assert_eq!(resolve_color(Some(&unknown), &color_scheme), None);
    }

    #[allow(clippy::too_many_lines)]
    #[test]
    fn convert_parsed_master_inherits_empty_layout_placeholder_frames_from_master() {
        let parsed = ParsedTemplate {
            theme: ParsedTheme {
                name: "Test".to_string(),
                color_scheme: ColorScheme::default(),
                font_scheme: FontScheme::default(),
                raw_xml: None,
            },
            masters: vec![ParsedMaster {
                name: "Master".to_string(),
                background: None,
                layouts: vec![ParsedLayout {
                    name: "Two Content".to_string(),
                    layout_type: "twoObj".to_string(),
                    placeholders: vec![
                        ParsedPlaceholder {
                            ph_type: Some("title".to_string()),
                            idx: 0,
                            frame: pptx_parser_core::Frame::default(),
                            list_style: None,
                            color: None,
                            inset_left_pt: 0.0,
                            inset_top_pt: 0.0,
                            inset_right_pt: 0.0,
                            inset_bottom_pt: 0.0,
                            vertical_anchor: None,
                        },
                        ParsedPlaceholder {
                            ph_type: Some("ftr".to_string()),
                            idx: 11,
                            frame: pptx_parser_core::Frame::default(),
                            list_style: None,
                            color: None,
                            inset_left_pt: 0.0,
                            inset_top_pt: 0.0,
                            inset_right_pt: 0.0,
                            inset_bottom_pt: 0.0,
                            vertical_anchor: None,
                        },
                    ],
                    fixed_shapes: Vec::new(),
                    background: None,
                    media_rels: HashMap::new(),
                    show_footer: true,
                    part: String::new(),
                }],
                skipped_layouts: Vec::new(),
                text_styles: None,
                fixed_shapes: Vec::new(),
                footer: None,
                media_rels: HashMap::new(),
                placeholders: vec![
                    ParsedPlaceholder {
                        ph_type: Some("title".to_string()),
                        idx: 0,
                        frame: pptx_parser_core::Frame {
                            x_pt: 24.63,
                            y_pt: 52.5,
                            w_pt: 500.0,
                            h_pt: 50.0,
                        },
                        list_style: None,
                        color: None,
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                        vertical_anchor: None,
                    },
                    ParsedPlaceholder {
                        ph_type: Some("ftr".to_string()),
                        idx: 11,
                        frame: pptx_parser_core::Frame {
                            x_pt: 50.0,
                            y_pt: 490.0,
                            w_pt: 240.0,
                            h_pt: 20.0,
                        },
                        list_style: None,
                        color: None,
                        inset_left_pt: 0.0,
                        inset_top_pt: 0.0,
                        inset_right_pt: 0.0,
                        inset_bottom_pt: 0.0,
                        vertical_anchor: None,
                    },
                ],
            }],
            media: Vec::new(),
            slide_size: Some((960.0, 540.0)),
            table_styles_xml: None,
            default_table_style_id: None,
        };

        let master =
            convert_parsed_master(&parsed).expect("template conversion should succeed");
        let layout = master
            .layouts
            .iter()
            .find(|layout| layout.name == "Two Content")
            .expect("expected Two Content layout");

        let title = layout
            .placeholders
            .iter()
            .find(|placeholder| placeholder.ph_type.as_deref() == Some("title"))
            .expect("expected title placeholder");
        assert!((title.frame.x_pt - 24.63).abs() < 0.01);
        assert!((title.frame.y_pt - 52.5).abs() < 0.01);
        assert!((title.frame.w_pt - 500.0).abs() < 0.01);
        assert!((title.frame.h_pt - 50.0).abs() < 0.01);

        let footer = layout
            .placeholders
            .iter()
            .find(|placeholder| placeholder.ph_type.as_deref() == Some("ftr"))
            .expect("expected footer placeholder");
        assert!((footer.frame.x_pt - 50.0).abs() < 0.01);
        assert!((footer.frame.y_pt - 490.0).abs() < 0.01);
        assert!((footer.frame.w_pt - 240.0).abs() < 0.01);
        assert!((footer.frame.h_pt - 20.0).abs() < 0.01);
    }
}
