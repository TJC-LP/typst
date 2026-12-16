//! Native PPTX compilation and `typst pptx export`, `verify` and `list-layouts`: their exit codes (a CI
//! contract: 0 clean or warnings, 1 usage or compile error, 2 content loss
//! or corruption, 3 warnings under `--strict-warnings`) and the verify
//! report's JSON.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

/// Prose, a list and a table: exports without loss.
const CLEAN: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Verify Probe Deck

Alphaline sentinel prose with several stable words for reconciliation.

- Bravoline bullet item
- Charlieline bullet item

#table(columns: 2, [Metric], [Value], [Deltaline], [42.5])
";

/// An empty strong emphasis: a compile warning, and nothing lost.
const WARN: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)

= Strict Warnings Probe

Echoline body paragraph that exports cleanly. **

Foxtrotline trailing prose after the empty strong emphasis.
";

/// An unknown font family before one typst embeds: a warning that never
/// trips --strict-warnings, and text the deck can name.
const UNKNOWN_FONT: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt, font: (\"Definitely Not A Real Font\", \"DejaVu Sans Mono\"))

= Info Floor Probe

Golfline body paragraph that exports cleanly under the fallback font.
";

/// A direct text box from y = 100 pt to 220 pt, and a table that starts
/// at about 182 pt, inside it.
const TEXT_OVER_TABLE: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#set text(size: 16pt)
#[#place(dx: 0pt, dy: 64pt, box(width: 400pt, height: 120pt, text(size: 12pt)[Echoline sentinel caption])) #label(\"pptx:slide:1:dtb:0:x=36.0;y=100.0;w=400.0;h=120.0;tv=top;as=1;af=1\")]

= Overlap Probe

#v(120pt)

#table(columns: 2, [Metric], [Value], [Deltaline], [42.5])
";

#[test]
fn test_compile_pptx() {
    let project = Project::new();
    let source = project.write("hello.typ", "Hello\n#pagebreak()\nWorld");
    let output = project.path("deck.PPTX");

    let run = typst(&["compile", "--format=pptx"]).arg(&source).output().unwrap();
    assert_exit(&run, 0);
    let deck = std::fs::read(project.path("hello.pptx")).unwrap();
    assert!(deck.starts_with(b"PK"));
    let deck = String::from_utf8_lossy(&deck);
    assert!(deck.contains("ppt/slides/slide2.xml"));
    assert!(!deck.contains("ppt/slides/slide3.xml"));

    let run = typst(&["compile"]).arg(&source).arg(&output).output().unwrap();
    assert_exit(&run, 0);
    assert!(std::fs::read(output).unwrap().starts_with(b"PK"));
}

#[test]
fn test_compile_pptx_input() {
    let project = Project::new();
    let source = project.write(
        "deck.typ",
        "#assert.eq(sys.inputs.at(\"pptx\", default: none), \"true\")",
    );
    let deck = project.path("deck.PPTX");

    for args in
        [&["compile", "--format=pptx"][..], &["pptx", "export"], &["pptx", "verify"]]
    {
        assert_exit(&typst(args).arg(&source).output().unwrap(), 0);
    }
    assert_exit(&typst(&["compile"]).arg(&source).arg(&deck).output().unwrap(), 0);
    for args in [
        &["compile", "--format=pptx", "--input=pptx=no"][..],
        &["pptx", "export", "--input=pptx=no"],
        &["pptx", "verify", "--input=pptx=no"],
        &["compile"],
    ] {
        assert_exit(&typst(args).arg(&source).output().unwrap(), 1);
    }
    // An explicit format overrides the output extension.
    let run = typst(&["compile", "--format=pdf"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 1);
}

#[test]
fn test_compile_pptx_warnings() {
    let project = Project::new();
    let source = project.write(
        "deck.typ",
        "#metadata(\"0.0.0-stale\") <pptx:package-version>\n\
         = Intro <intro>\n#link((page: 9, x: 0pt, y: 0pt))[Back to the start]",
    );
    let deck = project.path("deck.pptx");

    let run = typst(&["compile"]).arg(&source).arg(&deck).output().unwrap();
    assert_exit(&run, 0);
    let warning = "warning: PowerPoint export, slide 1: link left off; the text stays";
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("warning: PowerPoint export: the template package is version 0.0.0-stale, but this exporter reads version"), "{stderr}");
    assert!(stderr.contains(warning), "{stderr}");
    assert!(
        stderr.contains("hint: slide 1: \"Back to the start\" links to a place in the document no page shows"),
        "{stderr}"
    );
    assert!(std::fs::read(&deck).unwrap().starts_with(b"PK"));

    let run = typst(&["compile", "--diagnostic-format=short"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains(warning), "{stderr}");

    let run = typst(&["compile"]).arg(&source).output().unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!stderr.contains("PowerPoint"), "{stderr}");
}

/// An outline, then four pages with a heading each, the fourth page with
/// a speaker note.
const FIVE_PAGES: &str = "\
#set page(width: 960pt, height: 540pt, margin: 36pt)
#outline()
#pagebreak()
= Pagetwo
#pagebreak()
= Pagethree
#pagebreak()
= Pagefour
#metadata((t: \"Note\", v: \"Fourthnote\")) <pdfpc>
#pagebreak()
= Pagefive
";

#[test]
fn test_compile_pptx_pages() {
    let project = Project::new();
    let source = project.write("deck.typ", FIVE_PAGES);
    let deck = project.path("deck.pptx");

    // Pages 2, 4 and 5 are three slides; the note of page 4 is the deck's
    // one note.
    let run = typst(&["compile", "--pages", "2,4-5"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!stderr.contains("--pages"), "{stderr}");
    assert!(!stderr.contains("link left off"), "{stderr}");
    assert!(stderr.contains("slides 1, 2 and 3:"), "{stderr}");
    let parts = String::from_utf8_lossy(&std::fs::read(&deck).unwrap()).into_owned();
    assert!(parts.contains("ppt/slides/slide3.xml"));
    assert!(!parts.contains("ppt/slides/slide4.xml"));
    assert!(parts.contains("ppt/notesSlides/notesSlide1.xml"));
    assert!(!parts.contains("ppt/notesSlides/notesSlide2.xml"));

    // The deck has the text of those pages, and not the others' (the
    // outline's and page 3's).
    let run = typst(&["pptx", "verify", "--pages", "2,4-5"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("across 3 page(s) / 3 slide(s)"), "{stderr}");
    let run = typst(&["pptx", "verify"]).arg(&source).arg(&deck).output().unwrap();
    assert_exit(&run, 2);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("found across 5 page(s) / 3 slide(s)"), "{stderr}");
    assert!(stderr.contains("\"pagethree\" claimed \u{d7}2"), "{stderr}");
    assert!(stderr.contains("\"contents\" claimed \u{d7}1"), "{stderr}");

    // The outline's entries for pages left out are left off, with a
    // warning.
    let run = typst(&["compile", "--pages", "1,3"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains(
            "warning: PowerPoint export, slide 1: link left off; the text stays"
        ),
        "{stderr}"
    );
    for page in [2, 4, 5] {
        assert!(
            stderr.contains(&format!("links to page {page}, which isn't exported")),
            "{stderr}"
        );
    }
    assert!(!stderr.contains("links to page 3"), "{stderr}");

    // Pages the document doesn't have: no deck.
    let run = typst(&["compile", "--pages", "6-"])
        .arg(&source)
        .arg(project.path("none.pptx"))
        .output()
        .unwrap();
    assert_exit(&run, 1);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains(
            "no page to export: --pages selects none of the document's 5 pages"
        ),
        "{stderr}"
    );
    assert!(!project.path("none.pptx").exists());
}

#[test]
fn test_pptx_export_pages() {
    let project = Project::new();
    let source = project.write("deck.typ", FIVE_PAGES);
    let deck = project.path("deck.pptx");

    // The deck lost nothing of the pages it has.
    let run = typst(&["pptx", "export", "--pages", "4-"])
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let parts = String::from_utf8_lossy(&std::fs::read(&deck).unwrap()).into_owned();
    assert!(parts.contains("ppt/slides/slide2.xml"));
    assert!(!parts.contains("ppt/slides/slide3.xml"));

    // --verify checks those pages.
    let report = project.path("deck.json");
    let run = typst(&["pptx", "export", "--pages", "2,5", "--verify", "--report"])
        .arg(&report)
        .arg(&source)
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("across 2 page(s) / 2 slide(s)"), "{stderr}");
    assert!(stderr.contains("verify: 0 error(s)"), "{stderr}");
    let json = read_json(&report);
    assert_eq!(json["text_runs"]["pages"], 2);
    assert_eq!(json["text_runs"]["slides"], 2);

    let run = typst(&["pptx", "export", "--pages", "0"])
        .arg(&source)
        .output()
        .unwrap();
    assert_exit(&run, 1);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("page numbers start at one"), "{stderr}");
}

