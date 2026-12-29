# Scrigno

Local-first password manager (Rust, egui/eframe) with a built-in SSH agent. Ships for macOS, Linux and Windows;
the SSH agent, the command line and the browser extension's local program talk over `ipc` (a Unix socket, or a named pipe on Windows).
The git repo root is this `app/` dir only. Nothing outside it belongs to the project or may be committed.

## Commands
- `export PATH="$HOME/.cargo/bin:$PATH"` - if `cargo` is "not found", run this first
- `cargo run --release` - launch the app
- `cargo test` - unit + end-to-end tests (fast once built)
- `cargo run -- --screenshot docs/screenshot.png --view home` - render the UI from `demo::sample()` and exit; never touches a real vault.
  `--view home|item|login|issue|security|ssh|key|settings|edit|generator|new|menu|approval|cli|browser|browsers|passkey|passkey-new|passkeys|save|save-update|make|make-update|files|file-first|quick|shortcut|import|merge|lock|newer|create|updates|update`, `--dark`, `--size 960x600`,
  `--lang it` pick what to draw, `--ppp 1` draws at 1x (a 1080p monitor) whatever screen the window opens on (by default
  the picture has the scale of that screen, so check crispness with `--ppp 1`). `lock` and `create` read the data dir (account hint, "a vault exists"): run them with `SCRIGNO_HOME=<empty dir>`
- `SCRIGNO_HOME=<dir> cargo run` - use a throwaway data dir instead of the real vault
- CI gates, run before pushing: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`,
  `cargo deny check` (`cargo install cargo-deny --locked`), `scripts/check-loc.sh`
- `rustup target add x86_64-pc-windows-msvc && cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings` -
  checks the Windows build from macOS/Linux (analysis only: it cannot link or run). Do the same for
  `x86_64-unknown-linux-gnu` after touching `#[cfg]` code.
- `cargo test --target x86_64-apple-darwin` (after `rustup target add`) - the Intel Mac tests on Apple Silicon, through Rosetta. Run it after
  touching `src/peer/`: Intel programs may have no code signature, this one included
- `scripts/make-macos-app.sh [--install]` - builds `target/Scrigno.app` (release binary, brand icon, ad-hoc signature) and with
  `--install` copies it to `/Applications` (or `~/Applications`); macOS only
- `bash scripts/third-party.sh <version> <out-dir> <target>...` - licence notices (cargo-about, `about.toml` + `about.hbs`) and
  CycloneDX SBOMs, as the release `notices` job writes them; needs `cargo install --locked cargo-about --features cli`
  and `cargo install --locked cargo-cyclonedx`. A licence added to `deny.toml` must be added to `about.toml` too
- `bash scripts/repro-build.sh [target]` - release build with normalised paths, the same one the release job runs;
  Linux and Windows output is identical from any checkout path (CI checks it in `security.yml`), macOS only from the same path
  on an Intel Mac (the release builds both Mac targets on `macos-15-intel`).
- `node tests/extension/run.mjs target/debug/scrigno` (after `cargo build`) - the browser extension in a real Chrome with a temporary profile
  and a stand-in app; run it after touching `extension/`, `src/browser/` or `src/hub/`. `SCRIGNO_TEST_CHROME=<path>` picks the browser
- `node tests/extension/live.mjs target/debug/scrigno` - passkeys on webauthn.io with the real signatures (network, by hand only)
- `fuzz/run.sh <target> [seconds]` - fuzz one parser (`cargo install cargo-fuzz --locked` once; the nightly compiler is pinned in
  `fuzz/rust-toolchain.toml`). Seeds are in `fuzz/seeds/`, the grown corpus (`fuzz/corpus/`) and crashes (`fuzz/artifacts/`) are not committed
- `python3 scripts/check-docs.py` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked` -
  docs checks: links, paths, the CONTRIBUTING layout, `//!` headers, rustdoc warnings. They run as the `docs-check` pre-commit
  hook (commit), `cargo-doc` (push) and the `docs` CI job, which `CI OK` requires
- `actionlint` and `zizmor .github` - lint workflow changes (both must stay clean)
- `pre-commit install` (once) and `pre-commit run --all-files` - git hooks (`.pre-commit-config.yaml`); commit stage is
  fast, clippy + tests run on push, `pre-commit run --hook-stage manual cargo-deny` on demand

## Conventions
- UI text exists in English (default) and Italian, written in place as a pair: `t!("Lock", "Blocca")` (`&'static str`) or
  `tf!("{n} items", "{n} elementi")` (`String`); see `src/i18n/`. Never a bare literal a person reads. Code, comments,
  doc comments and commit messages are English.
