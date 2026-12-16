#!/usr/bin/env bash
# Fails if a hand-written Rust source file exceeds the line limit (see CLAUDE.md). Limit: LOC_LIMIT, default 500.
set -euo pipefail

limit="${LOC_LIMIT:-500}"
cd "$(dirname "$0")/.."

status=0
while IFS= read -r file; do
  lines="$(wc -l < "$file" | tr -d ' ')"
  if (( lines > limit )); then
    echo "::error file=${file}::${file} has ${lines} lines (limit ${limit}). Split it into a submodule."
    status=1
  fi
done < <(git ls-files --cached --others --exclude-standard -- '*.rs')

exit "$status"
