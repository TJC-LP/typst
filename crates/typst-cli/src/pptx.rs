//! `typst pptx`: export to `PowerPoint` with checks, verify a deck, and list a
//! template's layouts.
//!
//! `typst compile` to a `.pptx` file keeps Typst's exit codes: warnings never
//! fail it. The commands here are for CI and give exit codes a meaning
//! beyond that: 2 when the deck lost
//! content or is corrupt, and 3 when `--strict-warnings` is set and warnings
//! were recorded. Their usage errors exit 1, not clap's 2 (see
//! [`invoked`]).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use ecow::eco_format;
use typst::World;
use typst::diag::{
    At, HintedStrResult, SourceDiagnostic, SourceResult, StrResult, Warned,
};
use typst::layout::PageRanges;
use typst::syntax::Span;
use typst_layout::PagedDocument;
use typst_pptx::PptxOptions;
use typst_pptx::input::template_compat::{parse_template, placeholder_keys};
use typst_pptx::verify::{VerifyReport, text_accounting, verify_pptx_bytes};

use crate::args::pptx::{
    PptxCommand, PptxExportCommand, PptxListLayoutsCommand, PptxSubcommand,
    PptxVerifyCommand,
};
use crate::args::{
    Command, CompileArgs, DiagnosticFormat, Input, Output, OutputFormat, Pages,
    ProcessArgs, WorldArgs,
};
use crate::compile::{CompileConfig, print_diagnostics};
use crate::world::SystemWorld;
use crate::{set_exit_code, set_failed};

/// Exit code when the deck lost content or is corrupt: text the compiled
/// pages claim but the deck lacks, or a verify ERROR finding.
const EXIT_CONTENT_ERROR: u8 = 2;

/// Exit code when `--strict-warnings` is set and warnings were recorded.
const EXIT_STRICT_WARNINGS: u8 = 3;

pub fn is_extension(extension: &OsStr) -> bool {
    extension.eq_ignore_ascii_case("pptx")
}

fn selects_pptx(args: &CompileArgs) -> bool {
    match args.format {
        Some(format) => format == OutputFormat::Pptx,
        None => {
            matches!(&args.output, Some(Output::Path(path)) if path.extension().is_some_and(is_extension))
        }
    }
}

/// Prepare the input used by templates to lay themselves out for `PowerPoint`.
pub fn prepare(command: &mut Command) {
    let world = match command {
        Command::Compile(command) if selects_pptx(&command.args) => {
            &mut command.args.world
        }
        Command::Watch(command) if selects_pptx(&command.args) => &mut command.args.world,
        Command::Pptx(command) => match &mut command.command {
            PptxSubcommand::Export(command) => &mut command.world,
            PptxSubcommand::Verify(command) => &mut command.world,
            PptxSubcommand::ListLayouts(_) => return,
        },
        _ => return,
    };
    if !world.inputs.iter().any(|(key, _)| key == "pptx") {
        world.inputs.push(("pptx".into(), "true".into()));
    }
}

/// Write a deck for `typst compile` or `typst watch` and preserve export warnings.
pub fn export_paged(
    document: &PagedDocument,
    config: &CompileConfig,
) -> Warned<SourceResult<Vec<Output>>> {
    let options =
        pptx_options(config.creation_timestamp, config.ppi, config.pages.clone());
    let Warned { output, warnings } = typst_pptx::export(document, &options);
    let output = output.and_then(|buffer| {
        config
            .output
            .write(&buffer)
            .map_err(|err| eco_format!("failed to write PPTX file ({err})"))
            .at(Span::detached())?;
        Ok(vec![config.output.clone()])
    });
    Warned { output, warnings }
}

/// Execute a `typst pptx` command.
pub fn pptx(command: &'static PptxCommand) -> HintedStrResult<()> {
    match &command.command {
        PptxSubcommand::Export(command) => export(command),
        PptxSubcommand::Verify(command) => verify(command),
        PptxSubcommand::ListLayouts(command) => list_layouts(command),
    }
}

/// Whether the command line runs `typst pptx`: its first argument that is
/// neither a flag nor a global flag's value is `pptx`.
pub fn invoked() -> bool {
    is_pptx_invocation(std::env::args_os().skip(1))
}

fn is_pptx_invocation(args: impl IntoIterator<Item = OsString>) -> bool {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            // The global flags that take a separate value.
            Some("--cert" | "--color") => {
                args.next();
            }
            Some(flag) if flag.starts_with('-') => {}
            Some(name) => return name == "pptx",
            None => return false,
        }
    }
    false
}

