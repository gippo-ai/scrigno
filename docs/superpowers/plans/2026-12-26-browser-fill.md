# Browser fill implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** fill the username, password and one-time code of a saved login in Chrome, Chromium, Arc and Dia, on one gesture.

**Architecture:** the listening part of the command line becomes a shared `hub`, used by two services (`cli`, `browser`).
`scrigno`, started by the browser, carries one message from the extension to the app and the answer back. The app matches
the address, asks the person, and answers. The extension is plain JavaScript compiled into the program.

**Tech stack:** Rust 1.100.1, egui, serde_json, `windows-sys`; Manifest V3; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-25-browser-fill-design.md`

## Global constraints

- Permissions are exactly `activeTab`, `scripting`, `nativeMessaging`. No remote code, no storage, no site access.
- Off by default. Allow lasts until lock, for one browser (path and SHA-256) and one origin; refusal 30 s; wait 60 s; 4 waiting.
- The app decides which address matches; a page can neither start a fill nor learn which logins exist.
- `t!`/`tf!` pairs, files under 500 lines, `//!` headers, `// SAFETY:` comments, docs in the same change.

## Review focus

1. A same-site page change between the look and the fill: fills the new page of that origin or nothing, never another site.
2. A page whose own script holds the message channel sends made-up requests: gets nothing without the current number.
3. Registration and change-password forms (two password fields, no marker): the saved password goes nowhere.
4. The browser closes while the person is being asked: the window goes away, and it counts as a refusal.
5. Scrigno was updated and is still the old one in memory: the request is refused with a reason, not a silent hang.

## Tasks

### 1. Shared hub
- [ ] Move `cli/hub/{mod,socket}.rs` to `src/hub/{mod,socket}.rs`, and the framing and `Code` to `src/hub/wire.rs`, generic over
  `trait Service { type Request; type Question; type Response; fn check(Request, enabled, unlocked) -> Result<Question, Response> }`.
  `cli::hub::{Hub, Incoming}` become aliases. No behaviour changes: every existing `cli` test passes as it is.
- [ ] `requester_of(chain, skip_shell)`: the browser service skips the system's `cmd.exe`. Test both.

### 2. Addresses, messages, broker (`src/browser/{address,protocol,broker}.rs`)
- [ ] `Address::page(&str)` (strict origin) and `Address::saved(&str)` (as a person writes it) `-> Option<Address>`;
  `saved.covers(&page) -> bool`. Tests: every row of the spec's table; properties: no panic, a different host never matches.
- [ ] `Request { v, origin, want: Vec<Want>, login: Option<String> }`; `Response { ok, code, username, password, otp, logins }`.
- [ ] `Broker::{intake, front, decide(Option<String>), expire, lock}`. Tests: not the real program, no match, one and several
  matches, standing approval by browser and origin, unidentified browser once only, refusal, hang-up, lock, wanted field missing.
- [ ] Fuzz targets `browser_address` and `browser_message` with seeds.

### 3. Local program and connection (`src/browser/{host,connect,bundle}.rs`)
- [ ] `host::main(args) -> i32` for a first argument `chrome-extension://<known id>/`; end of input withdraws the request.
  Tests with the real binary against a stand-in app; on Linux, that it can be identified while it asks.
- [ ] `connect`: found, unsupported (Snap, Flatpak), `connect`, `disconnect`, `refresh`. Tests on made-up home directories.
- [ ] `bundle`: the embedded extension, written and rewritten in `browser-extension/`; the identifier matches the manifest's key.

### 4. Window (`src/ui/browser.rs`, `windows/browser_approval.rs`, `pages/browser_settings.rs`)
- [ ] Settings `browser_enabled`, log `browser_activity`; card with switch, browsers, steps, recent requests; approval window
  with the choice of login; `--view browser` and the card checked in both themes and languages at 1x.

### 5. Extension (`extension/`) and its test (`tests/extension/`)
- [ ] `worker.js`, `page.js`, `popup.*`, `_locales/{en,it}`, icons. Real Chrome, real local program, stand-in app: every case in the
  spec's "Checks" and the review focus above. On macOS and on Linux.

### 6. Documents, whole check, live run
- [ ] README, threat model, architecture, ADR 0002, CONTRIBUTING, CLAUDE.md. Clippy for three systems, all tests, live run of the
  real app with a throwaway vault, independent review, then ask before pushing.
