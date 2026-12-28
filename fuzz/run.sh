#!/usr/bin/env bash
# Runs one fuzz target for a while: `fuzz/run.sh <target> [seconds]` (default 60). Run it from anywhere.
# The same flags are used by .github/workflows/fuzz.yml, so a crash found there repeats here.
#   - seeds/<target>   small valid inputs, committed: where the fuzzer starts
#   - corpus/<target>  what it grows from them: not committed
#   - a crash input lands in artifacts/<target>/; replay it with `cargo fuzz run <target> <that file>`
set -euo pipefail
cd "$(dirname "$0")"
target="${1:?usage: run.sh <target> [seconds]}"
seconds="${2:-60}"
# the longest input worth trying: a little above what each parser accepts as valid
case "$target" in
  update_archive) max_len=262144 ;;
  update_release_json | breach_list | csv_import) max_len=65536 ;;
  qr_picture) max_len=16384 ;;
  *) max_len=4096 ;;
esac
mkdir -p "corpus/$target" "seeds/$target"
exec cargo fuzz run "$target" "corpus/$target" "seeds/$target" -- \
  -max_total_time="$seconds" -max_len="$max_len" -timeout=10 -rss_limit_mb=2048
