//! Shared helpers for the `PowerPoint` export's integration tests: a world
//! rooted at `tests/fixtures`, compiling and exporting a fixture, reading
//! the deck's parts, and checking the package is well formed.

#![allow(dead_code)]

pub mod package;

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use typst_pptx::{Pptx, PptxOptions};

/// The fixtures' root: absolute paths in a fixture (`/deck.typ`) start here.
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The timestamp every export writes, so decks compare byte for byte.
pub const TIMESTAMP: &str = "2020-01-02T03:04:05Z";

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

/// Typst's own fonts, read once.
static SHARED: LazyLock<Shared> = LazyLock::new(|| {
    let fonts: Vec<Font> = typst_assets::fonts()
        .flat_map(|data| Font::iter(Bytes::new(data)))
        .collect();
    Shared {
        library: LazyHash::new(Library::builder().build()),
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
    }
});

/// Template files built from their `.typ` source, by path.
static BUILT: LazyLock<Mutex<HashMap<PathBuf, Bytes>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// A world whose files are the fixtures, with typst's own fonts.
struct FixtureWorld {
    main: Source,
}

fn id(path: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap()).intern()
}

fn real_path(id: FileId) -> PathBuf {
    fixtures().join(id.vpath().get_without_slash())
}

impl World for FixtureWorld {
    fn library(&self) -> &LazyHash<Library> {
        &SHARED.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &SHARED.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            return Ok(self.main.clone());
        }
        let bytes = self.file(id)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text.to_string()))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = real_path(id);
        if let Ok(bytes) = std::fs::read(&path) {
            return Ok(Bytes::new(bytes));
        }
        // A template file the fixtures attach is built from its source:
        // `templates/basic.pptx` is `templates/basic.typ`, exported.
        let source = path.with_extension("typ");
        if path.extension().is_some_and(|e| e == "pptx") && source.exists() {
            return Ok(build_template(&source));
        }
        // `templates/basic-bullets.pptx` is that template with its layouts'
        // placeholders drawing bullets themselves.
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if let Some(stem) = name.strip_suffix("-bullets.pptx") {
            let source = path.with_file_name(format!("{stem}.typ"));
            if source.exists() {
                return Ok(with_layout_bullets(&build_template(&source)));
            }
        }
        Err(FileError::NotFound(path))
    }

    fn font(&self, index: usize) -> Option<Font> {
        SHARED.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        Datetime::from_ymd(2020, 1, 2)
    }
}

fn build_template(source: &Path) -> Bytes {
    let mut built = BUILT.lock().unwrap();
    if let Some(bytes) = built.get(source) {
        return bytes.clone();
    }
    let rel = source
        .strip_prefix(fixtures())
        .unwrap()
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let bytes = Bytes::new(export(&compile_fixture(&rel)).bytes);
    built.insert(source.to_path_buf(), bytes.clone());
    bytes
}