- Every module opens with a `//!` doc comment. `vault/` must not depend on `ui/`.
- Docs (`README.md`, `docs/`, `SECURITY.md`) are English and change in the same commit as the behavior they describe.
  Use the `maintaining-docs` skill (`.claude/skills/maintaining-docs/SKILL.md`) for any docs work: it says which doc
  owns which fact and runs the checks. The PostToolUse hook `.claude/hooks/docs-impact.sh` reminds you, once per
  session, when you edit code the docs describe (crypto, vault storage, hardening, SSH agent, workflows, ...).
- Hand-written source files stay under 500 lines (LOC), for modularity and scalability. When a file approaches
  the limit, split it into a submodule (`foo.rs` -> `foo/mod.rs` + focused files) before adding more. Applies to
  new and edited files. Generated files (e.g. `Cargo.lock`) are exempt. Enforced for `.rs` files by the
  PostToolUse hook `.claude/hooks/check-loc.sh` (limit is the `LIMIT` constant there).
- UI look: colours come from the active palette in `ui/theme` (`ink()`, `muted()`, `pal().raised`, ...), never `Color32::from_rgb`
  in a screen; icons are `ui::icons::Icon` (Phosphor SVGs in `assets/icons/src/`, rasterised at the device pixel size by `ui::vector`: adding one means adding its SVG there and a name to the `icons!` list; `icon.art(..)` draws the gradient version, `icon.paint(..)` a tinted one);
  brand marks (`ui::brand::Picture`) are drawn the same way, so never draw a bitmap scaled by the GPU for crisp art;
  text weights are font families (`semibold()`, `medium()`, `bold()`): egui's `.strong()` only changes the colour. The visual
  system is in `DESIGN.md`, product context in `PRODUCT.md`.
- Anything secret written to disk (vault, device key, CSV export, Emergency Kit, exported SSH keys) goes through
  `vault::write_private` (0600 from creation, atomic rename). Never `std::fs::write` for these.
- Commits and PR titles follow Conventional Commits: semantic-release derives the version from them
  (`feat` minor, `fix`/`perf` patch, `!` or `BREAKING CHANGE:` major, `docs`/`chore`/`ci`/`test`/`refactor` no release).
  Never hand-edit `version` in `Cargo.toml` or `CHANGELOG.md`: the release job owns both.

