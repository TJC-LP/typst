use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;

use crate::input::builders::template::TemplateArtifacts;
use crate::model::{
    AssetHandle, AssetRef, ChartAssetSource, DeckItem, DeckModel, DeckSlide,
    EmbeddedMedia, PlaceholderContent, Size,
};

use super::payload_types::{ChartData, ExactOoxmlChart, Media};
use super::template_types::{MasterSpec, TemplateSource, ThemeSpec};

/// Template-derived artifacts that accompany a `DeckModel` into PPTX export.
///
/// Every field is `None` when exporting without a template; the
/// `From<TemplateArtifacts>` conversion fills them from a loaded template.
#[derive(Clone, Debug, Default)]
pub struct PreparedTemplateArtifacts {
    /// Slide master (background, fixed shapes, layouts) resolved from the template.
    pub master: Option<MasterSpec>,
    /// Raw template parts (theme, master, layouts, media, tags) for passthrough export.
    pub template_source: Option<TemplateSource>,
    /// Theme fonts and colour scheme resolved from the template.
    pub theme: Option<ThemeSpec>,
    /// Slide size declared by the template's `p:sldSz`, in points; `None` when unknown.
    pub template_size: Option<Size>,
}

impl From<TemplateArtifacts> for PreparedTemplateArtifacts {
    fn from(artifacts: TemplateArtifacts) -> Self {
        let TemplateArtifacts { master, template_source, theme, template_size, .. } =
            artifacts;
        Self {
            master: Some(master),
            template_source,
            theme: Some(theme),
            template_size,
        }
    }
}

/// A `DeckModel` plus everything the PPTX writer needs to emit it as a package.
///
/// Media and chart payloads are resolved once here — from embedded bytes, DSL
/// chart specs, or asset source paths — and keyed by asset handle so the writer
/// can look them up while emitting slides.
#[derive(Clone, Debug, Default)]
pub struct PreparedPptxExport {
    /// The deck being exported.
    pub model: DeckModel,
    /// Template artifacts, or all-`None` defaults when exporting without a template.
    pub template: PreparedTemplateArtifacts,
    /// Image bytes for every picture asset the slides reference.
    pub media_payloads: HashMap<AssetHandle, Media>,
    /// Chart documents for every chart asset the slides reference.
    pub chart_payloads: HashMap<AssetHandle, ChartData>,
}

impl PreparedPptxExport {
    /// Build a prepared export package from a `DeckModel` without template
    /// passthrough artifacts.
    ///
    /// # Errors
    /// Returns an error if staged media or chart payloads cannot be resolved
    /// from the model's asset references and embedded payloads.
    pub fn from_model(model: &DeckModel) -> Result<Self> {
        Self::from_parts(model.clone(), PreparedTemplateArtifacts::default())
    }

    /// Build a prepared export package from a `DeckModel` plus already-loaded
    /// template artifacts.
    ///
    /// # Errors
    /// Returns an error if staged media or chart payloads cannot be resolved
    /// from the model's asset references, embedded payloads, or chart sources.
    pub fn from_parts(
        model: DeckModel,
        template: PreparedTemplateArtifacts,
    ) -> Result<Self> {
        let asset_lookup = asset_lookup(&model);
        let payloads = stage_payloads(&model.slides, &asset_lookup)?;
        Ok(Self {
            model,
            template,
            media_payloads: payloads.media,
            chart_payloads: payloads.charts,
        })
    }
}

#[derive(Default)]
struct StagedPayloads {
    media: HashMap<AssetHandle, Media>,
    charts: HashMap<AssetHandle, ChartData>,
}

fn asset_lookup(model: &DeckModel) -> HashMap<&str, &AssetRef> {
    model
        .assets
        .assets
        .iter()
        .map(|asset| (asset.handle.as_str(), asset))
        .collect()
}

fn stage_payloads(
    slides: &[DeckSlide],
    asset_lookup: &HashMap<&str, &AssetRef>,
) -> Result<StagedPayloads> {
    let mut payloads = StagedPayloads::default();
    for slide in slides {
        stage_slide_payloads(slide, asset_lookup, &mut payloads)?;
    }
    Ok(payloads)
}