/// Export a Typst file to a deck, check what it lost, and set the exit code.
fn export(command: &'static PptxExportCommand) -> HintedStrResult<()> {
    let output = command
        .output
        .clone()
        .or_else(|| command.output_flag.clone())
        .unwrap_or_else(|| command.input.with_extension("pptx"));

    let (world, Warned { output: document, mut warnings }) =
        compile(&command.input, &command.world, &command.process)?;
    let document = match document {
        Ok(document) => document,
        Err(errors) => {
            return fail(&world, &errors, &warnings, command.process.diagnostic_format);
        }
    };

    let timestamp = command
        .world
        .creation_timestamp
        .map(|time| {
            DateTime::from_timestamp(time, 0).ok_or("creation timestamp is out of range")
        })
        .transpose()?;
    let pages = page_ranges(command.pages.as_deref());
    let options = pptx_options(timestamp, command.ppi, pages.clone());
    let pptx =
        typst_pptx::pptx(&document, &options).map_err(|err| eco_format!("{err}"))?;
    warnings.extend(pptx.report.warnings());
    std::fs::write(&output, &pptx.bytes)
        .map_err(|err| eco_format!("failed to write PPTX file ({err})"))?;

    let wants_verify = command.verify || command.report.is_some();
    let mut errors = Vec::new();
    let mut report = None;
    if wants_verify {
        report = Some(
            verify_pptx_bytes(&document, &pptx.bytes, pages.as_ref())
                .map_err(|err| eco_format!("failed to verify the deck ({err:#})"))?,
        );
    } else {
        match text_accounting(&document, &pptx.bytes, pages.as_ref()) {
            Ok(section) => errors.extend(section.missing.iter().map(|missing| {
                SourceDiagnostic::error(
                    Span::detached(),
                    eco_format!(
                        "the deck lost text: {token:?} claimed \u{d7}{claimed} by \
                         compiled page {page}, found \u{d7}{found} in exported XML",
                        token = missing.token,
                        claimed = missing.claimed,
                        page = missing.page,
                        found = missing.found,
                    ),
                )
            })),
            Err(err) => warnings.push(SourceDiagnostic::warning(
                Span::detached(),
                eco_format!("text accounting unavailable ({err:#})"),
            )),
        }
    }

    print_diagnostics(&world, &errors, &warnings, command.process.diagnostic_format)
        .map_err(|err| eco_format!("failed to print diagnostics ({err})"))?;

    let mut error_count = errors.len();
    if let Some(report) = &report {
        print_verify_report(&command.input, &output, report);
        if let Some(path) = &command.report {
            write_report(report, path)?;
        }
        error_count += report.error_count();
    }

    finish(command.strict_warnings, error_count, &warnings);
    Ok(())
}

/// Verify a deck against the Typst file it was exported from, and set the
/// exit code.
fn verify(command: &'static PptxVerifyCommand) -> HintedStrResult<()> {
    let deck = command
        .pptx
        .clone()
        .unwrap_or_else(|| command.input.with_extension("pptx"));
    let bytes = std::fs::read(&deck).map_err(|err| {
        eco_format!("failed to read PPTX file {} ({err})", deck.display())
    })?;

    let (world, Warned { output: document, warnings }) =
        compile(&command.input, &command.world, &command.process)?;
    let document = match document {
        Ok(document) => document,
        Err(errors) => {
            return fail(&world, &errors, &warnings, command.process.diagnostic_format);
        }
    };

    let pages = page_ranges(command.pages.as_deref());
    let report = verify_pptx_bytes(&document, &bytes, pages.as_ref())
        .map_err(|err| eco_format!("failed to verify {} ({err:#})", deck.display()))?;

    print_diagnostics(&world, &[], &warnings, command.process.diagnostic_format)
        .map_err(|err| eco_format!("failed to print diagnostics ({err})"))?;
    print_verify_report(&command.input, &deck, &report);
    if let Some(path) = &command.report {
        write_report(&report, path)?;
    }

    finish(command.strict_warnings, report.error_count(), &warnings);
    Ok(())
}

/// Print a template's masters, layouts and placeholders, with each
/// placeholder's fill key as the Typst package exposes it.
fn list_layouts(command: &PptxListLayoutsCommand) -> HintedStrResult<()> {
    let path = command.template.as_path();
    if !path.exists() {
        Err(eco_format!("template file not found: {}", path.display()))?;
    }
    let parsed = parse_template(path).map_err(|err| eco_format!("{err:#}"))?;

    println!("\n┌─ TEMPLATE LAYOUTS");
    println!("│  File: {}", path.display());
    for (master_idx, master) in parsed.masters.iter().enumerate() {
        println!("│");
        println!("│  Master {}: {}", master_idx, master.name);
        if master.layouts.is_empty() {
            println!("│    (no layouts)");
            continue;
        }
        for (layout_idx, layout) in master.layouts.iter().enumerate() {
            println!("│");
            println!("│    Layout {}: \"{}\"", layout_idx, layout.name);
            if layout.placeholders.is_empty() {
                println!("│      (no placeholders)");
                continue;
            }
            // The fill keys exactly as the Typst package exposes them
            // (`template.layouts.<layout>.placeholders.keys()`); slide()
            // rejects any other key.
            let keys = placeholder_keys(layout);
            for (key, ph) in keys.iter().zip(&layout.placeholders) {
                let frame = format!(
                    "({:.0}, {:.0}) {:.0}×{:.0} pt",
                    ph.frame.x_pt, ph.frame.y_pt, ph.frame.w_pt, ph.frame.h_pt
                );
                let kind = ph.ph_type.as_deref().unwrap_or("<content>");
                println!("│      • {key} ({kind}, idx={}) @ {frame}", ph.idx);
            }
        }
    }
    println!("└─");

    println!("\nTo use a layout in your Typst file:");
    println!("  #show: presentation(template)");
    println!("  #slide(\"Layout Name\", fills: (title: [Slide Title]))");
    println!(
        "Fill keys must match the placeholder keys listed above; slide() rejects \
         unknown keys."
    );
    Ok(())
}