## Gotchas
- The language is a process-wide atomic (`i18n::set`), so tests never set it: code under test reads English, and a test
  of the Italian side calls the pure `i18n::pick`. Text that is stored (field labels from `template_fields`, the first
  vault's name, activity-log details) is in the language of the moment it was made; code that matches stored text
  must accept both languages. Activity outcomes are stored as codes (`vault::outcome`) and put into words when shown.
- Never cite local notes that are not in the repo, or another product's internals, in code or docs: comments explain
  a rule by its public source (an RFC, a paper, a documented format) or by the reason for it.
- `ssh::agent::tests` sets the process-global `SCRIGNO_HOME` to `target/agent-test` with no lock. Vault tests must not:
  `Session::create_in` / `unlock_in` take a directory, so each test uses its own under `target/session-tests/`.
- Vault file format: in `vault/storage.rs` (5 = an attached file, 4 = an SSH key limited to some servers, 3 = a passkey inside, all laid out like 2 and chosen at each save by `Session::format`; 2 = Argon2id +
  header as AEAD associated data; 1 = legacy PBKDF2, read and upgraded on unlock). The key set is always bound to the number 2.
  Anything new that an older version would drop at its next save needs a new number. Anything in the header that must not change goes into `header_aad`.
- The Secret Key lives in the system keystore (`vault/device_key.rs`, via `keyring-core`) when requested. The old 0600 file is
  read for migration only. Normal tests use mock stores or no store. The ignored macOS test enables the native
  backend on one thread with a random test service. Run it with `cargo test --locked real_keychain -- --ignored`.
- SSH agent: `Conn` (in `server.rs`) is the per-connection state (peer, program SHA-256, session bindings). Approvals match
  program path **and** SHA-256, never forwarded connections or keys with `confirm_each_use`. Tests in `ssh/agent/tests/`:
  `behaviour` drives `Agent::handle` with a stand-in `Person`; `sshd` runs the real `ssh` against a throwaway `sshd`
  (skips itself, with a note, where they are missing).
  A key's `servers` are host key fingerprints; the rule is `limits::permits`, and what it does not permit is refused without asking.
  On macOS `peer/running.rs` ties the hashed file to the running process: keep its order (hash, signature, path, file state).
- Command line (`src/cli/`): `Broker` (pure rules: what may be asked, standing approvals, cooldown) is separate from `Hub`
  (`src/hub/`: socket and queue, shared with the browser) and the window (`ui/cli.rs`, `ui/windows/cli_approval.rs`). A reference to anything the command line
  may not see must answer exactly like a missing one (`resolve.rs`). Tests: in-process end to end in `cli/tests.rs`, and
  `tests/cli.rs` runs the real `scrigno` binary against a hand-written fake app (`CARGO_BIN_EXE_scrigno`; its socket or
  pipe side is `tests/cli/transport.rs`, written without the program's own `ipc`).
  `scrigno mcp` (`cli/mcp/`) is one more client of that socket: never give it a tool that returns a secret's value, and
  every command output it writes to stdout (the agent's context) goes through `run::conceal` first.
- Browser (`src/browser/`, `extension/`): the app decides from the origin the browser reports, never from what the page or the extension
  says (`address.rs`). Do not widen the extension's permissions, draw in a page, or pass a value as a script argument: the page's script asks
  for it with a one-time number and the worker checks tab, frame and origin. An address with no login is never logged. The extension is
  embedded (`bundle.rs` lists its files: a new one goes there too) and its `version` is filled in when it is written out.
- Saving a login from the browser (`src/browser/saving/`): only when the person asks, one window each time, nothing approved in advance.
  Never tell the browser whether a password was there already, and answer "saved" only after `Session::save_login`. The page's
  script returns what was typed to the worker that started it ('read' in `page.js`): never send it before the person chose to save.
  A password made for a page (`Keep::Wanted`) is made in the window and on disk before the page has it: never the other way round.
- Passkeys (`src/passkey/`, `src/browser/passkeys/`): never answer without a decision, never remember one, and set "user verified" only when the
  master password was typed in that window. `not_found` means "let the browser answer". A new passkey goes through `Session::add_passkey`
  (saved before the site hears of it, undone if the save fails). In `extension/passkeys.js`, `standIn` and `bridge` are injected on their own:
  each must be self-contained. A change to the bytes a site receives changes `tests/vectors/passkey.json`: check the new ones with a WebAuthn
  server library first, then with `live.mjs`.
- Recovery shares (`src/recovery/`): pure maths and text, no dependency on `vault` or `ui`. Share arithmetic must not branch on
  secret values (`gf256.rs`). Never log or persist a share: the vault keeps only `RecoveryInfo` (set id, threshold, date). Rotating
  the Secret Key (`Session::rotate_secret_key`) is what retires old shares and Emergency Kits.
- Backups (`vault/backup/`): only files named exactly `scrigno-backup-<time>-r<rev>.scrigno` are listed, pruned or deleted - never
  widen that, the folder is the user's. A backup is made only from a file `Session::can_open` accepts. Restore keeps the old vault
  as `vault.scrigno.before-restore` and never touches the revision record (the rollback warning decides). `backup::due` is the one
  rule for when to back up; `ui/backup.rs` only calls it.
- Merge (`vault/merge/`, pure; `session/merge.rs`; `ui/merge.rs`): it goes by the marks `vault/changes.rs` leaves in `save_inner` (`Item::touched`,
  `VaultInfo::touched`, `VaultData::removed`), found by comparing with the last save. Never set them where a change is made. A result must not
  depend on which copy is open, and merging again must change nothing (property tests). After a merge the snapshot is that of the result,
  so what came from the other copy keeps its own time.
- Import (`src/import/`): the file is untrusted and is told apart by its contents, not its name. Never drop anything in silence: a value of an
  unknown kind becomes a field, and what has no place is counted in `LeftOut` and shown. `merge::content` decides when an item is already there.
  A passkey Scrigno could not sign in with (not P-256, a signature count other than 0) is refused at import and counted: a passkey that
  fails on the site is found out too late. The ones an item lacks are added to it, never a second copy (`merge::add`).
- QR codes (`src/qr/`): only PNG and JPEG, size checked before decoding, and `rqrr` runs inside `catch_unwind` (its rules are assertions). Never show
  what a code says beyond issuer and account: it is the secret. No camera and no screen capture, which need a system permission: the person copies
  the picture. Tests draw their codes with `qrcodegen`, a different implementation.
- Attached files (`vault/attachment.rs`, `session/attachments.rs`, `ui/attach.rs`): part of the vault's contents, so every save writes them all: that is what
  `MAX_FILE` and `MAX_TOTAL` are for (ADR 0007). `Content` is shared by clones: never copy its bytes in a frame. Every name from outside goes through `safe_name`
  (`Attachment::new` does it), and a copy saved outside never takes the place of a file (`free_name`). Never open or preview one, nor let the command line see it.
- Export (`src/export/`): Bitwarden's JSON (in a ZIP with the attached files when there are any), asked for with the master password. What has no place in the format goes into a named field, never lost in
  silence, and importing the file back must find every item there already (property test). Never write a `collections` key: programs
  then take the file for an organisation's. A new category or a new part of `Item` needs a place here.
- Quick search (`src/hotkey/`, `src/ui/quick/`): it copies and never types (ADR 0008): no Accessibility permission, no watching of keys. It shows no
  secret. It is a second viewport, drawn from the main window's `ui`, which a hidden window runs only when `RequestPaintWhileHidden` is sent
  from `logic`. Give the front back (`foreground`) **before** the small window closes, or macOS brings the large one forward. On macOS it is a
  panel that does not activate Scrigno (`foreground/macos.rs`): no ordinary window shows over a program in full screen, and the window must be hidden until then. The choice is in a
  file, not in `Settings`: it is needed while the vault is locked. No test presses the real shortcut: try it by hand after touching this.
- Breach check (`src/breach.rs`): offline only, never add a network call here. The list is untrusted input (bounded line reads,
  step cap, errors not panics); only SHA-1 hex of a password is ever held, in `Zeroizing`. Results are cleared at lock.
- `Session::save` takes `&mut self` and bumps `VaultData::revision`; `vault/revision.rs` keeps the newest revision seen
  per device. A lower one on unlock sets `Session::rollback`: no saves, no SSH agent keys, until `accept_rollback`.
- Idle and clipboard timers use `idle::Activity` (monotonic + wall clock), never a bare `Instant`: `Instant` stops during
  sleep on macOS and Linux.
- `Item`, `Field` and `SshData` derive `ZeroizeOnDrop`, so they cannot be destructured by move: clone the field you need.
- Parsers of untrusted input get property tests (`proptest`, in a `hostile_input` test module next to the code): no
  panics on arbitrary input, and round-trips where there is one. `proptest-regressions/` holds the cases they once
  found and is committed. Slice strings by `chars()` or `get(..)`, never `&s[a..b]` with computed byte indices.
- `unsafe_code` is denied in `lib.rs` (all modules live in the library; `main.rs` only calls `scrigno::run`); a module that needs it says so with `#![allow(unsafe_code, reason = ...)]` and
  every block has a `// SAFETY:` comment (`clippy::undocumented_unsafe_blocks` is denied, tests included).
- UI fields holding secrets use `ui::secret::SecretText` (wiped on clear/drop), never a plain `String`, and are added with
  `ui.secret_edit(...)` (egui keeps every typed text for undo; `secret_edit` clears that history). A test fails if a
  `.password(true)` field is added any other way.
- The global allocator wipes every freed block (`zeroizing_alloc.rs`). Do not replace it, and do not assume a secret that is
  still *alive* is protected: keep it in `Zeroizing`/`SecretText` and avoid copies.
- Upkeep that must go on while the window is hidden belongs in `eframe::App::logic`, not `ui` (eframe runs no `ui` for a
  minimised or covered window). Never count input as activity while `viewport().visible() == Some(false)`.
- A standing SSH approval is scoped to key + login/signature kind + program hash + terminal session; anything without a
  scope (`Other`, an unbound login) is asked every time. Text from outside shown next to a decision goes through
  `textsafe::printable`/`short`.
- `Session::save` refuses if the file disappears or differs from the last authenticated snapshot (`disk_conflict`); the key-changing flows (`create`, `upgrade`,
  `change_password`, `rotate_secret_key`) check first and then use `save_inner`. The rollback counter only goes up
  (`revision::record`); `lower_to` is for `accept_rollback` alone. `change_password` also replaces the vault key.
- `openssh_tools_talk_to_agent` returns early (reports "ok") when `ssh-add` is missing, so a green run
  doesn't prove the OpenSSH end-to-end test ran. The post-quantum cases also skip themselves below OpenSSH 10.6 (CI has
  an older one): after touching SSH keys, run them with `SCRIGNO_TEST_OPENSSH=<prefix> cargo test --lib ssh::`, where
  `<prefix>` is a newer OpenSSH built from source and installed there.
- `KeyGenType` is saved as `new_key_type`, not `keygen_type`: a value an older version does not know, under a name it does
  know, makes that version refuse the whole vault. Do the same for any enum in `Settings` that gains a value.
- Never commit `vault.scrigno`, `device-secret-key`, `agent.sock` (kept in `.gitignore`).
- The toolchain is pinned in `rust-toolchain.toml` (Dependabot bumps it) and rustfmt uses `max_width = 120`.
  rustfmt silently leaves a whole block unformatted when one line in it cannot fit (a long call chain inside a closure),
  and `cargo fmt --check` still passes. Split such lines by hand; `rustfmt --check --config error_on_line_overflow=true`
  on a file lists them (proptest macro headers are the expected exceptions).
- Shortcut labels are written the macOS way and go through `widgets::shortcut` (Ctrl/Maiusc on Linux and Windows).
- Navigation away from an item being edited goes through `App::leave_draft`, which keeps an edit with changes open.
  egui's `Id::new` is deprecated: use `Id::unique`.
- Fuzzing (`fuzz/`, `src/fuzz_api.rs`): the program is a library (`src/lib.rs`) plus a one-line `main.rs`, so the fuzz crate can import it.
  Entry points exist only under `cfg(fuzzing)` (`fuzz_api`, `ssh/agent/fuzz.rs`, `update/fuzz.rs`); never make one `pub` outside it.
  A new parser of untrusted input gets a wrapper, a target (`[[bin]]` in `fuzz/Cargo.toml`: the CI matrix reads it from there) and
  seeds; every finding gets a regression test in the normal suite before the fix. Seeds hold synthetic data only (the ssh key seeds are
  throwaway keys, allowlisted in `.gitleaks.toml` and the `detect-private-key` hook) and are kept byte-exact (`.gitattributes`, hook excludes).
- Updates (`src/update/`, the only network code): HTTPS goes through the system's `curl` (never add a TLS crate: their
  crypto compiles C). Trust is the minisign signature of `SHA256SUMS` with the comment `scrigno v<version>`, checked
  against `TRUSTED_KEYS` in `verify.rs`; `minisign.pub` must hold one of them (a test checks it). To change keys, add the
  new public key a release before the `sign` job (environment `release-signing`, secret `MINISIGN_SECRET_KEY`) uses
  it. Never check for updates without the person's click or `auto=on` in the `updates` file. The new program is
  started with `--after-update` and waits for the old one's data-directory lock. `testdata/` was signed with a
  throwaway key whose private half is gone: to change those files, make a new key and replace `TEST_KEY`.
- Workflows (`.github/`): actions are pinned by commit SHA with a version comment (Dependabot updates them);
  `ci.yml` is reused by `release.yml`; release jobs use no caches on purpose. In-repo actions use `./...`, not the
  newer `$/...`, because actionlint rejects it (see `.github/zizmor.yml`).
- Release tooling (`package.json`) is npm packages, but npm itself is kept out: `scripts/no-npm-plugin` stands in for `@semantic-release/npm`,
  which `.releaserc.json` never loads and which brings all of npm along (its bundled packages cannot be updated on their own). After changing
  the tooling run `npm ci --ignore-scripts` and a `npx --no-install semantic-release --dry-run --no-ci`, which publishes nothing.
- Platform split: the agent and the command line run everywhere. `ipc/` and `peer/` each have a `unix` and a `windows` side
  with the same functions (on Unix `ipc::Stream` is `UnixStream`, so the serving code is shared); `winuser.rs` is Windows only.
  `screen_lock/` has one file per system behind the same `Session::is_locked`; `None` means "cannot say" and never locks.
  `libc` is a unix-only dependency and `windows-sys` a Windows-only one. Windows code cannot run here: check it with the
  cross clippy above and read the Windows CI run before trusting it. A pipe has no timeouts of its own, so `ipc::windows`
  does every read, write and accept as an overlapped call that is waited for and cancelled at the deadline; any new call on a
  pipe must go through `transfer`. CI jobs run with
  `defaults.run.shell: bash` so steps look the same on Windows. Release archives come from `scripts/package.py`
  (stdlib only: tar.gz on Unix, zip on Windows, LF checksum lines; CRLF would break `shasum -c` on SHA256SUMS).
- Keep the advisory ignore list empty. Check SSH dependency
  updates with `cargo deny check`, the RSA blinding tests and OpenSSH interoperability tests.
- Pre-commit: the cargo hooks use `language: system`, so `cargo` must be on PATH (GUI git clients often miss
  `~/.cargo/bin`). The commit type must be lower case (`Feat:` is accepted by conventional-pre-commit but never
  releases, so `commit-type-lowercase` rejects it). `detect-private-key` skips `ssh/keys.rs` and its tests, `ssh_editor.rs` and
  `vault/item.rs` (they only mention PEM markers); `.gitleaks.toml` allowlists the fake Stripe key in `src/demo.rs`.
- CodeQL, dependency review and build attestations only run when the repo is public (private repos need paid
  GitHub features); the jobs skip themselves via `github.event.repository.private`.
