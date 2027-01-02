<div align="center">

<img src="brand/app-icon/scrigno-app-blue-256.png" alt="" width="96">

# Scrigno

**A local-first password manager with a built-in SSH agent, written in Rust.**

Your logins, cards, notes, identities and SSH keys in one encrypted file on your own machine.<br>
No cloud, no online account, no telemetry.

[![CI and release](https://github.com/gippo-ai/scrigno/actions/workflows/release.yml/badge.svg?branch=main)](https://github.com/gippo-ai/scrigno/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/gippo-ai/scrigno?sort=semver)](https://github.com/gippo-ai/scrigno/releases/latest)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)
![Status](https://img.shields.io/badge/status-experimental-yellow)

[Download](https://github.com/gippo-ai/scrigno/releases/latest) ·
[Quick start](#quick-start) ·
[Security model](docs/THREAT_MODEL.md) ·
[Contributing](CONTRIBUTING.md)

<img src="docs/screenshot.png" alt="Scrigno home page: the security score with the problems by name, what the vault holds, recently changed items and the sidebar with categories and vaults" width="880">

<img src="docs/screenshot-detail-dark.png" alt="An item with a weak password open in the dark theme" width="432"> <img src="docs/screenshot-lock.png" alt="The lock screen" width="432">

</div>

> [!WARNING]
> **Scrigno is experimental and has not been independently audited.** Do not make it the only place you keep
> anything important, and keep a backup. It is an independent project, not affiliated with or endorsed by any
> commercial password manager.

## Why Scrigno

- **Yours, on your disk.** The vault is one file. There is no server to breach, no subscription, and the vault code
  never touches the network. The "account" is local: a name, a master password and a Secret Key.
- **Two secrets, not one.** Opening the vault takes the master password *and* a 128-bit Secret Key optionally kept in the
  system keystore, so a weak or reused password alone does not open a stolen vault file.
- **SSH keys where your passwords are.** A built-in SSH agent serves keys to `ssh` and `git`, and asks which program
  may use which key, for which server, before signing anything.
- **Secrets for scripts and AI agents, on your terms.** `scrigno run` hands a secret to a command only after you
  approve it in a window that says who is asking, and `scrigno mcp` lets an AI agent use a secret without ever
  seeing it.
- **Checkable.** GPL-3.0 source, an explicit [threat model](docs/THREAT_MODEL.md) that lists its own gaps, Linux
  release builds you can reproduce byte for byte, nightly fuzzing of every parser of untrusted input, and an offline
  breach check.

The name is Italian for *casket*. The interface is in English, and in Italian too.

## Features

- **Encrypted vault**: one file, AES-256-GCM, with a key derived from your master password **and** the Secret Key
  (Argon2id, 64 MiB). The header is authenticated, so tampering and format downgrades are refused, and a vault older
  than one already opened on this device is flagged (rollback protection).
- **Secrets are wiped**: keys, items and typed secrets are zeroized when no longer needed; the vault locks when idle,
  on wake from sleep and when you lock the screen; copied secrets stay out of clipboard history and are cleared after
  90 seconds. On Windows the window also stays out of screenshots and screen sharing.
- **Item types**: logins, passwords, secure notes, credit cards, identities, SSH keys and API credentials, with
  custom fields, tags, favourites, archive, a 30-day trash and password history. Several vaults, full-text search.
- **Password generator**: random, memorable (English or Italian words) and PIN, with entropy-based strength; typed
  passwords are rated with zxcvbn.
- **Attached files**: scans, recovery codes or certificates kept inside the encrypted vault, up to 10 MB each and 25 MB in all.
- **One-time codes (TOTP)**: SHA-1/256/384/512, 6–8 digits, from an `otpauth://` URL, a bare secret or the QR code a site
  shows: copy that part of the screen, or drop a PNG or JPEG on the login you are editing (on Wayland, copying only).
- **Security review**: flags weak, reused, leaked (offline, against a hash list you download) and expiring
  credentials, insecure `http://` sites and weak RSA keys, with an overall score.
- **SSH agent**: generate or import Ed25519, ECDSA, RSA and post-quantum (`ssh-mldsa44-ed25519`, for
  OpenSSH 10.6 or later) keys and serve them over a Unix socket (a named pipe on Windows). Each new
  application (and terminal session) must be approved; the prompt says what is being signed, a login as which user
  on which server or a Git signature. Approvals last until lock, for 4/12/24 hours or until quit, are tied to the
  program's contents, and never cover agent forwarding or a key set to "confirm each use". A key can be limited to the servers you
  choose, by their host key. Supports
  `rsa-sha2-256/512`, Git commit signing and a configurable `agent.toml`.
- **Command line**: `scrigno read` and `scrigno run` for scripts and AI agents. Off by default, only
  for items you switch on, each request approved in the window.
- **MCP server for AI agents**: `scrigno mcp` runs commands for an agent with secrets in their environment and
  returns their output with the secret values concealed. There is no tool that reveals a value.
- **Browser logins**: on a login page, one click on the extension fills in the username, password and one-time code, only
  on the address saved in the login. It also saves the login you have typed in a page, or makes the password for a new one, when you ask. Chrome and Chromium, and on macOS Arc and Dia. Off by default.
- **Cards and identities in the browser**: at a checkout the same click fills in the card, your name and your address, after you have
  picked them in Scrigno's window. It asks every time, and writes only in empty fields.
- **Passkeys**: made, kept in the vault and used on sites through the same extension, each time with your approval. The
  private key never leaves Scrigno.
- **Recovery**: an Emergency Kit, Secret Key shares you can give to people you trust (Shamir's secret sharing, any
  *k* of *n*), and Secret Key rotation that retires old kits and shares.
- **Backups, import and export**: verified copies of the sealed vault in a folder you choose, restorable on a new
  machine; import from 1Password (1PUX), Bitwarden (JSON with its passkeys, or ZIP with the attached files), KeePass and KeePassXC (the
  `.kdbx` file itself, without writing anything in plain text) and CSV files;
  export of everything as JSON that other managers read (a ZIP when there are attached files), or of the logins as CSV; OpenSSH and PKCS#8 key export.
- **Two computers**: when two copies of the vault were both changed, Scrigno merges them, item by item, after showing what
  would happen. It reads a file; it does not send or fetch one.
- **Updates**: **Settings → General → Check now** asks GitHub for a newer release (a daily check is there too, off by
  default) and shows its notes. **Install** downloads it, checks the release signature and the archive's SHA-256,
  replaces the program and offers to restart; nothing changes if a check fails.
- **Quick search** (macOS and Windows): a shortcut you turn on in **Settings → General** (`⌥⇧Space`, `Ctrl+Alt+Space` on
  Windows, or your own) opens a small search over any program. Enter copies the password, `⌘Enter` the username,
  `⌥Enter` the one-time code (Ctrl and Alt on Windows); of a card, the number, the expiry and the security code. Then you are back where you were, ready to paste. Scrigno has to be running.
- **Interface**: light and dark themes, English or Italian, keyboard shortcuts (`⌘⇧L` lock, `⌘F` search, `⌘N` new
  item, `⌘,` settings; Ctrl on Linux and Windows), and an item with a problem says so and offers the fix. One native
  binary built on [egui](https://github.com/emilk/egui).

## Install

### Download a release

Each [release](https://github.com/gippo-ai/scrigno/releases/latest) has an archive per platform with the `scrigno`
binary, this README and the licences (Scrigno's, the bundled font and icons', and every Rust crate compiled in, in
`licenses/THIRD-PARTY-LICENSES.txt`). Next to each archive is a CycloneDX SBOM, `scrigno-v<version>-<target>.cdx.json`,
listing the crates that binary is built from:

| Platform              | Archive                                          |
| --------------------- | ------------------------------------------------ |
| macOS (Apple Silicon) | `scrigno-v<version>-aarch64-apple-darwin.tar.gz`  |
| macOS (Intel)         | `scrigno-v<version>-x86_64-apple-darwin.tar.gz`   |
| Linux x86_64          | `scrigno-v<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM (64-bit)    | `scrigno-v<version>-aarch64-unknown-linux-gnu.tar.gz` |
| Windows x86_64        | `scrigno-v<version>-x86_64-pc-windows-msvc.zip`   |

The Linux builds need glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later).

Check the download before you run it:

```sh
minisign -Vm SHA256SUMS -p minisign.pub                     # the list was signed with the release key (minisign.pub is in this repo)
grep <archive> SHA256SUMS | shasum -a 256 -c                  # the archive is the one that was published
gh attestation verify <archive> --repo gippo-ai/scrigno     # it was built by this repository's release job
```

The binaries are not code-signed yet, so macOS Gatekeeper and Windows SmartScreen warn on first launch. On macOS,
after checking the archive, clear the quarantine flag with `xattr -d com.apple.quarantine scrigno`.
[SECURITY.md](SECURITY.md#verify-a-download) explains how to rebuild a release and compare it.

### Build from source

You need [Rust](https://rustup.rs) through rustup; the toolchain is pinned in `rust-toolchain.toml` and installed on
first build.

```sh
git clone https://github.com/gippo-ai/scrigno.git
cd scrigno
cargo run --release
```

On macOS, `scripts/make-macos-app.sh --install` builds `Scrigno.app` (with its icon) and copies it to
`/Applications`, or to `~/Applications` when that is not writable, so Scrigno opens from Launchpad, Spotlight and the
Dock. The app is signed ad hoc: the Keychain asks again for access to the Secret Key after each rebuild (choose
**Always Allow**).

## Quick start

1. **Create a local vault.** Choose an alias and a master password. Scrigno then shows your
   **Emergency Kit** with the Secret Key. Save or print it and keep it somewhere safe: without the master password
   *and* the Secret Key the vault cannot be opened, and nobody can reset them for you.
2. **Add items** with **New item** (`⌘N`), or [bring them over](#move-from-another-password-manager) from another manager.
3. **Set up recovery** in **Settings → Recovery**: a backup folder under **Backup**, and optionally Secret Key shares for people
   you trust under **Account recovery**.
4. **Choose your language** in **Settings → General** or on the lock screen.

### Use the SSH agent

Enable the agent on the **SSH agent** page, then point your SSH client at its socket:

```sh
# ~/.ssh/config
Host *
  IdentityAgent "<path shown on the SSH agent page>"
```

Check it with `SSH_AUTH_SOCK="<path>" ssh-add -l`. The page also gives copy-ready settings for Git commit signing.

On Windows the agent listens on a named pipe, and OpenSSH is pointed at it with `SSH_AUTH_SOCK` (the SSH agent page shows
the pipe's name and copies the command):

```powershell
$env:SSH_AUTH_SOCK = '<pipe name shown on the SSH agent page>'
ssh-add -l
```

### Use the command line

Turn it on in **Settings → SSH / CLI**, then switch on **Allow command-line access** on each item a script may
read. Scrigno must be open and unlocked, and you approve each request in its window.

```sh
scrigno read "scrigno://Personal/GitHub/password"        # vault / item / field, %20 for spaces
scrigno run --env TOKEN="scrigno://Work/API/credential" -- ./deploy.sh
scrigno run --env-file secrets.env -- terraform apply    # lines like NAME=scrigno://...
```

Fields are `password`, `username`, `url`, `notes`, `otp` (the current code, never the seed) or a custom field's label.
`scrigno help` lists the exit statuses. A secret you hand to a script or an AI agent is out of Scrigno's hands from
then on; the [threat model](docs/THREAT_MODEL.md) says what that means.

For an AI agent that speaks the Model Context Protocol, register `scrigno mcp` as a server, for instance
`claude mcp add scrigno -- <path to scrigno> mcp` in Claude Code, or `{"command": "<path to scrigno>", "args": ["mcp"]}`
in a client's `mcpServers` setting. The agent then calls `scrigno_run` with a command and `scrigno://` references;
you approve in the window, and the output it reads has the secrets replaced by `<concealed by Scrigno>`.

### Fill in and save logins in the browser

Turn it on in **Settings → Browser**, press **Connect** next to your browser and follow the page to add the extension: it
comes inside Scrigno, and you load its folder once per browser, in developer mode. Then, on a login page, click Scrigno's
icon in the toolbar or press `Alt+Shift+F` (`⌘⇧Y` on a Mac). An
extension added by an earlier version may keep `⌥⇧F` there, which also types a character in the page: Scrigno's small window says so and opens the page to change it. The first time on a site you confirm in Scrigno's window; the confirmation
lasts until Scrigno locks. You press the site's own button to log in.

A login is filled in only on an address saved in it: the scheme, host and port must match, `www.` aside, and a subdomain
such as `accounts.example.com` must be saved too. If nothing happens on a page you expected to work, check the address
before you add it: it may be a look-alike. Dia looks for local programs in Chrome's folder, so connecting or disconnecting
one of the two does the same to the other. On macOS keep Scrigno in the Applications folder: the system may stop a
browser from starting programs that are in Documents, Desktop or Downloads.

To save a login, type it in the page, on the login form or the one to register, and press Scrigno's button **before you
send the form**: choose **Save this login**, then confirm in Scrigno's window. If that address has logins already you can
update one of them instead, and its old password goes to its history. A new password typed on a page to change it is saved
the same way. Scrigno does not notice new logins by itself: it sees a page only when you press the button there.

### Fill in a card or an address in the browser

Press the same button on a page that asks for a card or for your details. Scrigno's window shows the address of the page and lets
you pick a card, an identity or both; **Fills in** says exactly what the page will get. Check the address: a card belongs to no
site, so Scrigno cannot tell whether a shop is the real one, and asks every time. Then look the page over and send it yourself.

- Only empty fields are written. With two addresses on the page, click in the one you want before you press the button.
- If something could not be written, the button shows `~` and its tooltip says what.
- Many shops keep the card's fields in a frame of their payment service, which Scrigno cannot reach: the button says so. Copy the
  card from Scrigno, or from the quick search.
- An identity has the street, postal code, city, province and country in fields of their own. One made with an earlier version has the
  whole address in one line: edit it to split it, or only pages with a single field for the address get it.

Where a site asks for a new password, the button offers **Create a password** too. Scrigno's window shows one, made with your
generator settings: you can ask for another, change its length or add symbols. **Save and fill in** keeps it in the vault first,
then writes it in the page. On a page to change a password it also fills in the old one, if the page asks for it, and asks which login it is about when the
address has several. If the site
then refuses the new password, the old one is in the login's history, and at the next try Scrigno proposes it as the current one.

### Use a passkey

1. On the site, click Scrigno's icon (or press its shortcut). If there is nothing to fill in, it says that Scrigno will answer.
2. Press the site's own button to create a passkey or to sign in with one.
3. Confirm in Scrigno's window. The master password is asked when the site requires proof that it
   is you; otherwise it is optional, but some sites refuse a passkey without it. **Use the browser** leaves the request to the browser's own passkeys or to a security key.

A passkey is kept in a login, whose page lists and deletes it. Scrigno stays ready in that tab until it goes to another
site. A site that offers passkeys only inside the username field, with no button, may not notice Scrigno.

Another password manager's extension may keep passkeys to itself. Scrigno's button then says so and leaves it alone: to use
Scrigno's passkeys, turn them off in the other extension's settings and reload the page.

**Update Scrigno on every computer that opens the vault before you create the first one.** A vault with a passkey is
written in a format that versions without passkeys refuse to open.

## Attach a file

1. Copy the file in its folder, open the item in Scrigno and choose **Attach the copied file**; or drop the file on the window
   (on Wayland, copying only).
2. The original stays where it was, not encrypted: delete it if the vault should have the only copy.

The button beside each file saves a copy in your Downloads folder, not encrypted. Scrigno does not open or show the files.
A file can have 10 MB at most, and all those of a vault 25 MB together.

**Update Scrigno on every computer that opens the vault before you attach the first one**: versions without attached files
refuse to open it.

## Move from another password manager

1. Export from the other program. In 1Password: **File → Export**, format 1PUX. In Bitwarden: **Export vault**, format
   `.json`, or `.zip` for the attached files too (not the encrypted one). With KeePass and KeePassXC there is nothing to export:
   see [below](#from-keepass-or-keepassxc). Apple Passwords, browsers and most other managers export a CSV file.
2. In **Settings → Data** drop the file on the window, or type its path, and read it. Scrigno shows what is in it.
3. Add it. Vaults keep their names, folders become tags, and an item that is already there is not added again.
4. Check that everything arrived, then delete the exported file: **it holds every secret in plain text**.

1PUX and JSON bring everything Scrigno has a place for: logins, one-time codes, cards, identities, notes, SSH keys, custom
fields, tags and old passwords. Other kinds of item become secure notes that keep every field. CSV brings logins only.
Attached files come from 1PUX and from Bitwarden's `.zip`, into the item they belong to. Bitwarden's archive names an item by its
title: when two have the same one, the files go into a secure note with that title. What is too large, or not in the export, is
left out, and the window says how many there are. If you imported before with a version that left files out, import again: each goes
into the item that is already there. The first one changes the vault's format, as [above](#attach-a-file).

**Passkeys come from Bitwarden's JSON and from KeePassXC.** Those in 1Password's file are not imported: make new ones on their sites. Left out
too, and counted, are those with a key other than ES256 and those that count their signatures: Scrigno keeps no count,
and a site that remembers one would refuse them. If you imported from Bitwarden with a version that left passkeys out,
import again: each goes into the login that is already there. An imported passkey also keeps working in Bitwarden, so try
it in Scrigno before you delete it there. The first one changes the vault's format, as [above](#use-a-passkey).

### From KeePass or KeePassXC

Give Scrigno the `.kdbx` file you open in the other program, then type its password, the path of its key file, or both. Everything is
decrypted in memory and nothing is written in plain text, so there is no file to delete afterwards.

- **What comes over:** logins, with every address, the notes, the other fields (protected ones stay hidden), one-time codes, attached files and
  old passwords. Folders and tags become tags (`Work/Servers`), a reference to another entry (`{REF:…}`) becomes the value it stands
  for, and the notes of a folder become a secure note. A reference to a password in a title, a user name, an address or the notes
  stays as it is written, so that the password is not shown there.
- **From KeePassXC also** passkeys and SSH keys. A key stays attached to its login and becomes an item for the SSH agent too.
- **Left out, and counted:** the recycle bin, files with no room, passkeys Scrigno could not sign in with.
- **Left out without a word:** icons, colours, auto-type, what browser plug-ins keep there, and older versions of an entry except for its passwords.
- **A one-time code Scrigno does not make** (Steam's, one that counts, one of ten digits) stays as a hidden field: keep using the other
  program for it.

Scrigno cannot open a `.kdb` file of KeePass 1 (save it as `.kdbx` first), a database encrypted with Twofish, or one that also needs a hardware key or
the Windows account.

## Move to another password manager

1. In **Settings → Data → Export** type the master password and choose **Export everything (JSON)**. The file goes to your
   Downloads folder.
2. Import it in the other program as a Bitwarden JSON file: that is its format, which many managers read. If the vault has
   attached files, it is a ZIP archive with `data.json` and the files: when the other program does not take the archive, extract
   it, import `data.json` and add the files by hand.
3. Check that everything arrived, then delete the file from the same card: **it holds every secret in plain text**, private
   keys of SSH keys and passkeys included.

The items in the trash are left out. A vault, or the first tag when there is only one vault, becomes the folder; the other tags, and
details without a place of their own such as a card's PIN, become named fields. What the SSH agent and the command line
may do with an item stays behind. The other program may take less than the file has: some keep one passkey for each
login, or no passkeys at all. **Export the logins (CSV)** is for programs that do not read the JSON.

For a copy to come back to, use a backup instead: it is encrypted and complete.

## Configuration

| Variable       | Purpose                                                                   |
| -------------- | ------------------------------------------------------------------------- |
| `SCRIGNO_HOME` | Override the data directory (default: the platform data dir + `Scrigno`) |

The data directory holds `vault.scrigno` (the encrypted vault), `agent.toml`, `agent.sock` and `cli.sock`, plus
`browser.sock` and `browser-extension/` once the browser is switched on, `vault.scrigno.revision` (the newest revision seen, also recorded in the keystore when available), and
`vault.scrigno.v1.bak` after an upgrade from an older version (a later upgrade never overwrites it: its copy gets the
time appended). `appearance` holds the theme choice (`system`, `light` or `dark`) and `language` the interface
language (`en`, the default, or `it`), both as plain text: they are not secret and are read before unlocking.
`quick-search` says whether the quick search has its shortcut (`shortcut=on`) and which (`keys=alt+shift+space`).
`updates` (created by the first update check) says whether to check once a day (`auto=on`) and when the last check was.

## Security model

See the [internal cryptographic review and macOS Keychain tests](docs/CRYPTO_AUDIT.md) for scope and results.
The app reads regular vault files up to 256 MiB with account aliases up to 4096 UTF-8 bytes.
New and changed master passwords need at least 15 characters after trimming. Existing passwords still unlock.

- Opening the vault takes the master password **and** the Secret Key. During setup, save the Emergency Kit separately
  before confirming creation. Its text file is **unencrypted**. The account alias is visible in the vault header.
  Choose **Save in the system keychain** to remember the key in macOS Keychain, Windows Credential Manager or Linux
  Secret Service. If unavailable, enter the key manually. Scrigno never creates a plaintext key cache.
- **Upgrading** from a version that wrote `device-secret-key`? A normal unlock with that key attempts to migrate it.
  Scrigno removes the matching legacy file only after verifying the keystore copy. If it remains, save your key
  separately and use **Settings → Security → Account → Forget**. Older copies may still contain the plaintext key.
  Rotate the key in **Settings → Recovery** if exposed. Save the new key before activating it.
- The vault file is `0600` and authenticated end to end; every save checks that the file on disk was not changed by
  someone else.
- The SSH agent, command-line and browser sockets are `0600` (on Windows their pipes let in your account alone), and every new
  program must be approved.
- Nothing is sent over the network, except an update check you ask for (or turn on) to GitHub; an update is installed
  only with a valid release signature. The breach check compares password hashes with a list you download yourself.
- Not yet: independent audit, and code-signed releases (so no Touch ID or Windows Hello unlock).

What is protected, from whom, and every known gap: [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md). To report a
vulnerability, follow [SECURITY.md](SECURITY.md); please do not open a public issue.

## Known limitations

- **Passkeys work in the browser only**, not in Safari or other programs. A site
  that needs the `prf` or `largeBlob` extension, or does not accept ES256, gets the browser's own.
- **No sync service, by design.** Carry the vault file between machines, or keep it in a folder that a service syncs. When
  both sides changed it, Scrigno never overwrites the other's work: it offers to merge the two, and **Settings → Data**
  merges any other copy. The version of an item changed last wins, by the clocks of the two computers. Copies
  from before or after a change of the master password or Secret Key cannot be merged.
- **Cards are filled in only in fields of the page itself**, not in those of a payment service's frame, and never over `http`. A
  card typed in a page is not saved from there.
- **No mobile app**. The browser extension saves a login only when you ask, before the form is sent, and it
  skips forms and passkey requests embedded from another page. No Firefox or Safari, nor browsers installed as Snap or Flatpak packages. Filling is tested in Chrome on macOS
  and Chromium on Linux, saving and passkeys in Chrome on macOS; all three were tried by hand in Dia. Windows and Arc have not been tried by hand.
- **On Windows** an approval for a program covers it anywhere in your Windows session (there are no terminal sessions
  to tell apart), and `scrigno run` waits for its command instead of becoming it. Details in the
  [threat model](docs/THREAT_MODEL.md).
- **Memory can be swapped out while the vault is unlocked.** Use full-disk encryption and an encrypted swap (macOS
  does; on Linux and Windows it is a setting). Details in the [threat model](docs/THREAT_MODEL.md).

## Documentation

| Document                                   | What is in it                                                        |
| ------------------------------------------ | -------------------------------------------------------------------- |
| [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md) | what Scrigno protects, from whom, and its known gaps               |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | modules, dependency rules, the unlock and save flows, platform split |
| [SECURITY.md](SECURITY.md)                 | reporting a vulnerability, verifying a download                      |
| [CONTRIBUTING.md](CONTRIBUTING.md)         | setting up, the checks, project layout, commit and release rules     |
| [DESIGN.md](DESIGN.md)                     | the visual system of the window                                      |
| [CHANGELOG.md](CHANGELOG.md)               | what changed in each release                                         |

## Contributing

Bug reports, ideas and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, and the
[Code of Conduct](CODE_OF_CONDUCT.md). Translations are welcome too: every text sits in the code as a language pair
(see `src/i18n/`).

## License

Scrigno is free software: you can redistribute it and modify it under the terms of the
[GNU General Public License](LICENSE), version 3 or (at your option) any later version. It comes with no warranty.

The Scrigno name and logo are not covered by that licence: see [TRADEMARKS.md](TRADEMARKS.md). Bundled assets keep
their own licences: the [Inter](https://rsms.me/inter/) font (SIL Open Font License, `assets/fonts/Inter-OFL.txt`) and
[Phosphor](https://phosphoricons.com) icons (MIT, `assets/icons/Phosphor-MIT.txt`).

## Acknowledgements

Scrigno stands on [egui](https://github.com/emilk/egui), the [RustCrypto](https://github.com/RustCrypto) crates,
[ssh-key](https://github.com/RustCrypto/SSH), [zxcvbn](https://github.com/shssoichiro/zxcvbn-rs), and the
[Pwned Passwords](https://haveibeenpwned.com/Passwords) list by Have I Been Pwned for the offline breach check.
