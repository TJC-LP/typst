#!/usr/bin/env bash
# Packs a release build as <asset>.tar.gz in the current directory: the
# binary as `typst`, with LICENSE and NOTICE, all at the archive's top level.
#
# Usage: package.sh <typst binary> <asset name>
# Run it from the repository's root, where LICENSE and NOTICE are.
set -euo pipefail

bin=$1
asset=$2
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

cp "$bin" "$stage/typst"
chmod 755 "$stage/typst"
cp LICENSE NOTICE "$stage/"
tar -czf "$asset.tar.gz" -C "$stage" typst LICENSE NOTICE
ls -l "$asset.tar.gz"
