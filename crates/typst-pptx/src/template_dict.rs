//! A deck template described by a Typst dictionary instead of a template
//! file: its slide size, the master's background, and its layouts with
//! their placeholders' frames and text styles. The deck template attaches
//! the dictionary as `metadata(dictionary)` labelled `pptx:template` when it
//! has no template file. The deck gets a master and layouts built from it:
//! each layout of the dictionary's name, with a placeholder of each name at
//! its frame, in its size, colour and font, and a blank layout after them.
//!
//! What the dictionary says that the master can't carry (fixed shapes, a
//! footer, a background that isn't one colour) stays where the deck
//! template draws it for the PDF preview: its art is then kept.

use typst::foundations::{Dict, Value};

use crate::input::builders::template::TemplateArtifacts;
use crate::model::{ParaAlign, Rgb, Size};
use crate::output::pptx::{
    Background, Frame, LayoutSpec, MasterSpec, PlaceholderDefaultStyle, PlaceholderKind,
    PlaceholderSpec, ThemeSpec,
};
use crate::style;

/// A dictionary template, read.
pub(crate) struct DictTemplate {
    pub artifacts: TemplateArtifacts,
    /// Whether the master and layouts carry all the art the deck template
    /// draws, so it can be left out of the slides.
    pub carries_art: bool,
}

/// Reads a dictionary template. `Err` says what it lacks.
pub(crate) fn read(dict: &Dict) -> Result<DictTemplate, String> {
    let length = |d: &Dict, key: &str| match d.get(key) {
        Ok(Value::Length(l)) => Some(l.abs.to_pt()),
        Ok(Value::Int(i)) => Some(*i as f64),
        Ok(Value::Float(f)) => Some(*f),
        _ => None,
    };
    let size = Size {
        w_pt: length(dict, "slide-width").unwrap_or(960.0),
        h_pt: length(dict, "slide-height").unwrap_or(540.0),
    };
    let empty = Dict::new();
    let master = match dict.get("master") {
        Ok(Value::Dict(m)) => m,
        _ => &empty,
    };
    let mut carries_art = has_none(master, "fixed-shapes") && is_none(master, "footer");
    let background = match master.get("background") {
        Ok(Value::None) | Err(_) => None,
        Ok(Value::Dict(bg)) => match (bg.get("type"), bg.get("fill")) {
            (Ok(Value::Str(kind)), Ok(fill)) if kind.as_str() == "solid" => {
                let rgb = color(fill);
                carries_art &= rgb.is_some();
                rgb.map(Background::Solid)
            }
            _ => {
                carries_art = false;
                None
            }
        },
        Ok(_) => {
            carries_art = false;
            None
        }
    };

    let mut layouts = vec![];
    if let Ok(Value::Dict(dict_layouts)) = dict.get("layouts") {
        for (name, layout) in dict_layouts {
            let Value::Dict(layout) = layout else {
                return Err(format!("its layout {name:?} isn't a dictionary"));
            };
            carries_art &= has_none(layout, "fixed-shapes");
            let mut placeholders = vec![];
            if let Ok(Value::Dict(phs)) = layout.get("placeholders") {
                for (key, ph) in phs {
                    let Value::Dict(ph) = ph else { continue };
                    let kind = kind(key.as_str(), ph);
                    let idx = if kind == PlaceholderKind::Title {
                        0
                    } else {
                        placeholders
                            .iter()
                            .filter(|p: &&PlaceholderSpec| p.idx > 0)
                            .count() as u32
                            + 1
                    };
                    let (Some(x), Some(y), Some(w), Some(h)) = (
                        length(ph, "x"),
                        length(ph, "y"),
                        length(ph, "w"),
                        length(ph, "h"),
                    ) else {
                        return Err(format!(
                            "its placeholder {key:?} in layout {name:?} has no frame"
                        ));
                    };
                    let inset =
                        |side: &str, default: f64| length(ph, side).unwrap_or(default);
                    placeholders.push(PlaceholderSpec {
                        name: key.to_string(),
                        ph_type: crate::output::ooxml::presentation_ml::ph_type_attr(
                            &kind,
                        )
                        .map(str::to_string),
                        kind,
                        idx,
                        frame: Frame { x_pt: x, y_pt: y, w_pt: w, h_pt: h },
                        default_style: Some(PlaceholderDefaultStyle {
                            font: match ph.get("font") {
                                Ok(Value::Str(font)) => Some(font.to_string()),
                                _ => None,
                            },
                            size_pt: length(ph, "size"),
                            bold: match ph.get("weight") {
                                Ok(Value::Str(w)) => Some(w.as_str() == "bold"),
                                Ok(Value::Int(w)) => Some(*w >= 600),
                                _ => None,
                            },
                            italic: match ph.get("italic") {
                                Ok(Value::Bool(i)) => Some(*i),
                                _ => None,
                            },
                            color: ph.get("fill").ok().and_then(color),
                            align: match ph.get("align") {
                                Ok(Value::Str(a)) => match a.as_str() {
                                    "ctr" | "center" => Some(ParaAlign::Center),
                                    "r" | "right" => Some(ParaAlign::Right),
                                    "l" | "left" => Some(ParaAlign::Left),
                                    _ => None,
                                },
                                _ => None,
                            },
                            ..PlaceholderDefaultStyle::default()
                        }),
                        levels: vec![],
                        inset_left_pt: inset("inset-left", 7.2),
                        inset_top_pt: inset("inset-top", 3.6),
                        inset_right_pt: inset("inset-right", 7.2),
                        inset_bottom_pt: inset("inset-bottom", 3.6),
                    });
                }
            }
            layouts.push(LayoutSpec { name: name.to_string(), placeholders });
        }
    }
    if layouts.is_empty() {
        return Err("it has no layouts".into());
    }
    layouts.push(LayoutSpec { name: "Blank".into(), placeholders: vec![] });

    Ok(DictTemplate {
        artifacts: TemplateArtifacts {
            master: MasterSpec {
                name: "Master".into(),
                background,
                fixed: vec![],
                layouts,
                body_style_levels: None,
            },
            template_source: None,
            theme: ThemeSpec::default(),
            template_size: Some(size),
            notes: Vec::new(),
        },
        carries_art,
    })
}

