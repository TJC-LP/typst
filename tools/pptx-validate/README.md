# pptx-validate

Checks the PowerPoint export's fixture decks
(`crates/typst-pptx/tests/fixtures`) with the typst CLI, the way CI's
`PowerPoint export` job does:

```sh
cargo build -p typst-cli
tools/pptx-validate/export-fixtures.sh target/debug/typst target/pptx-fixtures
dotnet run --project tools/pptx-validate -c Release -- target/pptx-fixtures/*.pptx
```

- `export-fixtures.sh` exports every fixture twice with `typst compile
  --format pptx` (with `SOURCE_DATE_EPOCH` set and only typst's own fonts)
  and fails when the two exports of a fixture differ.
- `pptx-validate` (.NET 8) validates each deck against the Office 2019
  schema with the [Open XML SDK](https://github.com/dotnet/Open-XML-SDK) and
  fails on any validation error: the errors that make PowerPoint offer to
  repair a file, which the Rust tests' package checks don't see.

The Rust side of the same fixtures runs with `cargo test -p typst-pptx`:
`crates/typst-pptx/tests` checks each deck's package (content types,
relationships, ids), byte-identical exports, and that no text typst drew is
lost, plus what each fixture is about (tables, lists, templates, charts,
direct text boxes, pictures).