/// A template file whose layouts' placeholders draw a bullet where they
/// say none (`a:buNone`), the first level at a hanging indent.
fn with_layout_bullets(template: &[u8]) -> Bytes {
    let mut zip = zip::ZipArchive::new(Cursor::new(template)).expect("a zip");
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let name = file.name().to_string();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name.starts_with("ppt/slideLayouts/") && name.ends_with(".xml") {
            data = String::from_utf8(data)
                .unwrap()
                .replace(r#"marL="0" indent="0""#, r#"marL="228600" indent="-228600""#)
                .replace("<a:buNone/>", r#"<a:buChar char="•"/>"#)
                .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&data).unwrap();
    }
    Bytes::new(out.finish().unwrap().into_inner())
}

fn diagnostics(errors: &[SourceDiagnostic]) -> String {
    errors
        .iter()
        .map(|d| format!("{:?}: {}", d.severity, d.message))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Compiles `text` as `/main.typ` among the fixtures.
pub fn compile_str(text: &str) -> PagedDocument {
    compile(Source::new(id("main.typ"), text.to_string()))
}

/// Compiles the fixture at `path`, relative to `tests/fixtures`.
pub fn compile_fixture(path: &str) -> PagedDocument {
    let text = std::fs::read_to_string(fixtures().join(path))
        .unwrap_or_else(|e| panic!("reading the fixture {path}: {e}"));
    compile(Source::new(id(path), text))
}

fn compile(main: Source) -> PagedDocument {
    let path = main.id().vpath().get_with_slash().to_string();
    let world = FixtureWorld { main };
    typst::compile::<PagedDocument>(&world)
        .output
        .unwrap_or_else(|errors| {
            panic!("{path} doesn't compile:\n{}", diagnostics(&errors))
        })
}

pub fn options() -> PptxOptions {
    PptxOptions {
        timestamp: Some(TIMESTAMP.into()),
        ..PptxOptions::default()
    }
}

/// Exports a document with a fixed timestamp.
pub fn export(document: &PagedDocument) -> Pptx {
    typst_pptx::pptx(document, &options()).expect("the export succeeds")
}

/// Compiles and exports `text`.
pub fn deck_str(text: &str) -> Deck {
    Deck::new(export(&compile_str(text)))
}

/// Compiles and exports a fixture.
pub fn deck_fixture(path: &str) -> Deck {
    Deck::new(export(&compile_fixture(path)))
}

/// An exported deck: its parts by name, and the export's report.
pub struct Deck {
    pub bytes: Vec<u8>,
    pub report: typst_pptx::Report,
    pub parts: BTreeMap<String, Vec<u8>>,
}

impl Deck {
    pub fn new(pptx: Pptx) -> Self {
        let parts = unzip(&pptx.bytes);
        Self { bytes: pptx.bytes, report: pptx.report, parts }
    }

    /// A part's XML.
    pub fn xml(&self, name: &str) -> String {
        self.try_xml(name).unwrap_or_else(|| {
            panic!(
                "no part {name}; the deck has {:?}",
                self.parts.keys().collect::<Vec<_>>()
            )
        })
    }

    pub fn try_xml(&self, name: &str) -> Option<String> {
        self.parts
            .get(name)
            .map(|bytes| String::from_utf8(bytes.clone()).unwrap())
    }

    pub fn slide_count(&self) -> usize {
        self.parts.keys().filter(|name| is_slide(name)).count()
    }

    /// Slide `n`'s XML, from 1.
    pub fn slide(&self, n: usize) -> String {
        self.xml(&format!("ppt/slides/slide{n}.xml"))
    }

    pub fn slide_rels(&self, n: usize) -> String {
        self.xml(&format!("ppt/slides/_rels/slide{n}.xml.rels"))
    }

    /// The parts whose names start with `prefix`.
    pub fn parts_under(&self, prefix: &str) -> Vec<&str> {
        self.parts
            .keys()
            .filter(|name| name.starts_with(prefix))
            .map(String::as_str)
            .collect()
    }

    /// The layout part slide `n` goes on.
    pub fn slide_layout(&self, n: usize) -> String {
        let rels = self.slide_rels(n);
        let at = rels.find("../slideLayouts/").expect("the slide has a layout");
        let name = rels[at + 3..].split('"').next().unwrap();
        format!("ppt/{name}")
    }

    /// All the text of every slide, in order, each slide's paragraphs on
    /// lines of their own.
    pub fn all_text(&self) -> String {
        (1..=self.slide_count())
            .map(|n| paragraphs(&self.slide(n)).join("\n"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn is_slide(name: &str) -> bool {
    name.starts_with("ppt/slides/slide") && name.ends_with(".xml")
}

pub fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).expect("the deck is a zip");
    let mut parts = BTreeMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        parts.insert(file.name().to_string(), data);
    }
    parts
}

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// A whole part as it is; a fragment of one (a shape, a cell) inside an
/// element that declares the prefixes it uses.
fn rooted(xml: &str) -> String {
    if xml.starts_with("<?xml") {
        return xml.to_string();
    }
    format!(
        "<fragment xmlns:a=\"{A}\" xmlns:p=\"{P}\" xmlns:c=\"{C}\" xmlns:r=\"{R}\" \
         xmlns:m=\"{M}\" xmlns:mc=\"{MC}\" xmlns:a14=\"{A14}\">{xml}</fragment>"
    )
}

const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
/// Office Math.
pub const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";

/// The text of `xml`'s runs (`a:t`), unescaped and joined.
pub fn texts(xml: &str) -> String {
    let xml = rooted(xml);
    let doc = roxmltree::Document::parse(&xml).expect("the part parses");
    doc.descendants()
        .filter(|n| n.has_tag_name((A, "t")))
        .filter_map(|n| n.text())
        .collect()
}

/// The text of each of `xml`'s paragraphs (`a:p`), unescaped. An
/// equation's (Office Math) is the characters it draws: its runs' text and
/// its delimiters and operators.
pub fn paragraphs(xml: &str) -> Vec<String> {
    let xml = rooted(xml);
    let doc = roxmltree::Document::parse(&xml).expect("the part parses");
    doc.descendants()
        .filter(|n| n.has_tag_name((A, "p")))
        .map(|p| {
            p.descendants()
                .filter_map(|n| {
                    if n.has_tag_name((A, "t")) || n.has_tag_name((M, "t")) {
                        n.text()
                    } else if ["chr", "begChr", "sepChr", "endChr"]
                        .iter()
                        .any(|name| n.has_tag_name((M, *name)))
                    {
                        n.attribute((M, "val"))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .collect()
}

/// The XML of each of the slide's shapes (`p:sp`), top-level or grouped.
pub fn shapes(xml: &str) -> Vec<String> {
    let xml = rooted(xml);
    let doc = roxmltree::Document::parse(&xml).expect("the part parses");
    doc.descendants()
        .filter(|n| n.has_tag_name((P, "sp")))
        .map(|n| xml[n.range()].to_string())
        .collect()
}

/// The shape (`p:sp`) whose text contains `needle`.
pub fn shape_with(xml: &str, needle: &str) -> String {
    shapes(xml)
        .into_iter()
        .find(|sp| texts(sp).contains(needle))
        .unwrap_or_else(|| panic!("no shape with {needle:?} in {xml}"))
}

/// Every element of `xml` with the qualified tag name `tag` (such as
/// `a:tc`), in document order, as XML.
pub fn elements(xml: &str, tag: &str) -> Vec<String> {
    let (prefix, local) = tag.split_once(':').unwrap();
    let ns = match prefix {
        "a" => A,
        "p" => P,
        "c" => C,
        "m" => M,
        "mc" => MC,
        _ => panic!("unknown prefix {prefix}"),
    };
    let xml = rooted(xml);
    let doc = roxmltree::Document::parse(&xml).expect("the part parses");
    doc.descendants()
        .filter(|n| n.has_tag_name((ns, local)))
        .map(|n| xml[n.range()].to_string())
        .collect()
}

/// The first `a:off`/`a:ext` of `xml`, in pt: (x, y, w, h).
pub fn frame_pt(xml: &str) -> (f64, f64, f64, f64) {
    let attr = |tag: &str, name: &str| -> f64 {
        let at = xml.find(tag).unwrap_or_else(|| panic!("no {tag} in {xml}"));
        let rest = &xml[at..];
        let key = format!("{name}=\"");
        let start = rest.find(&key).unwrap() + key.len();
        let emu: i64 = rest[start..].split('"').next().unwrap().parse().unwrap();
        emu as f64 / 12700.0
    };
    (attr("<a:off", "x"), attr("<a:off", "y"), attr("<a:ext", "cx"), attr("<a:ext", "cy"))
}

/// The text the document's pages draw, as typst set it.
pub fn document_text(document: &PagedDocument) -> String {
    fn walk(frame: &Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                FrameItem::Group(group) => walk(&group.frame, out),
                FrameItem::Text(text) => {
                    out.push_str(&text.text);
                    out.push(' ');
                }
                _ => {}
            }
        }
    }
    let mut out = String::new();
    for page in document.pages() {
        walk(&page.frame, &mut out);
    }
    out
}

/// Checks every word typst drew is in the deck's text: what the deck
/// writes as text, or as the description of a picture of what typst drew
/// (an equation typst breaks across pages), loses none of it. Whitespace
/// is ignored, since the deck may break lines or join runs differently.
pub fn assert_text_kept(document: &PagedDocument, deck: &Deck, context: &str) {
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let parts = (1..=deck.slide_count()).map(|n| deck.slide(n)).collect::<String>();
    let described: String = parts
        .split(" descr=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(unescape)
        .collect();
    let have = squash(&(deck.all_text() + &described));
    // List markers typst drew as text are the deck's bullets and numbers.
    let bullets: Vec<String> = parts
        .split("<a:buChar char=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(unescape)
        .collect();
    let numbered = parts.contains("<a:buAutoNum");
    // In a placeholder the template draws the bullet.
    let bullet_glyph = |word: &str| matches!(word, "•" | "‣" | "–" | "◦" | "▪");
    let is_number = |word: &str| {
        word.len() <= 4
            && word.ends_with(['.', ')'])
            && word[..word.len() - 1].chars().all(|c| c.is_ascii_alphanumeric())
    };
    let drawn = document_text(document);
    let missing: Vec<&str> = drawn
        .split_whitespace()
        .filter(|word| !have.contains(&squash(word)))
        .filter(|word| !bullets.iter().any(|b| b == word))
        .filter(|word| !(numbered && is_number(word)))
        .filter(|word| !bullet_glyph(word))
        .collect();
    assert!(
        missing.is_empty(),
        "{context}: the deck lost text typst drew: {missing:?}\ndeck text:\n{}",
        deck.all_text()
    );
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
