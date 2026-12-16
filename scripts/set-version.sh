#!/usr/bin/env bash
# Stamps a release version into Cargo.toml ([package] only) and Cargo.lock.
# Called by semantic-release (prepare step) and by the release build job, so binaries report the real version.
set -euo pipefail

version="${1:?usage: set-version.sh <semver>}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "set-version: '$version' is not a valid semver version" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
awk -v v="$version" '
  /^\[/ { in_package = ($0 == "[package]") }
  in_package && !done && /^version[[:space:]]*=/ { print "version = \"" v "\""; done = 1; next }
  { print }
  END { if (!done) exit 1 }
' Cargo.toml > "$tmp" || { echo "set-version: no version key found in [package]" >&2; exit 1; }
cat "$tmp" > Cargo.toml

# Re-sync only the workspace package entry in Cargo.lock; third-party versions stay as locked.
cargo update --workspace --quiet
echo "set-version: Cargo.toml and Cargo.lock are now at $version"
