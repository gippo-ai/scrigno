#!/usr/bin/env bash
# PostToolUse hook (Edit|Write): enforce the 500-line limit on Rust source files (see CLAUDE.md).
# Reads the tool call as JSON on stdin. Exit 2 sends stderr back to Claude so it splits the file.

LIMIT=500

command -v jq >/dev/null 2>&1 || exit 0
file=$(jq -r '.tool_input.file_path // empty')

[[ "$file" == *.rs && -f "$file" ]] || exit 0

lines=$(wc -l < "$file" | tr -d ' ')
if (( lines > LIMIT )); then
  echo "$file has $lines lines (limit $LIMIT). Split it into a submodule (foo.rs -> foo/mod.rs + focused files) before continuing." >&2
  exit 2
fi
exit 0
