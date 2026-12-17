#!/usr/bin/env bash
# Writes what a release says about the code it is built from, for each target triple given:
#   <out-dir>/THIRD-PARTY-LICENSES-<target>.txt     licence notices of every crate in the binary (cargo-about,
#                                                   about.toml + about.hbs), packed into the archive by package.py
#   <out-dir>/scrigno-v<version>-<target>.cdx.json  CycloneDX SBOM of the same dependency graph (cargo-cyclonedx),
#                                                   attached to the release next to the archive, with its .sha256 line
# Run by the release workflow after set-version.sh, so the SBOM names the released version.
#
# usage: third-party.sh <version> <out-dir> <target-triple>...
# needs: cargo install --locked cargo-about --features cli && cargo install --locked cargo-cyclonedx
set -euo pipefail

version="${1:?usage: third-party.sh <version> <out-dir> <target-triple>...}"
out="${2:?usage: third-party.sh <version> <out-dir> <target-triple>...}"
shift 2
[[ $# -gt 0 ]] || { echo "third-party: give at least one target triple" >&2; exit 2; }

cd "$(dirname "$0")/.."
mkdir -p "$out"

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi; }

for target in "$@"; do
  # --fail: a crate whose licence cannot be read or matched stops the release instead of being left out
  cargo about generate --locked --fail --target "$target" -o "$out/THIRD-PARTY-LICENSES-$target.txt" about.hbs

  sbom="scrigno-v$version-$target"
  cargo cyclonedx --format json --spec-version 1.6 --target "$target" --override-filename "$sbom"
  # --override-filename takes the name without the extension and writes <name>.json
  mv "$sbom.json" "$out/$sbom.cdx.json"
  # same LF "<hash>  <file>" line as package.py writes, so SHA256SUMS covers the SBOMs too
  (cd "$out" && sha256 "$sbom.cdx.json" > "$sbom.cdx.json.sha256")
  echo "third-party: $target done"
done
