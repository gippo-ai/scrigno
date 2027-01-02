# Architecture

How Scrigno is put together: which module owns what, which way dependencies point, how the vault is opened and
saved, and which rules the code relies on. For what the design protects and where it stops, read the
[threat model](THREAT_MODEL.md). For the detail of any single module, read its `//!` header, or build the API docs
with `cargo doc --no-deps --document-private-items --open`.

## Overview

Scrigno is one Rust binary. A window built on egui/eframe owns an unlocked `Session`; everything that is not
drawing lives in domain modules that know nothing about the window. The SSH agent and the sockets of the command
line and the browser run on their own threads (one listener, one per connection) and share state with the window through a mutex.

## Modules

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | the entry point: calls `scrigno::run` |
| `src/lib.rs` | the module tree, the global allocator and `run`: applies hardening first, loads the interface language, parses `--screenshot` (with `--view`, `--dark`, `--size`, `--lang`), opens the window |
| `src/hardening.rs` | best-effort process hardening: no core dumps and no debugger attach on Unix; on Windows an access list for the process and crash reports without the heap |
| `src/crypto/` | Secret Key, key derivation (Argon2id; legacy PBKDF2 for format 1), AES-256-GCM sealing with associated data, and `random`: the one place random values come from (the operating system's generator) |
| `src/import/` | reading what other password managers export (1PUX, Bitwarden JSON with its passkeys, CSV), with the files attached (`files`), and KeePass databases as they are (`keepass`: the container, its key, what is inside); merging it all into the vault |
| `src/export/` | everything in the vault as one JSON file in Bitwarden's format, passkeys included, or an archive with the attached files beside it; `import` reads it back |
| `src/vault/` | items, settings, the decrypted `VaultData`, the on-disk envelope, `Session`, device key, rollback revision, backups and restore, merging two copies (`merge`, from the marks `changes` leaves at each save), CSV |
| `src/generator/` | password generation, strength meter, word lists |
| `src/ssh/` | key creation, import, export and signing; `agent/` serves keys over a local socket (`ipc`) |
| `src/recovery/` | splitting the Secret Key into shares and putting it back: GF(256) arithmetic, Shamir's scheme, the share text format with its integrity check |
| `src/cli/` | `scrigno read` / `run` / `status` / `mcp`: references, what the command line may see, the rules for asking (`broker`), the commands (`client`), the MCP server for AI agents (`mcp`) |
| `src/passkey/` | passkeys (WebAuthn): which site a page may name (`rp`), and the authenticator's bytes and signatures (`authenticator`); pure code |
| `src/browser/` | logins, cards, identities and passkeys for the browser extension: which address may have which login (`address`), the rules for asking (`broker` for logins to fill in, `saving` for logins to save, `details` for cards and identities, `passkeys` for passkeys, whose requests are read by `ceremony`), the local program a browser starts (`host`), connecting a browser to it (`connect`), writing out the extension (`bundle`) |
| `src/hub/` | what the command line and the browser share: the listening thread and its queue, the message framing, the client's side of an exchange |
| `extension/` (outside `src/`) | the browser extension, plain JavaScript compiled into the program: `worker.js` asks, `page.js` looks at the page, fills it and reads the login to save, `details.js` does the same for cards and the details of a person, `passkeys.js` stands in for the browser's passkey functions, `popup.*` is its small window |
| `src/ipc/` | the local transport of the agent, the command line and the browser: an owner-only Unix socket, or a named pipe that only your account can open (overlapped I/O with deadlines, so read and write timeouts work the same) |
| `src/peer/` | who is on the other end of a local connection: pid, program path and SHA-256, terminal (logon) session, parent chain; read from the kernel on Unix and from the process APIs on Windows |
| `src/winuser.rs` | Windows only: which account a process runs as, and the access lists: one gives a pipe to your account alone, one closes the process to your other programs |
| `src/watchtower.rs` | security review of the vault (weak, reused, expiring, insecure, leaked) |
| `src/fuzz_api.rs` | entry points for the fuzzers in `fuzz/`: one function per parser of untrusted input, over raw bytes; compiled only when `cargo fuzz` sets `--cfg fuzzing` (the agent's and the updater's private parsers are reached through `ssh/agent/fuzz.rs` and `update/fuzz.rs`) |
| `src/update/` | in-app updates: ask GitHub for the latest release (through the system's `curl`), check the minisign signature of `SHA256SUMS` and the archive's SHA-256, take the program out of the archive, put it in place of the running one; makes no connection unless asked |
| `src/breach.rs` | offline binary search of a leaked-password SHA-1 list (never loaded into memory) |
| `src/totp.rs` | one-time codes |
| `src/qr/` | the one-time code address in a picture of a QR code (PNG, JPEG or copied pixels): bounded sizes, `rqrr` as the reader, and a panic in it counts as nothing found |
| `src/idle.rs` | idle time that counts time asleep, and suspend detection |
| `src/screen_lock/` | notices that the screen was locked or the session left to another user: a thread that asks the system once a second, with one file per system |
| `src/foreground/` | remembers which program was in front when a request brought Scrigno's window forward, and puts it in front again after the answer; shows the quick search over a program in full screen; one file per system |
| `src/hotkey/` | a shortcut that works in every program: the system is asked for one combination and says when it is pressed; one file per system |
| `src/zeroizing_alloc.rs` | the global allocator: every freed block of memory is wiped before it is returned |
| `src/i18n/` | the interface language (English by default, or Italian) and the `t!` / `tf!` macros that write every text as an English-Italian pair; a leaf every layer may use |
| `src/textsafe.rs` | control and invisible characters in text from outside (program names, commands, user names) become a visible mark; long text is cut visibly |
| `src/time.rs` | Unix timestamps and their display form |
| `src/demo.rs` | sample vault for `--screenshot`; never written to disk |
| `src/ui/` | the window: screens, detail pane, pages, pop-up windows, clipboard and secret-buffer handling; `theme/` (palettes, fonts, egui style), `icons` (the embedded Phosphor set), `brand` (images from `brand/`), `paint` (gradients, glow, the score and countdown rings), `widgets/` (buttons, cards, fields), `appearance` (the remembered theme and language choices), `quick/` (the quick search: a second small window over any program) |

## Dependency rule

Arrows mean "uses". The window depends on the domain; the domain never depends on the window.

```mermaid
flowchart LR
  main --> hardening
  main --> ui
  ui --> vault
  ui --> ssh
  ui --> cli
  ui --> browser
  ui --> import
  ui --> export
  ui --> recovery
  ui --> update
  ui --> watchtower
  ui --> generator
  ui --> helpers["totp, qr, idle, time, breach"]
  ssh --> vault
  cli --> vault
  cli --> hub
  browser --> hub
  browser --> vault
  browser --> passkey
  import --> vault
  import --> ssh
  import --> passkey
  import --> export
  export --> vault
  export --> passkey
  watchtower --> vault
  watchtower --> generator
  vault --> crypto
  vault --> generator
```

The diagram leaves out the leaf helper `time` (used by `vault`, `ssh` and `watchtower`) and `demo` (used by `ui`
for `--screenshot`). `crypto`, `vault` and `ssh` do not import `ui`; `vault` and `ssh/agent` say so in their `//!`
headers. Only `ui/` and `lib.rs` use egui.

## Key flows

**Creation** (`src/vault/session/create.rs`)

Scrigno stages the new session in memory. Confirming the Emergency Kit checks that the original file has not
changed, keeps a copy if replacing it, commits the vault and optionally stores the Secret Key in the OS keystore.

**Unlock** (`Session::unlock` in `src/vault/session/mod.rs`)

1. Bound reads to 256 MiB and check the header before selecting an account. On macOS, the lock screen
   checks Keychain attributes. The unlock worker fetches the key when requested. A legacy cache may still be read
   to determine its location. The window retains only the location.
2. Check that the Secret Key belongs to this account, then derive the unlock key from the master password and the
   Secret Key.
3. Open the sealed key set with it (a wrong password fails here), then the sealed contents with the vault key. Both
   are authenticated together with the file header (`header_aad` in `src/vault/storage.rs`).
4. Drop trash older than 30 days.
5. Compare the vault's `revision` with the newest this device has seen (`src/vault/revision.rs`). A lower one sets
   `Session::rollback`; a higher one is recorded.
6. A format 1 file is rewritten as format 2 and the old file is kept as a backup.
7. With "remember", cache only in the system keystore after any rollback warning is accepted.
   A matching legacy file is removed after checking that the key can be read back.

The format is 2, 3 while the vault holds a passkey, 4 while an SSH key is limited to some servers, or 5 while it holds an attached file (`src/vault/storage.rs`): each save picks it from the contents.
Attached files (`src/vault/attachment.rs`) are part of the contents. Why: [ADR 0007](adr/0007-attached-files-inside-the-vault.md).
A file that declares a later format is not opened: in place of the lock screen the window says to update Scrigno
(`src/ui/screens/newer_vault.rs`), and offers to look for the new version.

**Save** (`Session::save`)

1. Refuse while a rollback is unresolved, and do nothing for an in-memory demo session. Refuse if the file disappears
   or differs from the last authenticated snapshot (`disk_conflict`).
2. Increment `revision` and mark what is new, changed or gone since the last save (`src/vault/changes.rs`). Serialize, seal with the vault key and the header as associated data.
3. Write through `write_private` (`0600`, atomic rename), then record the new revision and the file's SHA-256.

**Merge** (`Session::merge` in `src/vault/session/merge.rs`): when a save is refused because the file on disk is another copy of this vault, or
when a copy is chosen in the settings, the window shows what `src/vault/merge/` would do. On a yes the version on disk is
kept beside the vault, and the result is saved with a revision above both. The rule gives the same items whichever copy is merged into the
other.

**Lock** (`App::lock` in `src/ui/actions.rs`): dropping the `Session` wipes keys and items, typed secrets and
drafts are cleared, and the agent is told the vault is locked, so it offers no keys.

**SSH signing request**: the agent thread (`src/ssh/agent/server.rs`) parses the wire format (`protocol`), reads what is
being signed and for which server (`request`), identifies the caller and the SHA-256 of its program (`peer`), applies
standing approvals, and otherwise waits for the window's decision. New activity lines are drained by the window into
the vault (`App::store_ssh_activity`). The window shares `AgentState` through a mutex and a repaint hook
(`Agent::with`, `Agent::decide`) and feeds keys only while the vault is unlocked.

**Command-line request** (`src/cli/`): `scrigno read|run` connects to `cli.sock` (`client`), and a hub thread
(`src/hub/socket.rs`) reads the request, checks the peer is the same user and reads its process chain (`peer`). The window
takes the request once per frame (`App::serve_cli`): `Broker::intake` resolves every reference against the unlocked
vault (`resolve`), answers at once when it can (nothing visible, a standing approval, a recent refusal), or queues it
for the approval window (`App::cli_approval_window`). `Broker::decide` sends the secrets back and records an
approval; the hub thread writes the reply. While it waits, the hub thread checks that the caller is still connected,
and `Broker::expire` withdraws a request whose caller hung up or ran out of time. `Broker` knows nothing of the window or the socket, so its rules are tested
directly. `scrigno mcp` (`cli/mcp/`) is one more client: it reads JSON-RPC lines from the agent, asks through the same
socket, runs the command itself (`run.rs`) and conceals the secrets in its output before answering.

**Browser request** (`src/browser/`): on the person's gesture the extension's worker looks at the page's top frame, then
starts `scrigno chrome-extension://<id>/` through native messaging and sends it the origin and the kinds of field it
found. That process (`host`) passes the message to `browser.sock` and the answer back. The window takes it once per frame
(`App::serve_browser`): `Broker::intake` finds the logins whose address covers the origin, answers at once when it can,
or queues the request for the approval window. The worker hands the values to a script in the page that asks for them,
after checking tab, frame and origin. Why: [ADR 0002](adr/0002-browser-fill-on-request.md).

**Login to save** (`src/browser/saving/`): when a password is typed in the page the extension's window asks whether to save it
or to fill in. To save, the script in the page returns the username and the password to the worker that started it, which
sends them with the origin the same way as above. `Saving::intake` lists the logins whose address covers the origin and
queues the request; `Saving::decide` writes the vault (`Session::save_login`) before it answers. Why:
[ADR 0004](adr/0004-browser-save-on-request.md). A password wanted for a page (`Keep::Wanted`) takes the same way: the window
makes it (`generator::generate_within`), `decide` saves it and then answers with it, and the worker hands it to the page like a
login. Why: [ADR 0005](adr/0005-passwords-made-for-a-page.md).

**Card or identity** (`src/browser/details/`): `details.js` looks at the page before `page.js`, and leaves it a note of the card's fields,
or a security code would pass for a password. The worker sends the kinds of the empty ones. `Filling::intake` lists the items that have
something for them and queues the request; the window lets the person pick, and `Filling::decide` answers with the values that
`values` puts in one agreed form (`MM/YYYY`, digits alone). How each field wants them written is for the script in the page to find
out. Why: [ADR 0009](adr/0009-cards-and-identities-asked-every-time.md).

**Passkey request** (`src/browser/passkeys/`): the same gesture puts two scripts in the page's top frame. `standIn`, among the
page's own scripts, takes the place of `navigator.credentials.create` and `get`; `bridge`, in the extension's world, passes
each request to the worker, which adds the origin and sends it the same way as above. At every press `inPlace` checks that the
stand-in is really there, because another extension can hold those functions; the button then says so. `Asked::check` reads it and applies the
site rule (`passkey::rp`). `Passkeys::intake` answers `not_found` when there is nothing for Scrigno to do, and the page then
calls the browser's own function; otherwise the approval window asks. `Passkeys::decide` signs, or makes a passkey and saves
the vault before it answers. Why: [ADR 0003](adr/0003-passkeys-on-request.md).

**Update** (`src/update/`, driven by `src/ui/updates.rs` on a thread): `github::latest` reads the latest release and
offers it only if it is newer and lists this target's archive, `SHA256SUMS` and `SHA256SUMS.minisig` at the expected
addresses. On **Install**, the small files are fetched first, then the archive; `verify` checks the signature and its
version comment, then the archive's hash; `archive` takes out the one program file; `install` writes it beside the
running one and renames it over (on Windows the running `.exe`, which cannot be overwritten, is renamed aside first; in `Scrigno.app` the
bundle's version is updated and it is signed again). **Restart** starts the new program with `--after-update`, which
waits up to 20 seconds for the old one to release the data directory lock (`vault::lock::acquire_waiting`). Why it is
built this way: [ADR 0001](adr/0001-in-app-updates.md).

## Platform split

| Area | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Local transport (`ipc/`, `peer/`) | Unix socket `0600`; peer from `LOCAL_PEERPID`, libproc | Unix socket `0600`; peer from `SO_PEERCRED`, `/proc` | named pipe with an access list for your account; peer from the pipe's client process id and the process APIs; no terminal sessions (the logon session stands in) |
| SSH agent (`ssh/agent/`) | yes | yes | yes, over the pipe |
| Command line (`cli/`) | `hub`'s socket and `client`; `run` replaces itself with the command | same | the same over the pipe; `run` waits for the command and passes its exit status on |
| Browser (`browser/`) | Chrome, Chromium, Arc, Dia; a file in each browser's `NativeMessagingHosts` folder (Dia reads Chrome's, so the two are connected together) | Chrome, Chromium; the same; Snap and Flatpak packages are recognised as unsupported | Chrome, Chromium; a registry value of the account that names a file in the data directory |
| Process hardening (`hardening.rs`) | no core dumps; no debugger attach in release builds | no core dumps, no debugger attach | access list that keeps your other programs from opening the process; no heap in crash reports |
| Suspend detection (`idle.rs`) | yes | yes | yes, with the one clock that stops during sleep (`QueryUnbiasedInterruptTime`) |
| Screen lock (`screen_lock/`) | the window server's session dictionary | `systemd-logind` over D-Bus | the session state from Remote Desktop Services |
| Front of the screen after a request (`foreground/`) | the application that was in front is activated | left to the desktop | the window that was in front is raised |
| Quick search shortcut (`hotkey/`) | `RegisterEventHotKey` | none: the card is not shown | `RegisterHotKey`, on a thread of its own |
| Window kept out of captures (`ui/lifecycle.rs`) | no | no | yes |
| Secret Key store (`device_key.rs`) | Keychain | Secret Service | Credential Manager |
| Updates (`update/`) | `.tar.gz`; inside `Scrigno.app` the bundle is signed again | `.tar.gz` | `.zip`; the running `.exe` is renamed aside, and removed by the next update |

Any file or crate that only one platform needs sits behind `#[cfg]`. After touching `#[cfg]` code, check the other
targets too. This works from any system, because it only analyses the code:

```sh
rustup target add x86_64-pc-windows-msvc
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

## Rules the code relies on

| Rule | Where it is enforced |
| --- | --- |
| Anything secret written to disk goes through `write_private` (`0600`, atomic rename) | `src/vault/storage.rs` |
| Secret-bearing types are wiped on drop (`ZeroizeOnDrop`, `Zeroizing`) | `src/vault/item.rs`, `src/crypto/` |
| Secrets typed into the window live in `SecretText`, never a plain `String` | `src/ui/secret.rs` |
| Text stays readable in both themes: every text and tint colour in the palettes keeps its WCAG contrast (4.5:1 for text, 3:1 for icons and tiles) | tests in `src/ui/theme/mod.rs` |
| `unsafe` is denied crate-wide; a few modules opt in with a stated reason | `src/lib.rs`, `src/hardening.rs`, `src/idle.rs`, `src/screen_lock/{macos,windows}.rs`, `src/foreground/{macos,windows}.rs`, `src/hotkey/{macos,windows}.rs`, `src/ui/secret.rs`, `src/peer/{unix,windows}.rs`, `src/ipc/windows.rs`, `src/winuser.rs`, `src/time.rs`, `src/cli/mcp/tree.rs`, `src/zeroizing_alloc.rs` |
| Upkeep (idle lock, lock on wake and with the screen, clipboard timer, prompts) runs from `eframe::App::logic`, which eframe calls even while the window is hidden; `ui` is not called then | `src/ui/mod.rs`, test in `src/ui/lifecycle.rs` |
| Every secret text field is added with `secret_edit`, which clears egui's undo history for it | `src/ui/secret.rs`, test of every call site |
| `Session::save` checks for a missing or changed file. Only one window can own the data directory | `src/vault/session/mod.rs`, `src/vault/lock.rs` |
| Idle and clipboard timers use `idle::Activity`, never a bare `Instant` (which stops during sleep) | `src/idle.rs` |
| Fuzzing code never reaches a release: it sits behind `cfg(fuzzing)`, which only `cargo fuzz` sets, and `fuzz/` is a separate crate and workspace with its own nightly toolchain | `src/fuzz_api.rs`, `fuzz/Cargo.toml`, `fuzz/rust-toolchain.toml` |
| Hand-written source files stay under 500 lines | `scripts/check-loc.sh` (pre-commit `loc-limit`, CI) |
| Every module opens with a `//!` comment; docs links and the CONTRIBUTING layout match the repo | `scripts/check-docs.py` (pre-commit `docs-check`, CI `docs` job) |
