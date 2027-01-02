# Contributing to Scrigno

Thank you for helping. Scrigno holds people's passwords, so the bar is correctness first: small, reviewed changes
with tests, and docs that say exactly what the code does.

- **Security problem?** Do not open an issue: follow [SECURITY.md](SECURITY.md).
- **Bug or idea?** Open an issue with the matching template before a large change, so the approach can be agreed first.
- **Conduct:** everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Set up

You need [Rust](https://rustup.rs) through rustup: the exact toolchain is pinned in `rust-toolchain.toml` and installed
on first build. Then:

```sh
git clone https://github.com/gippo-ai/scrigno.git
cd scrigno
pre-commit install          # once; pre-commit from `uv tool install pre-commit` or `brew install pre-commit`
SCRIGNO_HOME="$(mktemp -d)" cargo run    # a throwaway data directory, never your real vault
```

Each commit then runs formatting, secret and file checks and the docs check, and must follow Conventional Commits;
each push runs Clippy, rustdoc and the tests (see `.pre-commit-config.yaml`).

## Checks

CI runs all of these on Linux, macOS and Windows; run them before you push:

```sh
cargo fmt --check                           # formatting, configured in rustfmt.toml
cargo clippy --all-targets --locked -- -D warnings   # lints; warnings are errors
cargo test                                  # unit and end-to-end tests (incl. real OpenSSH tools when present)
cargo deny check                            # advisories, licences, sources (cargo install cargo-deny --locked)
scripts/check-loc.sh                        # source files stay under 500 lines
python3 scripts/check-docs.py               # doc links, paths and the project layout below match the repo
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked   # module docs build cleanly
```

After touching `#[cfg]` code, also run Clippy for the other platforms (analysis only, it does not link):
`cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings`, and the same for
`x86_64-unknown-linux-gnu`.

### Try the browser extension

After a change to `extension/` or `src/browser/`, run it in a real Chrome (or Chromium) with a temporary profile, the real
local program and a stand-in for the app. It needs Node.js 18 or later, takes a few seconds, and never touches your own browser:

```sh
cargo build
node tests/extension/run.mjs target/debug/scrigno    # SCRIGNO_TEST_CHROME=<path> picks the browser
```

After a change to passkeys, also try them on a public test site, with the real rules and signatures and a stand-in only for
your click. This one goes to the network, so nothing runs it for you:

```sh
node tests/extension/live.mjs target/debug/scrigno
```

### Fuzz a parser

The code that reads untrusted input is fuzzed (libFuzzer through `cargo-fuzz`, in `fuzz/`; CI runs every target nightly,
see `.github/workflows/fuzz.yml`). To run one target for a minute:

```sh
cargo install cargo-fuzz --locked
fuzz/run.sh vault_envelope 60      # targets: fuzz/fuzz_targets/; the nightly compiler is pinned in fuzz/rust-toolchain.toml
```

A crash, hang or out-of-memory input lands in `fuzz/artifacts/<target>/`. Replay it with
`cd fuzz && cargo fuzz run <target> artifacts/<target>/<file>`, add it as a regression test next to the other
`hostile_input` tests of the code it broke (it must fail first), then fix the code. A new parser of untrusted input gets
a wrapper in `src/fuzz_api.rs` (a function over `&[u8]` that never panics by itself), a file in `fuzz/fuzz_targets/` with
a `[[bin]]` entry in `fuzz/Cargo.toml`, and a few small valid inputs in `fuzz/seeds/<target>/` (synthetic data only; the
grown corpus is not committed). `cfg(fuzzing)` code is compiled only by `cargo fuzz`, never into a release.

To look at the window without a vault, render it from sample data:

```sh
cargo run -- --screenshot docs/screenshot.png --view home
# options: --view home|item|login|issue|security|ssh|key|settings|edit|generator|new|menu|approval|browser|browsers|passkey|passkey-new|passkeys|save|save-update|make|make-update|details|details-framed|files|file-first|quick|shortcut|import|import-locked|merge|lock|newer|create, --dark,
#          --size 960x600, --lang it (this run only; the saved choice is untouched)
#          --ppp 1 (draw at 1x, as on a 1080p monitor, whatever screen the window opens on)
# use SCRIGNO_HOME=<empty dir> for lock and create, which read the data directory
```

## Project layout

```
src/
├── main.rs        the entry point: calls `run`
├── lib.rs         every module, and `run`: hardening, the command line, window setup
├── i18n/          interface language: English (default) or Italian, the t!/tf! text pairs
├── crypto/        Argon2id KDF, Secret Key, AES-256-GCM sealing with associated data, random values
├── demo.rs        sample vault for the screenshot
├── fuzz_api.rs    entry points for the fuzzers in fuzz/ (only compiled when fuzzing)
├── hardening.rs   no core dumps, no debugger attach; on Windows an access list for the process
├── idle.rs        idle time and sleep detection that count the time the machine was suspended
├── screen_lock/   notices that the screen was locked, one file per system
├── foreground/    gives the front of the screen back after a request, one file per system
├── hotkey/        a shortcut that works in every program, one file per system
├── textsafe.rs    makes text from outside safe to show next to a decision
├── winuser.rs     Windows only: which account a process runs as, and the access lists of the pipes and the process
├── zeroizing_alloc.rs   global allocator that wipes every freed block
├── time.rs        clock helpers
├── totp.rs        one-time codes
├── qr/            the one-time code address in a picture of a QR code
├── breach.rs      offline search of a leaked-password hash list
├── update/        in-app updates: release check, signature and hash checks, replacing the program
├── watchtower.rs  security review
├── generator/     password generation, strength meter, word lists
├── vault/         items, settings, storage, session, CSV, device key, rollback revision, backups, merging two copies
├── import/        moving in from other password managers: 1PUX, Bitwarden JSON, KeePass databases, CSV, with attached files
├── export/        everything in the vault as one file for other password managers (Bitwarden JSON)
├── cli/           command line: references, rules (broker), commands (client), MCP server (mcp)
├── passkey/       passkeys (WebAuthn): which site a page may name, the authenticator's bytes and signatures
├── browser/       logins, cards, identities and passkeys for the browser extension: addresses, rules, local program (host), connection
├── hub/           listening thread, queue and messages shared by the command line and the browser
├── ipc/           local transport of the agent, the command line and the browser: Unix socket, or named pipe on Windows
├── peer/          who is on the other end of a local connection
├── recovery/      Secret Key shares (Shamir) and the text form that guards against typos
├── ssh/           key handling and the SSH agent (config, protocol, request, server)
└── ui/            egui interface: screens, detail pane, pages, windows, theme, icons, brand images
```

`fuzz/` (outside `src/`) holds the coverage-guided fuzzers: one target per parser of untrusted input, their
starting inputs in `fuzz/seeds/`, and `fuzz/run.sh <target> [seconds]` to run one.

`extension/` holds the browser extension: plain JavaScript with no build step, compiled into the program. `tests/extension/`
tries it in a real Chrome.

The domain layers (`crypto`, `vault`, `generator`, `ssh`) never depend on the UI. Module responsibilities, the
unlock and save flows and the platform split are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); the visual system is
in [DESIGN.md](DESIGN.md). Fonts are in `assets/fonts/` (Inter, SIL Open Font License), icons in `assets/icons/src/`
(Phosphor Duotone SVGs, MIT, rasterised at run time), brand images and tokens in `brand/`.