#[test]
fn test_pptx_export_and_report() {
    let project = Project::new();
    let deck = project.write("deck.typ", CLEAN);
    let report = project.path("deck.json");

    // A clean export exits 0 and writes the deck.
    let run = typst(&["pptx", "export"]).arg(&deck).output().unwrap();
    assert_exit(&run, 0);
    assert!(std::fs::read(project.path("deck.pptx")).unwrap().starts_with(b"PK"));

    // --report implies --verify and writes the schema 1 report; -o names the
    // deck.
    let out = project.path("out.pptx");
    let run = typst(&["pptx", "export"])
        .arg(&deck)
        .arg("-o")
        .arg(&out)
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    assert!(out.exists());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("verify: 0 error(s), 0 warning(s)"), "{stderr}");
    let json = read_json(&report);
    assert_eq!(json["schema_version"], 1);
    assert!(json["fit"].is_null(), "fit is reserved (null) in schema 1");
    for section in ["text_runs", "assets", "occlusion", "contrast", "duplicates"] {
        assert!(json.get(section).is_some(), "the report lacks {section}: {json:#}");
    }
    assert_eq!(json["text_runs"]["missing"].as_array().unwrap().len(), 0);
}

#[test]
fn test_pptx_verify_exits_two_on_loss() {
    let project = Project::new();
    let deck = project.write("deck.typ", CLEAN);
    assert_exit(&typst(&["pptx", "export"]).arg(&deck).output().unwrap(), 0);

    // The deck checks clean against its source, with the deck's path
    // defaulting to the source's.
    let run = typst(&["pptx", "verify"]).arg(&deck).output().unwrap();
    assert_exit(&run, 0);

    // A source that claims text the deck lacks: the deck lost it.
    let changed = project.write("changed.typ", format!("{CLEAN}\nZululine extra words"));
    let report = project.path("changed.json");
    let run = typst(&["pptx", "verify"])
        .arg(&changed)
        .arg(project.path("deck.pptx"))
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    assert_exit(&run, 2);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("ERROR [text-runs] text \"zululine\""), "{stderr}");
    assert!(stderr.contains("exit 2: content loss or corruption detected"), "{stderr}");
    let json = read_json(&report);
    let missing = json["text_runs"]["missing"].as_array().unwrap();
    assert!(missing.iter().any(|token| token["token"] == "zululine"), "{json:#}");
}

