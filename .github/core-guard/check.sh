#!/usr/bin/env bash
# Checks that the committed tree (HEAD) changes upstream Typst's files only
# as its .github/core-guard/rules allows. Run it from anywhere in the
# repository; uncommitted changes are not checked.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
rules=.github/core-guard/rules
failures=0

fail() {
  echo "core guard: $1" >&2
  failures=$((failures + 1))
}

# The rules come from the same commit as the changes they allow.
if ! rules_text=$(git show "HEAD:$rules" 2>/dev/null); then
  echo "core guard: HEAD has no $rules" >&2
  exit 2
fi
upstream=$(awk '$1 == "upstream" { print $2 }' <<<"$rules_text")
if [ -z "$upstream" ]; then
  echo "core guard: $rules names no upstream commit" >&2
  exit 2
fi
if ! git cat-file -e "$upstream^{commit}" 2>/dev/null; then
  git fetch --quiet --no-tags --depth=1 https://github.com/typst/typst.git "$upstream"
fi

# The rule lines, as "<rule> <path>".
rule_lines=$(awk '!/^#/ && NF == 2 && $1 != "upstream" { print $1, $2 }' <<<"$rules_text")

# Prints the first rule line ("<rule> <path>") that matches a path, or nothing.
match_for() {
  awk -v p="$1" '
    (substr($2, length($2)) == "/" && index(p, $2) == 1) || p == $2 { print; exit }
  ' <<<"$rule_lines"
}

# "name version" for each package in a Cargo.lock read from stdin.
lock_packages() {
  awk '/^name = / { name = $3 } /^version = / { print name, $3 }' | tr -d '"' | sort -u
}

changes=$(git diff --no-renames --name-status "$upstream" HEAD)
used=""
while IFS=$'\t' read -r status path; do
  [ -n "$path" ] || continue
  match=$(match_for "$path")
  rule=${match%% *}
  [ -z "$match" ] || used+="${match#* }"$'\n'
  case "$rule" in
    ours | any) ;;
    add-only)
      removed=$(git diff --numstat "$upstream" HEAD -- "$path" | awk '{ print $2 }')
      if [ "$status" = D ] || [ "$removed" != 0 ]; then
        fail "$path may only gain lines, but this removes or changes $removed of upstream's lines"
      fi
      ;;
    lock)
      missing=$(comm -23 \
        <(git show "$upstream:$path" | lock_packages) \
        <(git show "HEAD:$path" 2>/dev/null | lock_packages))
      if [ -n "$missing" ]; then
        fail "$path changes or drops these packages of upstream's:"$'\n'"$(sed 's/^/  /' <<<"$missing")"
      fi
      ;;
    *)
      case "$status" in
        A) what="adds $path outside our crates" ;;
        D) what="deletes upstream Typst's $path" ;;
        *) what="changes upstream Typst's $path" ;;
      esac
      fail "this $what, and $rules doesn't allow that"
      ;;
  esac
done <<<"$changes"

# Every rule line has to match at least one changed file.
while read -r rule path; do
  [ -n "$path" ] || continue
  if ! grep -qxF "$path" <<<"$used"; then
    fail "$rules allows '$path', but nothing there differs from upstream; remove the line"
  fi
done <<<"$rule_lines"

count=$(grep -c . <<<"$changes" || true)
if [ "$failures" -gt 0 ]; then
  echo "core guard: $failures problem(s) against typst/typst@${upstream:0:7}." >&2
  echo "If a change is intended, allow it in $rules so reviewers see it. After merging upstream Typst, update the upstream line." >&2
  exit 1
fi
echo "core guard: ok. $count files differ from typst/typst@${upstream:0:7}, all as $rules allows."
