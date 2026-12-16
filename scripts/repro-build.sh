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
# byte for byte from the same checkout path. Windows is not covered.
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
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$root=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"

cargo build --release --locked ${target[@]+"${target[@]}"}