#[test]
fn test_pptx_text_over_table_exits_two() {
    let project = Project::new();
    let deck = project.write("deck.typ", TEXT_OVER_TABLE);
    let report = project.path("deck.json");
    let run = typst(&["pptx", "export"])
        .arg(&deck)
        .arg("--verify")
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    assert_exit(&run, 2);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.contains("ERROR [occlusion] ppt/slides/slide1.xml: text box"),
        "{stderr}"
    );
    let errors = read_json(&report)["occlusion"]["errors"].as_array().unwrap().clone();
    assert!(
        errors
            .iter()
            .any(|error| error.as_str().unwrap().contains("below the top of table")),
        "{errors:#?}"
    );
    // The deck is still written.
    assert!(project.path("deck.pptx").exists());
}

#[test]
fn test_pptx_turned_label_beside_table_verifies() {
    // A label turned up the side of a table: turned in the deck, beside
    // the table, not over it.
    let project = Project::new();
    let deck = project.write(
        "deck.typ",
        "#set page(width: 960pt, height: 540pt, margin: 40pt)\n\
         #set text(size: 16pt)\n\
         #grid(columns: 2, gutter: 6pt, align: horizon,\n\
         rotate(-90deg, reflow: true)[Region totals for the year],\n\
         table(columns: (120pt, 120pt), [North], [120], [South], [180],\n\
         [East], [90], [West], [70], [Mid], [10], [Sum], [470]))\n",
    );
    let run = typst(&["pptx", "export"])
        .arg(&deck)
        .arg("--verify")
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!stderr.contains("ERROR [occlusion]"), "{stderr}");
}

