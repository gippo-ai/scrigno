#!/usr/bin/env bash
# semantic-release verifyRelease hook: publishes the computed next version as a workflow step output.
# Outside GitHub Actions (no GITHUB_OUTPUT) it just prints the line.
set -euo pipefail

echo "version=${1:?usage: emit-version.sh <semver>}" >> "${GITHUB_OUTPUT:-/dev/stdout}"
