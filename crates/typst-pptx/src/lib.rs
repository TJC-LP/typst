//! typst-pptx: exports typst's laid-out pages to `PowerPoint`.
//!
//! Shaped like typst-pdf: a compiled [`PagedDocument`] and options in, the
//! file's bytes out. The pages are read through typst's public types only:
//! the frames and the tags realization leaves in them. Each page becomes a
//! slide. Its text goes into text boxes at its laid-out position: one for
//! each frame's paragraphs, list and direct text box (a `place` labelled
//! `pptx:slide:<page>:dtb:<index>:<fields>`, see `direct`), each paragraph
//! where typst set it. `PowerPoint` wraps the lines, at the column typst
//! wrapped them at; real bullets at the list's level, and each run in the
//! face, size, style and colour typst drew (the face named as `PowerPoint`
//! names it: Arial Black and Arial Narrow are families of their own; typst's
//! own default faces not named, so `PowerPoint` uses the deck's). Shapes
//! and images become shapes and pictures where the [deck model](model) has
//! them, and pictures drawn by typst-render where it doesn't. The writer
//! ([`export_deck_model`]) writes the file.
//!
//! A deck template can attach its `.potx` or `.pptx` file to the document as
//! `metadata(bytes)` labelled `pptx:template` (see [`template`]). The deck is
//! then written on that template: its master, layouts, theme and slide size,
//! copied as they are. Each slide goes on the layout the deck template names
//! with the label `pptx:slide:<page>:layout:<name>`, or on the template's
//! blank layout when it names none (or one the template doesn't have).
//! Template art the deck template draws for the PDF preview (each `place`
//! labelled `pptx:art`: backgrounds, logos, rules) is left out, since the
//! master and layouts supply it.
//!
//! A deck template without a file attaches its dictionary instead,
//! `metadata(dictionary)` under the same label. The deck then gets a master
//! with the dictionary's background and a layout of each of its names, with
//! the dictionary's placeholders at their frames and in their text styles,
//! and a blank layout. Its art is left out when the master carries it all
//! (no fixed shapes or footer, a background of one colour).
//!
//! The deck template also labels where it put each placeholder:
//! `pptx:slide:<page>:ph:<name>` on the placeholder's `place`. On a
//! template, a placeholder's text goes into the layout's placeholder of
//! that name, with its bullet levels, and only the formatting that differs
//! from the template's is written; a placeholder that drew one picture
//! fills the layout's picture or content placeholder, where typst drew it.
//! A placeholder that holds anything else (a table, shapes) stays as typst
//! drew it. Hidden labels `pptx:phb:af=0` and `pptx:phb:as=0` inside a
//! placeholder turn its shrink-on-overflow and the template's list style
//! off.
//!
//! A table becomes a `PowerPoint` table, read off the tags typst's grid
//! layouter puts on each cell: typst's column widths and row heights, each
//! cell's text (which `PowerPoint` wraps again in the cell), fill,
//! alignment and inset, the strokes typst drew along its edges, merged
//! cells for spans, and the header rows. A table that breaks across pages
//! is a table on each slide, with the header rows typst repeats. A table
//! whose cells hold shapes, pictures or another table stays as typst drew
//! it. On a template, a table that is all a labelled placeholder drew goes
//! into the layout's table or content placeholder of that name, where
//! typst drew it. A deck template lays a placeholder's content out on one
//! page, so a long table runs past its placeholder there; in the deck it
//! continues on further slides of the same layout, as many as its rows
//! need, each with the table's header rows and the slide's other
//! placeholders (its title), and what typst drew outside the placeholders
//! on the first. A placeholder's label `pptx:phb:rps=<n>` puts `n` body
//! rows on each slide instead, and `pptx:phb:pg=0` keeps the table on one
//! slide.
//!
//! A chart the deck template draws as a preview picture, labelled
//! `pptx:slide:<page>:chart:<index>:<data>` with the chart's data, becomes
//! a native `PowerPoint` chart where typst drew the preview: bar, line,
//! pie, waterfall and range-bar charts, with their categories, series,
//! titles and colours, data labels, axes, legend and gridlines, and the
//! exact-layout options (plot area, fonts, per-point colours and labels).
//! Options a chart can't carry are left out, and the report says so.
//!
//! An EMF or WMF picture (`PowerPoint`'s vector formats, which typst can't
//! draw) whose preview the deck template labels `pptx:media:<format>`, with
//! the file as `metadata(bytes)` inside the labelled element, becomes a
//! picture of that file, byte for byte, where typst drew the preview (see
//! `media`).
//!
//! What the export knows the deck shows differently from typst is in the
//! [`Report`], including each placeholder that stays as drawn, and each
//! placeholder whose text, at the size the deck writes it, is taller than
//! the placeholder's text area (or, on one line, wider): `PowerPoint` shows
//! it overflowing. [`export`]
//! hands what the deck lost or shows differently to typst's diagnostics as
//! warnings ([`Report::warnings`]).
//!
//! Speaker notes are `metadata((t: "Note", v: text))` labelled `pdfpc`
//! ([`NOTES_LABEL`]), as Polylux's and Touying's `speaker-note` write them
//! for pdfpc's presenter console: the text of each on a page becomes its
//! slide's notes in `PowerPoint`'s Notes pane, a paragraph a line, several
//! on one page joined by a blank line. A slide whose table continues on
//! more slides has its notes on the first.
//!
//! [`PptxOptions::pages`] exports some of the pages, as `typst compile
//! --pages` does for a PDF: each page it selects becomes its slides, in the
//! document's order, with its notes. A link to a page left out keeps its
//! text without the link, and the report says so.
//!
//! A deck template package can stamp its version on the document, a string
//! `metadata` labelled `pptx:package-version`. When it isn't the version
//! this exporter reads its labels as ([`PACKAGE_VERSION`]), the report says
//! so and [`export`] warns.
//!
//! [`verify`] checks an exported deck against the document it came from:
//! the text the pages claim, the package's parts and relationships, shapes
//! painted over content, text in its own fill's colour, and duplicated
//! shape text. The CLI's `typst pptx export` and `typst pptx verify` run it
//! and write its JSON report.
//!
//! ```no_run
//! # fn run(document: &typst_layout::PagedDocument) -> Result<(), typst_pptx::Error> {
//! let pptx = typst_pptx::pptx(document, &typst_pptx::PptxOptions::default())?;
//! std::fs::write("deck.pptx", &pptx.bytes).unwrap();
//! eprint!("{}", pptx.report.summary(3));
//! # Ok(())
//! # }
//! ```

mod chart;
mod deck;
mod direct;
mod fit;
mod math;
mod media;
mod notes;
mod number;
mod pagination;
mod raster;
mod report;
mod style;
mod template_dict;
mod walk;

// The writer and the modules it imports, at the paths it was written against.
#[doc(hidden)]
pub mod core;
mod support;
mod util;

pub mod input;
pub mod model;
pub mod options;
pub mod output;
pub mod verify;

pub use support::diagnostics;

pub use input::DeckBuildOptions;
pub use options::ExportOptions;
pub use output::pptx::export_deck_model;

use std::fmt;
use std::io::Cursor;

