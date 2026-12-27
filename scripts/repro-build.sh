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
# On Windows the linker is the one of the installed Visual Studio Build Tools: the same version is needed, and the
# number is in the header of the program (`dumpbin /headers`, "linker version").
set -euo pipefail

cd "$(dirname "$0")/.."
root="$PWD"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
fixed=/
link=()
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    # rustc sees Windows paths, not those of this shell
    root="$(cygpath -w "$root")"
    cargo_home="$(cygpath -w "$cargo_home")"
    rustup_home="$(cygpath -w "$rustup_home")"
    # This shell rewrites what looks like a Unix path in the environment of a Windows program: the flags are kept out
    # of that, and have nothing in them that looks like one (the linker takes "-" for "/").
    export MSYS2_ENV_CONV_EXCL=CARGO_ENCODED_RUSTFLAGS
    fixed=
    # -Brepro: a hash of the program in place of the time it was linked. -DEBUG:NONE: no link to a file of debug
    # symbols, which has a random identifier and is not shipped.
    link=(-Clink-arg=-Brepro -Clink-arg=-DEBUG:NONE)
    ;;
esac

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
  "--remap-path-prefix=$root=${fixed}build"
  "--remap-path-prefix=$cargo_home=${fixed}cargo"
  "--remap-path-prefix=$rustup_home=${fixed}rustup"
  ${link[@]+"${link[@]}"}
)
CARGO_ENCODED_RUSTFLAGS="$(IFS=$'\x1f'; echo "${flags[*]}")"
export CARGO_ENCODED_RUSTFLAGS
unset RUSTFLAGS

cargo build --release --locked ${target[@]+"${target[@]}"}
