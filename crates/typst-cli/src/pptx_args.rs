//! `PowerPoint` command definitions shared by the CLI and its build script.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueHint};

use super::{ProcessArgs, WorldArgs};

/// Exports PPTX decks with checks, verifies them, and lists a template's
/// layouts.
#[derive(Debug, Clone, Parser)]
#[clap(after_long_help = PPTX_EXIT_CODES)]
pub struct PptxCommand {
    /// The PPTX command to run.
    #[command(subcommand)]
    pub command: PptxSubcommand,
}

/// Exit codes of `typst pptx export` and `typst pptx verify`.
#[rustfmt::skip]
const PPTX_EXIT_CODES: &str = "\
Exit codes (export, verify):
  0  success, possibly with warnings
  1  usage error, compile error, or export error
  2  completed, but content loss or corruption was detected
     (text the deck lost, or a verify ERROR finding)
  3  warnings were recorded and --strict-warnings was set

--strict-warnings counts compile and export warnings, except unknown font
families. Verify-report warnings (contrast, duplicates, orphaned media) are
advisory and never affect the exit code. `typst compile` to a .pptx file
keeps Typst's usual exit codes: warnings never fail it.";

/// What `typst pptx verify` checks.
#[rustfmt::skip]
const PPTX_VERIFY_HELP: &str = "\
Compiles the Typst file and checks a PPTX deck exported from it. No byte or
image comparison; the checks are structural and content-based:

  text-runs   every text-bearing frame node of the compiled document must
              appear among the exported <a:t> runs (slides, layouts, masters,
              notes) or chart <a:t>/<c:v> values           [ERROR]
  assets      media parts, relationships, and [Content_Types].xml must be
              mutually consistent                          [ERROR]
  occlusion   a near-full-slide opaque fill ordered after content in the
              spTree paints over that content, or a text shape overlaps a
              table on the same slide by more than 0.5 pt  [ERROR]
  contrast    a text run whose explicit color equals its enclosing shape or
              cell fill is invisible                       [WARN]
  duplicates  identical non-trivial text emitted by several shapes on one
              slide                                        [WARN]

--report writes a versioned JSON report ({schema_version: 1, text_runs,
assets, occlusion, contrast, duplicates, fit: null}).

Scope: verification is one-directional loss detection. It proves the compiled
document's content is present, not that the package contains nothing extra.
Text with no frame claim is ignored unless it exactly duplicates same-slide
shape text; an image the exporter consistently omits passes the assets check;
tokens shorter than two characters are not reconciled; and layout/master/
notes boilerplate can mask a token's loss from a slide.

Compile the file with the same --root, --input, font and package arguments
it was exported with, so the checks see the document the deck came from.";

/// A PPTX command.
#[derive(Debug, Clone, Subcommand)]
pub enum PptxSubcommand {
    /// Exports a Typst file to a PPTX deck and checks what the deck lost.
    ///
    /// Like `typst compile` to a .pptx file, with exit codes for CI: text
    /// the compiled pages claim but the deck lacks exits 2. With --verify
    /// (or --report), the deck also gets the checks of `typst pptx verify`.
    #[clap(after_long_help = PPTX_EXIT_CODES)]
    Export(PptxExportCommand),

    /// Checks a PPTX deck against the Typst file it was exported from.
    #[clap(after_long_help = PPTX_VERIFY_HELP)]
    Verify(PptxVerifyCommand),

    /// Lists a template's masters, layouts, and placeholders.
    ListLayouts(PptxListLayoutsCommand),
}

/// Exports a Typst file to a PPTX deck and checks what the deck lost.
#[derive(Debug, Clone, Parser)]
pub struct PptxExportCommand {
    /// Path to the input Typst file.
    #[clap(value_name = "INPUT.typ", value_hint = ValueHint::FilePath)]
    pub input: PathBuf,

    /// Path to the output PPTX file [default: <INPUT>.pptx].
    #[clap(value_name = "OUTPUT.pptx", value_hint = ValueHint::FilePath)]
    pub output: Option<PathBuf>,

    /// Path to the output PPTX file, as an option.
    #[clap(
        short = 'o',
        long = "output",
        value_name = "FILE",
        conflicts_with = "output",
        value_hint = ValueHint::FilePath
    )]
    pub output_flag: Option<PathBuf>,

    /// Verifies the exported deck (see `typst pptx verify --help`).
    #[arg(long)]
    pub verify: bool,

    /// Writes the JSON verify report to this file (implies --verify).
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub report: Option<PathBuf>,

    /// Exits 3 when compile or export warnings were recorded.
    #[arg(long)]
    pub strict_warnings: bool,

    /// The PPI (pixels per inch) for what the deck draws as a picture.
    ///
    /// [default: 192]
    #[arg(long = "ppi")]
    pub ppi: Option<f64>,

    /// World arguments.
    #[clap(flatten)]
    pub world: WorldArgs,

    /// Processing arguments.
    #[clap(flatten)]
    pub process: ProcessArgs,
}

/// Checks a PPTX deck against the Typst file it was exported from.
#[derive(Debug, Clone, Parser)]
pub struct PptxVerifyCommand {
    /// Path to the Typst file the deck was exported from.
    #[clap(value_name = "INPUT.typ", value_hint = ValueHint::FilePath)]
    pub input: PathBuf,

    /// Path to the PPTX deck to check [default: <INPUT>.pptx].
    #[clap(value_name = "DECK.pptx", value_hint = ValueHint::FilePath)]
    pub pptx: Option<PathBuf>,

    /// Writes the JSON verify report to this file.
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub report: Option<PathBuf>,

    /// Exits 3 when compile warnings were recorded.
    #[arg(long)]
    pub strict_warnings: bool,

    /// World arguments.
    #[clap(flatten)]
    pub world: WorldArgs,

    /// Processing arguments.
    #[clap(flatten)]
    pub process: ProcessArgs,
}

/// Lists a template's masters, layouts, and placeholders.
#[derive(Debug, Clone, Parser)]
pub struct PptxListLayoutsCommand {
    /// Path to the PPTX or POTX template.
    #[clap(value_name = "TEMPLATE.pptx", value_hint = ValueHint::FilePath)]
    pub template: PathBuf,
}