## Write the change

- **Tests with every fix and feature.** A bug fix comes with a test that fails without it. Parsers of untrusted
  input (files, pasted text, bytes on a socket) get property tests in a `hostile_input` module.
- **Secrets** stay in `Zeroizing` or `ui::secret::SecretText`, are typed with `ui.secret_edit`, and reach the disk only
  through `vault::write_private`. Never log one.
- **Text a person reads** is written as an English–Italian pair: `t!("Lock", "Blocca")` or
  `tf!("{n} items", "{n} elementi")` (see `src/i18n/`). If you do not speak Italian, write the English and say so in
  the pull request: a maintainer will add the translation.
- **Colours and icons** come from `ui/theme` and `ui::icons::Icon`, never literals in a screen.
- **Files stay under 500 lines**: split into a submodule before adding more.
- **Docs change with the behaviour** they describe, in the same pull request: protections and gaps in
  `docs/THREAT_MODEL.md`, modules and flows in `docs/ARCHITECTURE.md`, features and settings in `README.md`.
- **No network code** outside `src/update/` (and none in the vault or the breach check), and no new dependency
  without a reason in the pull request.

The rules the code relies on, and where each is enforced, are in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#rules-the-code-relies-on).

## Commits and pull requests

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org): the
release is derived from them, so the type matters.

| Commit                                 | Release | Example                          |
| -------------------------------------- | ------- | -------------------------------- |
| `feat:`                                | minor   | `feat(agent): approve per app`   |
| `fix:`, `perf:`                        | patch   | `fix(vault): write exports 0600` |
| `!` after the type, `BREAKING CHANGE:` | major   | `feat(vault)!: new file format`  |
| `docs:`, `chore:`, `ci:`, `test:`, ... | none    |                                  |

Never edit the version in `Cargo.toml` or `CHANGELOG.md`: the release job owns both.

## Continuous integration and releases

Every pull request runs formatting, Clippy and the tests on Linux (x86_64 and ARM), macOS and Windows, the browser extension in Chrome on Linux, a dependency audit
([cargo-deny](https://github.com/EmbarkStudios/cargo-deny): advisories, licences, sources), the file-size limit, the
docs check (links, paths, layout, rustdoc warnings) and a lint of the workflows themselves. A scheduled job re-checks
advisories daily.

Each push to `main` runs the full CI, then [semantic-release](https://semantic-release.gitbook.io) reads the commits
since the last tag. A release updates `CHANGELOG.md` and the version, tags `vX.Y.Z`, and attaches binaries for
macOS (Apple Silicon and Intel), Linux on x86_64 and 64-bit ARM and Windows x86_64 (these three reproducible byte for byte), with a `SHA256SUMS` file,
a CycloneDX SBOM per target and build provenance attestations. Every archive carries the licence notices of the crates
compiled into it, written by `scripts/third-party.sh` from `about.toml` and `about.hbs` (cargo-about). Release jobs use no caches, on purpose.

## Licence of contributions

Scrigno is licensed under the [GNU General Public License v3.0 or later](LICENSE). By contributing you agree that your
contribution is licensed the same way. The Scrigno name and logo are covered separately: see
[TRADEMARKS.md](TRADEMARKS.md).
