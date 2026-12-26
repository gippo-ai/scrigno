# Filling logins in the browser, on request

Status: approved on 2026-12-26 (approach 1, on request).

## Intent

Today a person copies a username, a password and a one-time code by hand, one at a time, through the clipboard, and
nothing checks that the page they paste into is the right one. That is the largest gap in daily use, and a phishing
risk. A browser extension closes both: one gesture fills the page, and only when its address is the saved one.

## Goals

- One gesture (the toolbar button or a shortcut) fills the username, password and current one-time code of the login
  saved for the page's address.
- A look-alike address never gets anything.
- The extension can read a page only after the person calls it on that page, and never draws anything inside it.
- Nothing new goes over the network, and Scrigno is still the only program that opens the vault.
- First version: Google Chrome and Chromium on macOS, Windows and Linux; Arc and Dia on macOS. On Linux, only browsers
  installed as ordinary packages: Snap and Flatpak confine the browser away from local programs. The card recognises
  them and says they are not supported, instead of offering **Connect**.

## Non-goals (this version)

- An icon or menu inside the fields. It can be added later on the same base.
- Saving or updating logins, generating passwords, cards, identities, passkeys.
- Firefox (next) and Safari (to be assessed), other Chromium browsers, publishing on a web store.
- Filling inside frames, HTTP authentication windows, or pages where the browser does not allow extensions.
- Submitting the form: the person always presses the site's own button.

## Anti-goals

It has failed, even if it fills, when a page can start a fill or learn which logins exist, when a secret reaches a page
of another address, or when the person gets used to approving without reading.

## What was tried

A throwaway extension and local program, in Chrome 159 on macOS with a temporary profile:

- Before the gesture the extension cannot see the tab's address or run code in it. After it, it can, in the page and
  its same-site frames only; a frame from another address stayed out of reach.
- The browser starts the local program directly, as its own child, with `chrome-extension://<id>/` as first argument.
- The `key` in the extension's manifest fixes its identifier when it is loaded from a folder.
- If the tab moves to another site between the look and the fill, the browser refuses the script.
- If it moves to another page of the **same** site, a script aimed at the old document (`documentIds`) still ran in the
  new one. So `documentIds` must not be what protects the secret; see "Delivery".
- A script that runs in the page and asks the extension for the values gets them, and the extension sees the true
  origin of whoever asks.
- A local program kept under `~/Documents` did not start, one under `/private/tmp` did. The likely cause is the macOS
  protection of that folder. An installed Scrigno is not there, a development build may be.

Dia is not tried yet: see "Order of work".

## Approaches

1. **Fill on request (chosen).** Toolbar button or shortcut. Access to one tab, on the gesture. Costs a gesture more.
2. **Icon inside the fields.** Handier, but needs access to every site all the time, and a hostile page can hide the
   injected menu under something else and steal the click. Not now.
3. **Typing into the front window, no extension.** Works everywhere, but Scrigno cannot reliably tell which site is
   there, so it does nothing against phishing. Rejected.

## How it works

```text
page  <-- script on the gesture -->  extension  <-- stdin/stdout -->  scrigno (local program)  <-- ipc -->  Scrigno
```

1. The person presses the button. A small window of the extension opens; its background worker does the work, because
   that window may close when Scrigno comes to the front.
2. The worker looks at the page's top frame for the fields to fill. No secret is involved yet.
3. It sends Scrigno the page's origin (scheme, host, port; never the full address) and which fields it found.
4. Scrigno finds the matching logins. If this browser is not yet allowed on this origin, it shows the approval window.
5. Scrigno answers with only the values asked for, and the worker delivers them to the page.
6. The toolbar button shows whether it worked, and the reason when it did not.

### Which address matches

The app decides, never the extension. Only active items of category Login count, with any of their addresses.

| Saved | Page | Fills |
| --- | --- | --- |
| `https://github.com/login` | `https://github.com` | yes: the path does not count |
| `github.com` (no scheme) | `https://github.com` | yes: read as `https` |
| `https://github.com` | `https://www.github.com` | yes, and the other way round: one leading `www.` is ignored |
| `http://nas.local` | `https://nas.local` | yes: same host, safer scheme, both on their usual port |
| `https://github.com` | `http://github.com` | no |
| `https://google.com` | `https://accounts.google.com` | no: a subdomain must be saved |
| `https://localhost:3000` | `https://localhost:4000` | no: ports must be equal |
| `https://github.com` | `https://github.com.example.org`, `https://githüb.com` | no |

Saved addresses with a user part (`https://github.com@example.org`), with a scheme other than `http` or `https`, or
that do not parse match nothing. Hosts are compared as ASCII, ignoring case; a saved host with other characters
matches nothing until it is saved in its `xn--` form, and the item's page says so.

When nothing matches, the extension says that no login is saved for that address, and to add it to the login in Scrigno.
It offers no shortcut to add it: on a phishing page that shortcut would be the attack.

### Approval

- Off by default: a "Browser" card in Settings switches it on. There is no switch per item, because the address already
  limits what an item can be used for.