fn stage_slide_payloads(
    slide: &DeckSlide,
    asset_lookup: &HashMap<&str, &AssetRef>,
    payloads: &mut StagedPayloads,
) -> Result<()> {
    for fill in &slide.fills {
        stage_placeholder_fill(fill.content.as_ref(), asset_lookup, payloads)?;
    }

    for item in &slide.items {
        stage_item_payloads(item, asset_lookup, payloads)?;
    }

    Ok(())
}

fn stage_placeholder_fill(
    content: Option<&PlaceholderContent>,
    asset_lookup: &HashMap<&str, &AssetRef>,
    payloads: &mut StagedPayloads,
) -> Result<()> {
    let Some(PlaceholderContent::Picture { asset, embedded, .. }) = content else {
        return Ok(());
    };

    stage_media_payload(asset, embedded.as_ref(), asset_lookup, payloads)
}

fn stage_item_payloads(
    item: &DeckItem,
    asset_lookup: &HashMap<&str, &AssetRef>,
    payloads: &mut StagedPayloads,
) -> Result<()> {
    match item {
        DeckItem::TextBox(textbox) => {
            textbox.fallback.as_deref().map_or(Ok(()), |fallback| {
                stage_item_payloads(fallback, asset_lookup, payloads)
            })
        }
        DeckItem::Shape { .. } | DeckItem::Table { .. } => Ok(()),
        DeckItem::Picture { asset, embedded, .. } => {
            stage_media_payload(asset, embedded.as_ref(), asset_lookup, payloads)
        }
        DeckItem::Chart { asset, .. } => {
            stage_chart_payload(asset, asset_lookup, payloads)
        }
        DeckItem::Group { items } => {
            for child in items {
                stage_item_payloads(child, asset_lookup, payloads)?;
            }
            Ok(())
        }
    }
}

fn stage_media_payload(
    asset: &AssetHandle,
    embedded: Option<&EmbeddedMedia>,
    asset_lookup: &HashMap<&str, &AssetRef>,
    payloads: &mut StagedPayloads,
) -> Result<()> {
    if payloads.media.contains_key(asset) {
        return Ok(());
    }

    if let Some(media) = resolve_media_payload(asset, embedded, asset_lookup)? {
        payloads.media.insert(asset.clone(), media);
    }

    Ok(())
}

fn stage_chart_payload(
    asset: &AssetHandle,
    asset_lookup: &HashMap<&str, &AssetRef>,
    payloads: &mut StagedPayloads,
) -> Result<()> {
    if payloads.charts.contains_key(asset) {
        return Ok(());
    }

    if let Some(chart) = resolve_chart_payload(asset, asset_lookup)? {
        payloads.charts.insert(asset.clone(), chart);
    }

    Ok(())
}

fn resolve_media_payload(
    asset: &AssetHandle,
    embedded: Option<&EmbeddedMedia>,
    asset_lookup: &HashMap<&str, &AssetRef>,
) -> Result<Option<Media>> {
    if let Some(embedded) = embedded.or_else(|| {
        asset_lookup
            .get(asset.as_str())
            .and_then(|asset_ref| asset_ref.embedded.as_ref())
    }) {
        return Ok(Some(media_from_embedded(embedded)));
    }

    let Some(source_path) = asset_source_path(asset_lookup, asset) else {
        return Ok(None);
    };

    Ok(Some(media_from_path(source_path)?))
}

fn resolve_chart_payload(
    asset: &AssetHandle,
    asset_lookup: &HashMap<&str, &AssetRef>,
) -> Result<Option<ChartData>> {
    if let Some(ChartAssetSource::Dsl(spec)) = asset_lookup
        .get(asset.as_str())
        .and_then(|asset_ref| asset_ref.chart_source.as_ref())
    {
        let chart = crate::input::chart_builder::build_chart_space(spec)
            .map_err(|err| anyhow::anyhow!("failed to build staged DSL chart: {err}"))?;
        return Ok(Some(ChartData::DrawingMl(Box::new(chart))));
    }

    if let Some(embedded) = asset_lookup
        .get(asset.as_str())
        .and_then(|asset_ref| asset_ref.embedded.as_ref())
    {
        return Ok(Some(ChartData::Ooxml(ExactOoxmlChart::Raw(embedded.bytes.clone()))));
    }

    let Some(source_path) = asset_source_path(asset_lookup, asset) else {
        return Ok(None);
    };

    Ok(Some(chart_from_path(source_path)?))
}