/// A placeholder's kind from its `kind`, else its name: `title`,
/// `subtitle`, `body`, `pic`, `content`, ..., with a `_<n>` suffix for a
/// second one.
fn kind(name: &str, ph: &Dict) -> PlaceholderKind {
    let named = match ph.get("kind") {
        Ok(Value::Str(kind)) => kind.to_string(),
        _ => name.to_string(),
    };
    let base = named
        .rsplit_once('_')
        .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
        .map_or(named.as_str(), |(base, _)| base);
    match base.to_ascii_lowercase().as_str() {
        "title" | "ctrtitle" => PlaceholderKind::Title,
        "subtitle" => PlaceholderKind::Subtitle,
        "pic" | "picture" => PlaceholderKind::Picture,
        "content" | "obj" => PlaceholderKind::Content,
        "tbl" | "table" => PlaceholderKind::Table,
        "dt" | "date" => PlaceholderKind::Dt,
        "ftr" | "footer" => PlaceholderKind::Ftr,
        "sldnum" | "slide-number" => PlaceholderKind::SldNum,
        _ => PlaceholderKind::Body,
    }
}

/// A colour value (or a `#rrggbb` string) in sRGB.
fn color(value: &Value) -> Option<Rgb> {
    match value {
        Value::Color(c) => Some(style::rgba(c).0),
        Value::Str(s) => {
            let hex = s.as_str().strip_prefix('#')?;
            let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6)?;
            Some(Rgb { r: (n >> 16) as u8, g: (n >> 8) as u8, b: n as u8 })
        }
        _ => None,
    }
}

fn is_none(d: &Dict, key: &str) -> bool {
    matches!(d.get(key), Ok(Value::None) | Err(_))
}

/// Whether the field is missing, `none` or an empty array.
fn has_none(d: &Dict, key: &str) -> bool {
    match d.get(key) {
        Ok(Value::Array(a)) => a.is_empty(),
        Ok(Value::None) | Err(_) => true,
        _ => false,
    }
}