/// Compile a Typst file to pages, in a world built from the same arguments
/// `typst compile` takes.
fn compile(
    input: &Path,
    world: &'static WorldArgs,
    process: &ProcessArgs,
) -> HintedStrResult<(SystemWorld, Warned<SourceResult<PagedDocument>>)> {
    let input = Input::Path(input.to_path_buf());
    let world = SystemWorld::new(Some(&input), world, process)
        .map_err(|err| eco_format!("{err}"))?;
    world.source(world.main()).map_err(|err| err.to_string())?;
    let result = typst::compile::<PagedDocument>(&world);
    Ok((world, result))
}

/// Print a failed compile's diagnostics and fail with exit code 1.
fn fail(
    world: &SystemWorld,
    errors: &[SourceDiagnostic],
    warnings: &[SourceDiagnostic],
    format: DiagnosticFormat,
) -> HintedStrResult<()> {
    set_failed();
    print_diagnostics(world, errors, warnings, format)
        .map_err(|err| eco_format!("failed to print diagnostics ({err})"))?;
    Ok(())
}

fn pptx_options(
    timestamp: Option<DateTime<Utc>>,
    ppi: Option<f64>,
    pages: Option<PageRanges>,
) -> PptxOptions {
    PptxOptions {
        timestamp: timestamp.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        pixel_per_pt: ppi.map_or(PptxOptions::default().pixel_per_pt, |ppi| ppi / 72.0),
        pages,
    }
}

/// The page ranges a `--pages` argument selects, as `typst compile` reads
/// them.
fn page_ranges(pages: Option<&[Pages]>) -> Option<PageRanges> {
    pages.map(|pages| PageRanges::new(pages.iter().map(|r| r.0.clone()).collect()))
}

fn print_verify_report(input: &Path, deck: &Path, report: &VerifyReport) {
    eprintln!("┌─ VERIFY");
    eprintln!("│  Source: {}", input.display());
    eprintln!("│  PPTX:   {}", deck.display());
    eprintln!("└─");
    eprintln!("{}", report.render_human());
}

/// Write the report as JSON (`schema_version` 1).
fn write_report(report: &VerifyReport, path: &PathBuf) -> StrResult<()> {
    let mut json = report.to_json().map_err(|err| eco_format!("{err:#}"))?;
    json.push('\n');
    std::fs::write(path, json).map_err(|err| {
        eco_format!("failed to write verify report {} ({err})", path.display())
    })
}

/// Set the exit code: 2 when the deck lost content or is corrupt, else 3
/// when `--strict-warnings` is set and a counted warning was recorded.
fn finish(strict_warnings: bool, error_count: usize, warnings: &[SourceDiagnostic]) {
    if error_count > 0 {
        eprintln!(
            "exit {EXIT_CONTENT_ERROR}: content loss or corruption detected \
             (see the errors above)"
        );
        set_exit_code(EXIT_CONTENT_ERROR);
    } else if strict_warnings && warnings.iter().any(counts_as_warning) {
        eprintln!(
            "exit {EXIT_STRICT_WARNINGS}: warnings present and --strict-warnings is set"
        );
        set_exit_code(EXIT_STRICT_WARNINGS);
    }
}

/// Whether a warning trips `--strict-warnings`. An unknown font family
/// doesn't: the text falls back to another font and nothing is lost.
fn counts_as_warning(warning: &SourceDiagnostic) -> bool {
    !warning.message.starts_with("unknown font family")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn test_pptx_invocation() {
        assert!(is_pptx_invocation(args(&["pptx", "verify", "a.typ"])));
        assert!(is_pptx_invocation(args(&["--color", "never", "pptx", "export"])));
        assert!(is_pptx_invocation(args(&["--color=never", "pptx"])));
        assert!(is_pptx_invocation(args(&["--cert", "ca.pem", "pptx"])));
        assert!(!is_pptx_invocation(args(&["compile", "pptx"])));
        assert!(!is_pptx_invocation(args(&["compile", "pptx.typ", "deck.pptx"])));
        assert!(!is_pptx_invocation(args(&["--help"])));
    }
}
