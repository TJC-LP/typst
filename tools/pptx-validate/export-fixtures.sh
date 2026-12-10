#!/usr/bin/env bash
# Exports every fixture deck in crates/typst-pptx/tests/fixtures with a typst
# CLI, twice, and checks the two exports are byte-identical.
#
#   tools/pptx-validate/export-fixtures.sh TYPST OUT
#
# TYPST is the typst binary (e.g. target/debug/typst), OUT the folder the
# decks go in (OUT/<dir>-<name>.pptx). The fixtures' helper libraries are
# skipped. The template the template fixtures attach,
# templates/basic.pptx, is exported from templates/basic.typ first, into a
# copy of the fixtures. Validate the decks with
#
#   dotnet run --project tools/pptx-validate -c Release -- OUT/*.pptx
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: $0 TYPST OUT" >&2
  exit 2
fi
typst=$(realpath "$1")
out=$(realpath -m "$2")
repo=$(cd "$(dirname "$0")/../.." && pwd)
fixtures="$repo/crates/typst-pptx/tests/fixtures"

export SOURCE_DATE_EPOCH=1577934245
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
cp -R "$fixtures/." "$root/"
mkdir -p "$out"

export_deck() {
  "$typst" compile --root "$root" --ignore-system-fonts --format pptx "$root/$1" "$2"
}

export_deck templates/basic.typ "$root/templates/basic.pptx"

failed=0
count=0
while IFS= read -r rel; do
  case "$rel" in
    deck.typ | templates/frames.typ | templates/slides.typ) continue ;;
  esac
  name=$(echo "${rel%.typ}" | tr '/' '-')
  echo "--- $rel"
  export_deck "$rel" "$out/$name.pptx"
  export_deck "$rel" "$out/$name.again.pptx"
  if ! cmp -s "$out/$name.pptx" "$out/$name.again.pptx"; then
    echo "error: two exports of $rel differ" >&2
    failed=1
  fi
  rm "$out/$name.again.pptx"
  count=$((count + 1))
done < <(cd "$root" && find . -name '*.typ' | sed 's|^\./||' | sort)

echo "$count decks in $out"
exit $failed