#[test]
fn test_pptx_strict_warnings_exit_three() {
    let project = Project::new();
    let deck = project.write("deck.typ", WARN);

    let run = typst(&["pptx", "export"]).arg(&deck).output().unwrap();
    assert_exit(&run, 0);
    assert!(run.stdout.is_empty(), "diagnostics go to stderr");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("warning: no text within stars")
    );

    let run = typst(&["pptx", "export", "--strict-warnings"])
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 3);

    // verify's compile records the same warning.
    assert_exit(&typst(&["pptx", "verify"]).arg(&deck).output().unwrap(), 0);
    let run = typst(&["pptx", "verify", "--strict-warnings"])
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 3);

    // `typst compile` keeps Typst's exit codes: warnings never fail it.
    let run = typst(&["compile"])
        .arg(&deck)
        .arg(project.path("c.pptx"))
        .output()
        .unwrap();
    assert_exit(&run, 0);
}

#[test]
fn test_pptx_unknown_font_never_trips_strict_warnings() {
    let project = Project::new();
    let deck = project.write("deck.typ", UNKNOWN_FONT);
    let run = typst(&["pptx", "export", "--strict-warnings", "--ignore-system-fonts"])
        .arg(&deck)
        .output()
        .unwrap();
    assert_exit(&run, 0);
    assert!(String::from_utf8_lossy(&run.stderr).contains("unknown font family"));
}

#[test]
fn test_pptx_usage_and_compile_errors_exit_one() {
    let project = Project::new();
    let deck = project.write("deck.typ", CLEAN);

    // A typo'd flag must not be read as content loss (clap's own code is 2).
    let run = typst(&["pptx", "export"]).arg(&deck).arg("--verfy").output().unwrap();
    assert_exit(&run, 1);
    assert!(String::from_utf8_lossy(&run.stderr).contains("--verfy"));
    // A missing input, after a global flag and its value.
    assert_exit(&typst(&["--color", "never", "pptx", "verify"]).output().unwrap(), 1);

    // Outside `typst pptx`, clap's usage errors keep their code.
    assert_exit(&typst(&["compile", "--verfy"]).output().unwrap(), 2);

    // A compile error, a missing deck, and a deck that isn't one.
    let broken = project.write("broken.typ", "#let");
    assert_exit(&typst(&["pptx", "export"]).arg(&broken).output().unwrap(), 1);
    assert_exit(&typst(&["pptx", "verify"]).arg(&deck).output().unwrap(), 1);
    let not_a_deck = project.write("not.pptx", "not a zip");
    let run = typst(&["pptx", "verify"])
        .arg(&deck)
        .arg(&not_a_deck)
        .output()
        .unwrap();
    assert_exit(&run, 1);
}

#[test]
fn test_pptx_list_layouts() {
    let project = Project::new();
    let deck = project.write("deck.typ", CLEAN);
    assert_exit(&typst(&["pptx", "export"]).arg(&deck).output().unwrap(), 0);

    let run = typst(&["pptx", "list-layouts"])
        .arg(project.path("deck.pptx"))
        .output()
        .unwrap();
    assert_exit(&run, 0);
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("┌─ TEMPLATE LAYOUTS"), "{stdout}");
    assert!(stdout.contains("│  Master 0: "), "{stdout}");
    assert!(stdout.contains("│    Layout 0: \""), "{stdout}");

    let run = typst(&["pptx", "list-layouts"])
        .arg(project.path("none.pptx"))
        .output()
        .unwrap();
    assert_exit(&run, 1);
    assert!(String::from_utf8_lossy(&run.stderr).contains("template file not found"));
}

/// The Typst CLI with these arguments.
fn typst(args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_typst"));
    command.args(args);
    command
}

#[track_caller]
fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "expected exit {code}\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

struct Project(TempDir);

impl Project {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, text: impl AsRef<str>) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, text.as_ref()).unwrap();
        path
    }
}