use typst::diag::{At, SourceResult, StrResult, Warned};
use typst::ecow::{EcoVec, eco_format};
use typst::foundations::{Bytes, Label, Selector, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::layout::PageRanges;
use typst::syntax::Span;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use crate::input::builders::template::TemplateArtifacts;
use crate::output::pptx::{PreparedPptxExport, export_prepared_deck_model};

pub use crate::model::DeckModel;
pub use crate::report::{
    Impact, Issue, IssueKind, RegionReport, Report, SlideReport, VersionSkew,
};

/// Options for the export.
#[derive(Clone, Debug)]
pub struct PptxOptions {
    /// The timestamp written to `docProps/core.xml`, in RFC 3339. `None`
    /// takes the writer's default: `SOURCE_DATE_EPOCH` when set, else the
    /// clock.
    pub timestamp: Option<String>,
    /// Pixels per pt for what is drawn as a picture (curves, gradients, SVG
    /// images). The default is 192 dpi.
    pub pixel_per_pt: f64,
    /// The pages to export, as `typst compile --pages` selects them for a
    /// PDF; `None` exports every page. Each selected page becomes its
    /// slides, in the document's order. A link to a page left out goes
    /// nowhere, so it is left off, as a link to a page the document doesn't
    /// have is; speaker notes go with their page.
    pub pages: Option<PageRanges>,
}

impl Default for PptxOptions {
    fn default() -> Self {
        Self {
            timestamp: None,
            pixel_per_pt: 192.0 / 72.0,
            pages: None,
        }
    }
}

/// An exported deck: the file's bytes, and what it shows differently from
/// typst.
#[derive(Clone, Debug)]
pub struct Pptx {
    pub bytes: Vec<u8>,
    pub report: Report,
}

/// The writer failed, or the pages to export select no page.
#[derive(Clone, Debug)]
pub struct Error(String);

impl Error {
    /// Writing the deck failed for this reason.
    fn failed(reason: impl fmt::Display) -> Self {
        Self(format!("writing the deck failed: {reason}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The label a deck template puts on the `metadata` that carries its
/// template file's bytes.
pub const TEMPLATE_LABEL: &str = "pptx:template";

/// The label on a speaker note's `metadata`, whose value is a dictionary
/// `(t: "Note", v: text)`: the convention of pdfpc's `.pdfpc` files, which
/// Polylux's and Touying's `speaker-note` follow. Its text becomes the
/// notes of the slide of the page it is on.
pub const NOTES_LABEL: &str = "pdfpc";

/// The label a deck template package puts on the `metadata` that carries
/// its version, a string.
pub const PACKAGE_VERSION_LABEL: &str = "pptx:package-version";

/// The version of the deck template package whose labels this exporter
/// reads. A document stamped with another version gets a warning (see
/// [`Report::package_version`]); one without a stamp gets none, since a
/// document needn't come from a package at all.
///
/// The exporter has no version scheme of its own yet (it is built into
/// typst, whose version says nothing about the labels it reads), so this
/// constant is the one place the expected version is set: change it with
/// the code that reads a new package version's labels. The value is the
/// label contract's version as a package stamps it, not a version of this
/// crate.
pub const PACKAGE_VERSION: &str = "1.0.0-rc11";

/// Exports a laid-out document to a `.pptx` file, on the template the
/// document carries ([`template`]) if it carries one.
pub fn pptx(document: &PagedDocument, options: &PptxOptions) -> Result<Pptx, Error> {
    let (model, report, artifacts) = build(document, options)?;
    let bytes = match artifacts {
        Some(artifacts) => write_on_artifacts(&model, artifacts, options)?,
        None => write(&model, options)?,
    };
    Ok(Pptx { bytes, report })
}

/// The deck model, its report and the template it goes on.
fn build(
    document: &PagedDocument,
    options: &PptxOptions,
) -> Result<(DeckModel, Report, Option<TemplateArtifacts>), Error> {
    let (artifacts, leave_art, why) = template_artifacts(document)?;
    let mut pages = walk::read(
        document,
        options.pixel_per_pt,
        artifacts.is_some(),
        leave_art,
        options.pages.as_ref(),
    );
    if pages.is_empty() {
        let count = document.pages().len();
        return Err(Error(format!(
            "no page to export: --pages selects none of the document's {count} page{}",
            if count == 1 { "" } else { "s" }
        )));
    }
    let mut notes = notes::read(document);
    for page in &mut pages {
        page.notes = notes.remove(&page.number);
    }
    let (model, mut report) =
        deck::build(pages, artifacts.as_ref().map(|a| &a.master), leave_art);
    if let Some(why) = why {
        report.issues.insert(0, Issue::new(1, IssueKind::Template, why));
    }
    if let Some(artifacts) = &artifacts {
        report.issues.splice(
            0..0,
            artifacts
                .notes
                .iter()
                .map(|n| Issue::new(1, IssueKind::Template, n.clone())),
        );
    }
    report.package_version = package_version_skew(document);
    Ok((model, report, artifacts))
}

/// The version the document's template package stamped
/// ([`PACKAGE_VERSION_LABEL`]), when it isn't [`PACKAGE_VERSION`].
fn package_version_skew(document: &PagedDocument) -> Option<VersionSkew> {
    let label = Label::new(PicoStr::intern(PACKAGE_VERSION_LABEL))?;
    let stamped = document
        .introspector()
        .query(&Selector::Label(label))
        .iter()
        .find_map(|content| match &content.to_packed::<MetadataElem>()?.value {
            Value::Str(version) => Some(version.to_string()),
            _ => None,
        })?;
    (stamped != PACKAGE_VERSION)
        .then(|| VersionSkew { stamped, expected: PACKAGE_VERSION.into() })
}

/// The template the document carries ([`template`]), read; whether the
/// art the deck template draws can be left out; and, for a dictionary
/// template, why the deck isn't on it or keeps that art.
#[allow(clippy::type_complexity)]
fn template_artifacts(
    document: &PagedDocument,
) -> Result<(Option<TemplateArtifacts>, bool, Option<String>), Error> {
    if let Some(bytes) = template(document) {
        return Ok((Some(read_template(&bytes)?), true, None));
    }
    let Some(dict) = template_dict(document) else {
        return Ok((None, false, None));
    };
    Ok(match template_dict::read(&dict) {
        Ok(read) => {
            let why = (!read.carries_art).then(|| {
                "the dictionary template's fixed shapes, footer or background aren't one the \
                 master can carry; the slides keep them as typst drew them"
                    .to_string()
            });
            (Some(read.artifacts), read.carries_art, why)
        }
        Err(why) => (
            None,
            false,
            Some(format!(
                "the dictionary template can't be read ({why}); the deck has no layouts"
            )),
        ),
    })
}

/// The dictionary a deck template without a template file attaches
/// instead: the first `metadata` labelled `pptx:template` whose value is a
/// dictionary.
fn template_dict(document: &PagedDocument) -> Option<typst::foundations::Dict> {
    let label = Label::new(PicoStr::intern(TEMPLATE_LABEL))?;
    document
        .introspector()
        .query(&Selector::Label(label))
        .iter()
        .find_map(|content| match &content.to_packed::<MetadataElem>()?.value {
            Value::Dict(dict) => Some(dict.clone()),
            _ => None,
        })
}

fn read_template(bytes: &[u8]) -> Result<TemplateArtifacts, Error> {
    TemplateArtifacts::from_bytes(bytes)
        .map_err(|e| Error::failed(format_args!("reading the template: {e:#}")))
}

/// Exports a laid-out document to a `.pptx` file, for a caller that reports
/// typst's diagnostics: [`pptx`]'s bytes, its error as a diagnostic, and
/// its report as warnings ([`Report::warnings`]). Warnings don't stop the
/// export: the deck is written with what it could carry.
pub fn export(
    document: &PagedDocument,
    options: &PptxOptions,
) -> Warned<SourceResult<Vec<u8>>> {
    match pptx(document, options) {
        Ok(pptx) => Warned {
            output: Ok(pptx.bytes),
            warnings: pptx.report.warnings(),
        },
        Err(err) => {
            let result: StrResult<Vec<u8>> = Err(eco_format!("{err}"));
            Warned {
                output: result.at(Span::detached()),
                warnings: EcoVec::new(),
            }
        }
    }
}

/// Writes a deck model with the writer ([`export_deck_model`]).
pub fn write(model: &DeckModel, options: &PptxOptions) -> Result<Vec<u8>, Error> {
    let mut out = Cursor::new(Vec::new());
    export_deck_model(model, &export_options(options), &mut out)
        .map_err(|e| Error::failed(format_args!("{e:#}")))?;
    Ok(out.into_inner())
}

fn export_options(options: &PptxOptions) -> ExportOptions {
    ExportOptions {
        core_timestamp_iso: options.timestamp.clone(),
        ..ExportOptions::default()
    }
}

/// Writes a deck model on a template: `template` is a `.potx` or `.pptx`
/// file's bytes. The deck gets the template's master, layouts and theme as
/// they are, and its slide size. A slide whose layout the template doesn't
/// have goes on its blank layout.
pub fn write_on_template(
    model: &DeckModel,
    template: &[u8],
    options: &PptxOptions,
) -> Result<Vec<u8>, Error> {
    write_on_artifacts(model, read_template(template)?, options)
}

fn write_on_artifacts(
    model: &DeckModel,
    artifacts: TemplateArtifacts,
    options: &PptxOptions,
) -> Result<Vec<u8>, Error> {
    let mut model = model.clone();
    for slide in &mut model.slides {
        if let Some(name) = &slide.layout_name
            && !artifacts.master.layouts.iter().any(|layout| &layout.name == name)
        {
            tracing::warn!("the template has no layout {name:?}; using its blank layout");
            slide.layout_name = None;
        }
    }
    let package = PreparedPptxExport::from_parts(model, artifacts.into())
        .map_err(|e| Error::failed(format_args!("{e:#}")))?;
    let mut out = Cursor::new(Vec::new());
    export_prepared_deck_model(&package, &export_options(options), &mut out)
        .map_err(|e| Error::failed(format_args!("{e:#}")))?;
    Ok(out.into_inner())
}

/// The template file a deck template attached to the document: the bytes of
/// the first `metadata` labelled `pptx:template` ([`TEMPLATE_LABEL`]).
/// `None` when there is none, or its value isn't bytes.
pub fn template(document: &PagedDocument) -> Option<Bytes> {
    let label = Label::new(PicoStr::intern(TEMPLATE_LABEL))?;
    document
        .introspector()
        .query(&Selector::Label(label))
        .iter()
        .find_map(|content| match &content.to_packed::<MetadataElem>()?.value {
            Value::Bytes(bytes) => Some(bytes.clone()),
            _ => None,
        })
}

/// A text dump of the laid-out pages' frame trees and tags, for debugging.
pub fn dump_frames(document: &PagedDocument) -> String {
    walk::dump(document)
}

/// The deck model [`pptx`] writes, and its report, without writing.
pub fn deck(
    document: &PagedDocument,
    options: &PptxOptions,
) -> Result<(DeckModel, Report), Error> {
    let (model, report, _) = build(document, options)?;
    Ok((model, report))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use typst::diag::{FileError, FileResult};
    use typst::foundations::{Bytes, Datetime, Duration};
    use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
    use typst::text::{Font, FontBook};
    use typst::utils::LazyHash;
    use typst::{Library, LibraryExt, World};

    use super::*;
    use crate::model::{DeckItem, Hyperlink, Paragraph, PlaceholderContent, TextRun};
    use crate::output::pptx::templates::{DEFAULT_MASTER_TEXT_STYLES, theme_xml};

    const NS: &str = concat!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#,
    );
    const REL: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
    const TITLE: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="838200" y="365125"/><a:ext cx="10515600" cy="1325563"/></a:xfrm></p:spPr></p:sp>"#;
    /// A picture placeholder at (100, 400) pt, 200 × 100 pt.
    const PICTURE: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="Picture 4"/><p:cNvSpPr/><p:nvPr><p:ph type="pic" idx="3"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="5080000"/><a:ext cx="2540000" cy="1270000"/></a:xfrm></p:spPr></p:sp>"#;
    /// A 2 × 1 pixel PNG, red then blue.
    const PNG: [u8; 70] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0,
        0, 1, 8, 2, 0, 0, 0, 123, 64, 232, 221, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156,
        99, 248, 207, 0, 4, 255, 1, 7, 0, 1, 255, 226, 35, 158, 89, 0, 0, 0, 0, 73, 69,
        78, 68, 174, 66, 96, 130,
    ];
    /// A content placeholder at (66, 144) pt, 828 × 400 pt.
    const CONTENT: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Content 2"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="838200" y="1828800"/><a:ext cx="10515600" cy="5080000"/></a:xfrm></p:spPr></p:sp>"#;
    const BODIES: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body 2"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="838200" y="1825625"/><a:ext cx="10515600" cy="2000000"/></a:xfrm></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="Body 3"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="838200" y="4000000"/><a:ext cx="10515600" cy="2000000"/></a:xfrm></p:spPr></p:sp>"#;

    /// A small 1280 × 720 pt template: Office's default theme colours and
    /// fonts under the name "Test Theme", a master with a title placeholder,
    /// and four layouts: "Title Slide", "Blank", "Title and Content" with a
    /// title, two body placeholders and a picture placeholder, and "Title
    /// and Object" with a title and a content placeholder.
    fn test_template() -> Vec<u8> {
        zip_parts(&test_template_parts())
    }

    /// A package of these parts.
    fn zip_parts(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, data) in parts {
            zip.start_file(path, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// [`test_template`]'s parts.
    fn test_template_parts() -> Vec<(String, Vec<u8>)> {
        let rels = |items: &[(&str, &str)]| {
            let mut xml = String::from(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
            );
            for (i, (kind, target)) in items.iter().enumerate() {
                xml += &format!(
                    r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{target}"/>"#,
                    i + 1
                );
            }
            xml + "</Relationships>"
        };
        let layout = |kind: &str, name: &str, shapes: &str| {
            format!(
                r#"<p:sldLayout {NS} type="{kind}" preserve="1"><p:cSld name="{name}"><p:spTree>{TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
            )
        };
        let to_master = rels(&[("slideLayout", "../slideMasters/slideMaster1.xml")])
            .replace("/slideLayout\"", "/slideMaster\"");
        let parts = [
            (
                "ppt/presentation.xml",
                format!(
                    r#"<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldSz cx="16256000" cy="9144000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
                ),
            ),
            (
                "ppt/theme/theme1.xml",
                theme_xml().replacen(r#"name="typst-pptx""#, r#"name="Test Theme""#, 1),
            ),
            (
                "ppt/slideMasters/slideMaster1.xml",
                format!(
                    r#"<p:sldMaster {NS}><p:cSld><p:spTree>{TREE}{TITLE}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/><p:sldLayoutId id="2147483651" r:id="rId3"/><p:sldLayoutId id="2147483652" r:id="rId4"/></p:sldLayoutIdLst>{DEFAULT_MASTER_TEXT_STYLES}</p:sldMaster>"#
                ),
            ),
            (
                "ppt/slideMasters/_rels/slideMaster1.xml.rels",
                rels(&[
                    ("slideLayout", "../slideLayouts/slideLayout1.xml"),
                    ("slideLayout", "../slideLayouts/slideLayout2.xml"),
                    ("slideLayout", "../slideLayouts/slideLayout3.xml"),
                    ("slideLayout", "../slideLayouts/slideLayout4.xml"),
                    ("theme", "../theme/theme1.xml"),
                ]),
            ),
            ("ppt/slideLayouts/slideLayout1.xml", layout("title", "Title Slide", TITLE)),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", to_master.clone()),
            ("ppt/slideLayouts/slideLayout2.xml", layout("blank", "Blank", "")),
            ("ppt/slideLayouts/_rels/slideLayout2.xml.rels", to_master.clone()),
            (
                "ppt/slideLayouts/slideLayout3.xml",
                layout("obj", "Title and Content", &format!("{TITLE}{BODIES}{PICTURE}")),
            ),
            ("ppt/slideLayouts/_rels/slideLayout3.xml.rels", to_master.clone()),
            (
                "ppt/slideLayouts/slideLayout4.xml",
                layout("obj", "Title and Object", &format!("{TITLE}{CONTENT}")),
            ),
            ("ppt/slideLayouts/_rels/slideLayout4.xml.rels", to_master),
        ];
        parts
            .into_iter()
            .map(|(path, xml)| (path.to_string(), xml.into_bytes()))
            .collect()
    }

    /// A world with one source file, the files it reads, and typst's own
    /// fonts.
    struct TestWorld {
        main: Source,
        files: Vec<(FileId, Bytes)>,
        library: LazyHash<Library>,
        book: LazyHash<FontBook>,
        fonts: Vec<Font>,
    }

    fn id(path: &str) -> FileId {
        RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap()).intern()
    }

    impl World for TestWorld {
        fn library(&self) -> &LazyHash<Library> {
            &self.library
        }
        fn book(&self) -> &LazyHash<FontBook> {
            &self.book
        }
        fn main(&self) -> FileId {
            self.main.id()
        }
        fn source(&self, id: FileId) -> FileResult<Source> {
            if id == self.main.id() {
                Ok(self.main.clone())
            } else {
                Err(FileError::NotFound(id.vpath().get_without_slash().into()))
            }
        }
        fn file(&self, id: FileId) -> FileResult<Bytes> {
            self.files
                .iter()
                .find(|(file, _)| *file == id)
                .map(|(_, bytes)| bytes.clone())
                .ok_or_else(|| FileError::NotFound(id.vpath().get_without_slash().into()))
        }
        fn font(&self, index: usize) -> Option<Font> {
            self.fonts.get(index).cloned()
        }
        fn today(&self, _: Option<Duration>) -> Option<Datetime> {
            None
        }
    }

    fn compile(text: &str) -> PagedDocument {
        compile_with(text, vec![])
    }

    /// [`compile`] with these files too, before the usual ones of the
    /// same name.
    fn compile_with(text: &str, extra: Vec<(&str, Vec<u8>)>) -> PagedDocument {
        let fonts: Vec<Font> = typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect();
        let mut files: Vec<(FileId, Bytes)> = extra
            .into_iter()
            .map(|(path, data)| (id(path), Bytes::new(data)))
            .collect();
        let world = TestWorld {
            main: Source::new(id("main.typ"), text.into()),
            files: files
                .drain(..)
                .chain([
                    (id("template.potx"), Bytes::new(test_template())),
                    (id("pic.png"), Bytes::new(PNG)),
                    (id("pic.emf"), Bytes::new(crate::media::tests::emf())),
                    (id("pic.wmf"), Bytes::new(crate::media::tests::wmf())),
                ])
                .collect(),
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        };
        typst::compile::<PagedDocument>(&world)
            .output
            .expect("the test document compiles")
    }

    fn part(deck: &[u8], path: &str) -> Option<String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
        let mut file = zip.by_name(path).ok()?;
        let mut xml = String::new();
        file.read_to_string(&mut xml).unwrap();
        Some(xml)
    }

    const SLIDE: &str = "#set page(width: 960pt, height: 540pt)\n#rect(width: 100pt, height: 50pt, fill: blue)\n";

    #[test]
    fn a_deck_on_the_attached_template() {
        let document = compile(&format!(
            "#metadata(read(\"template.potx\", encoding: none)) <pptx:template>\n{SLIDE}"
        ));
        assert_eq!(template(&document).map(|t| t.len()), Some(test_template().len()));
        let deck = pptx(&document, &PptxOptions::default()).unwrap().bytes;

        // The template's slide size, theme, master and layouts.
        let presentation = part(&deck, "ppt/presentation.xml").unwrap();
        assert!(presentation.contains(r#"cx="16256000" cy="9144000""#), "{presentation}");
        assert!(
            part(&deck, "ppt/theme/theme1.xml")
                .unwrap()
                .contains(r#"name="Test Theme""#)
        );
        assert!(
            part(&deck, "ppt/slideMasters/slideMaster1.xml")
                .unwrap()
                .contains("Title 1")
        );
        assert!(
            part(&deck, "ppt/slideLayouts/slideLayout1.xml")
                .unwrap()
                .contains("Title Slide")
        );
        assert!(
            part(&deck, "ppt/slideLayouts/slideLayout2.xml")
                .unwrap()
                .contains(r#"type="blank""#)
        );
        // The slide goes on the blank layout, and gets none of its placeholders.
        let rels = part(&deck, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout2.xml"), "{rels}");
        assert!(!part(&deck, "ppt/slides/slide1.xml").unwrap().contains("<p:ph"));
    }

    /// A page that names its layout and draws a full-page red rectangle as
    /// template art, then its own blue rectangle.
    fn on_layout(layout: &str) -> String {
        format!(
            "#set page(width: 960pt, height: 540pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:{layout}\")]\n\
             #[#place(rect(width: 960pt, height: 540pt, fill: rgb(\"#ff0000\"))) #label(\"pptx:art\")]\n\
             #rect(width: 100pt, height: 50pt, fill: rgb(\"#0000ff\"))\n"
        )
    }

    const TEMPLATE: &str =
        "#metadata(read(\"template.potx\", encoding: none)) <pptx:template>\n";

    #[test]
    fn slides_on_their_layouts_without_template_art() {
        let document = compile(&format!("{TEMPLATE}{}", on_layout("Title Slide")));
        let deck = pptx(&document, &PptxOptions::default()).unwrap().bytes;
        let rels = part(&deck, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout1.xml"), "{rels}");
        // The art is left out, the slide's own drawing stays.
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("FF0000"), "{slide}");
        assert!(slide.contains("0000FF"), "{slide}");

        // A layout the template doesn't have: the blank one.
        let document = compile(&format!("{TEMPLATE}{}", on_layout("Nonexistent")));
        let deck = pptx(&document, &PptxOptions::default()).unwrap().bytes;
        let rels = part(&deck, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout2.xml"), "{rels}");
    }

    #[test]
    fn labels_without_a_template_change_nothing() {
        // No template: no layout, and the art is drawn like anything else.
        let options = PptxOptions {
            timestamp: Some("2026-01-01T00:00:00Z".into()),
            ..PptxOptions::default()
        };
        let labelled = pptx(&compile(&on_layout("Title Slide")), &options).unwrap().bytes;
        let slide = part(&labelled, "ppt/slides/slide1.xml").unwrap();
        assert!(slide.contains("FF0000") && slide.contains("0000FF"), "{slide}");
        let plain = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #place(hide(box(width: 1pt, height: 1pt)))\n\
             #place(rect(width: 960pt, height: 540pt, fill: rgb(\"#ff0000\")))\n\
             #rect(width: 100pt, height: 50pt, fill: rgb(\"#0000ff\"))\n",
        );
        assert_eq!(labelled, pptx(&plain, &options).unwrap().bytes);
    }

    /// A slide on "Title and Content" that fills its placeholders the way
    /// the deck template does: each `place`d at the placeholder, in the
    /// placeholder's first-level style (title 44 pt, body 28 pt with •
    /// bullets), and labelled with the placeholder's name. `extra` goes in
    /// the title's placeholder after its text.
    fn filled(title: &str, extra: &str) -> String {
        format!(
            "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Content\")]\n\
             #[#place(dx: 66pt, dy: 29pt, box(width: 300pt, {{set text(size: 44pt); [{title}]; {extra}}})) #label(\"pptx:slide:1:ph:title\")]\n\
             #[#place(dx: 66pt, dy: 144pt, box(width: 828pt, {{set text(size: 28pt); set list(marker: [•]); [\n- First point\n  - Nested #text(size: 20pt)[larger]\n- Second *bold*]}})) #label(\"pptx:slide:1:ph:body\")]\n\
             #[#place(dx: 66pt, dy: 315pt, box(width: 828pt, {{set text(size: 28pt); [Second body]}})) #label(\"pptx:slide:1:ph:body_2\")]\n"
        )
    }

    /// The `p:sp` of the slide's placeholder `ph` (e.g. `type="title"`).
    fn placeholder_shape(slide: &str, ph: &str) -> String {
        let at = slide
            .find(&format!("<p:ph {ph}/>"))
            .unwrap_or_else(|| panic!("{slide}"));
        let start = slide[..at].rfind("<p:sp>").unwrap();
        let end = at + slide[at..].find("</p:sp>").unwrap();
        slide[start..end].to_string()
    }

    fn texts(xml: &str) -> String {
        xml.split("<a:t>")
            .skip(1)
            .map(|t| t.split("</a:t>").next().unwrap())
            .collect()
    }

    #[test]
    fn text_goes_into_the_layouts_placeholders() {
        let document =
            compile(&format!("{TEMPLATE}{}", filled("A title long enough to wrap", "")));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let deck = pptx.bytes;
        let rels = part(&deck, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout3.xml"), "{rels}");
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        // Nothing in text boxes: the layout places it.
        assert!(!slide.contains("TextBox"), "{slide}");
        assert_eq!(pptx.report.slides[0].placeholders, 3);
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Placeholder));

        // The title: one line of text that PowerPoint wraps, no position,
        // shrinks on overflow, in the template's size.
        let title = placeholder_shape(&slide, r#"type="title""#);
        assert_eq!(texts(&title), "A title long enough to wrap");
        assert!(!title.contains("<a:br"), "{title}");
        assert!(
            title.contains("<p:spPr/>") && title.contains("<a:normAutofit/>"),
            "{title}"
        );
        assert!(!title.contains("sz=") && !title.contains("<a:latin"), "{title}");

        // The body: bullets at their levels in the template's bullet; only
        // the larger run's size and the bold run's weight are written.
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert_eq!(texts(&body), "First pointNested largerSecond bold");
        assert!(body.contains(r#"<a:pPr lvl="0"/>"#), "{body}");
        assert!(body.contains(r#"<a:pPr lvl="1"/>"#), "{body}");
        assert!(!body.contains("buChar") && !body.contains("marL"), "{body}");
        assert_eq!(body.matches("sz=").count(), 1, "{body}");
        assert!(body.contains(r#"sz="2000""#), "{body}");
        assert_eq!(body.matches(r#"b="1""#).count(), 1, "{body}");

        // The second body placeholder by its key, `body_2`.
        let second = placeholder_shape(&slide, r#"type="body" idx="2""#);
        assert_eq!(texts(&second), "Second body");
    }

    /// The hidden, placed marker the deck template puts in a placeholder
    /// to set a behaviour switch (`af`: shrink-on-overflow, `as`: the
    /// template's list style) off.
    fn off(key: &str) -> String {
        format!(
            "[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:phb:{key}=0\")]"
        )
    }

    #[test]
    fn shrink_on_overflow_can_be_turned_off() {
        let document = compile(&format!("{TEMPLATE}{}", filled("Title", &off("af"))));
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        let title = placeholder_shape(&slide, r#"type="title""#);
        assert!(!title.contains("normAutofit"), "{title}");
        assert_eq!(texts(&title), "Title");
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert!(body.contains("<a:normAutofit/>"), "{body}");
    }

    #[test]
    fn the_templates_list_style_can_be_turned_off() {
        let marker = off("as");
        let source = filled("Title", "").replace(
            "set list(marker: [•]); [",
            &format!("set list(marker: [•]); {marker}; ["),
        );
        let document = compile(&format!("{TEMPLATE}{source}"));
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        // typst's bullets and indents, still at their levels.
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert_eq!(body.matches(r#"<a:buChar char="•"/>"#).count(), 3, "{body}");
        assert!(body.contains("marL=") && body.contains(r#"lvl="1""#), "{body}");
        assert!(body.contains("<a:normAutofit/>"), "{body}");
        // Only that placeholder.
        let second = placeholder_shape(&slide, r#"type="body" idx="2""#);
        assert!(!second.contains("buChar"), "{second}");
    }

    #[test]
    fn a_run_unlike_the_template_keeps_its_colour() {
        let title = "Plain #text(fill: rgb(\"#ff0000\"))[red]";
        let document = compile(&format!("{TEMPLATE}{}", filled(title, "")));
        let deck = pptx(&document, &PptxOptions::default()).unwrap().bytes;
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        let title = placeholder_shape(&slide, r#"type="title""#);
        assert_eq!(title.matches("<a:solidFill>").count(), 1, "{title}");
        assert!(title.contains(r#"<a:srgbClr val="FF0000"/>"#), "{title}");
    }

    #[test]
    fn a_placeholder_with_a_shape_stays_as_drawn() {
        let document = compile(&format!(
            "{TEMPLATE}{}",
            filled("Boxed", "rect(width: 10pt, height: 10pt, fill: rgb(\"#00ff00\"))")
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains(r#"<p:ph type="title"/>"#), "{slide}");
        assert!(
            slide.contains("<a:t>Boxed</a:t>") && slide.contains("00FF00"),
            "{slide}"
        );
        // The other placeholders are filled.
        assert_eq!(pptx.report.slides[0].placeholders, 2);
        let issue = pptx.report.issues.iter().find(|i| i.kind == IssueKind::Placeholder);
        assert!(
            issue.is_some_and(|i| i.message.contains("\"title\"")),
            "{:?}",
            pptx.report.issues
        );
    }

    #[test]
    fn a_placeholder_the_layout_lacks_stays_as_drawn() {
        let document = compile(&format!(
            "{TEMPLATE}{}",
            filled("Title", "").replace("ph:body_2", "ph:subTitle")
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(
            slide.contains("<a:t>Second body</a:t>") && slide.contains("TextBox"),
            "{slide}"
        );
        assert!(!slide.contains(r#"idx="2""#), "{slide}");
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder
            && i.message.contains("no text placeholder \"subTitle\"")));
    }

    #[test]
    fn without_a_template_placeholder_text_stays_in_text_boxes() {
        let deck = pptx(&compile(&filled("Title", "")), &PptxOptions::default())
            .unwrap()
            .bytes;
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("<p:ph"), "{slide}");
        assert!(slide.contains("<a:t>Second body</a:t>"), "{slide}");
    }

    /// A direct text box as the deck template draws one: `place`d inside
    /// its insets, labelled with its geometry (insets included) and its
    /// switches, holding a list whose second item wraps, and a paragraph.
    fn direct_box(autostyle: u8) -> String {
        format!(
            "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Blank\")]\n\
             #[#place(dx: 107.2pt, dy: 105.2pt, box(width: 385.6pt, height: 191.2pt, {{\
               set text(size: 14pt); set list(marker: [§]); set par(leading: 0.4em)\n\
               [- One\n- A second item long enough that typst wraps it onto another line, and a third\n\n#v(30pt)\nA note]}})) \
               #label(\"pptx:slide:1:dtb:0:x=100.0;y=100.0;w=400.0;h=200.0;fs=14.0;b=0;i=0;c=000000;ta=left;tv=top;f=none;as={autostyle};af=1\")]\n"
        )
    }

    /// The slide's loose text boxes (`p:sp` without a placeholder).
    fn text_boxes(slide: &str) -> Vec<String> {
        slide
            .split("<p:sp>")
            .skip(1)
            .map(|sp| sp.split("</p:sp>").next().unwrap().to_string())
            .filter(|sp| !sp.contains("<p:ph") && sp.contains("<a:t>"))
            .collect()
    }

    #[test]
    fn a_direct_text_box_holds_its_text_where_its_label_puts_it() {
        for text in [direct_box(0), format!("{TEMPLATE}{}", direct_box(1))] {
            let deck = pptx(&compile(&text), &PptxOptions::default()).unwrap().bytes;
            let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
            let boxes = text_boxes(&slide);
            assert_eq!(boxes.len(), 1, "{slide}");
            let tb = &boxes[0];
            // The label's geometry, wrapping, shrinking on overflow.
            assert!(
                tb.contains(r#"<a:off x="1270000" y="1270000"/><a:ext cx="5080000" cy="2540000"/>"#),
                "{tb}"
            );
            assert!(
                tb.contains(r#"<a:bodyPr wrap="square" anchor="t"><a:normAutofit/>"#),
                "{tb}"
            );
            // PowerPoint wraps the second item: no line break in it.
            assert!(!tb.contains("<a:br/>"), "{tb}");
            assert_eq!(tb.matches("<a:p>").count(), 3, "{tb}");
            assert!(texts(tb).contains("wraps it onto another line"), "{tb}");
        }
    }

    #[test]
    fn a_direct_text_box_takes_the_templates_list_style() {
        // On the template, with autostyle: the template's list style and
        // bullets, without typst's marker; the note keeps typst's place.
        let text = format!("{TEMPLATE}{}", direct_box(1));
        let deck = pptx(&compile(&text), &PptxOptions::default()).unwrap().bytes;
        let tb = &text_boxes(&part(&deck, "ppt/slides/slide1.xml").unwrap())[0];
        assert!(tb.contains("<a:lvl1pPr"), "{tb}");
        assert!(!tb.contains(r#"<a:buChar char="§"/>"#), "{tb}");
        assert!(!tb.contains("<a:spcBef>"), "{tb}");
        // Without autostyle: typst's marker, and the space typst left before
        // the note.
        let deck = pptx(
            &compile(&format!("{TEMPLATE}{}", direct_box(0))),
            &PptxOptions::default(),
        )
        .unwrap()
        .bytes;
        let tb = &text_boxes(&part(&deck, "ppt/slides/slide1.xml").unwrap())[0];
        assert!(!tb.contains("<a:lvl1pPr"), "{tb}");
        assert!(tb.contains(r#"<a:buChar char="§"/>"#), "{tb}");
        let note = &tb[tb.rfind("<a:p>").unwrap()..];
        assert!(note.contains("<a:spcBef>") && note.contains("A note"), "{tb}");
    }

    fn body_source() -> &'static str {
        "set list(marker: ([•], [§])); list(list[Nested one][Nested *two*], [Second])"
    }

    #[test]
    fn an_item_holding_only_a_list_has_no_paragraph() {
        // The first item holds only a nested list: its marker is no
        // paragraph of its own, and the nested items keep theirs.
        let body = body_source();
        let source = filled("Title", "").replace(
            "set list(marker: [•]); [\n- First point\n  - Nested #text(size: 20pt)[larger]\n- Second *bold*]",
            body,
        );
        assert!(source.contains(body));
        for text in [source.clone(), format!("{TEMPLATE}{source}")] {
            let slide =
                part(&pptx_bytes(&compile(&text)), "ppt/slides/slide1.xml").unwrap();
            assert!(!slide.contains("<a:t>•</a:t>"), "{slide}");
            assert!(!slide.contains("<a:t>§</a:t>"), "{slide}");
            assert!(texts(&slide).contains("Nested oneNested twoSecond"), "{slide}");
        }
        let slide = part(
            &pptx_bytes(&compile(&format!("{TEMPLATE}{source}"))),
            "ppt/slides/slide1.xml",
        )
        .unwrap();
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert_eq!(body.matches("<a:p>").count(), 3, "{body}");
        assert_eq!(body.matches(r#"<a:pPr lvl="1">"#).count(), 2, "{body}");

        // The same with each marker in a box of its own before the item's
        // body, which a nested list starts on a line below it.
        let boxed = "show list: it => for item in it.children { block(inset: (left: 20pt))[#box(width: 18pt, align(right)[§]) #item.body] }; list(list[Nested one][Nested *two*], [Second])";
        let text = format!("{TEMPLATE}{}", source.replace(body_source(), boxed));
        let slide = part(&pptx_bytes(&compile(&text)), "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("<a:t>§</a:t>"), "{slide}");
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert_eq!(texts(&body), "Nested oneNested twoSecond", "{body}");
    }

    #[test]
    fn an_unmarked_nested_item_keeps_its_indent() {
        // A list without markers, as an agenda draws one, under a wider
        // paragraph: the nested items sit 20 pt further right, in the same
        // text box.
        let deck = pptx_bytes(&compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #set list(marker: none, indent: 20pt, body-indent: 0pt)\n\
             A paragraph wider than any of the list's items below it.\n\n\
             - One\n  - Nested one\n  - Nested two\n- Two\n",
        ));
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        let boxes: Vec<String> =
            text_boxes(&slide).into_iter().filter(|b| b.contains("One")).collect();
        assert_eq!(boxes.len(), 1, "{slide}");
        let paragraphs: Vec<&str> = boxes[0].split("<a:p>").skip(1).collect();
        assert_eq!(paragraphs.len(), 4, "{slide}");
        for (p, indented) in paragraphs.iter().zip([false, true, true, false]) {
            assert_eq!(p.contains(r#"marL="254000""#), indented, "{p}");
            assert!(!p.contains("indent="), "{p}");
        }
    }

    #[test]
    fn letter_spacing_is_kept() {
        let deck = pptx_bytes(&compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #text(size: 8pt, tracking: 1.5pt)[PAGE 2 | CONFIDENTIAL] and plain text\n",
        ));
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        assert_eq!(slide.matches(r#"spc="150""#).count(), 1, "{slide}");
        assert_eq!(slide.matches("spc=").count(), 1, "{slide}");
    }

    #[test]
    fn a_blocks_paragraphs_and_a_lists_items_share_a_text_box() {
        let deck = pptx(
            &compile(
                "#set page(width: 960pt, height: 540pt)\n\
                 #block(width: 300pt)[= Heading\n\nA paragraph long enough that typst wraps it onto a second line in the block.\n\n- One\n- Two]\n\
                 Text on the page\n\n- Three\n- Four\n",
            ),
            &PptxOptions::default(),
        )
        .unwrap()
        .bytes;
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        let boxes = text_boxes(&slide);
        // The heading (a block of its own), the block's paragraph and list,
        // the page's paragraph, its list.
        let paragraphs: Vec<usize> =
            boxes.iter().map(|tb| tb.matches("<a:p>").count()).collect();
        assert_eq!(paragraphs, vec![1, 3, 1, 2], "{slide}");
        assert!(!slide.contains("<a:br/>"), "{slide}");
    }

    /// A slide on "Title and Content" whose placeholder `name` holds
    /// `image`, placed at the picture placeholder's frame as the deck
    /// template places one.
    fn picture_in(name: &str, image: &str) -> String {
        format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Content\")]\n\
             #[#place(dx: 100pt, dy: 400pt, box(width: 200pt, height: 100pt, {image})) #label(\"pptx:slide:1:ph:{name}\")]\n"
        )
    }

    /// The slide's `p:pic`.
    fn picture_shape(slide: &str) -> String {
        let start = slide.find("<p:pic>").unwrap_or_else(|| panic!("{slide}"));
        let end = start + slide[start..].find("</p:pic>").unwrap();
        slide[start..end].to_string()
    }

    #[test]
    fn a_picture_goes_into_its_placeholder() {
        // Filling the frame: the layout's position, the whole picture.
        let document = compile(&picture_in("pic", "image(\"pic.png\", height: 100%)"));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(pic.contains(r#"<p:ph type="pic" idx="3"/>"#), "{pic}");
        assert!(pic.contains("<p:spPr/>") && !pic.contains("srcRect"), "{pic}");
        let rels = part(&pptx.bytes, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        let media = rels.split("../media/").nth(1).unwrap().split('"').next().unwrap();
        assert_eq!(part_bytes(&pptx.bytes, &format!("ppt/media/{media}")), PNG);

        // Half the width: where typst drew it, the top left of the frame.
        let document = compile(&picture_in("pic", "image(\"pic.png\", width: 100pt)"));
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(
            pic.contains(
                r#"<a:off x="1270000" y="5080000"/><a:ext cx="1270000" cy="635000"/>"#
            ),
            "{pic}"
        );
    }

    #[test]
    fn a_cropped_picture_keeps_its_crop() {
        // Twice the frame's width, centred: the frame shows the middle
        // half.
        let document = compile(&picture_in(
            "pic",
            "place(dx: -100pt, image(\"pic.png\", width: 400pt, height: 100pt, fit: \"stretch\"))",
        ));
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(pic.contains("<p:spPr/>"), "{pic}");
        assert!(pic.contains(r#"<a:srcRect l="25000" r="25000"/>"#), "{pic}");
    }

    #[test]
    fn a_picture_in_a_text_placeholder_stays_as_drawn() {
        let document = compile(&picture_in("body", "image(\"pic.png\", height: 100%)"));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(!pic.contains("<p:ph"), "{pic}");
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder
            && i.message.contains("no picture or content placeholder \"body\"")));
    }

    /// An EMF or WMF picture as the deck template draws it: a box at
    /// (100, 400) pt, 200 × 100 pt, holding the file and `preview`, labelled
    /// with the file's format.
    fn media(format: &str, data: &str, preview: &str) -> String {
        format!(
            "#place(dx: 100pt, dy: 400pt)[#box(width: 200pt, height: 100pt)[#metadata({data}) #{preview}] #label(\"pptx:media:{format}\")]\n"
        )
    }

    /// The deck's media parts.
    fn media_parts(deck: &[u8]) -> Vec<String> {
        let zip = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
        zip.file_names()
            .filter(|n| n.starts_with("ppt/media/"))
            .map(String::from)
            .collect()
    }

    #[test]
    fn an_emf_picture_is_written_as_its_file() {
        let document = compile(&format!(
            "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
            media(
                "emf",
                "read(\"pic.emf\", encoding: none)",
                "image(\"pic.png\", width: 100%, height: 100%, fit: \"stretch\")"
            )
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Media));
        assert_eq!(pptx.report.slides[0].pictures, 1);
        // The file, not the preview, where typst drew the preview.
        assert_eq!(media_parts(&pptx.bytes), ["ppt/media/image1.emf"]);
        assert_eq!(
            part_bytes(&pptx.bytes, "ppt/media/image1.emf"),
            crate::media::tests::emf()
        );
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(
            pic.contains(
                r#"<a:off x="1270000" y="5080000"/><a:ext cx="2540000" cy="1270000"/>"#
            ),
            "{pic}"
        );
        let rels = part(&pptx.bytes, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains(r#"Target="../media/image1.emf""#), "{rels}");
        let types = part(&pptx.bytes, "[Content_Types].xml").unwrap();
        assert!(
            types.contains(r#"Extension="emf" ContentType="image/x-emf""#),
            "{types}"
        );
        let warnings =
            crate::output::pptx::validate::validate_pptx(Cursor::new(&pptx.bytes));
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_wmf_picture_replaces_its_placeholder_box() {
        // The box the deck template draws when it can't render the file:
        // a grey rectangle saying what it is. None of it is on the slide.
        let document = compile(&format!(
            "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
            media(
                "wmf",
                "read(\"pic.wmf\", encoding: none)",
                "box(width: 100%, height: 100%, fill: luma(220), stroke: luma(180), align(center + horizon)[pic.wmf])"
            )
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(media_parts(&pptx.bytes), ["ppt/media/image1.wmf"]);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("pic.wmf") && !slide.contains("<p:sp>"), "{slide}");
        assert!(picture_shape(&slide).contains(r#"<a:ext cx="2540000" cy="1270000"/>"#));
        let types = part(&pptx.bytes, "[Content_Types].xml").unwrap();
        assert!(
            types.contains(r#"Extension="wmf" ContentType="image/x-wmf""#),
            "{types}"
        );
    }

    #[test]
    fn an_emf_picture_without_its_file_stays_as_its_preview() {
        let preview = "image(\"pic.png\", width: 100%, height: 100%, fit: \"stretch\")";
        for (format, data) in [
            ("emf", "none"),
            ("emf", "read(\"pic.wmf\", encoding: none)"),
            ("png", "read(\"pic.png\", encoding: none)"),
        ] {
            let document = compile(&format!(
                "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
                media(format, data, preview)
            ));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(
                media_parts(&pptx.bytes),
                ["ppt/media/image1.png"],
                "{format} {data}"
            );
            assert_eq!(part_bytes(&pptx.bytes, "ppt/media/image1.png"), PNG);
            assert!(
                pptx.report.issues.iter().any(|i| i.kind == IssueKind::Media),
                "{format} {data}"
            );
        }
    }

    /// An EMF picture's preview inside `transform`, a `rotate` or `scale`
    /// call taking the preview as its body.
    fn media_in(transform: &str) -> PagedDocument {
        compile(&format!(
            "#set page(width: 1280pt, height: 720pt, margin: 0pt)\n#place(dx: 100pt, dy: 400pt, {transform}[#box(width: 200pt, height: 100pt)[#metadata(read(\"pic.emf\", encoding: none)) #image(\"pic.png\", width: 100%, height: 100%, fit: \"stretch\")] #label(\"pptx:media:emf\")])\n"
        ))
    }

    #[test]
    fn a_rotated_or_reflected_emf_picture_stays_as_its_preview() {
        // The deck's picture has no rotation or flip: drawn upright, it
        // would be wrong, so the preview stays as typst drew it.
        for transform in [
            "rotate(30deg, reflow: true)",
            "rotate(180deg)",
            "scale(x: -100%)",
            "scale(y: -50%)",
        ] {
            let pptx = pptx(&media_in(transform), &PptxOptions::default()).unwrap();
            assert_eq!(media_parts(&pptx.bytes), ["ppt/media/image1.png"], "{transform}");
            let media: Vec<_> = pptx
                .report
                .issues
                .iter()
                .filter(|i| i.kind == IssueKind::Media)
                .collect();
            assert_eq!(media.len(), 1, "{transform}: {:?}", pptx.report.issues);
            assert!(
                media[0].message.contains("rotated, skewed or reflected"),
                "{}",
                media[0].message
            );
        }
    }

    #[test]
    fn a_scaled_emf_picture_is_written_as_its_file() {
        // A plain scale (and the label's element inside it) keeps the
        // picture axis-aligned: the deck has the file, stretched.
        let pptx = pptx(
            &media_in("scale(x: 150%, y: 50%, reflow: true)"),
            &PptxOptions::default(),
        )
        .unwrap();
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Media));
        assert_eq!(media_parts(&pptx.bytes), ["ppt/media/image1.emf"]);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(pic.contains(r#"<a:ext cx="3810000" cy="635000"/>"#), "{pic}");
        assert!(!pic.contains("rot=") && !pic.contains("flip"), "{pic}");
    }

    #[test]
    fn an_emf_picture_goes_into_its_placeholder() {
        let document = compile(&picture_in(
            "pic",
            "[#box(width: 100%, height: 100%)[#metadata(read(\"pic.emf\", encoding: none)) #image(\"pic.png\", width: 100%, height: 100%, fit: \"stretch\")] #label(\"pptx:media:emf\")]",
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let pic = picture_shape(&slide);
        assert!(pic.contains(r#"<p:ph type="pic" idx="3"/>"#), "{pic}");
        assert_eq!(media_parts(&pptx.bytes), ["ppt/media/image1.emf"]);
    }

    fn pptx_bytes(document: &PagedDocument) -> Vec<u8> {
        pptx(document, &PptxOptions::default()).unwrap().bytes
    }

    fn part_bytes(deck: &[u8], path: &str) -> Vec<u8> {
        let mut zip = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
        let mut file = zip.by_name(path).unwrap();
        let mut bytes = vec![];
        file.read_to_end(&mut bytes).unwrap();
        bytes
    }

    /// The slide's `a:tbl`s.
    fn tables(slide: &str) -> Vec<String> {
        slide
            .split("<a:tbl>")
            .skip(1)
            .map(|t| t.split("</a:tbl>").next().unwrap().to_string())
            .collect()
    }

    /// The `w` (columns) or `h` (rows) values of a table's grid, in pt.
    fn tracks(table: &str, tag: &str, attr: &str) -> Vec<f64> {
        table
            .split(&format!("<a:{tag} {attr}=\""))
            .skip(1)
            .map(|t| t.split('"').next().unwrap().parse::<f64>().unwrap() / 12700.0)
            .collect()
    }

    const TABLE: &str = "#set page(width: 400pt, height: 300pt, margin: 20pt)\n\
        #table(columns: (60pt, 1fr), stroke: 0.5pt + rgb(\"#0000ff\"), \
        fill: (x, y) => if y == 0 { rgb(\"#ff0000\") }, align: (left, right), \
        table.header([*Item*], [Value]), \
        [Alpha], [10], \
        table.cell(colspan: 2, align: center)[Total], \
        table.cell(rowspan: 2)[Tall], [20], [30])\n";

    #[test]
    fn a_table_is_a_powerpoint_table() {
        let pptx = pptx(&compile(TABLE), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Table));
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        // The cells' text is in the table, not in text boxes; their fills and
        // strokes are the table's, not shapes.
        assert!(!slide.contains("TextBox") && !slide.contains("<p:sp>"), "{slide}");
        let tables = tables(&slide);
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        assert_eq!(texts(table), "ItemValueAlpha10TotalTall2030");
        // typst's columns and rows.
        let columns = tracks(table, "gridCol", "w");
        assert_eq!(columns.len(), 2);
        assert!((columns[0] - 60.0).abs() < 0.01 && (columns[1] - 300.0).abs() < 0.01);
        assert_eq!(tracks(table, "tr", "h").len(), 5);
        // The header row, its fill and the strokes.
        assert!(table.contains(r#"<a:tblPr firstRow="1"/>"#), "{table}");
        assert_eq!(table.matches(r#"<a:srgbClr val="FF0000"/>"#).count(), 2, "{table}");
        assert!(
            table.contains(r#"<a:lnL w="6350"><a:solidFill><a:srgbClr val="0000FF"/>"#)
        );
        // Spans: the total row's two columns, the tall cell's two rows.
        assert!(table.contains(r#"<a:tc gridSpan="2">"#), "{table}");
        assert!(table.contains(r#"<a:tc hMerge="1">"#), "{table}");
        assert!(table.contains(r#"<a:tc rowSpan="2">"#), "{table}");
        assert!(table.contains(r#"<a:tc vMerge="1">"#), "{table}");
        // Alignment: the value column right, the total centred.
        assert!(table.contains(r#"<a:pPr algn="r""#), "{table}");
        assert!(table.contains(r#"<a:pPr algn="ctr""#), "{table}");
        // typst's 5 pt inset left and right.
        assert!(table.contains(r#"marL="63500" marR="63500""#), "{table}");
    }

    /// The `a:tcPr` of the table's first cell whose `a:tc` tag is `tag`.
    #[test]
    fn a_tables_last_row_ends_at_its_bottom_line() {
        // Rows alike are as tall as each other, the last too: it ends at the
        // line typst drew under it, which it keeps.
        let pptx = pptx_bytes(&compile(
            "#set page(width: 400pt, height: 300pt, margin: 20pt)\n\
             #set text(size: 14pt)\n\
             #table(columns: 2, stroke: 0.5pt + black, [Revenue], [100], [EBITDA], [20], [Margin], [20%])\n",
        ));
        let slide = part(&pptx, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        let rows = tracks(table, "tr", "h");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|h| (h - rows[0]).abs() < 0.05), "{rows:?}");
        let last = table.split("<a:tr ").last().unwrap();
        assert_eq!(
            last.matches(r#"<a:lnB w="6350"><a:solidFill><a:srgbClr val="000000"/>"#)
                .count(),
            2,
            "{last}"
        );
    }

    fn cell_properties(table: &str, tag: &str) -> String {
        let cell = table.split(tag).nth(1).unwrap().split("</a:tc>").next().unwrap();
        cell.split("<a:tcPr").nth(1).unwrap().to_string()
    }

    #[test]
    fn a_merged_cell_holds_all_its_edges() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 3, stroke: 0.5pt + rgb(\"#0000ff\"), \
             table.cell(colspan: 2)[Wide], [C], \
             table.cell(rowspan: 2)[Tall], [B], [C], [B], [C], \
             [A], [B], [C])\n",
        );
        let pptx = pptx_bytes(&document);
        let slide = part(&pptx, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        // The spanning cells carry their right and bottom edges, not only
        // the covered cells along them.
        for tag in [r#"<a:tc gridSpan="2">"#, r#"<a:tc rowSpan="2">"#] {
            let props = cell_properties(table, tag);
            for side in ["lnL", "lnR", "lnT", "lnB"] {
                assert!(
                    props.contains(&format!(
                        r#"<a:{side} w="6350"><a:solidFill><a:srgbClr val="0000FF"/>"#
                    )),
                    "{side} of {tag}: {props}"
                );
            }
        }
        // The covered cells keep the edges they lie on.
        let covered = cell_properties(table, r#"<a:tc hMerge="1">"#);
        assert!(covered.contains("<a:lnR ") && !covered.contains("<a:lnL "), "{covered}");
        let covered = cell_properties(table, r#"<a:tc vMerge="1">"#);
        assert!(covered.contains("<a:lnB ") && !covered.contains("<a:lnT "), "{covered}");
    }

    #[test]
    fn an_unstroked_merged_cell_has_no_right_line() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 3, stroke: none, \
             table.cell(colspan: 3, fill: white)[], [A], [B], [C])\n",
        );
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        let props = cell_properties(&tables(&slide)[0], r#"<a:tc gridSpan="3">"#);
        for side in ["lnL", "lnR", "lnT", "lnB"] {
            assert!(
                props.contains(&format!(r#"<a:{side} w="0"><a:noFill/>"#)),
                "{side}: {props}"
            );
        }
    }

    #[test]
    fn a_table_without_strokes_has_no_lines() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n#table(columns: 2, stroke: none, [A], [B])\n",
        );
        let slide = part(&pptx_bytes(&document), "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        assert_eq!(table.matches(r#"w="0"><a:noFill/>"#).count(), 8, "{table}");
        assert!(!table.contains("</a:lnB><a:solidFill>"), "{table}");
    }

    #[test]
    fn a_table_with_a_shape_in_a_cell_keeps_it_over_the_table() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 2, [A], rect(width: 10pt, height: 10pt, fill: rgb(\"#ff0000\")), \
             image(\"pic.png\", width: 20pt), [B])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Table));
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        assert_eq!(texts(table), "AB");
        // The shape and the picture go after the table, over it.
        let at = slide.find("<a:tbl>").unwrap();
        let shape = slide.find(r#"<a:srgbClr val="FF0000"/>"#).unwrap();
        let picture = slide.find("<p:pic>").unwrap();
        assert!(at < shape && at < picture, "{slide}");
    }

    #[test]
    fn a_table_with_a_shape_beside_a_cells_text_stays_as_drawn() {
        // Text on the shape's line would go under it in the table's cell.
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 2, [A], [B #box(rect(width: 10pt, height: 10pt, fill: red))])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 0);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(tables(&slide).is_empty() && slide.contains("<a:t>A</a:t>"), "{slide}");
        assert!(pptx.report.issues.iter().any(|i| {
            i.kind == IssueKind::Table
                && i.message
                    .contains("a cell holds a shape or a picture beside its text")
        }));
    }

    #[test]
    fn a_table_across_pages_is_a_table_on_each_slide() {
        let rows = (1..=30)
            .map(|i| format!("[Row {i}], [{i}]"))
            .collect::<Vec<_>>()
            .join(", ");
        let document = compile(&format!(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 2, table.header([*Name*], [*N*]), {rows})\n"
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert!(pptx.report.slides.len() >= 2);
        let mut seen = String::new();
        for (i, report) in pptx.report.slides.iter().enumerate() {
            assert_eq!(report.tables, 1);
            let slide =
                part(&pptx.bytes, &format!("ppt/slides/slide{}.xml", i + 1)).unwrap();
            let table = &tables(&slide)[0];
            // Each part repeats the header.
            assert!(texts(table).starts_with("NameN"), "{table}");
            assert!(table.contains("firstRow"), "{table}");
            seen += &texts(table).replace("NameN", "");
        }
        let all: String = (1..=30).map(|i| format!("Row {i}{i}")).collect();
        assert_eq!(seen, all);
    }

    #[test]
    fn a_table_with_gutters_is_a_table_with_gap_tracks() {
        // Each gap is a column or row of its own, as wide or tall as typst
        // left it, with no fill and no lines.
        for (gutter, columns, rows) in [
            ("column-gutter: 10pt", vec![50.0, 10.0, 50.0], 2),
            ("row-gutter: 4pt", vec![50.0, 50.0], 3),
            ("gutter: 1em", vec![50.0, 11.0, 50.0], 3),
        ] {
            let document = compile(&format!(
                "#set page(width: 400pt, height: 300pt)\n\
                 #table(columns: (50pt, 50pt), {gutter}, fill: rgb(\"#ff0000\"), [A], [B], [C], [D])\n"
            ));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.slides[0].tables, 1, "{gutter}");
            assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Table));
            let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
            assert!(!slide.contains("<p:sp>"), "{slide}");
            let table = &tables(&slide)[0];
            assert_eq!(texts(table), "ABCD", "{gutter}");
            let widths = tracks(table, "gridCol", "w");
            assert_eq!(widths.len(), columns.len(), "{gutter}: {widths:?}");
            for (w, c) in widths.iter().zip(&columns) {
                assert!((w - c).abs() < 0.01, "{gutter}: {widths:?}");
            }
            let heights = tracks(table, "tr", "h");
            assert_eq!(heights.len(), rows, "{gutter}: {heights:?}");
            if rows == 3 {
                let gap = if gutter.contains("1em") { 11.0 } else { 4.0 };
                assert!((heights[1] - gap).abs() < 0.01, "{gutter}: {heights:?}");
            }
            // The cells' fills, none in the gaps; a gap's mark is 1 pt, so
            // a row of gaps is as thin as typst drew it.
            assert_eq!(table.matches(r#"<a:srgbClr val="FF0000"/>"#).count(), 4);
            let gaps = columns.len() * rows - 4;
            assert_eq!(
                table.matches(r#"<a:endParaRPr lang="en-US" sz="100""#).count(),
                gaps
            );
            assert_eq!(
                table
                    .matches(r#"<a:tcPr marL="0" marR="0" marT="0" marB="0">"#)
                    .count(),
                gaps,
                "{table}"
            );
        }
        // No gap: no gap tracks.
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n#table(columns: 2, gutter: 0pt, [A], [B])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert_eq!(tracks(&tables(&slide)[0], "gridCol", "w").len(), 2);
    }

    #[test]
    fn a_gap_takes_its_size_from_the_gutter_when_nothing_shows_it() {
        // No fill and no strokes: the gutter set on the table says how wide
        // the gap is, and the right-aligned text stays in its own column.
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: (60pt, 60pt), stroke: none, column-gutter: 2em, \
             row-gutter: (3pt, 6pt), align: right, [A], [B], [C], [D], [E], [F])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        let widths = tracks(table, "gridCol", "w");
        assert_eq!(widths.len(), 3, "{widths:?}");
        assert!((widths[1] - 22.0).abs() < 0.01, "{widths:?}");
        let heights = tracks(table, "tr", "h");
        assert_eq!(heights.len(), 5, "{heights:?}");
        assert!((heights[1] - 3.0).abs() < 0.01 && (heights[3] - 6.0).abs() < 0.01);
    }

    #[test]
    fn a_gutter_whose_size_cant_be_read_keeps_the_table_as_drawn() {
        // A fraction or a ratio, with nothing drawn along it: a cell would
        // take in the gap, and its right-aligned text would move by it.
        for gutter in ["1fr", "5%"] {
            let document = compile(&format!(
                "#set page(width: 960pt, height: 300pt)\n\
                 #table(columns: (150pt, 150pt, 150pt), column-gutter: {gutter}, \
                 stroke: none, align: right, [a], [b], [c])\n"
            ));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.slides[0].tables, 0, "{gutter}");
            assert!(
                pptx.report.issues.iter().any(|i| i.kind == IssueKind::Table
                    && i.message.contains("whose size can't be read")),
                "{gutter}: {:?}",
                pptx.report.issues
            );
        }
        // Drawn along, the same gaps can be read: a table.
        let document = compile(
            "#set page(width: 960pt, height: 300pt)\n\
             #table(columns: (150pt, 150pt, 150pt), column-gutter: 1fr, \
             align: right, [a], [b], [c])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert_eq!(tracks(&tables(&slide)[0], "gridCol", "w").len(), 5);
    }

    #[test]
    fn a_right_to_left_table_with_gutters_stays_as_drawn() {
        // Its columns start right to left.
        for gutter in ["column-gutter: 12pt", "row-gutter: 6pt", "gutter: 5%"] {
            let document = compile(&format!(
                "#set page(width: 960pt, height: 300pt)\n#set text(dir: rtl)\n\
                 #table(columns: (200pt, 150pt, 100pt), {gutter}, \
                 [one], [two], [three], [four], [five], [six])\n"
            ));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.slides[0].tables, 0, "{gutter}");
            assert!(
                pptx.report.issues.iter().any(|i| i.kind == IssueKind::Table),
                "{gutter}"
            );
            let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
            assert!(slide.contains("<a:t>six</a:t>"), "{gutter}: {slide}");
        }
    }

    #[test]
    fn a_centred_cell_with_a_picture_keeps_its_caption_below_it() {
        // In the middle of the cell, the caption would go under the
        // picture: it stays where typst put it, from the cell's top.
        let document = compile(
            "#set page(width: 600pt, height: 400pt)\n\
             #table(columns: (200pt, 200pt), stroke: 1pt, \
             table.cell(align: horizon + center)[#image(\"pic.png\", height: 40pt) Caption], \
             [Tall #v(120pt) cell])\n",
        );
        let deck = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(deck.report.slides[0].tables, 1);
        let slide = part(&deck.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(slide.contains("<p:pic>"), "{slide}");
        let table = &tables(&slide)[0];
        let props = cell_properties(table, "<a:tc>");
        let props = props.split('>').next().unwrap();
        assert!(!props.contains("anchor"), "{props}");
        let top = props.split("marT=\"").nth(1).unwrap().split('"').next().unwrap();
        let top = top.parse::<f64>().unwrap() / 12700.0;
        // Below the 40pt picture, in a cell about 150pt tall.
        assert!(top > 45.0 && top < 100.0, "{props}");
        // A centred cell with only text is still centred.
        let document = compile(
            "#set page(width: 600pt, height: 400pt)\n\
             #table(columns: (200pt, 200pt), table.cell(align: horizon)[Caption], \
             [Tall #v(120pt) cell])\n",
        );
        let bytes = pptx(&document, &PptxOptions::default()).unwrap().bytes;
        let slide = part(&bytes, "ppt/slides/slide1.xml").unwrap();
        let props = cell_properties(&tables(&slide)[0], "<a:tc>");
        assert!(props.split('>').next().unwrap().contains("anchor=\"ctr\""), "{props}");
    }

    #[test]
    fn a_cell_with_text_above_and_below_a_picture_keeps_the_table_as_drawn() {
        // Written one line after another from the top, the text below the
        // picture would land on it or under it, whatever the alignment.
        for cell in [
            "[top text #image(\"pic.png\", height: 30pt) bottom text]",
            "table.cell(align: horizon)[top text #image(\"pic.png\", height: 30pt) bottom text]",
            "table.cell(align: bottom)[top text #image(\"pic.png\", height: 30pt) bottom text]",
            "table.cell(align: horizon)[one #image(\"pic.png\", height: 30pt) two \
             #image(\"pic.png\", height: 30pt) three]",
            "[top text #line(length: 100%) bottom text]",
        ] {
            let document = compile(&format!(
                "#set page(width: 960pt, height: 540pt)\n\
                 #table(columns: (200pt,) * 3, gutter: 6pt, {cell}, \
                 [#image(\"pic.png\", height: 30pt) below only], \
                 [above only #image(\"pic.png\", height: 30pt)])\n"
            ));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.slides[0].tables, 0, "{cell}");
            assert!(
                pptx.report.issues.iter().any(|i| {
                    i.kind == IssueKind::Table
                        && i.message.contains(
                            "a cell holds a shape or a picture between its text",
                        )
                }),
                "{cell}: {:?}",
                pptx.report.issues
            );
            let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
            for text in ["top", "bottom", "three"] {
                if cell.contains(text) {
                    assert!(slide.contains(text), "{text}: {slide}");
                }
            }
        }
        // Text on one side of each cell's pictures: a table.
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #table(columns: (200pt,) * 2, gutter: 6pt, \
             [#image(\"pic.png\", height: 30pt) below only], \
             [above only #image(\"pic.png\", height: 30pt)])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1, "{:?}", pptx.report.issues);
    }

    #[test]
    fn a_bottom_aligned_cell_keeps_its_text_above_its_picture() {
        // At the cell's bottom, the text would go under the picture: it is
        // written from the top, where typst put it.
        let document = compile(
            "#set page(width: 600pt, height: 400pt)\n\
             #table(columns: (200pt, 200pt), stroke: 1pt, \
             table.cell(align: bottom)[Caption #image(\"pic.png\", height: 30pt)], \
             [Tall #v(120pt) cell])\n",
        );
        let deck = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(deck.report.slides[0].tables, 1, "{:?}", deck.report.issues);
        let slide = part(&deck.bytes, "ppt/slides/slide1.xml").unwrap();
        let off_y = |from: usize| -> f64 {
            let y = slide[from..].split("<a:off ").nth(1).unwrap();
            let y = y.split("y=\"").nth(1).unwrap().split('"').next().unwrap();
            y.parse::<f64>().unwrap() / 12700.0
        };
        let frame = off_y(slide.find("<p:graphicFrame>").unwrap());
        let picture = off_y(slide.find("<p:pic>").unwrap());
        let props = cell_properties(&tables(&slide)[0], "<a:tc>");
        let props = props.split('>').next().unwrap();
        assert!(!props.contains("anchor"), "{props}");
        let top = props.split("marT=\"").nth(1).unwrap().split('"').next().unwrap();
        let top = top.parse::<f64>().unwrap() / 12700.0;
        // Low in the cell, its line ending above the picture.
        assert!(top > 60.0 && frame + top + 11.0 < picture, "{top} {frame} {picture}");
    }

    #[test]
    fn cells_span_the_gaps_between_their_columns_and_rows() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: (50pt, 50pt, 50pt), gutter: 6pt, stroke: 0.5pt + blue, \
             table.cell(colspan: 2)[Wide], table.cell(rowspan: 2)[Tall], [A], [B], [C])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Table));
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        assert_eq!(texts(table), "WideTallABC");
        assert_eq!(tracks(table, "gridCol", "w").len(), 5);
        assert_eq!(tracks(table, "tr", "h").len(), 5);
        // The wide cell takes in the gap between its columns, the tall one
        // the gap between its rows.
        assert!(table.contains(r#"<a:tc gridSpan="3">"#), "{table}");
        assert!(table.contains(r#"<a:tc rowSpan="3">"#), "{table}");
        // Strokes along the cells' edges, none along the gaps' own.
        let props = cell_properties(table, r#"<a:tc rowSpan="3">"#);
        assert!(props.contains(r#"<a:lnB w="6350">"#), "{props}");
    }

    #[test]
    fn a_gap_table_across_pages_repeats_its_header_and_the_gap_below_it() {
        let rows = (1..=30)
            .map(|i| format!("[Row {i}], [{i}]"))
            .collect::<Vec<_>>()
            .join(", ");
        let document = compile(&format!(
            "#set page(width: 400pt, height: 300pt)\n\
             #table(columns: 2, row-gutter: 5pt, table.header([*Name*], [*N*]), {rows})\n"
        ));
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert!(pptx.report.slides.len() >= 2);
        let mut seen = String::new();
        for (i, report) in pptx.report.slides.iter().enumerate() {
            assert_eq!(report.tables, 1);
            let slide =
                part(&pptx.bytes, &format!("ppt/slides/slide{}.xml", i + 1)).unwrap();
            let table = &tables(&slide)[0];
            assert!(texts(table).starts_with("NameN"), "{table}");
            // Header, gap, then a body row and a gap each, but for the last.
            let heights = tracks(table, "tr", "h");
            assert_eq!(heights.len() % 2, 1, "{heights:?}");
            assert!((heights[1] - 5.0).abs() < 0.01, "{heights:?}");
            seen += &texts(table).replace("NameN", "");
        }
        let all: String = (1..=30).map(|i| format!("Row {i}{i}")).collect();
        assert_eq!(seen, all);
    }

    #[test]
    fn a_table_with_a_negative_inset() {
        // Negative insets are no margin: no panic, the table is a table.
        for table in [
            "#table(inset: (bottom: -1pt), [A])",
            "#table(align: bottom, inset: (top: -1pt), [A])",
        ] {
            let document =
                compile(&format!("#set page(width: 400pt, height: 300pt)\n{table}\n"));
            let pptx = pptx(&document, &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.slides[0].tables, 1, "{table}");
            let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
            assert!(!tables(&slide)[0].contains("=\"-"), "{slide}");
        }
    }

    #[test]
    fn a_scaled_table_keeps_its_text_at_the_size_drawn() {
        let document = compile(
            "#set page(width: 400pt, height: 300pt)\n#set text(size: 20pt)\n\
             #scale(50%, reflow: true, table(columns: 2, [A], [B]))\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let table = &tables(&slide)[0];
        // 10 pt, as its half-size tracks are.
        assert!(
            table.contains(r#"sz="1000""#) && !table.contains(r#"sz="2000""#),
            "{table}"
        );
    }

    /// A slide on "Title and Object" whose content placeholder holds a
    /// table, placed as the deck template places one; `extra` goes in the
    /// placeholder after the table.
    fn table_in(name: &str, extra: &str) -> String {
        format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Object\")]\n\
             #[#place(dx: 66pt, dy: 144pt, box(width: 828pt, {{table(columns: 2, [A], [B], [C], [D]); {extra}}})) #label(\"pptx:slide:1:ph:{name}\")]\n"
        )
    }

    #[test]
    fn a_table_goes_into_its_placeholder() {
        let pptx =
            pptx(&compile(&table_in("content", "")), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 1);
        assert_eq!(pptx.report.slides[0].tables, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
        assert!(frame.contains(r#"<p:ph idx="1"/>"#), "{frame}");
        // Where typst drew it.
        assert!(frame.contains(r#"<a:off x="838200" y="1828800"/>"#), "{frame}");
        assert_eq!(texts(&tables(&slide)[0]), "ABCD");
        assert!(!slide.contains("tableStyleId"), "{slide}");
    }

    /// The offset of the slide's first table frame, in EMU.
    fn table_offset(source: &str) -> (i64, i64) {
        let slide = part(&pptx_bytes(&compile(source)), "ppt/slides/slide1.xml").unwrap();
        let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
        assert!(frame.contains(r#"<p:ph idx="1"/>"#), "{frame}");
        let at = |attr: &str| -> i64 {
            let off = frame.split("<a:off ").nth(1).unwrap();
            off.split(&format!("{attr}=\""))
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        (at("x"), at("y"))
    }

    #[test]
    fn a_table_in_its_placeholders_text_insets_goes_to_its_corner() {
        // The template's preview sets a fill 7.2 pt in and 5.2 pt down from
        // the placeholder's corner (its insets, and 1.6 pt lower); PowerPoint
        // sets a placeholder's table at the corner.
        let source = table_in("content", "")
            .replace("dx: 66pt, dy: 144pt", "dx: 73.2pt, dy: 149.2pt");
        assert_eq!(table_offset(&source), (838200, 1828800));
        // Each side on its own: a table centred across the placeholder keeps
        // its left edge, and moves up to the top.
        let source = table_in("content", "")
            .replace("dx: 66pt, dy: 144pt", "dx: 300pt, dy: 149.2pt");
        assert_eq!(table_offset(&source), (3810000, 1828800));
        // Set further down than the insets: it stays where typst drew it.
        let source = table_in("content", "")
            .replace("dx: 66pt, dy: 144pt", "dx: 73.2pt, dy: 200pt");
        assert_eq!(table_offset(&source), (838200, 2540000));
    }

    #[test]
    fn a_table_with_text_beside_it_stays_on_the_slide() {
        let pptx =
            pptx(&compile(&table_in("content", "[Note]")), &PptxOptions::default())
                .unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert_eq!(tables(&slide).len(), 1);
        assert!(!slide.split("<p:graphicFrame>").nth(1).unwrap().contains("<p:ph"));
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder
            && i.message.contains("holds more than its table")));
    }

    #[test]
    fn a_list_above_a_table_in_one_placeholder_ends_above_it() {
        // The table stays on the slide, so the list beside it does too, in
        // a text box where typst drew it rather than in the placeholder (in
        // the template's spacing), and the box ends above the table.
        let source = table_in("content", "").replace(
            "{table(columns: 2",
            "{set text(size: 14pt); [- One\n- Two\n- Three\n- Four]; table(columns: 2",
        );
        assert!(source.contains("- Four"));
        let slide =
            part(&pptx_bytes(&compile(&source)), "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("<p:ph idx=\"1\"/></p:nvPr></p:nvSpPr>"), "{slide}");
        let boxes = text_boxes(&slide);
        assert_eq!(boxes.len(), 1, "{slide}");
        assert_eq!(texts(&boxes[0]), "OneTwoThreeFour");
        let number = |xml: &str, attr: &str| -> i64 {
            xml.split(&format!(" {attr}=\""))
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let bottom = number(&boxes[0], "y") + number(&boxes[0], "cy");
        let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
        assert!(bottom <= number(frame, "y"), "{slide}");
    }

    #[test]
    fn a_table_over_something_drawn_before_it_stays_on_the_slide() {
        // A shape drawn first, partly under the table: in the placeholder,
        // written before the slide's shapes, the table would go under it.
        let shape = "#place(dx: 40pt, dy: 130pt, rect(width: 200pt, height: 30pt, fill: rgb(\"#ffff00\")))\n";
        let source = table_in("content", "").replacen(
            "#[#place(dx: 66pt",
            &format!("{shape}#[#place(dx: 66pt"),
            1,
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].tables, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        // The table is on the slide, after (over) the shape.
        let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
        assert!(!frame.contains("<p:ph"), "{frame}");
        assert!(slide.find("FFFF00").unwrap() < slide.find("<p:graphicFrame>").unwrap());
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder
            && i.message.contains("drawn over something")));

        // A page background drawn first is written under the placeholders.
        let background = "#place(rect(width: 1280pt, height: 720pt, fill: yellow))\n";
        let source = table_in("content", "").replacen(
            "#[#place(hide",
            &format!("{background}#[#place(hide"),
            1,
        );
        let deck = pptx_bytes(&compile(&source));
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
        assert!(frame.contains(r#"<p:ph idx="1"/>"#), "{frame}");
    }

    /// A behaviour label, as the deck template puts one in a placeholder.
    fn behaviour(key: &str) -> String {
        format!("[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:phb:{key}\")]")
    }

    /// Page `page` on "Title and Object": a title, and in the content
    /// placeholder a table of a header row and `rows` body rows, `labels`
    /// before it; a text placed outside the placeholders.
    fn long_table(page: usize, rows: usize, labels: &str) -> String {
        format!(
            "#[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:{page}:layout:Title and Object\")]\n\
             #[#place(dx: 66pt, dy: 30pt, box(width: 828pt)[Long table]) #label(\"pptx:slide:{page}:ph:title\")]\n\
             #[#place(dx: 66pt, dy: 144pt, box(width: 828pt, {{{labels} table(columns: 2, table.header([Metric], [Value]), ..range(1, {}).map(i => ([Item #i], [#i])).flatten())}})) #label(\"pptx:slide:{page}:ph:content\")]\n\
             #place(dx: 1000pt, dy: 650pt)[Mark {page}]\n",
            rows + 1
        )
    }

    /// Each slide's XML.
    fn slides(deck: &[u8]) -> Vec<String> {
        (1..)
            .map_while(|k| part(deck, &format!("ppt/slides/slide{k}.xml")))
            .collect()
    }

    #[test]
    fn a_long_placeholder_table_continues_on_further_slides() {
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
            long_table(1, 40, "")
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        let slides = slides(&pptx.bytes);
        assert!(slides.len() > 1, "{:?}", pptx.report.issues);
        assert_eq!(pptx.report.slides.len(), slides.len());
        let mut items = vec![];
        for (k, slide) in slides.iter().enumerate() {
            // The same layout, the title, the header row once, one table,
            // in the placeholder, within it.
            let rels =
                part(&pptx.bytes, &format!("ppt/slides/_rels/slide{}.xml.rels", k + 1))
                    .unwrap();
            assert!(rels.contains("slideLayout4.xml"), "{rels}");
            assert!(slide.contains("<a:t>Long table</a:t>"), "{slide}");
            assert_eq!(slide.matches("<a:t>Metric</a:t>").count(), 1, "{slide}");
            let tables = tables(slide);
            assert_eq!(tables.len(), 1);
            assert!(tables[0].contains(r#"<a:tblPr firstRow="1""#), "{}", tables[0]);
            let frame = slide.split("<p:graphicFrame>").nth(1).unwrap();
            assert!(frame.contains(r#"<p:ph idx="1"/>"#), "{frame}");
            let height: f64 = tracks(&tables[0], "tr", "h").iter().sum();
            assert!(height <= 400.0 + 0.5, "slide {}: {height} pt", k + 1);
            // What typst drew outside the placeholders: on the first.
            assert_eq!(slide.contains("Mark 1"), k == 0, "{slide}");
            items.extend(
                (1..=40).filter(|i| slide.contains(&format!("<a:t>Item {i}</a:t>"))),
            );
        }
        // Every body row once, in order.
        assert_eq!(items, (1..=40).collect::<Vec<_>>());
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Continued
            && i.slide == 1
            && i.message.contains(&format!("continues on {} slides", slides.len()))));
    }

    #[test]
    fn a_note_goes_on_the_first_slide_of_a_continued_table() {
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}\
             #metadata((t: \"Note\", v: \"Only once.\")) <pdfpc>\n",
            long_table(1, 40, "")
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        let slides = slides(&pptx.bytes);
        assert!(slides.len() > 1, "{:?}", pptx.report.issues);
        for k in 1..=slides.len() {
            let rels = part(&pptx.bytes, &format!("ppt/slides/_rels/slide{k}.xml.rels"))
                .unwrap();
            assert_eq!(rels.contains("notesSlide"), k == 1, "slide {k}: {rels}");
        }
        let notes = part(&pptx.bytes, "ppt/notesSlides/notesSlide1.xml").unwrap();
        assert!(notes.contains("<a:t>Only once.</a:t>"), "{notes}");
        assert!(part(&pptx.bytes, "ppt/notesSlides/notesSlide2.xml").is_none());
    }

    #[test]
    fn rows_per_slide_sets_a_slides_body_rows() {
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
            long_table(1, 5, &format!("{};", behaviour("rps=2")))
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        let slides = slides(&pptx.bytes);
        assert_eq!(slides.len(), 3);
        for (slide, want) in slides.iter().zip(["12", "34", "5"]) {
            let table = &tables(slide)[0];
            let got: String = (1..=5)
                .filter(|i| table.contains(&format!("<a:t>Item {i}</a:t>")))
                .map(|i| i.to_string())
                .collect();
            assert_eq!(got, want);
            assert!(table.contains("<a:t>Metric</a:t>"));
        }
    }

    #[test]
    fn paginate_off_keeps_a_long_table_on_one_slide() {
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}",
            long_table(1, 40, &format!("{}; {};", behaviour("pg=0"), behaviour("rps=2")))
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(slides(&pptx.bytes).len(), 1);
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Continued));
    }

    #[test]
    fn the_report_numbers_the_slides_after_a_continued_table() {
        // Page 2's text is in a placeholder the layout lacks.
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n{}#pagebreak()\n{}",
            long_table(1, 5, &format!("{};", behaviour("rps=2"))),
            "#[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:2:layout:Title and Object\")]\n\
             #[#place(dx: 66pt, dy: 600pt)[Aside] #label(\"pptx:slide:2:ph:aside\")]\n"
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(slides(&pptx.bytes).len(), 4);
        let numbers: Vec<usize> = pptx.report.slides.iter().map(|s| s.slide).collect();
        assert_eq!(numbers, [1, 2, 3, 4]);
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Placeholder
            && i.slide == 4
            && i.message.contains("\"aside\"")));
    }

    /// A page with a chart preview at (100, 50) pt, 200 × 100 pt, labelled
    /// as the deck template labels one: `fields` are the label's.
    fn chart(fields: &str) -> String {
        format!(
            "#set page(width: 960pt, height: 540pt, margin: 0pt)\n\
             #place(dx: 100pt, dy: 50pt)[#image(bytes(\"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 2 1'><rect width='2' height='1' fill='red'/></svg>\"), format: \"svg\", width: 200pt, height: 100pt) #label(\"pptx:slide:1:chart:0:{fields}\")]\n"
        )
    }

    #[test]
    fn a_chart_preview_is_a_powerpoint_chart() {
        let fields = "ttl=Sales;sc=none;pc=none;ct=bar;dir=col;grp=clustered;cats=Q1|Q2;ser=North~1~2||South~3~\u{2212}4";
        let pptx = pptx(&compile(&chart(fields)), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].charts, 1);
        assert_eq!(pptx.report.slides[0].pictures, 0);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("<p:pic>"), "{slide}");
        // Where typst drew the preview.
        assert!(
            slide.contains(
                r#"<a:off x="1270000" y="635000"/><a:ext cx="2540000" cy="1270000"/>"#
            ),
            "{slide}"
        );
        let chart = part(&pptx.bytes, "ppt/charts/chart1.xml").unwrap();
        assert!(
            chart.contains("<c:barChart>") && chart.contains(r#"<c:barDir val="col"/>"#)
        );
        assert!(
            chart.contains("Sales") && chart.contains("North") && chart.contains("South")
        );
        assert!(chart.contains("<c:v>-4</c:v>"), "{chart}");
        assert!(chart.contains("<c:v>Q2</c:v>"), "{chart}");
    }

    #[test]
    fn a_shape_drawn_after_a_chart_is_in_front_of_it() {
        let fields = "ttl=none;ct=bar;cats=Q1|Q2;ser=North~1~2";
        let source = format!(
            "{}#place(dx: 150pt, dy: 80pt, rect(width: 50pt, height: 20pt, fill: red))\n",
            chart(fields)
        );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].charts, 1);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let chart = slide.find("<p:graphicFrame>").unwrap();
        let shape = slide.find("<p:sp>").unwrap();
        assert!(chart < shape, "{slide}");
    }

    #[test]
    fn a_chart_without_series_stays_a_picture() {
        let pptx =
            pptx(&compile(&chart("ttl=none;ct=bar;cats=Q1")), &PptxOptions::default())
                .unwrap();
        assert_eq!(pptx.report.slides[0].charts, 0);
        assert_eq!(pptx.report.slides[0].pictures, 1);
        assert!(part(&pptx.bytes, "ppt/charts/chart1.xml").is_none());
        assert!(
            pptx.report.issues.iter().any(
                |i| i.kind == IssueKind::Chart && i.message.contains("has no series")
            )
        );
    }

    /// A dictionary template: a navy master background, one layout with a
    /// title and a body placeholder; `fixed` goes in the master's fixed
    /// shapes.
    fn dict_template(fixed: &str) -> String {
        format!(
            "#metadata((slide-width: 960pt, slide-height: 540pt, \
             master: (background: (type: \"solid\", fill: rgb(\"#1F3A5F\")), fixed-shapes: ({fixed}), footer: none), \
             layouts: (\"Title and Content\": (placeholders: ( \
               title: (x: 72pt, y: 48pt, w: 816pt, h: 60pt, size: 28pt, fill: rgb(\"#FFFFFF\"), font: \"Arial\"), \
               body: (x: 72pt, y: 140pt, w: 816pt, h: 300pt, size: 14pt, fill: rgb(\"#FFFFFF\"), font: \"Arial\")), \
               fixed-shapes: ())))) <pptx:template>\n\
             #set page(width: 960pt, height: 540pt, margin: 0pt)\n\
             #[#place(rect(width: 960pt, height: 540pt, fill: rgb(\"#1F3A5F\"))) #label(\"pptx:art\")]\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Content\")]\n\
             #[#place(dx: 72pt, dy: 48pt, box(width: 816pt, {{set text(size: 28pt, fill: white); [Dict title]}})) #label(\"pptx:slide:1:ph:title\")]\n\
             #[#place(dx: 72pt, dy: 140pt, box(width: 816pt, {{set text(size: 14pt, fill: white); [Body text]}})) #label(\"pptx:slide:1:ph:body\")]\n"
        )
    }

    #[test]
    fn a_deck_on_a_dictionary_template() {
        let pptx = pptx(&compile(&dict_template("")), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 2);
        assert!(pptx.report.issues.iter().all(|i| i.kind != IssueKind::Template));
        let deck = pptx.bytes;
        // The layout of the dictionary's name, its placeholders at their
        // frames in their styles, and a blank layout after it.
        let layout = part(&deck, "ppt/slideLayouts/slideLayout1.xml").unwrap();
        assert!(layout.contains(r#"<p:cSld name="Title and Content">"#), "{layout}");
        assert!(layout.contains(r#"<a:off x="914400" y="1778000"/>"#), "{layout}");
        assert!(
            layout.contains(
                r#"<a:defRPr sz="1400"><a:solidFill><a:srgbClr val="FFFFFF"/>"#
            )
        );
        assert!(!layout.contains("<p:bg>"), "{layout}");
        let blank = part(&deck, "ppt/slideLayouts/slideLayout2.xml").unwrap();
        assert!(blank.contains(r#"name="Blank""#), "{blank}");
        // The master's background; the art drawing it is left out.
        let master = part(&deck, "ppt/slideMasters/slideMaster1.xml").unwrap();
        assert!(master.contains(r#"<a:srgbClr val="1F3A5F"/>"#), "{master}");
        let slide = part(&deck, "ppt/slides/slide1.xml").unwrap();
        assert!(!slide.contains("1F3A5F"), "{slide}");
        let rels = part(&deck, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout1.xml"), "{rels}");
        // The text in the placeholders, in the layout's size and colour.
        assert_eq!(texts(&placeholder_shape(&slide, r#"type="title""#)), "Dict title");
        let body = placeholder_shape(&slide, r#"type="body" idx="1""#);
        assert_eq!(texts(&body), "Body text");
        assert!(!body.contains("sz=") && !body.contains("FFFFFF"), "{body}");
    }

    #[test]
    fn a_dictionary_template_with_fixed_shapes_keeps_its_art() {
        let fixed = "(type: \"rect\", x: 0pt, y: 0pt, w: 10pt, h: 10pt),";
        let pptx =
            pptx(&compile(&dict_template(fixed)), &PptxOptions::default()).unwrap();
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        // Drawn as typst drew it, the text still in the placeholders.
        assert!(slide.contains("1F3A5F"), "{slide}");
        assert_eq!(pptx.report.slides[0].placeholders, 2);
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Template));
    }

    #[test]
    fn a_dictionary_placeholder_without_a_font_keeps_typsts() {
        // The title names no font: its text keeps the one typst drew, not
        // the theme's. The body names Arial: its text takes the template's.
        let source = dict_template("").replacen(
            ", size: 28pt, fill: rgb(\"#FFFFFF\"), font: \"Arial\")",
            ", size: 28pt, fill: rgb(\"#FFFFFF\"))",
            1,
        );
        let source = format!("#set text(font: \"DejaVu Sans Mono\")\n{source}");
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 2);
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let shapes: Vec<&str> = slide.split("<p:sp>").skip(1).collect();
        let title = shapes.iter().find(|s| s.contains("Dict title")).unwrap();
        assert!(title.contains(r#"<a:latin typeface="DejaVu Sans Mono""#), "{title}");
        let body = shapes.iter().find(|s| s.contains("Body text")).unwrap();
        assert!(!body.contains("<a:latin"), "{body}");
    }

    #[test]
    fn a_kept_background_picture_is_behind_the_placeholders() {
        // A background the master can't carry stays on the slide, under the
        // placeholders' text.
        let source = dict_template("")
            .replace(
                "background: (type: \"solid\", fill: rgb(\"#1F3A5F\"))",
                "background: (type: \"image\", path: \"pic.png\")",
            )
            .replace(
                "#place(rect(width: 960pt, height: 540pt, fill: rgb(\"#1F3A5F\")))",
                "#place(image(\"pic.png\", width: 960pt, height: 540pt))",
            );
        let pptx = pptx(&compile(&source), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.slides[0].placeholders, 2);
        assert!(pptx.report.issues.iter().any(|i| i.kind == IssueKind::Template));
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        let picture = slide.find("<p:pic>").expect("the background is kept");
        let title = slide.find("<p:ph type=\"title\"").unwrap();
        assert!(picture < title, "{slide}");
    }

    #[test]
    fn a_deck_without_a_template() {
        // No template, or metadata under the label that isn't a file's bytes:
        // the deck is written as before, on the exporter's own master.
        for text in [
            SLIDE.to_string(),
            format!("#metadata(\"template.potx\") <pptx:template>\n{SLIDE}"),
        ] {
            let document = compile(&text);
            assert!(template(&document).is_none());
            let options = PptxOptions {
                timestamp: Some("2026-01-01T00:00:00Z".into()),
                ..PptxOptions::default()
            };
            let deck = pptx(&document, &options).unwrap().bytes;
            let (model, _) = super::deck(&document, &options).unwrap();
            assert_eq!(deck, write(&model, &options).unwrap());
            assert!(
                part(&deck, "ppt/presentation.xml")
                    .unwrap()
                    .contains(r#"cx="12192000" cy="6858000""#)
            );
            assert!(!part(&deck, "ppt/theme/theme1.xml").unwrap().contains("Test Theme"));
        }
    }

    #[test]
    fn a_template_that_isnt_a_powerpoint_file() {
        let document = compile(SLIDE);
        let (model, _) = deck(&document, &PptxOptions::default()).unwrap();
        let err =
            write_on_template(&model, b"not a zip", &PptxOptions::default()).unwrap_err();
        assert!(err.to_string().contains("reading the template"), "{err}");
    }

    /// A deck stamped with `version` by its template package.
    fn stamped(version: &str) -> String {
        format!("#metadata({version:?}) <pptx:package-version>\n{SLIDE}")
    }

    #[test]
    fn a_matching_package_version_warns_about_nothing() {
        let pptx =
            pptx(&compile(&stamped(PACKAGE_VERSION)), &PptxOptions::default()).unwrap();
        assert_eq!(pptx.report.package_version, None);
        let warned = export(&compile(&stamped(PACKAGE_VERSION)), &PptxOptions::default());
        assert!(warned.output.is_ok());
        assert!(
            warned.warnings.iter().all(|w| !w.message.contains("package")),
            "{:?}",
            warned.warnings
        );
    }

    #[test]
    fn a_differing_package_version_warns_naming_both() {
        let document = compile(&stamped("0.0.0-stale"));
        // Pinned, so the two exports compared below write the same time.
        let options = PptxOptions {
            timestamp: Some("2026-01-01T00:00:00Z".into()),
            ..PptxOptions::default()
        };
        let pptx = pptx(&document, &options).unwrap();
        assert_eq!(
            pptx.report.package_version,
            Some(VersionSkew {
                stamped: "0.0.0-stale".into(),
                expected: PACKAGE_VERSION.into()
            })
        );
        // The deck is still written; the skew is a warning, not an error.
        let warned = export(&document, &options);
        assert_eq!(warned.output.unwrap(), pptx.bytes);
        let warning = &warned.warnings[0];
        assert_eq!(warning.severity, typst::diag::Severity::Warning);
        assert!(
            warning.message.contains("0.0.0-stale")
                && warning.message.contains(PACKAGE_VERSION),
            "{}",
            warning.message
        );
    }

    #[test]
    fn an_unstamped_document_warns_about_no_version() {
        // No stamp: a document needn't come from a package. A stamp that
        // isn't a string isn't one either.
        for text in
            [SLIDE.to_string(), format!("#metadata(1) <pptx:package-version>\n{SLIDE}")]
        {
            let pptx = pptx(&compile(&text), &PptxOptions::default()).unwrap();
            assert_eq!(pptx.report.package_version, None);
        }
    }

    #[test]
    fn export_warns_about_what_the_deck_shows_differently() {
        // A link to a page the document doesn't have is left off; the deck
        // keeps the text. The warning names the slide and the text.
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #set text(font: \"DejaVu Sans Mono\")\n\
             = Intro <intro>\n#link((page: 9, x: 0pt, y: 0pt))[Back to the start]\n",
        );
        let warned = export(&document, &PptxOptions::default());
        assert!(warned.output.is_ok());
        let link = warned
            .warnings
            .iter()
            .find(|w| w.message.contains("link left off"))
            .unwrap_or_else(|| panic!("{:?}", warned.warnings));
        assert_eq!(
            link.message,
            "PowerPoint export, slide 1: link left off; the text stays"
        );
        assert!(
            link.hints
                .iter()
                .any(|h| h.v.starts_with("slide 1: \"Back to the start\"")),
            "{:?}",
            link.hints
        );
    }

    /// Each linked run's text and the slide it jumps to, by slide.
    fn slide_jumps(model: &DeckModel) -> Vec<Vec<(String, usize)>> {
        fn item_runs<'a>(item: &'a DeckItem, runs: &mut Vec<&'a TextRun>) {
            let paragraphs = |ps: &'a [Paragraph], runs: &mut Vec<&'a TextRun>| {
                runs.extend(ps.iter().flat_map(|p| &p.runs));
            };
            match item {
                DeckItem::TextBox(text_box) => paragraphs(&text_box.paragraphs, runs),
                DeckItem::Shape { paragraphs: ps, .. } => paragraphs(ps, runs),
                DeckItem::Table { grid, .. } => {
                    for cell in grid.iter().flatten() {
                        paragraphs(&cell.paragraphs, runs);
                    }
                }
                DeckItem::Group { items } => {
                    for child in items {
                        item_runs(child, runs);
                    }
                }
                DeckItem::Picture { .. } | DeckItem::Chart { .. } => {}
            }
        }
        model
            .slides
            .iter()
            .map(|slide| {
                let mut runs = vec![];
                for item in &slide.items {
                    item_runs(item, &mut runs);
                }
                for fill in &slide.fills {
                    if let Some(PlaceholderContent::Text(ps)) = &fill.content {
                        runs.extend(ps.iter().flat_map(|p| &p.runs));
                    }
                }
                runs.iter()
                    .filter_map(|run| match run.hyperlink {
                        Some(Hyperlink::Slide { slide }) => {
                            Some((run.text.clone(), slide))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn outline_entries_and_references_jump_to_their_slides() {
        // An outline on slide 1 jumps to each heading's slide; a reference
        // jumps to its heading's slide, and one to a figure on the slide
        // it is on doesn't jump. Nothing is reported about the links.
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #set text(font: \"DejaVu Sans Mono\")\n\
             #set heading(numbering: \"1.\")\n\
             #outline()\n#pagebreak()\n\
             = Background <bg>\nSee @res.\n#pagebreak()\n\
             = Results <res>\nBack to @bg, and @fig.\n\
             #figure(rect(width: 40pt), caption: [A box]) <fig>\n",
        );
        let (model, report) = deck(&document, &PptxOptions::default()).unwrap();
        assert!(
            report.issues.iter().all(|i| i.kind != IssueKind::Link),
            "{:?}",
            report.issues
        );
        let jumps = slide_jumps(&model);
        let to = |slide: &[(String, usize)], text: &str| -> Vec<usize> {
            slide
                .iter()
                .filter(|(t, _)| t.contains(text))
                .map(|(_, s)| *s)
                .collect()
        };
        assert_eq!(jumps.len(), 3, "{jumps:?}");
        assert_eq!(to(&jumps[0], "Background"), [2], "{jumps:?}");
        assert_eq!(to(&jumps[0], "Results"), [3], "{jumps:?}");
        assert!(jumps[0].iter().all(|(_, s)| [2, 3].contains(s)), "{jumps:?}");
        assert_eq!(to(&jumps[1], "Section"), [3], "{jumps:?}");
        assert_eq!(to(&jumps[2], "Section"), [2], "{jumps:?}");
        assert!(to(&jumps[2], "Figure").is_empty(), "{jumps:?}");
    }

    /// Page ranges of these (start, end) page numbers, `None` for open.
    fn ranges(list: &[(Option<usize>, Option<usize>)]) -> PageRanges {
        let page = |n: Option<usize>| n.and_then(std::num::NonZeroUsize::new);
        PageRanges::new(list.iter().map(|&(a, b)| page(a)..=page(b)).collect())
    }

    /// Five pages: an outline, then a heading on each page with a note,
    /// and references between pages 3 and 5.
    const FIVE_PAGES: &str = "#set page(width: 960pt, height: 540pt)\n\
         #set text(font: \"DejaVu Sans Mono\")\n\
         #set heading(numbering: \"1.\")\n\
         #outline()\n#pagebreak()\n\
         = Alpha <a>\n#metadata((t: \"Note\", v: \"Note two\")) <pdfpc>\n#pagebreak()\n\
         = Bravo <b>\nOn to @d.\n#metadata((t: \"Note\", v: \"Note three\")) <pdfpc>\n#pagebreak()\n\
         = Charlie <c>\n#metadata((t: \"Note\", v: \"Note four\")) <pdfpc>\n#pagebreak()\n\
         = Delta <d>\nBack to @b.\n#metadata((t: \"Note\", v: \"Note five\")) <pdfpc>\n";

    #[test]
    fn the_selected_pages_become_the_slides_in_order() {
        // Pages 5, 3 and 1, asked for in that order, are slides 1 to 3 in
        // the document's order, each with its page's notes.
        let document = compile(FIVE_PAGES);
        let options = PptxOptions {
            timestamp: Some("2026-01-01T00:00:00Z".into()),
            pages: Some(ranges(&[
                (Some(5), Some(5)),
                (Some(3), Some(3)),
                (None, Some(1)),
            ])),
            ..PptxOptions::default()
        };
        let pptx = pptx(&document, &options).unwrap();
        assert_eq!(slides(&pptx.bytes).len(), 3);
        let slide =
            |k: usize| part(&pptx.bytes, &format!("ppt/slides/slide{k}.xml")).unwrap();
        assert!(slide(1).contains("Contents"), "{}", slide(1));
        assert!(
            slide(2).contains("Bravo") && !slide(2).contains("Alpha"),
            "{}",
            slide(2)
        );
        assert!(
            slide(3).contains("Delta") && !slide(3).contains("Charlie"),
            "{}",
            slide(3)
        );
        let notes =
            |k: usize| part(&pptx.bytes, &format!("ppt/notesSlides/notesSlide{k}.xml"));
        let rels = |k: usize| {
            part(&pptx.bytes, &format!("ppt/slides/_rels/slide{k}.xml.rels")).unwrap()
        };
        assert!(!rels(1).contains("notesSlide"), "{}", rels(1));
        assert!(rels(2).contains("notesSlide1.xml"), "{}", rels(2));
        assert!(rels(3).contains("notesSlide2.xml"), "{}", rels(3));
        assert!(notes(1).unwrap().contains("<a:t>Note three</a:t>"));
        assert!(notes(2).unwrap().contains("<a:t>Note five</a:t>"));
        assert!(notes(3).is_none());
        // What the report says is said of the slides the deck has.
        assert!(
            pptx.report.slides.iter().map(|s| s.slide).eq(1..=3),
            "{:?}",
            pptx.report.slides
        );
        assert!(pptx.report.issues.iter().all(|i| (1..=3).contains(&i.slide)));
    }

    #[test]
    fn a_selected_page_is_the_slide_the_whole_deck_has() {
        // Without links, a page's slide is the same with or without the
        // pages around it (only the shapes' ids, counted across the deck,
        // differ in the file).
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             = One\nFirst page.\n#pagebreak()\n\
             = Two\n#rect(width: 40pt, fill: red)\n- a list\n#pagebreak()\n\
             = Three\nLast page.\n",
        );
        let one = PptxOptions {
            pages: Some(ranges(&[(Some(2), Some(2))])),
            ..PptxOptions::default()
        };
        let (all, _) = deck(&document, &PptxOptions::default()).unwrap();
        let (one, _) = deck(&document, &one).unwrap();
        assert_eq!(one.slides.len(), 1);
        assert_eq!(one.slides[0], all.slides[1]);
        assert!(!one.slides[0].items.is_empty());
    }

    #[test]
    fn links_to_pages_left_out_are_left_off() {
        // Pages 1, 3 and 5: the outline's entries for pages 3 and 5 jump
        // to slides 2 and 3, those for pages 2 and 4 are left off with a
        // warning; the references between pages 3 and 5 jump.
        let document = compile(FIVE_PAGES);
        let options = PptxOptions {
            pages: Some(ranges(&[
                (Some(1), Some(1)),
                (Some(3), Some(3)),
                (Some(5), None),
            ])),
            ..PptxOptions::default()
        };
        let (model, report) = deck(&document, &options).unwrap();
        let jumps = slide_jumps(&model);
        let to = |slide: &[(String, usize)], text: &str| -> Vec<usize> {
            slide
                .iter()
                .filter(|(t, _)| t.contains(text))
                .map(|(_, s)| *s)
                .collect()
        };
        assert_eq!(jumps.len(), 3, "{jumps:?}");
        assert_eq!(to(&jumps[0], "Bravo"), [2], "{jumps:?}");
        assert_eq!(to(&jumps[0], "Delta"), [3], "{jumps:?}");
        assert!(to(&jumps[0], "Alpha").is_empty(), "{jumps:?}");
        assert!(to(&jumps[0], "Charlie").is_empty(), "{jumps:?}");
        assert!(jumps[0].iter().all(|(_, s)| [2, 3].contains(s)), "{jumps:?}");
        assert_eq!(to(&jumps[1], "Section"), [3], "{jumps:?}");
        assert_eq!(to(&jumps[2], "Section"), [2], "{jumps:?}");

        let links: Vec<&Issue> =
            report.issues.iter().filter(|i| i.kind == IssueKind::Link).collect();
        assert!(links.iter().all(|i| i.slide == 1), "{links:?}");
        for page in [2, 4] {
            assert!(
                links.iter().any(|i| i
                    .message
                    .contains(&format!("links to page {page}, which isn't exported"))),
                "{links:?}"
            );
        }
        assert!(links.iter().all(|i| !i.message.contains("page 3")), "{links:?}");

        // Every page exported: no link is left off.
        let (_, report) = deck(&document, &PptxOptions::default()).unwrap();
        assert!(
            report.issues.iter().all(|i| i.kind != IssueKind::Link),
            "{:?}",
            report.issues
        );
    }

    #[test]
    fn a_link_from_a_page_left_out_onto_an_exported_one_warns() {
        // The link starts on page 1 and goes on onto page 2; with page 2
        // alone exported, its text there is left without the link and the
        // report says so.
        let document = compile(
            "#set page(width: 960pt, height: 200pt)\n\
             #set text(font: \"DejaVu Sans Mono\")\n\
             #v(80pt)\n\
             #link(<far>)[#lorem(120)]\n\
             #pagebreak()\n\
             = Far <far>\n",
        );
        assert_eq!(document.pages().len(), 3);
        let options = PptxOptions {
            pages: Some(ranges(&[(Some(2), Some(2))])),
            ..PptxOptions::default()
        };
        let (_, report) = deck(&document, &options).unwrap();
        let links: Vec<&Issue> =
            report.issues.iter().filter(|i| i.kind == IssueKind::Link).collect();
        assert_eq!(links.len(), 1, "{:?}", report.issues);
        assert!(
            links[0].message.contains("links to page 3, which isn't exported"),
            "{links:?}"
        );
    }

    #[test]
    fn pages_that_select_no_page_are_an_error() {
        let document = compile(SLIDE);
        let options = PptxOptions {
            pages: Some(ranges(&[(Some(2), None)])),
            ..PptxOptions::default()
        };
        let err = pptx(&document, &options).unwrap_err();
        assert_eq!(
            err.to_string(),
            "no page to export: --pages selects none of the document's 1 page"
        );
    }

    #[test]
    fn a_link_inside_an_outline_entry_keeps_its_own_target() {
        // The heading's own link stays a URL in the outline; the rest of
        // the entry jumps to the heading's slide.
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             #set text(font: \"DejaVu Sans Mono\")\n\
             #outline()\n#pagebreak()\n\
             = About #link(\"https://example.com\")[the site]\n",
        );
        let (model, _) = deck(&document, &PptxOptions::default()).unwrap();
        let runs: Vec<&TextRun> = model.slides[0]
            .items
            .iter()
            .filter_map(|item| match item {
                DeckItem::TextBox(text_box) => Some(&text_box.paragraphs),
                _ => None,
            })
            .flatten()
            .flat_map(|p| &p.runs)
            .collect();
        let link = |text: &str| {
            runs.iter()
                .find(|r| r.text.contains(text))
                .unwrap_or_else(|| panic!("{text:?} in {runs:?}"))
                .hyperlink
                .clone()
        };
        assert_eq!(link("About"), Some(Hyperlink::Slide { slide: 2 }));
        assert_eq!(link("the site"), Some(Hyperlink::Url("https://example.com".into())));
    }

    /// The deck template's placeholder fill, as its PDF preview lays one
    /// out: at the placeholder's frame less its text insets (and 1.6 pt
    /// lower), in a box of that size; content more than 3 pt taller than
    /// the box shrunk to the largest scale in [0.5, 1] that fits it, laid
    /// out wider before the scale, unless `shrink` is false.
    const PH_FILL: &str = "#let ph-fill(x, y, w, h, shrink, content) = {\n\
           let (w, h) = (w - 14.4pt, h - 8.8pt)\n\
           place(dx: x + 7.2pt, dy: y + 5.2pt, context {\n\
             if shrink and measure(content, width: w).height > h + 3pt {\n\
               let fits(s) = measure(content, width: w / s).height * s <= h\n\
               let (lo, hi) = (0.5, 1.0)\n\
               if fits(lo) { for _ in range(10) { let mid = (lo + hi) / 2; if fits(mid) { lo = mid } else { hi = mid } } }\n\
               box(width: w, height: h, scale(lo * 100%, origin: top + left, reflow: true, block(width: w / lo, content)))\n\
             } else { box(width: w, height: h, content) }\n\
           })\n\
         }\n";

    /// A slide on "Title and Object" whose title and content placeholders
    /// (at (66, 28.75) pt, 828 × 104.38 pt, and (66, 144) pt, 828 × 400 pt)
    /// hold `title` and `body` as the deck template fills them, at 44 and
    /// 17 pt.
    fn fit_slide(title: &str, body: &str, shrink: bool) -> String {
        format!(
            "{TEMPLATE}{PH_FILL}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Object\")]\n\
             #[#ph-fill(66pt, 28.75pt, 828pt, 104.38pt, {shrink}, text(size: 44pt)[{title}]) #label(\"pptx:slide:1:ph:title\")]\n\
             #[#ph-fill(66pt, 144pt, 828pt, 400pt, {shrink}, {{set text(size: 17pt); [\n{body}\n]}}) #label(\"pptx:slide:1:ph:content\")]\n"
        )
    }

    /// Thirty bullets: well over the content placeholder's height at 17 pt.
    fn thirty_bullets() -> String {
        (1..=30)
            .map(|n| {
                format!(
                    "- Bullet line {n:02} with a few words so it reads like a real point"
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn fits(
        source: &str,
    ) -> (Vec<Issue>, typst::ecow::EcoVec<typst::diag::SourceDiagnostic>) {
        let document = compile(source);
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let fits = pptx
            .report
            .issues
            .iter()
            .filter(|i| matches!(i.kind, IssueKind::Fit | IssueKind::FitShrink))
            .cloned()
            .collect();
        (fits, pptx.report.warnings())
    }

    /// `(content height, text area height)` from "content is W×Hpt but the
    /// placeholder text area is W×Hpt".
    fn heights(message: &str) -> (f64, f64) {
        let after = |needle: &str| -> f64 {
            let tail = &message[message.find(needle).unwrap() + needle.len()..];
            let size = &tail[..tail.find("pt").unwrap()];
            size.split('\u{d7}')
                .nth(1)
                .unwrap()
                .trim_start_matches('~')
                .parse()
                .unwrap()
        };
        (after("content is "), after("placeholder text area is "))
    }

    fn fits_at(message: &str) -> f64 {
        let tail = &message[message.find("fits at ~").unwrap() + "fits at ~".len()..];
        tail[..tail.find("pt").unwrap()].parse().unwrap()
    }

    #[test]
    fn a_fill_that_fits_is_not_reported() {
        let (fits, _) =
            fits(&fit_slide("Fit probe", "- Revenue up 12%\n- Margin steady", true));
        assert!(fits.is_empty(), "{fits:#?}");
    }

    #[test]
    fn a_fill_the_template_shrank_is_reported_at_its_own_size() {
        let (fits, warnings) = fits(&fit_slide("Fit probe", &thirty_bullets(), true));
        let [fit] = fits.as_slice() else { panic!("{fits:#?}") };
        assert_eq!(fit.kind, IssueKind::Fit);
        let message = &fit.message;
        assert!(message.starts_with("fill 'content' content is "), "{message}");
        assert!(
            message.contains("pt but the placeholder text area is 814\u{d7}393pt ("),
            "{message}"
        );
        assert!(message.contains("pt taller)"), "{message}");
        assert!(message.contains("wrap the fill in autofit(...)"), "{message}");
        // Measured under the preview's scale: an estimate, at least as
        // tall as the text at 17 pt laid out wider.
        assert!(message.contains("\u{d7}~"), "{message}");
        assert!(message.contains("(at least ~"), "{message}");
        let (content, area) = heights(message);
        assert!(content > area + 100.0, "{message}");
        let at = fits_at(message);
        assert!(at > 0.0 && at < 17.0, "{message}");
        // One warning, naming the slide.
        let warning = warnings
            .iter()
            .find(|w| w.message.contains("fill 'content'"))
            .unwrap_or_else(|| panic!("{warnings:?}"));
        assert_eq!(warning.message, eco_format!("PowerPoint export, slide 1: {message}"));
        eprintln!("warning: {}", warning.message);
    }

    #[test]
    fn a_fill_left_to_overflow_is_reported() {
        let (fits, _) = fits(&fit_slide("Fit probe", &thirty_bullets(), false));
        let [fit] = fits.as_slice() else { panic!("{fits:#?}") };
        assert_eq!(fit.kind, IssueKind::Fit);
        eprintln!("unshrunk: {}", fit.message);
        let (content, area) = heights(&fit.message);
        assert!(content > area + 100.0, "{}", fit.message);
    }

    #[test]
    fn a_first_line_below_the_placeholder_is_reported() {
        let (fits, _) = fits(&fit_slide("Fit probe", "#v(400pt) X", false));
        let [fit] = fits.as_slice() else { panic!("{fits:#?}") };
        assert_eq!(fit.kind, IssueKind::Fit);
        assert!(fit.message.contains("taller"), "{}", fit.message);
    }

    #[test]
    fn a_title_too_wide_for_one_line_is_reported() {
        // A word that doesn't break, on one line.
        let (fits, _) = fits(&fit_slide(&"W".repeat(30), "- Short", true));
        let [fit] = fits.as_slice() else { panic!("{fits:#?}") };
        assert!(fit.message.starts_with("fill 'title' content is "), "{}", fit.message);
        assert!(fit.message.contains("pt wider)"), "{}", fit.message);
    }

    #[test]
    fn a_fill_asking_for_autofit_is_reported_but_not_warned_about() {
        let marker =
            "[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:phb:af=1\")]";
        let (fits, warnings) = fits(&fit_slide(
            "Fit probe",
            &format!("{marker}\n{}", thirty_bullets()),
            true,
        ));
        let [fit] = fits.as_slice() else { panic!("{fits:#?}") };
        assert_eq!(fit.kind, IssueKind::FitShrink);
        assert!(
            fit.message
                .contains("autofit requested; PowerPoint will shrink the text"),
            "{}",
            fit.message
        );
        assert!(
            warnings.iter().all(|w| !w.message.contains("fill 'content'")),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_table_fill_is_not_checked() {
        let rows = "table(columns: 2, rows: 24pt, ..range(40).map(i => ([Row #i], [Value #i])).flatten())";
        let source = format!(
            "{TEMPLATE}#set page(width: 1280pt, height: 720pt, margin: 0pt)\n\
             #[#place(hide(box(width: 1pt, height: 1pt))) #label(\"pptx:slide:1:layout:Title and Object\")]\n\
             #[#place(dx: 66pt, dy: 144pt, box(width: 828pt, {rows})) #label(\"pptx:slide:1:ph:content\")]\n"
        );
        let (fits, _) = fits(&source);
        assert!(fits.is_empty(), "{fits:#?}");
    }

    // A deck must always be a package PowerPoint opens: every XML part
    // well-formed, every relationship's part there, every part with a
    // content type, whatever the document's text and the template hold.

    /// The package errors `pptx verify` finds in `deck`.
    fn package_errors(document: &PagedDocument, deck: &[u8]) -> Vec<String> {
        crate::verify::verify_pptx_bytes(document, deck, None)
            .unwrap()
            .assets
            .errors
    }

    /// Every XML part of `deck` that isn't well-formed.
    fn malformed_parts(deck: &[u8]) -> Vec<String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(deck)).unwrap();
        let names: Vec<String> = zip.file_names().map(str::to_string).collect();
        names
            .into_iter()
            .filter(|name| name.ends_with(".xml") || name.ends_with(".rels"))
            .filter(|name| {
                let mut xml = String::new();
                zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
                roxmltree::Document::parse(&xml).is_err()
            })
            .collect()
    }

    fn issues_of(report: &Report, kind: IssueKind) -> Vec<String> {
        report
            .issues
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| i.message.clone())
            .collect()
    }

    #[test]
    fn control_characters_leave_the_xml_well_formed() {
        let document = compile(
            "#set page(width: 960pt, height: 540pt)\n\
             Hello #\"a\\u{1}b\\u{8}c\\u{b}d\"\n\n\
             #table(columns: 2, [f\\u{1}], [g\\u{c}])\n",
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        assert_eq!(malformed_parts(&pptx.bytes), Vec::<String>::new());
        let slide = part(&pptx.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(slide.contains(">Hello abc<") && slide.contains(">f<"), "{slide}");
        assert!(package_errors(&document, &pptx.bytes).is_empty());
        assert_eq!(
            issues_of(&pptx.report, IssueKind::Character).len(),
            1,
            "{:?}",
            pptx.report
        );
    }

    /// The test template with `edit` applied to its parts.
    fn edited_template(edit: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> Vec<u8> {
        let mut parts = test_template_parts();
        edit(&mut parts);
        zip_parts(&parts)
    }

    fn set_part(
        parts: &mut Vec<(String, Vec<u8>)>,
        path: &str,
        data: impl Into<Vec<u8>>,
    ) {
        parts.retain(|(p, _)| p != path);
        parts.push((path.to_string(), data.into()));
    }

    fn edit_part(
        parts: &mut [(String, Vec<u8>)],
        path: &str,
        f: impl Fn(String) -> String,
    ) {
        let (_, data) = parts.iter_mut().find(|(p, _)| p == path).unwrap();
        *data = f(String::from_utf8(std::mem::take(data)).unwrap()).into_bytes();
    }

    /// A page on `template` with a picture on it.
    fn picture_on(template: Vec<u8>) -> (PagedDocument, Pptx) {
        let document = compile_with(
            &format!(
                "{TEMPLATE}#set page(width: 1280pt, height: 720pt)\n#image(\"pic.png\", width: 100pt)\n"
            ),
            vec![("template.potx", template)],
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        (document, pptx)
    }

    #[test]
    fn a_picture_on_a_template_with_media_has_one_relationship() {
        let template = edited_template(|parts| {
            set_part(parts, "ppt/media/image1.jpeg", vec![0xff, 0xd8, 0xff, 0xd9]);
        });
        let (document, pptx) = picture_on(template);
        assert_eq!(package_errors(&document, &pptx.bytes), Vec::<String>::new());
        let rels = part(&pptx.bytes, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert_eq!(rels.matches("/image\"").count(), 1, "{rels}");
        assert!(rels.contains("../media/image2.png"), "{rels}");
    }

    #[test]
    fn deck_media_never_take_a_template_medias_name() {
        let template = edited_template(|parts| {
            set_part(parts, "ppt/media/image2.png", PNG.to_vec());
        });
        let (document, pptx) = picture_on(template);
        assert_eq!(package_errors(&document, &pptx.bytes), Vec::<String>::new());
        let rels = part(&pptx.bytes, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../media/image3.png"), "{rels}");
    }

    #[test]
    fn a_slide_goes_on_its_layouts_own_part() {
        // The master lists slideLayout2.xml ("Blank") first and
        // slideLayout1.xml ("Title Slide") second, and a layout whose part
        // is missing last.
        let template = edited_template(|parts| {
            edit_part(parts, "ppt/slideMasters/_rels/slideMaster1.xml.rels", |xml| {
                xml.replace("slideLayout1.xml", "SWAP")
                    .replace("slideLayout2.xml", "slideLayout1.xml")
                    .replace("SWAP", "slideLayout2.xml")
                    .replace(
                        "</Relationships>",
                        &format!(r#"<Relationship Id="rId9" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout9.xml"/></Relationships>"#),
                    )
            });
            edit_part(parts, "ppt/slideMasters/slideMaster1.xml", |xml| {
                xml.replace(
                    "</p:sldLayoutIdLst>",
                    r#"<p:sldLayoutId id="2147483659" r:id="rId9"/></p:sldLayoutIdLst>"#,
                )
            });
        });
        let document = compile_with(
            &format!("{TEMPLATE}{}", on_layout("Title Slide")),
            vec![("template.potx", template)],
        );
        let pptx = pptx(&document, &PptxOptions::default()).unwrap();
        let rels = part(&pptx.bytes, "ppt/slides/_rels/slide1.xml.rels").unwrap();
        assert!(rels.contains("../slideLayouts/slideLayout1.xml"), "{rels}");
        let skipped = issues_of(&pptx.report, IssueKind::Template);
        assert!(skipped.iter().any(|m| m.contains("slideLayout9.xml")), "{skipped:?}");
    }

    #[test]
    fn a_template_part_the_deck_lacks_leaves_no_relationship() {
        let template = edited_template(|parts| {
            // A second master with its own layout.
            set_part(
                parts,
                "ppt/slideMasters/slideMaster2.xml",
                part_of(parts, "ppt/slideMasters/slideMaster1.xml"),
            );
            set_part(
                parts,
                "ppt/slideMasters/_rels/slideMaster2.xml.rels",
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout5.xml"/><Relationship Id="rId2" Type="{REL}/theme" Target="../theme/theme1.xml"/></Relationships>"#
                ),
            );
            set_part(
                parts,
                "ppt/slideLayouts/slideLayout5.xml",
                part_of(parts, "ppt/slideLayouts/slideLayout2.xml"),
            );
            set_part(
                parts,
                "ppt/slideLayouts/_rels/slideLayout5.xml.rels",
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster2.xml"/></Relationships>"#
                ),
            );
            // A layout with a VML drawing and one with a relationship to a
            // part the template doesn't have.
            set_part(parts, "ppt/drawings/vmlDrawing1.vml", "<xml/>");
            edit_part(parts, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", |xml| {
                xml.replace("</Relationships>", &format!(r#"<Relationship Id="rId2" Type="{REL}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/></Relationships>"#))
            });
            edit_part(parts, "ppt/slideLayouts/_rels/slideLayout3.xml.rels", |xml| {
                xml.replace("</Relationships>", &format!(r#"<Relationship Id="rId2" Type="{REL}/image" Target="../media/gone.png"/></Relationships>"#))
            });
            // Its content types, as a template carries them.
            set_part(
                parts,
                "[Content_Types].xml",
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/></Types>"#,
            );
        });
        let (document, pptx) = picture_on(template);
        assert_eq!(package_errors(&document, &pptx.bytes), Vec::<String>::new());
        assert!(part(&pptx.bytes, "ppt/slideLayouts/slideLayout5.xml").is_none());
        assert!(part(&pptx.bytes, "ppt/drawings/vmlDrawing1.vml").is_some());
        let types = part(&pptx.bytes, "[Content_Types].xml").unwrap();
        assert!(types.contains("/ppt/drawings/vmlDrawing1.vml"), "{types}");
        let dropped = issues_of(&pptx.report, IssueKind::Template);
        assert!(dropped.iter().any(|m| m.contains("ppt/media/gone.png")), "{dropped:?}");
    }

    fn part_of(parts: &[(String, Vec<u8>)], path: &str) -> Vec<u8> {
        parts.iter().find(|(p, _)| p == path).unwrap().1.clone()
    }

    #[test]
    fn every_template_media_part_has_a_content_type() {
        let template = edited_template(|parts| {
            set_part(parts, "ppt/media/hdphoto1.wdp", vec![0x49, 0x49, 0xbc, 0x01]);
            set_part(parts, "ppt/media/media1.xyz", vec![0]);
        });
        let (document, pptx) = picture_on(template);
        assert_eq!(package_errors(&document, &pptx.bytes), Vec::<String>::new());
        let types = part(&pptx.bytes, "[Content_Types].xml").unwrap();
        assert!(
            types.contains(r#"Extension="wdp" ContentType="image/vnd.ms-photo""#),
            "{types}"
        );
        assert!(
            types.contains(r#"Extension="xyz" ContentType="application/octet-stream""#),
            "{types}"
        );
    }

    #[test]
    fn sizes_powerpoint_lacks_are_clamped_and_reported() {
        let small = compile(
            "#set page(width: 20pt, height: 20pt, margin: 0pt)\n#text(size: 0.1pt)[tiny]\n",
        );
        let pptx_small = pptx(&small, &PptxOptions::default()).unwrap();
        let presentation = part(&pptx_small.bytes, "ppt/presentation.xml").unwrap();
        assert!(
            presentation.contains(r#"<p:sldSz cx="914400" cy="914400"/>"#),
            "{presentation}"
        );
        let slide = part(&pptx_small.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(
            slide.contains(r#"sz="100""#) && !slide.contains(r#"sz="10""#),
            "{slide}"
        );
        assert_eq!(issues_of(&pptx_small.report, IssueKind::PageSize).len(), 1);
        assert_eq!(issues_of(&pptx_small.report, IssueKind::FontSize).len(), 1);

        let large = compile(
            "#set page(width: 300cm, height: 300cm, margin: 0pt)\n#text(size: 5000pt)[A]\n",
        );
        let pptx_large = pptx(&large, &PptxOptions::default()).unwrap();
        let presentation = part(&pptx_large.bytes, "ppt/presentation.xml").unwrap();
        assert!(
            presentation.contains(r#"<p:sldSz cx="51206400" cy="51206400"/>"#),
            "{presentation}"
        );
        let slide = part(&pptx_large.bytes, "ppt/slides/slide1.xml").unwrap();
        assert!(
            slide.contains(r#"sz="400000""#) && !slide.contains(r#"sz="500000""#),
            "{slide}"
        );
        assert_eq!(issues_of(&pptx_large.report, IssueKind::FontSize).len(), 1);
    }
}
