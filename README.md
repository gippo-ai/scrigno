<div align="center">

# Scrigno

**A local-first password manager with a built-in SSH agent, written in Rust.**

[![CI and release](https://github.com/gippo-ai/scrigno/actions/workflows/release.yml/badge.svg?branch=main)](https://github.com/gippo-ai/scrigno/actions/workflows/release.yml)
![Rust](https://img.shields.io/badge/Rust-2024_edition-orange?logo=rust)
![UI](https://img.shields.io/badge/UI-egui-blue)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)
![Status](https://img.shields.io/badge/status-experimental-yellow)

<img src="docs/screenshot.png" alt="Scrigno home page: item count, security score, recent items and quick access to categories" width="880">

<img src="docs/screenshot-detail-dark.png" alt="An item with a weak password open in the dark theme" width="432"> <img src="docs/screenshot-lock.png" alt="The lock screen" width="432">

</div>

Scrigno (Italian for *casket*) keeps your logins, notes, cards, identities and SSH keys in a single
encrypted file on your own machine. There is no server and no telemetry, and the vault code never touches the network.
The "account" is local: a name, a master password and a Secret Key that exist only on your devices.

> **Status: experimental.** Scrigno has not been independently audited. Do not rely on it as your only
> copy of anything important. It is an independent project and is not affiliated with or endorsed by 1Password or any
> other commercial password manager.

## Features

- **Encrypted vault**: one file, AES-256-GCM, with a key derived from your master password **and** a Secret Key
  (Argon2id, 64 MiB). The file header is authenticated, so tampering and format downgrades are refused, and a
  vault older than one already opened on this device is flagged. Vaults from earlier versions are upgraded on
  first unlock.
- **Secrets are wiped**: keys, items and typed secrets are zeroized when no longer needed; the vault locks on
  idle and, on macOS and Linux, on wake from sleep; copied secrets stay out of clipboard history and are cleared
  after 90 seconds.
- **Item types**: logins, passwords, secure notes, credit cards, identities, SSH keys and API credentials,
  with custom fields, tags, favorites, archive and a 30-day trash.
- **Multiple vaults**, full-text search, sorting, and password history per item.
- **Password generator**: random, memorable (Italian or English words, several separators) and PIN,
  with entropy-based strength feedback. Typed passwords are rated with zxcvbn.
- **One-time codes (TOTP)**: SHA-1/256/384/512, 6–8 digits, `otpauth://` URLs or bare secrets.
- **SSH agent**: generate or import Ed25519/RSA keys and serve them to `ssh`, `git` and friends over a
  Unix socket. Every new application (and terminal session) must be approved, and the approval window says what
  is being signed: a login as which user on which server, or a Git signature. Approvals last until lock,
  4/12/24 hours or until quit, are tied to the program's contents and to the login or signature shown, and never
  cover agent forwarding or a key set to "confirm each use". Legacy SHA-1 RSA signatures are refused by default; activity is logged in the vault.
  Supports `rsa-sha2-256/512`, Git commit signing and a configurable `agent.toml`.
- **Command line for scripts and AI agents**: `scrigno read` and `scrigno run` hand out secrets from the running app. Off
  by default, only for items you switch on, each request approved in a window that shows who asks. Unix only.
- **Watchtower** (the *Security* page): flags weak, reused, leaked (offline, against a hash list you download) and
  expiring credentials, insecure `http://` sites and weak RSA keys, with an overall security score.
- **Keyboard**: lock `⌘⇧L`, search `⌘F`, new item `⌘N`, settings `⌘,` (Ctrl instead of ⌘ on Linux and Windows).
- **Backups, import / export**: verified copies of the sealed vault in a folder you choose, restorable on a new machine;
  CSV import/export of logins (the export is plain text); OpenSSH and PKCS#8 key export.
- **Interface**: a Home page (item count, security score, recent items with one-click copy), a list and detail view
  where an item with a problem says so and offers the fix, and light and dark themes that follow the system or are set
  in Settings. English by default, Italian too: the language can be switched in Settings and on the lock screen, and
  the command line follows it. One native binary built on [egui](https://github.com/emilk/egui); the visual system is in
  [DESIGN.md](DESIGN.md).

## Getting started

### Requirements

- [Rust](https://rustup.rs) via rustup (edition 2024; the exact toolchain is pinned in `rust-toolchain.toml`
  and installed automatically)
- macOS, Linux or Windows. The SSH agent listens on a Unix domain socket, so it is not available on Windows yet;
  everything else works there.

### Build and run

```sh
git clone https://github.com/gippo-ai/scrigno.git
cd scrigno
cargo run --release
```

On first launch Scrigno asks you to create an account and shows your **Emergency Kit** with the Secret Key.
Store it somewhere safe: without the master password *and* the Secret Key the vault cannot be opened.

### Install on macOS

```sh
scripts/make-macos-app.sh --install
```

Builds the release binary into `Scrigno.app` (with the brand icon) and copies it to `/Applications`, or to
`~/Applications` when that is not writable, so Scrigno opens from Launchpad, Spotlight and the Dock. The app is signed
ad hoc, which is enough on the Mac that built it; run the script again after an update. Without `--install` the app is
left in `target/Scrigno.app`. The app may ask for access to the Keychain, where the Secret Key is kept: that item
belongs to the program that stored it, and an ad hoc signature changes with every build, so the prompt comes back after
each rebuild. Choose **Always Allow**. Releases ship the bare binary; the `.app` bundle is built locally only.

### Use the SSH agent

> Not available on Windows yet (it needs a Windows named-pipe transport).

Enable the agent from **Agente SSH** in the sidebar, then point your SSH client at its socket:

```sh
# ~/.ssh/config
Host *
  IdentityAgent "<path shown in the Agente SSH page>"
```

Verify with `SSH_AUTH_SOCK="<path>" ssh-add -l`. The page also gives copy-ready snippets for Git commit signing.

### Use the command line

> Not available on Windows yet.

Turn it on in **Impostazioni → Riga di comando**, then switch on **Consenti l'accesso da riga di comando** for each
item a script may read. Scrigno must be open and unlocked, and each request is approved in its window.

```sh
scrigno read "scrigno://Personale/GitHub/password"        # vault / item / field, %20 for spaces
scrigno run --env TOKEN="scrigno://Lavoro/API/credenziale" -- ./deploy.sh
scrigno run --env-file secrets.env -- terraform apply     # lines like NAME=scrigno://...
```

Fields are `password`, `username`, `url`, `notes`, `otp` (the current code, never the seed) or a custom field's label.
`scrigno help` lists the exit statuses. A secret you give to a script or an AI agent is out of Scrigno's hands; the
[threat model](docs/THREAT_MODEL.md) says what that means.

### Configuration

| Variable        | Purpose                                                             |
| --------------- | ------------------------------------------------------------------- |
| `SCRIGNO_HOME`  | Override the data directory (default: the platform data dir + `Scrigno`) |

The data directory holds `vault.scrigno` (encrypted vault), `agent.toml`, `agent.sock` and `cli.sock`, plus
`device-secret-key` and `vault.scrigno.revision` only when no system keystore is available, and
`vault.scrigno.v1.bak` after an upgrade from an older version (a later upgrade never overwrites it: its copy gets
the time appended). `appearance` holds the theme choice (`system`, `light`
or `dark`) and `language` the interface language (`en`, the default, or `it`), both as plain text: they are not secret
and are read before unlocking.

## Development

Install the git hooks once with `pre-commit install` ([pre-commit](https://pre-commit.com): `uv tool install pre-commit`
or `brew install pre-commit`). Each commit then runs formatting, secret and file checks and must follow
Conventional Commits, and a docs check fails the commit when links, paths or the project layout below no longer
match the repository; each push runs Clippy, rustdoc and the tests. See `.pre-commit-config.yaml`.

```sh
cargo test                                  # unit and end-to-end tests (incl. real OpenSSH tools)
cargo fmt --check                           # formatting, configured in rustfmt.toml
cargo clippy --all-targets -- -D warnings   # lints; warnings are errors
cargo deny check                            # advisories, licenses, sources (cargo install cargo-deny --locked)
scripts/check-loc.sh                        # source files stay under 500 lines
python3 scripts/check-docs.py               # doc links, paths and the project layout below match the repo
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked   # module docs build cleanly
cargo run -- --screenshot docs/screenshot.png --view home   # render the UI with sample data and exit
# options: --view home|item|login|issue|security|ssh|settings|edit|generator|new|menu|approval|lock|create, --dark, --size 960x600,
#          --lang it (this run only; the saved choice is untouched)
# use SCRIGNO_HOME=<empty dir> for lock and create, which read the data directory
```

### Project layout

```
src/
├── main.rs        window setup
├── crypto/        Argon2id KDF, Secret Key, AES-256-GCM sealing with associated data
├── demo.rs        sample vault for the screenshot
├── hardening.rs   no core dumps, no debugger attach (Unix only)
├── idle.rs        idle time and sleep detection that count the time the machine was suspended
├── i18n/          interface language: English (default) or Italian, the t!/tf! text pairs
├── textsafe.rs    makes text from outside safe to show next to a decision
├── zeroizing_alloc.rs   global allocator that wipes every freed block
├── time.rs        clock helpers
├── totp.rs        one-time codes
├── breach.rs      offline search of a leaked-password hash list
├── watchtower.rs  security review
├── generator/     password generation, strength meter, word lists
├── vault/         items, settings, storage, session, CSV, device key, rollback revision, backups
├── cli/           command line: references, rules (broker), socket (hub), commands (client)
├── peer.rs        who is on the other end of a local socket
├── recovery/      Secret Key shares (Shamir) and the text form that guards against typos
├── ssh/           key handling and the SSH agent (config, protocol, request, server)
└── ui/            egui interface: screens, detail pane, pages, windows, theme, icons, brand images
```

Fonts are in `assets/fonts/` (Inter, under the SIL Open Font License) and icons in `assets/icons/` (Phosphor Duotone,
MIT, rendered by `scripts/build-icons.mjs`); the licence texts sit beside the files and ship in every release archive.
Brand images and design tokens come from `brand/`, and the visual system is described in [DESIGN.md](DESIGN.md).

The domain layers (`crypto`, `vault`, `generator`, `ssh`) do not depend on the UI. Module responsibilities,
dependency rules, the unlock and save flows and the platform split are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Source files are kept under 500 lines each.

### Continuous integration and releases

Every pull request runs formatting, Clippy and the tests on Linux, macOS and Windows, a dependency audit
([cargo-deny](https://github.com/EmbarkStudios/cargo-deny): advisories, licenses, sources), the file-size
limit, the docs check (links, paths, layout, rustdoc warnings) and a lint of the workflows themselves. A scheduled
job re-checks advisories daily.

Releases are automatic. Each push to `main` runs the full CI, then
[semantic-release](https://semantic-release.gitbook.io) reads the
[Conventional Commits](https://www.conventionalcommits.org) since the last tag:

| Commit                               | Release | Example                          |
| ------------------------------------ | ------- | -------------------------------- |
| `feat:`                              | minor   | `feat(agent): approve per app`   |
| `fix:`, `perf:`                      | patch   | `fix(vault): write exports 0600` |
| `!` after the type, `BREAKING CHANGE:` | major   | `feat(vault)!: new file format`  |
| `docs:`, `chore:`, `ci:`, `test:`, ... | none    |                                  |

A release updates `CHANGELOG.md` and the version in `Cargo.toml`, tags `vX.Y.Z`, and attaches binaries for macOS
(Apple Silicon and Intel), Linux x86_64 and Windows x86_64 (`.zip`) together with a `SHA256SUMS` file. Verify a
download with `grep <archive> SHA256SUMS | shasum -a 256 -c`; [SECURITY.md](SECURITY.md) also explains how to rebuild a
release and compare it byte for byte. The binaries are not code-signed, so macOS
Gatekeeper and Windows SmartScreen warn on first launch. Never edit the version or the changelog by hand.

## Security model

- Opening the vault takes the master password **and** the Secret Key. The Secret Key is remembered in the system
  keystore (macOS Keychain, Windows Credential Manager, Secret Service on Linux), not in a file beside the vault;
  without a keystore it falls back to an owner-only file. If it is lost, it can be rebuilt from shares you gave to
  people you trust (the master password is still needed), and rotating it retires a leaked Kit or old shares. **Settings → Account → Dimentica** makes the device
  forget it.
- The vault file is `0600`, authenticated end to end, and rewritten from the old format on first unlock (the
  original is kept as `vault.scrigno.v1.bak`; delete it once you have checked the upgrade).
- The SSH agent socket is `0600`, and signing requests from unknown processes require explicit approval.
- No network access is used. The breach check compares password hashes with a list you download yourself, offline.
- Releases are not code-signed yet, so macOS and Windows warn on first launch and Touch ID / Windows Hello unlock
  is not available.

What is protected, from whom, and the known gaps: [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md). To report a
vulnerability, see [SECURITY.md](SECURITY.md).

## License

No license has been specified yet. Until one is added, all rights are reserved by the author.
