# Coverage-guided fuzzing of the parsers

Status: implemented (approach 1, 2026-12-17). Differences from the first draft: committed seeds live in `fuzz/seeds/` apart from the grown corpus, and the corpus travels in the Actions cache instead of artifacts.

## Intent

The threat model lists "no coverage-guided fuzzing" as a gap for hostile input (adversary 7). The parsers already have
property tests that run with `cargo test`, but random generation does not follow code coverage and finds shallow bugs
only. A fuzzer that mutates inputs toward unexplored branches closes the gap and keeps checking after the code changes.

## Goals

- One fuzz target per parser of untrusted input: vault file header and envelope, SSH agent wire messages, CLI request
  protocol and references, CSV, `otpauth://`, pasted SSH keys, recovery shares, the breach list, `agent.toml`, and the
  updater's inputs (GitHub JSON, archives, signature and `SHA256SUMS` text, release notes).
- Each target asserts "no panic, no hang, no unbounded allocation", and a round trip where the property tests already
  have one.
- Runs in CI on a schedule and on demand, never blocking a pull request.
- Every crash found gets a fix and a regression test in the normal suite.

## Non-goals

- No change to what the app does, to its public surface or to its dependencies.
- No fuzzing of the cryptographic primitives (they are upstream crates) or of the UI.
- Not a replacement for the property tests, which stay.

## Constraints

- Scrigno is a binary crate (`src/main.rs`, no `lib.rs`), so the parsers cannot be imported from outside.
- The release build must stay byte-identical (`scripts/repro-build.sh`): fuzzing code must not enter the release binary.
- The toolchain is pinned (`rust-toolchain.toml`, 1.97.1). `cargo-fuzz` needs nightly for sanitizers; that stays inside
  `fuzz/`, which is its own crate and workspace with its own lockfile.
- Files stay under 500 lines; every module opens with `//!`.

## Approaches

1. **`cargo-fuzz` plus a library split (chosen).** `main.rs`'s module declarations move to `lib.rs`; `main.rs` becomes a
   thin entry point. Parsers are reachable by the fuzz crate through one `#[cfg(fuzzing)]` module (`fuzz_api`) that
   re-exports exactly the entry points, so nothing becomes public in normal builds. Trade-off: a mechanical but wide diff.
2. **`bolero` inside the crate.** No restructuring, but less standard tooling and no ClusterFuzzLite path. Rejected.
3. **More property tests.** Cheap but not coverage-guided; does not close the gap. Rejected.

## Design

- `src/lib.rs` holds the module tree that `main.rs` holds today; `src/main.rs` calls into it. `unsafe_code` lints,
  the allocator and `mod` visibility stay as they are.
- `fuzz/` is a separate crate (`scrigno-fuzz`, `[workspace]` of its own, `libfuzzer-sys`), depending on `scrigno` by
  path with the `cfg(fuzzing)` API. Targets live in `fuzz/fuzz_targets/`, seeds in `fuzz/seeds/<target>/` (small,
  committed; the corpus the fuzzer grows is `fuzz/corpus/`, not committed), `fuzz/run.sh` holding the libFuzzer flags.
- `.github/workflows/fuzz.yml`: nightly cron and `workflow_dispatch`, nightly toolchain pinned by date, one matrix job
  per target with a time budget, crash inputs uploaded as artifacts and the grown corpus kept in the Actions cache (written back by runs on main only), so each night starts where the last stopped; actions pinned by SHA; no
  secrets and read-only permissions.
- Docs: threat-model gap rewritten to what is true (what is fuzzed, what is not), CONTRIBUTING and CLAUDE.md commands,
  README development section, ARCHITECTURE module map.

## Left to the builder

Exact list and granularity of targets (merge small ones), seed contents, time budget per target, which re-exports the
`fuzz_api` needs, and how to keep `cfg(fuzzing)` warnings quiet (`unexpected_cfgs` in `Cargo.toml`).
