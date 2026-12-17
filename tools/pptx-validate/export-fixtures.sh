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
# copy of the fixtures, and templates/basic-bullets.pptx made from it the
# way the tests make it (crates/typst-pptx/tests/support/mod.rs): its
# layouts' placeholders draw a bullet where they say none. Validate the
# decks with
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

# export_deck REL OUT [ARGS...]: further arguments go to `typst compile`.
export_deck() {
  "$typst" compile --root "$root" --ignore-system-fonts --format pptx "${@:3}" "$root/$1" "$2"
}

export_deck templates/basic.typ "$root/templates/basic.pptx"
python3 - "$root/templates/basic.pptx" "$root/templates/basic-bullets.pptx" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as src, \
        zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as dst:
    for info in src.infolist():
        data = src.read(info)
        if info.filename.startswith("ppt/slideLayouts/") and info.filename.endswith(".xml"):
            data = (data.decode("utf-8")
                    .replace('marL="0" indent="0"', 'marL="228600" indent="-228600"')
                    .replace("<a:buNone/>", '<a:buChar char="\u2022"/>')
                    .encode("utf-8"))
        dst.writestr(info.filename, data)
PY

failed=0
count=0

# export_twice REL OUT [ARGS...]: exports to OUT.pptx, and checks a second
# export is byte-identical.
export_twice() {
  local rel=$1 deck=$2
  shift 2
  export_deck "$rel" "$deck.pptx" "$@"
  export_deck "$rel" "$deck.again.pptx" "$@"
  if ! cmp -s "$deck.pptx" "$deck.again.pptx"; then
    echo "error: two exports of $rel $* differ" >&2
    failed=1
  fi
  rm "$deck.again.pptx"
  count=$((count + 1))
}

while IFS= read -r rel; do
  case "$rel" in
    deck.typ | templates/frames.typ | templates/slides.typ) continue ;;
  esac
  name=$(echo "${rel%.typ}" | tr '/' '-')
  echo "--- $rel"
  export_twice "$rel" "$out/$name"
done < <(cd "$root" && find . -name '*.typ' | sed 's|^\./||' | sort)

# Some of the pages fixture's pages, as `--pages` exports them.
echo "--- flow/pages.typ --pages 1,3,5-6"
export_twice flow/pages.typ "$out/flow-pages-some" --pages 1,3,5-6

echo "$count decks in $out"
exit $failed
