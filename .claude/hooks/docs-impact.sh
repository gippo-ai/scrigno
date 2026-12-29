#!/usr/bin/env bash
# PostToolUse hook (Edit|Write): remind Claude to update the docs after it changes code that the docs describe
# (security, vault format, platform behavior, release flow; see the maintaining-docs skill).
# Reads the tool call as JSON on stdin. Exit 2 sends stderr back to Claude. It fires once per session, so a long
# editing run is not nagged on every save.

command -v jq >/dev/null 2>&1 || exit 0
input=$(cat)
file=$(jq -r '.tool_input.file_path // empty' <<<"$input")
session=$(jq -r '.session_id // empty' <<<"$input")

case "$file" in
  */src/crypto/* | */src/recovery/* | */src/hardening.rs | */src/idle.rs | */src/screen_lock/* | */src/hotkey/* | */src/ui/quick/* | */src/vault/storage.rs | \
    */src/vault/device_key.rs | */src/vault/revision.rs | */src/vault/session/* | */src/vault/merge/* | */src/vault/changes.rs | */src/vault/attachment.rs | */src/ssh/agent/* | */src/ipc/* | */src/hub/* | */src/browser/* | */src/passkey/* | */src/import/* | */src/export/* | */src/qr/* | */extension/* | */src/peer/* | */src/winuser.rs | \
    */src/ssh/keys.rs | */src/fuzz_api.rs | */src/update/* | */fuzz/fuzz_targets/* | */deny.toml | */.github/workflows/* | */scripts/repro-build.sh) ;;
  *) exit 0 ;;
esac

marker="${TMPDIR:-/tmp}/scrigno-docs-impact-${session//[^A-Za-z0-9_-]/}"
[[ -e "$marker" ]] && exit 0
: >"$marker"

rel=${file#"${CLAUDE_PROJECT_DIR:-$PWD}/"}
cat >&2 <<EOF
docs impact: $rel is described by the docs (security, vault format, platform behavior or release flow).
Before you finish, use the maintaining-docs skill: update the doc that owns the change (docs/THREAT_MODEL.md for
protections and gaps, README.md, docs/ARCHITECTURE.md, SECURITY.md) and run python3 scripts/check-docs.py.
If the change has no visible behavior change, no doc edit is needed: say so in your report.
This reminder appears once per session.
EOF
exit 2
