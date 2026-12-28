#!/bin/sh
# Print the CHANGELOG.md section for one version, without its heading.
# The release workflow publishes this text; pull requests check that it exists.
set -eu

cd "$(dirname "$0")/.."
version=${1:-$(sed -n '/^version = "/{s/^version = "//;s/".*$//;p;q;}' Cargo.toml)}
notes=$(awk -v version="$version" '
  /^## / { if (found) exit; found = ($2 == version); next }
  found { print }
' CHANGELOG.md | sed '/./,$!d')
if [ -z "$notes" ]; then
  printf 'CHANGELOG.md has no entry for %s\n' "$version" >&2
  exit 1
fi
printf '%s\n' "$notes"