fn asset_source_path<'a>(
    asset_lookup: &'a HashMap<&str, &'a AssetRef>,
    asset: &AssetHandle,
) -> Option<&'a str> {
    asset_lookup
        .get(asset.as_str())
        .and_then(|asset_ref| asset_ref.preferred_source_path())
}

fn media_from_embedded(embedded: &EmbeddedMedia) -> Media {
    media_from_bytes(&embedded.ext, embedded.bytes.clone())
}

fn media_from_path(source_path: &str) -> Result<Media> {
    let bytes = std::fs::read(source_path)
        .with_context(|| format!("Failed to read media asset source: {source_path}"))?;
    let ext = Path::new(source_path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("bin");
    Ok(media_from_bytes(ext, bytes))
}

fn media_from_bytes(ext: &str, bytes: Vec<u8>) -> Media {
    match ext.to_ascii_lowercase().as_str() {
        "png" => Media::Png(bytes),
        "jpg" | "jpeg" => Media::Jpeg(bytes),
        other => Media::Other { ext: other.to_string(), bytes },
    }
}

fn chart_from_path(source_path: &str) -> Result<ChartData> {
    let bytes = std::fs::read(source_path)
        .with_context(|| format!("Failed to read chart asset source: {source_path}"))?;
    Ok(ChartData::Ooxml(ExactOoxmlChart::Raw(bytes)))
}

#[cfg(test)]
mod tests {
    use super::PreparedPptxExport;
    use crate::input::builders::template::TemplateArtifacts;
    use crate::model::Size;

    use super::super::payload_types::{ChartData, ExactOoxmlChart};
    use super::super::template_types::{LayoutSpec, MasterSpec, ThemeSpec};
    use crate::model::{
        AssetHandle, AssetKind, AssetRef, AssetStore, ChartAssetSource, DeckItem,
        DeckModel, DeckSlide, DslChartSeries, DslChartSpec, EmbeddedMedia, Point, Rect,
    };

    #[test]
    fn prepared_export_stages_embedded_media_and_template_artifacts() {
        let model = DeckModel {
            size: crate::model::Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: Some("Title Slide".to_string()),
                notes: None,
                fills: Vec::new(),
                items: vec![DeckItem::Picture {
                    asset: AssetHandle::from("image-1"),
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 10.0, y_pt: 20.0 },
                        crate::model::Size { w_pt: 100.0, h_pt: 50.0 },
                    ),
                    fit: crate::model::ImageFit::Stretch,
                    embedded: Some(EmbeddedMedia {
                        ext: "png".to_string(),
                        bytes: vec![1, 2, 3, 4],
                    }),
                    alt: None,
                    rotation_deg: 0.0,
                }],
            }],
            assets: AssetStore::default(),
            theme: None,
            diagnostics: Vec::new(),
        };
        let artifacts = TemplateArtifacts {
            master: MasterSpec {
                name: "Theme Master".to_string(),
                background: None,
                fixed: Vec::new(),
                layouts: vec![LayoutSpec {
                    name: "Title Slide".to_string(),
                    placeholders: Vec::new(),
                }],
                body_style_levels: None,
            },
            template_source: None,
            theme: ThemeSpec { name: "Theme".to_string(), ..ThemeSpec::default() },
            template_size: Some(Size { w_pt: 1280.0, h_pt: 720.0 }),
            notes: Vec::new(),
        };

        let prepared = PreparedPptxExport::from_parts(model, artifacts.into())
            .expect("prepared export should build");

        assert_eq!(prepared.media_payloads.len(), 1);
        assert!(prepared.media_payloads.contains_key(&AssetHandle::from("image-1")));
        assert_eq!(
            prepared.template.master.as_ref().map(|master| master.name.as_str()),
            Some("Theme Master")
        );
        assert_eq!(
            prepared.template.theme.as_ref().map(|theme| theme.name.as_str()),
            Some("Theme")
        );
        assert_eq!(
            prepared.template.template_size,
            Some(Size { w_pt: 1280.0, h_pt: 720.0 })
        );
    }

    #[test]
    fn prepared_export_stages_exact_chart_from_asset_embedded_bytes() {
        let chart_handle = AssetHandle::from("chart-ooxml-deadbeef");
        let chart_xml = b"<c:chartSpace xmlns:c=\"urn:test\"/>".to_vec();
        let model = DeckModel {
            size: crate::model::Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: None,
                notes: None,
                fills: Vec::new(),
                items: vec![DeckItem::Chart {
                    asset: chart_handle.clone(),
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 0.0, y_pt: 0.0 },
                        crate::model::Size { w_pt: 320.0, h_pt: 180.0 },
                    ),
                }],
            }],
            assets: AssetStore {
                assets: vec![AssetRef {
                    handle: chart_handle.clone(),
                    kind: AssetKind::Chart,
                    source_path: None,
                    resolved_source_path: None,
                    embedded: Some(EmbeddedMedia {
                        ext: "xml".to_string(),
                        bytes: chart_xml.clone(),
                    }),
                    chart_source: None,
                }],
            },
            theme: None,
            diagnostics: Vec::new(),
        };

        let prepared = PreparedPptxExport::from_model(&model)
            .expect("prepared export should stage chart");

        assert_eq!(
            prepared.chart_payloads.get(&chart_handle),
            Some(&ChartData::Ooxml(ExactOoxmlChart::Raw(chart_xml)))
        );
    }

    #[test]
    fn prepared_export_stages_dsl_chart_from_asset_source() {
        let chart_handle = AssetHandle::from("chart-bar-deadbeef");
        let model = DeckModel {
            size: crate::model::Size { w_pt: 960.0, h_pt: 540.0 },
            slides: vec![DeckSlide {
                name: Some("Slide 1".to_string()),
                layout_name: None,
                notes: None,
                fills: Vec::new(),
                items: vec![DeckItem::Chart {
                    asset: chart_handle.clone(),
                    bounds: Rect::from_origin_size(
                        Point { x_pt: 0.0, y_pt: 0.0 },
                        crate::model::Size { w_pt: 320.0, h_pt: 180.0 },
                    ),
                }],
            }],
            assets: AssetStore {
                assets: vec![AssetRef {
                    handle: chart_handle.clone(),
                    kind: AssetKind::Chart,
                    source_path: None,
                    resolved_source_path: None,
                    embedded: None,
                    chart_source: Some(ChartAssetSource::Dsl(DslChartSpec {
                        chart_type: "bar".to_string(),
                        direction: String::new(),
                        grouping: String::new(),
                        series: vec![DslChartSeries {
                            name: "Revenue".to_string(),
                            values: vec![10.0, 20.0],
                            color: None,
                            colors: None,
                        }],
                        categories: vec!["Q1".to_string(), "Q2".to_string()],
                        title: Some("Quarterly".to_string()),
                        width_pt: 320.0,
                        height_pt: 180.0,
                        x_axis_title: None,
                        y_axis_title: None,
                        label_color: None,
                        label_format: None,
                        label_font_size_pt: None,
                        label_position: None,
                        label_number_format: None,
                        y_min: None,
                        y_max: None,
                        y_interval: None,
                        y_number_format: None,
                        legend_position: None,
                        show_labels: true,
                        show_legend: true,
                        show_gridlines: true,
                        ..Default::default()
                    })),
                }],
            },
            theme: None,
            diagnostics: Vec::new(),
        };

        let prepared = PreparedPptxExport::from_model(&model)
            .expect("prepared export should stage chart");

        assert!(matches!(
            prepared.chart_payloads.get(&chart_handle),
            Some(ChartData::DrawingMl(_))
        ));
    }
}
