#!/usr/bin/env bash
# Checks a release build of the typst CLI before it's packaged: its version
# line names the release version and commit, `typst update` refuses, and it
# exports a PDF and a PPTX.
#
# Usage: check-binary.sh <typst binary>
# Reads TYPST_VERSION and TYPST_COMMIT_SHA, as the build did.
set -euo pipefail

bin=$1
: "${TYPST_VERSION:?set TYPST_VERSION to the version the build was given}"
: "${TYPST_COMMIT_SHA:?set TYPST_COMMIT_SHA to the commit the build was given}"

fail() {
  echo "::error::$1" >&2
  exit 1
}

want="typst $TYPST_VERSION (${TYPST_COMMIT_SHA:0:8})"
got=$("$bin" --version | head -n 1)
[ "$got" = "$want" ] || fail "--version says '$got', not '$want'"
echo "version: $got"

if out=$("$bin" update 2>&1); then
  fail "typst update succeeded, but release builds must not update themselves: $out"
fi
grep -q "self-updating is not enabled" <<<"$out" ||
  fail "typst update failed, but not because self-update is off: $out"
echo "update: $out"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf '%s\n' \
  '#set page(width: 254mm, height: 142.875mm)' \
  '= Release check' \
  'A paragraph of text.' >"$work/check.typ"

"$bin" compile "$work/check.typ" "$work/check.pdf"
[ "$(head -c 5 "$work/check.pdf")" = "%PDF-" ] || fail "the PDF export isn't a PDF"

"$bin" compile "$work/check.typ" "$work/check.pptx"
[ "$(head -c 2 "$work/check.pptx")" = "PK" ] || fail "the PPTX export isn't a zip"
grep -aq "ppt/presentation.xml" "$work/check.pptx" ||
  fail "the PPTX export has no ppt/presentation.xml"
echo "export: PDF and PPTX written"
