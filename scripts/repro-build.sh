#!/usr/bin/env bash
# Builds the release binary so that the same sources give the same bytes wherever the checkout lives:
# paths of the checkout, the cargo registry and the toolchain are rewritten to fixed names, and the build is
# locked to Cargo.lock. Used by the release builds and by the reproducibility check; run it yourself to verify
# a release (see SECURITY.md).
#
# usage: repro-build.sh [target-triple]     the binary lands in target/[<triple>/]release/
#
# Limits: the toolchain and the C linker must be the same ones (rust-toolchain.toml pins the compiler). On macOS
# the linker puts a UUID derived from the object file paths into the binary, so a macOS build only repeats
# byte for byte from the same checkout path. The release builds both Mac targets on an Intel Mac; a build of the
# Apple Silicon binary on an Apple Silicon Mac uses a different linker binary and is not checked to match.
# Windows is not covered.
set -euo pipefail

cd "$(dirname "$0")/.."
root="$PWD"

target=()
if [[ -n "${1:-}" ]]; then
  target=(--target "$1")
fi

export CARGO_INCREMENTAL=0
# a constant, so the result does not depend on when or from which commit the build is made
export SOURCE_DATE_EPOCH=1700000000
# Passed as CARGO_ENCODED_RUSTFLAGS (flags separated by 0x1f): RUSTFLAGS is split on spaces, which would break a
# checkout path that contains one. Flags already in RUSTFLAGS are kept, split the way cargo splits them.
read -ra flags <<< "${RUSTFLAGS:-}"
flags+=(
  "--remap-path-prefix=$root=/build"
  "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
  "--remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
)
CARGO_ENCODED_RUSTFLAGS="$(IFS=$'\x1f'; echo "${flags[*]}")"
export CARGO_ENCODED_RUSTFLAGS
unset RUSTFLAGS

cargo build --release --locked ${target[@]+"${target[@]}"}