- First time for a browser and an origin: a window like the command line's, with the browser's name and path, the
  address in full, and the logins to choose from. **Allow** covers that browser on that origin until Scrigno locks.
- After that, one matching login fills at once. With several, the extension's window lists title and username.
- The browser is identified by program path and SHA-256, as for the command line. When it cannot be, the approval is for
  one time.
- On Windows the browser may start the local program through `cmd.exe`. When the nearest parent is the system's own
  `cmd.exe`, the program that started it is the one named and remembered. If that one cannot be identified, the approval
  is for one time: `cmd.exe` itself never holds an approval.
- Only the genuine `scrigno` program may use this channel. Anything else is refused without asking. As for the command
  line, this is a hint and not a boundary against a hostile program of the same user.
- A refusal lasts 30 seconds for that browser and origin; requests wait 60 seconds; at most 4 wait.
- Every request for a saved login, answered or refused, is recorded in the vault, as the command line's are, and shown
  in the card. An address without a login is not recorded: the log must not become a list of visited sites.
- While Scrigno is locked, closed, or holds a vault older than the last one seen, nothing is given, and the extension
  says to open or unlock it.

### Delivery

The values are never passed as arguments of the script. The worker keeps them under a random one-time number, starts a
script in the tab's top frame with only that number and the expected origin, and the script asks for the values. The
worker answers only if the sender is this extension, that tab, the top frame and **that origin as the browser reports
it**, once, within 10 seconds. The script checks its own origin again just before writing.

It fills visible, enabled fields only: the password goes only into `type=password`; fields marked `new-password` are
never filled; a one-time code only goes into a field that looks like one. On a page with the username alone it fills
that, and the person presses again on the next page.

### The extension

Plain JavaScript in `extension/`, with no dependencies and no build step. Permissions: `activeTab`, `scripting`,
`nativeMessaging`; no site access, no storage, no code from elsewhere. Text in English and Italian (`_locales`).

It is compiled into the program, so it has the same version and release signature. Settings writes it to
`browser-extension/` in the data directory and explains how to load it: turn on developer mode, then choose the folder.
The person does that once per browser. The app writes the folder again when its content differs.

Its identifier comes from a public key in its manifest; the private half is destroyed. A store may give another
identifier later: the local program accepts a list.

### The local program

It is `scrigno` itself: a first argument starting with `chrome-extension://` selects this mode, and an identifier that
is not on the list ends it. It keeps no state: it checks one message, passes it to the app over a new endpoint
(`browser`, beside `cli`), and returns the answer. Its messages are separate from the command line's.

On Linux a process that has hardened itself (`PR_SET_DUMPABLE` 0) cannot be identified by others of the same user, so
the app would refuse its own program. The local program therefore does what the command line does: it stays open while
it asks and closes itself when the answer starts to arrive, before it holds any secret.

### Where the code goes

- `src/browser/`: `address` (parsing and matching), `protocol`, `broker` (rules and approvals), `host` (the local
  program), `connect` (files and registry). It depends on `vault`, `ipc` and `peer`, never on `ui`.
- The listening part of `src/cli/hub/` is shared rather than copied; how to split it is left to the builder.
- `src/ui/browser.rs`, `src/ui/windows/browser_approval.rs`, `src/ui/pages/browser_settings.rs`.
- New vault data (`browser_enabled`, the log) has defaults and new names, so older versions still open the vault.

## What it does not protect against

These go into the threat model with the change:

- A program running as the same user, with the vault unlocked, can alter the extension's folder or drive the browser,
  and then receives what gets filled. It can also start the local program itself: the window then names that program.
- Such a program can learn whether an address has a login, because only a match opens the approval window.
- Once filled, a password belongs to the page: the site's scripts and other extensions with access to it can read it.
- Values pass through the browser's memory, which Scrigno cannot wipe.

## Checks

- Unit tests for every row of the address table, and property tests (no panic; a different host never matches).
- Fuzz targets with seeds for the address parser and the new messages.
- Broker rules and the local program tested as the command line's are, with the real binary and a stand-in app.
- On Linux, in CI, the real binary is recognised as genuine by the app's own check, which the in-process tests cannot
  show.
- The extension in a real Chrome with a temporary profile: normal fill, two-step login, one-time code, frame from
  another site, page that moves before the fill, refusal, locked app. Without Chrome the test skips itself, with a
  note.
- By hand, before release: Chrome, Arc and Dia on the maintainer's Mac, with a throwaway vault.
- Not possible here: a manual run on Windows and Linux. CI covers what it can and the README says what was not tried.

## Order of work

1. Try Dia with the throwaway extension. If it cannot start local programs, Dia is dropped from this version and
   the rest does not change.
2. Addresses, messages and broker, with tests and fuzz targets.
3. The endpoint and the local program.
4. Approval window, settings card and browser connection.
5. The extension and its tests.
6. Documentation in the same change: README, threat model, architecture, a decision record, `CLAUDE.md`.

It ships as one `feat` release, after approval to push.

## Left to the builder

Exact message fields, how fields are recognised, the default shortcut (it must be changeable in the browser), the texts,
the layout of the card, how the shared listener is split, and whether the Chrome test runs in CI on one system or all.
