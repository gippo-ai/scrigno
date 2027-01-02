# Threat model

What Scrigno protects, from whom, how, and where it stops. It describes the code as it is, including the gaps.
Scrigno is experimental and has not been independently audited. Read this before trusting it with anything
you cannot afford to lose.

See the [internal cryptographic review](CRYPTO_AUDIT.md) for dated results and remaining release risks.

## What is protected

| Asset | Where it lives |
| --- | --- |
| Vault contents (logins, notes, cards, identities, SSH keys, TOTP seeds, attached files) | `vault.scrigno`, sealed with AES-256-GCM; in memory only while unlocked |
| Master password | in your head; typed into a wipe-on-drop buffer; never written to disk |
| Secret Key | your Emergency Kit; optionally in the system keystore or a legacy plaintext cache |
| SSH private keys served by the agent | inside the vault; in memory while unlocked |
| Secrets handed to scripts and AI agents (`scrigno read` / `run` / `mcp`) | read from the unlocked vault, only for items switched on, each time with the person's approval |
| Logins filled in the browser | read from the unlocked vault, only for the address the browser reports, with the person's approval |
| Cards and identities filled in the browser | read from the unlocked vault, only what the page has an empty field for, after a confirmation in Scrigno's window each time |
| Logins typed in the browser and saved from there | read from the page when the person asks, written to the vault only after a confirmation in Scrigno's window |
| Passkeys | the private keys are inside the vault, and leave it only in a full export that you ask for; a site receives a signature, only for its own address and each time with the person's approval |
| Integrity of the vault file | AEAD tag, authenticated header, revision counter |

## How the vault is protected

- **Two secrets are needed.** The unlock key mixes the master password (Argon2id, 64 MiB, 3 passes, 4 lanes) with
  the Secret Key (128 bits of entropy, through HKDF). Neither alone opens the file.
- **Formats 2 to 5 are authenticated.** Every ciphertext carries the header (format, account, KDF parameters) as
  associated data, so editing the header, swapping the two sealed parts or declaring the legacy format over an
  Argon2id file is refused. KDF costs outside a fixed range are refused too. Format 3 is format 2 with a passkey inside, so
  that a version which would drop it does not open the file, format 4 is the same for an SSH key limited to some
  servers, a limit such a version would lift, and format 5 the same for an attached file; the number is bound to the contents, while the sealed vault
  key stays bound to the number 2, since sealing it again would need the master password.
- **Secrets are wiped.** Keys, items and typed secrets are zeroized on drop, and a global allocator wipes **every** freed
  block of memory, so copies no wrapper type can reach (a string that grew and moved, serialisation buffers, the intermediate
  values of a key derivation) do not linger in freed heap. egui keeps a copy of every typed text for undo, so each secret
  field forgets its undo history as soon as it is drawn: after a lock, Cmd+Z cannot bring a wiped password back. This covers
  freed memory, not memory still in use: a live secret is readable by anything that can read the process, and nothing is
  pinned against swap. On Linux and macOS core dumps are disabled, and debuggers cannot attach to a Linux process or a macOS
  release build. On Windows the process has an access list of its own: your other programs may end it, wait for it and ask
  which program it is, but not open it to read or write its memory, copy its handles or attach a debugger, and the
  crash reports Windows makes leave out the heap (limits: see gaps).
- **New device caches use only the system keystore.** If the keystore is unavailable, the user must enter the
  key manually. Older installations may still have a plaintext `device-secret-key` beside the vault. A successful
  unlock with that cache attempts migration, with read-back verification before removing the matching file.
  A rollback warning defers caching. Deletion is not secure erasure and does not reach snapshots or old backups.
- **Locking.** Idle timeout (counting time asleep), lock on wake from sleep, lock when the screen is locked or the
  session is left to another user (asked of the system once a second), manual lock (⌘⇧L), lock on quit. The timers,
  the lock on wake or with the screen and the clipboard clearing run even while the window is minimised or covered, when the toolkit draws
  nothing. Locking also closes every window that shows a key or shares, empties half-typed passwords and clears a copied
  secret from the clipboard at once.
- **Screen captures (Windows only).** The window asks Windows to leave it out of screenshots, recordings and screen sharing.
  It is on by default, always on while the vault is locked, and a setting turns it off for an open vault. It protects
  against capturing by accident or by an ordinary program, not against malware that can reach the screen another way.
- **Clipboard.** Copies are marked to stay out of clipboard history and cloud clipboards, and cleared after 90 s by default. If the protected write fails, copying is refused.
  A copied picture of a QR code holds the secret of the one-time codes: once Scrigno has read it, it is taken off the
  clipboard, unless clearing is switched off in the settings.
- **Quick search.** Off until it is turned on. The system tells Scrigno when one combination is pressed, so it needs no permission and
  sees no other key. The window shows titles and usernames, never a secret, and only copies: it types nothing into other programs
  ([ADR 0008](adr/0008-quick-search-copies-and-never-types.md)). With the vault locked it leads to the unlock screen, and a request that
  waits for an answer goes first. As anywhere else, whoever is at the computer while the vault is open can use it: the locks
  above are what stops them.
- **Rollback and lost updates.** Saves are counted inside the sealed contents. A vault older than the newest one this
  device has opened is flagged before ordinary saves, CLI access or SSH signing. A format 1 migration keeps the
  old file and preserves the revision during a pending rollback. The device records the counter in a local file and
  attempts a second copy in the keystore. The higher value wins until explicit approval of an older vault.
  A second Scrigno on the same data directory is refused. Saves check for a missing or changed file, including an
  older copy. External writers can still race the interval between a check and the final rename. Changing the master password also replaces the vault key, so an earlier copy
  of the file cannot open anything saved afterwards.
- **The SSH agent says what it is asked.** The approval window reads the bytes to be signed: a login (user and,
  from the verified `session-bind@openssh.com` extension or the host-bound login, the server's host key and its
  `known_hosts` name), a Git or file signature (SSHSIG), or "not recognised", which is flagged. A connection that
  came through agent forwarding is asked every time (once a binding says so, the connection stays marked as forwarded, and
  a connection holding 16 bindings refuses more instead of forgetting old ones). A connection with a binding that was
  refused, because the server's signature could not be checked or the connection was full, may be a forwarded one, so it is
  asked every time too. Signatures of Ed25519, RSA, ECDSA and post-quantum (`ssh-mldsa44-ed25519`) host keys, bare or inside a host certificate, can be checked.
  Asked every time are also any key set to "confirm each
  use" (in any item holding that key), and anything
  whose server or purpose cannot be established (unrecognised data, a login with no verified server). A standing approval
  is tied to the key, to the **login or kind of signature that was shown** (user and server, or the SSHSIG namespace), to
  the program's SHA-256 (the change time is part of the cache key, so a restored modification time does not reuse an old
  hash) and to the terminal session, and it is never reused for anything else; a program that cannot be read is asked every
  time. A program that was just refused is refused again for 30 seconds without asking (a prompt that ran out or was
  closed by locking is not a refusal), at most four requests wait at once, a refusal nobody was asked about is logged once
  every ten seconds per program and reason,
  and the buttons of a prompt ignore input until it has been in front, with no mouse button or key held down, for a
  second (going behind starts the wait over; a press once it is armed is the answer), and a new prompt takes the
  keyboard focus away, so a click or keystroke meant for another window cannot answer
  a prompt that the window brought forward under it, nor one that replaced the prompt it was meant for. Timed approvals use a clock that keeps counting while the machine sleeps, and the settings page can revoke all. The legacy SHA-1 `ssh-rsa` signature is refused unless allowed in the settings. The last 500 requests are
  logged inside the sealed vault.
- **An SSH key can be limited to some servers.** The limit is a list of host key fingerprints; a name typed to add one is
  looked up in `known_hosts` and its keys are shown. A login goes on to the usual approval only when it is tied to one of
  those servers, by the verified session or by the server named in the signed data. On a forwarded connection only the name
  counts, because the server at its far end could sign another one's session as its own. Anything else is refused without asking:
  other servers, logins tied to none, Git and file signatures. A connection bound to another server is not offered the key.
- **Backups are checked copies of the sealed file.** A backup is made only from a vault file that still authenticates
  under the key held in memory, is read back after writing, and is `0600`. It holds nothing readable beyond the header
  (account name, key-derivation parameters), so it opens only with the master password and the Secret Key and can sit in a
  cloud-synced folder. Only files named exactly as backups are named are ever listed, pruned or deleted. Restoring keeps
  the current vault beside the restored one, refuses another account's backup, and leaves the question "is this older
  than what I have seen" to the rollback warning at unlock.
- **Two copies of the vault are merged only when you say so, and nothing is overwritten.** A save stops if the file on disk is
  not the one this session wrote. If it is another copy of the same vault, the window shows what a merge would do. Only a file that
  authenticates under the key held in memory is read, so a merge brings in nothing but what this vault once held. Per item, the version
  changed last is kept, with the other's password in its history and the passkeys and attached files of both; a deletion counts unless the
  item was changed after it. The versions from before are kept, sealed, as `vault.scrigno.before-merge-…`.
- **A lost Secret Key can be recovered, and a leaked one retired.** The Secret Key can be split with Shamir's scheme
  into up to 9 shares, any chosen number of which bring it back. A share holds no part of the key on its own (fewer
  than the threshold are consistent with every possible key), carries an integrity check so a mistyped character or a
  share from another set is reported and never turned into a wrong key, and is useless without the master password.
  Shares are shown once and never stored in the vault; only the set id, threshold and date are. "Rotate the Secret
  Key" replaces the key and the vault key, which voids the old Emergency Kit and every share made from it.
- **The command line is opt-in twice and asks every time.** It is off until switched on in the settings (nothing
  listens before that), and even then sees only the items that have command-line access switched on, never an SSH
  key, and never an OTP seed (it gets the current code). An item that is not visible answers like one that does not
  exist. Each request shows the person the secrets it names, the requesting program and the chain of processes
  that led to it as the kernel reports them, and the command line the client claims (marked as a claim, shown whole up
  to 2000 characters, which variable gets which secret included; the `scrigno` command refuses a longer one rather than
  cut it). An approval is for one item and field, one requesting program (path and SHA-256), one terminal
  session and the same claimed command line, ends at lock, and is never given to a program that is not the real `scrigno` command. A request naming anything unseen
  is refused whole; after a refusal the same requester is refused for 30 seconds without asking again; at most four
  requests wait at once. A request whose program hangs up while it waits is withdrawn from the window, so the person is
  never asked on behalf of a program that is gone, and counts as a refusal (the 30 seconds apply), so hanging up
  cannot be used to flash prompt after prompt that the person has no time to refuse; one nobody answers in 60 seconds
  is logged as unanswered. Replies
  are wiped after sending, and `run` becomes the command (`exec`) so no parent
  process holds the secrets. Requests are logged, without values, in the sealed vault.
- **An AI agent can use a secret without reading it.** `scrigno mcp` is a Model Context Protocol server that an agent
  starts on its own standard input and output. It asks through the same socket, so the approvals, scopes and refusals
  above apply, and the agent is the requesting program the prompt names. It has no tool that returns a value:
  `scrigno_run` starts a command (no shell unless the agent asks for one) with the secrets in its environment, and
  sends back its output with every byte that belongs to a secret replaced by `<concealed by Scrigno>` before the agent
  sees it, overlapping secrets and a secret cut off at the end of the output included. The prompt shows which variable
  gets which secret, each word of the command, quoted as a shell would need it, and the directory it runs in; a command too long to show whole is
  refused. Output is capped at 32 KiB per stream, and a secret that starts before the cap is replaced whole. Commands
  have a time limit (60 seconds unless the agent asks for up to 600), at most four calls run at once, and a call the
  agent cancels, or every call when the agent closes its end, is stopped, and one still waiting for the person is
  withdrawn from the window. Stopping kills the command's whole process
  group on Unix and its process tree on Windows (`taskkill /T`). Unlike `run`, which becomes the command,
  `scrigno mcp` holds the secrets in its own memory until the command ends, to conceal them; the process is hardened
  like the app (core dumps, debuggers, and on Windows the access list) and wipes them when done. On Linux the
  command stays open to your other processes while it asks, since that is how the app recognises it, and closes when the
  answer starts to arrive or the request fails. That keeps later programs out, not one that attached a debugger or
  opened its memory before (where the system lets a program debug others of the same user), and a second request of
  `scrigno mcp` opens it again while the first may still hold its secrets.
- **Hostile input is tested.** The parsers that read untrusted text or bytes (CSV, the exports of other
  password managers and KeePass databases, `otpauth://` addresses, pictures of QR codes, pasted keys, `agent.toml`, SSH agent messages,
  damaged vault files) have property tests that run with the normal test
  suite: they must never panic, and what is exported must import back unchanged. On top of that they are fuzzed with
  coverage guidance (libFuzzer, `fuzz/`): one target for each of the vault file's header, SSH agent messages and
  requests, `agent.toml`, pasted private keys, CSV, other managers' exports, KeePass databases and what is inside them, the breach list, command-line references and requests, what an agent sends to `scrigno mcp`,
  `otpauth://` addresses, pictures of QR codes and the squares in them, recovery shares, and what the updater reads (GitHub's release description, the archive, the
  signed checksum list, the release notes). CI runs every target nightly, from the corpus earlier runs grew. A hang or
  an out-of-memory counts as a failure, not only a panic; for instance an encrypted key that asks for more than 256
  rounds of key stretching is refused instead of freezing the window, and a KeePass database whose key would take more than 1 GiB of
  memory, or more than about a minute, is refused before its password is asked.
- **`unsafe` is rationed.** It is denied by default; only the few modules that call the system directly or wipe
  memory allow it ([the list](ARCHITECTURE.md#rules-the-code-relies-on)), and every block carries a `SAFETY` comment (enforced by Clippy).
- **Breach checking stays offline.** The security review can flag passwords found in a leaked-password list, but Scrigno never asks
  a service: you download Have I Been Pwned's "Pwned Passwords" (the SHA-1 list ordered by hash) yourself, and a lookup is a
  binary search over the file, which is never loaded. A password's SHA-1 exists only in memory, is wiped after the lookup, and is
  compared locally; the result names which of your items matched and is forgotten at lock. The list is treated as untrusted
  input: a damaged or foreign file ends the search with an error.
- **No network, except updates you ask for.** No telemetry, no sync, no breach lookups to any service. The only
  connections are the update check in **Settings → General** and, after you choose **Install**, the download: to GitHub,
  over HTTPS, through the system's `curl` (run by absolute path, with no configuration file, HTTPS only on every redirect,
  and a size limit on every answer). Nothing is checked by itself unless you turn on the daily check, which is off by
  default. A request carries the app's version (`Scrigno/<version>`); GitHub also sees your address and when you check.
- **An update is verified before anything changes.** The release job signs `SHA256SUMS` with an Ed25519 minisign key
  whose public half is built into the app (`src/update/verify.rs`) and published as `minisign.pub`. The signed comment
  names the version (`scrigno v<version>`), so a signature cannot be moved to another release, and only a version newer
  than the running one is offered (no downgrades). The archive must have the SHA-256 that list gives it, and only one
  file is taken from it: the regular file `scrigno-v<version>-<target>/scrigno` (`.exe` on Windows), at most 256 MiB.
  It is written beside the running program and renamed over it, so a failure leaves the old program whole; inside
  `Scrigno.app` the bundle's version is updated and the bundle signed again, ad hoc. The vault is not touched. The key
  is a secret of a GitHub environment that only `main` may use, read by a job that builds and runs nothing from the
  repository or its dependencies and checks its own signature against `minisign.pub`
  (`.github/workflows/release.yml`).

- **The browser gets a login only for its own address, and only when asked there.** It is off until switched on in the
  settings (nothing listens before that). The extension can reach a page only after the person presses its button on that
  page; it draws nothing in it, never submits a form, and skips frames, hidden fields and fields for a new password. The
  app compares the origin the browser reports with the addresses saved in the login: same scheme (or `https` where `http`
  was saved), host and port, one leading `www.` aside, so a look-alike or an unsaved subdomain gets nothing. The first
  request of a browser (path and SHA-256) on an address opens a window that names both; the approval ends at lock, and a
  browser that cannot be identified is asked about every time. Only the real `scrigno` program is heard, and refusals,
  timeouts, withdrawn requests and the limit of four work as for the command line. The values go to a script in the page
  that must ask for them with a one-time number, and only if the browser says it runs in the same tab, in the top frame
  and on the approved origin. Requests for a saved login are logged in the sealed vault (refusals nobody was asked about
  at most once every ten seconds for each reason); an address without one is not, so the log is not a list of the sites
  you visit. Leaving the page for another site withdraws its request. Why it is built this way:
  [ADR 0002](adr/0002-browser-fill-on-request.md).
- **A login typed in a page is saved only when asked there, and confirmed each time.** Scrigno never offers it by itself:
  the person presses its button and chooses to save, and only then does the extension read the username and the password from
  the page's top frame. The window shows the address the browser reports, the username and where the login will go: a new
  login of that address alone, or one saved for it, whose old password goes to its history. Nothing is approved in
  advance, and a refusal lasts 30 seconds. The vault is on disk before the browser is told that the login is saved. The
  browser is never told whether the vault had that password already, so nobody can try passwords out this way. A request
  that saves nothing on an address without a login is logged without the address. Why it is built this way:
  [ADR 0004](adr/0004-browser-save-on-request.md).
- **A password made for a page is saved before the page gets it.** The person asks for it with the same button, and it is made and
  shown in Scrigno's window: the page says only how many characters its field takes, and one that takes fewer than 8 gets
  none. The window names the address and the login, every time. The new password, and the one it replaces if the page has an
  empty field for it, reach the page by the same one-time number, tab and origin check as a login. Going to another site
  withdraws the request. Why it is built this way: [ADR 0005](adr/0005-passwords-made-for-a-page.md).
- **A card or an identity is given to a page only when picked for it, every time.** Nothing in the vault says which page may have a
  card, so the window shows the address the browser reports, whether a login is saved for it, and exactly which values the page
  gets. Nothing is approved in advance, and a refusal lasts 30 seconds. The extension says which empty fields the person can see in
  the page's top frame, and learns nothing of the vault before the answer except that it has nothing to offer. A card is not given
  over a connection that is not encrypted, this computer excepted. A card's PIN has no name in the message, so it cannot be asked
  for. The values reach the page by the same one-time number, tab and origin check as a login, only to fields that are still
  empty. What is given is logged in the sealed vault with the address; a refusal is logged without it. Why it is built
  this way: [ADR 0009](adr/0009-cards-and-identities-asked-every-time.md).
- **A passkey answers only its own site, and only with a decision each time.** The extension takes requests only in a tab
  where the person pressed its button, and only from the top frame. The app writes what is signed from the origin the
  browser reports, and refuses a page that names a site other than its own host or a parent domain that is not a public
  suffix; `https` or `localhost` only. The window names the site, the account and the browser, and nothing is approved in
  advance. A signature says that the person was *verified* only when the master password was typed in that window, and
  always says that the passkey is backed up. A new passkey is on disk before the site hears of it. The extension
  passes on one request per tab at a time. A refusal covers what the same page has waiting and makes its passkey requests wait
  30 seconds, and so do five requests taken back within a minute. Private keys are never shown
  and never reach the command line or an AI agent. Why it is built this way:
  [ADR 0003](adr/0003-passkeys-on-request.md).

## Adversaries

| # | Adversary | Capability | Outcome |
| --- | --- | --- | --- |
| 1 | Obtains `vault.scrigno` (stolen laptop disk, cloud backup, shared folder) | Offline guessing | Needs the Secret Key too (check for legacy plaintext caches). Without it, guessing is infeasible. |
| 2 | Obtains the vault **and** the Secret Key (leaked Emergency Kit, full-disk image including the keystore) | Offline guessing of the master password | Resistance is the master password's strength under Argon2id. Weak password: lost. |
| 3 | Physical access to a locked or sleeping machine | Opens the lid, reads memory later | Locked on wake, with the screen and on idle. Memory is wiped on lock, but not locked against swap (see gaps). |
| 4 | Malware as the same user, vault **locked** | Reads the data directory, queries the keystore | Sees nothing in the vault. But it can usually read the Secret Key: the macOS Keychain may prompt, while on Linux (Secret Service) and Windows (Credential Manager) any process of the user can read it without a prompt. Then this is adversary 2: the master password is all that stands in the way. |
| 5 | Malware as the same user, vault **unlocked** | Watches the clipboard, talks to the agent socket, screen-scrapes, logs keys | **Largely out of scope.** Core dumps are blocked on Linux and macOS, debugger attach on Linux and macOS release builds, and opening the process to read its memory on Windows; the agent asks the person before each new application or terminal session signs (and says what it is signing). A keylogger or screen reader defeats the whole design. |
| 6 | Replaces or rewrites the vault file | Swaps in an older copy, edits bytes, truncates | Edits and truncation fail authentication. An older copy is flagged as a rollback (with a keystore; without one the counter sits beside the file and only catches accidents). |
| 7 | Hostile input | A crafted CSV, export of another manager or KeePass database, `otpauth://` address, picture of a QR code, pasted key or `agent.toml`; arbitrary bytes on the agent socket; a damaged vault file | Refused or handled without a crash: see "Hostile input is tested". The agent socket is `0600` (on Windows its pipe lets in your account alone). Property tests and nightly fuzzing cover the parsers (see "Hostile input is tested"), not the behaviour built on them. |
| 8 | Supply chain | A malicious dependency or CI change, a tampered release | `cargo deny` (advisories, licenses, sources), actions pinned by commit SHA, `--locked` builds, checksums on releases signed with the release key (what the in-app updater checks), a CycloneDX SBOM per release target. Linux and Windows builds are reproducible from any directory, with the same linker, and CI checks it; macOS builds only from the same checkout path on an Intel Mac (the release builds both Mac targets there). Releases are **not yet code-signed**. |
| 13 | Gets the backup folder (cloud account, shared disk, stolen drive) | Reads every backup, offline guessing | The same as adversary 1: backups are copies of the sealed file. The names and sizes show when you worked and how often. Deleting backups is within reach of whoever can write the folder. |
| 12 | Holds some recovery shares, or all of them | Combines them | Fewer than the threshold: nothing. Threshold or more: the Secret Key, which is what a leaked Emergency Kit gives, and still not the vault: the master password is needed. Rotating the Secret Key retires the shares. |
| 11 | A script or AI agent running as you, asking for secrets | Connects to the command-line socket, runs `scrigno read` / `run` / `mcp`, spawns helpers, floods prompts | Sees nothing the person did not switch on, and gets nothing without a click. The prompt names who asks. See the command-line gaps below for what an approved request can still do. |
| 14 | A hostile web page | Imitates a site, moves to another address while you decide, embeds or is embedded by another page, calls the extension | Gets nothing: it cannot start a fill, its address matches no login, and the values are delivered only to the approved origin. A page of the **right** site that was broken into gets what you fill in it. |
| 9 | Network attacker | Anything on the wire | Nothing to attack until you check for updates. Then it can block the check or the download (you see an error), and one that can forge HTTPS can hide a newer release. It cannot make the app install anything the release key did not sign, or an older release. |
| 10 | Root, kernel, or a malicious OS | Reads all memory | **Out of scope.** |

## Known gaps

Stated plainly, so you can weigh them:

- **Updates trust one key, and whoever can make the release job use it.** Someone who steals the release signing key,
  or who can push to `main` (every push there runs the release), can ship an update the app installs. There is no
  second signature, no transparency log, and the app does not check build attestations. Retiring a stolen key needs a
  release that drops it from `TRUSTED_KEYS`, which a stolen key can also sign. The updater replaces the program it runs
  from and stops, changing nothing, when it cannot write there (a read-only `/Applications`, a package manager's
  directory). On macOS the new bundle's ad hoc signature differs, so the Keychain may ask again for the Secret Key.
- **Fuzzing covers parsers, not behaviour.** The targets feed bytes to the code that reads them. They do not drive the
  stateful parts (the agent's approval logic, the command-line broker, unlock and save), the cryptographic libraries,
  the interface, or the Windows-only paths: CI fuzzes on Linux. A clean run shows no crash within the time given, not
  that none exists.
- **Releases are not code-signed or notarized.** SmartScreen and Gatekeeper warn, and macOS may ask again for
  keychain access after an update. Biometric unlock (Touch ID, Windows Hello) needs a signed app and is not built.
- **Secrets can reach swap and hibernation files.** Memory is wiped on drop, not pinned. Pinning would not help much:
  the unlocked vault is megabytes of ordinary heap (items, text the interface keeps for drawing), the limit on locked
  memory is small (8 MiB by default on Linux, a working-set quota on Windows), and locking only the keys would leave
  every item readable in a swapped page. What protects you is the machine: full-disk encryption and an encrypted swap
  (macOS reports it: `sysctl vm.swapusage` ends in `(encrypted)`; Linux: encrypt the swap partition or file, or have
  none; Windows: `fsutil behavior query EncryptPagingFile`), and no unencrypted hibernation image. Copies made by the
  windowing system, the clipboard daemon and the IME are outside our reach.
- **The lock with the screen depends on what the system says.** On macOS it reads a key that Apple does not document: if a
  release drops it, the screen lock goes unnoticed. On Linux it needs `systemd-logind` and a desktop that tells it (GNOME
  and KDE do; a window manager with a locker of its own may not). Where the system cannot say, only the idle timer and the
  lock on wake are left, and the app does not warn about it.
- **Process hardening has limits.** On Windows the access list does not stop an administrator or the system, nor the
  program that started Scrigno (it was handed full access at that moment) or one that opened the process before the list was
  set; it covers the process, not its threads, which have lists of their own; and full crash dumps that an administrator turned on
  for the machine still hold the memory. On macOS, debug builds still let a debugger attach.
- **No capture protection on macOS and Linux** (screen recording, screenshots by other apps). Linux has no such request, and on
  macOS we could not show that it holds, so the app does not offer it.
- **The SSH agent identifies callers by the contents of their program file and their terminal session, not by a
  code signature.** Replacing the program at an approved path voids the approval, but a process that is the
  approved program, or a script run by an approved interpreter, inherits it. The hash is of the file on disk, read
  when the first signing request arrives. On macOS the system is then asked whether the process still runs what is in that
  file, by comparing code signatures: a program replaced after it started, or altered in memory, is not identified and is
  asked about every time. An Intel Mac also runs programs without any signature (the release for it is one): there the file must not have
  changed since the program started, and an alteration in memory goes unnoticed. A program of yours that swaps files or folders at the very
  moment of the check can still pass for the approved one, as it could by starting that one. The system names the process that opened the connection: one that hands its connection to another and then becomes an approved
  program is taken for that program.
- **What the prompt shows about the server is only as good as the client.** The fingerprint is verified (the server's key
  signed the session); the *name* is only what `known_hosts` says about that key, and any program of the user can add a
  line to that file, so the name is a hint and is labelled as one. Hashed entries show the fingerprint only. Clients that send
  neither a session binding nor a host-bound login are shown as "server not identified" and are asked every time. Whether a
  connection is forwarded is known only if the client sends a session binding: one that sends none (OpenSSH before 8.9)
  looks local. On a forwarded connection a login that does not name the server (one older than OpenSSH 8.9 is not named) is shown
  as for an unidentified server. A server with another kind of host key (such as `ssh-mldsa87-p384`) cannot be verified and is asked about every
  time. The authority behind a host certificate is not checked, only the key inside it. A key limited to
  some servers is limited at the last step only: the servers a forwarded connection passes through on the way (`ssh-add -h`
  can name those) are not looked at, but each such login is asked about.
- **The agent does not serve FIDO security keys**: their secret is inside the device, which Scrigno does not talk to.
- **Post-quantum SSH keys rest on young code.** A `ssh-mldsa44-ed25519` signature is made of an ML-DSA-44 and an Ed25519
  one, and a server must accept both, so a flaw in the first still leaves the strength of the second. The `ml-dsa` crate has not been independently
  audited. Such a key protects the login, not the vault or the connection.
- **The SSH activity log is sealed in the vault**, but whoever holds the master password and Secret Key can rewrite it.
- **A secret handed to a script or an AI agent is out of Scrigno's hands.** The command it feeds can print it, store
  it, send it to a model provider or put it in a log; the environment of a process started by `run` is readable by
  the same user (`ps eww`, `/proc/<pid>/environ`) and inherited by its children. Scrigno shows who asked, not what
  they will do with the answer.
- **`scrigno mcp` hides a secret's exact bytes, not the secret.** A command that prints it transformed (encoded,
  hashed, reversed, split across lines, re-encoded in a console code page other than UTF-8) or that sends it somewhere
  gets it past the concealment, and a very short secret (a PIN) also conceals every unrelated match in the output. The
  guard is that the person sees the command before approving it; a standing approval covers the same command line
  again without asking, even if a script or file it uses has changed since (an agent can rewrite one), and the window
  says so when a duration is picked. An agent can still use `scrigno read`, which prints
  the value, if it is allowed to run shell commands: the MCP server keeps an honest agent from seeing secrets, it does
  not contain a hostile one. A process that leaves the command's group or tree on purpose (`setsid`, a detached
  process), or that the command leaves running when it ends by itself, is not stopped.
- **"Who asked" is the program that started `scrigno`, not the tool inside it.** An approval for five minutes covers
  the same claimed command line from that program in the same terminal session for that time, and an AI agent's
  harness is one program.
  "Just this once" is the default. A `scrigno` that was orphaned (its parent exited) has no requester that can be named, so
  nothing is remembered for it. Process ids can in theory be reused between the kernel's answer and the click. That the
  peer is the genuine `scrigno` command is a hint that only withholds long grants from other programs, not a boundary: on
  Linux the kernel reports the process that connected, which can hand the connection to another.
- **Once filled in, a password belongs to the page.** The site's own scripts, and other extensions that can read the page,
  can read it, and the values pass through the memory of the browser, which Scrigno cannot wipe. Over `http` anyone on the network
  can change the page: a login saved with an `http` address is filled there.
- **A false shop gets what you confirm for it.** Scrigno shows the address and cannot judge it. Once written, a card and an address
  belong to the page as a password does. A field covered by something else, or in the colour of the page, counts as one
  you can see: the line **Fills in** of the window is what gives it away.
- **A login is saved as the page has it.** The password was typed in the browser, whose memory Scrigno cannot wipe, and a
  page may show one text and hold another: the window shows the username, and the password when asked. Scrigno cannot know
  whether the site accepted it, one that it made included: the old one stays in the history.
- **Another program of yours can use the browser too.** With the vault unlocked, it can alter the extension's folder (the
  browser does not check it), or drive a browser you already approved, and receive what gets filled in. It can also start the
  local program itself: the window then names that program. A request for an address with no login fails without a window, so
  such a program can learn which addresses have one. It can also ask to save a login, or a new password for one: the window
  names the program, and the password it replaces stays in the history. It can open the window for a card or an identity in the
  name of any address, and gets one only if you confirm.
- **A passkey in a vault can be copied by whoever can open the vault.** A hardware security key cannot: for the accounts
  that matter most it stays the better choice.
- **A program running as you can ask for a passkey in the name of any site**, by altering the extension or starting the local
  program itself. The window names the program and the site, and each use needs your decision. A script injected in a site
  can ask for a sign-in to that site, as it can with the browser's own passkeys.
- **A site can tell that Scrigno is there** after you press the button on it. From whether a request goes straight to the
  browser, it can also tell whether Scrigno is unlocked and holds a passkey of that site. It learns nothing about others.
- **The breach list is a snapshot you must fetch and refresh yourself,** from a source you trust: a tampered list could hide a
  leak (it cannot reveal a secret). Not being in the list does not make a password safe. The path to the file is kept in the
  vault settings, and a file on a network drive is read by the operating system over the network, not by Scrigno.
- **On Windows the agent and the command line run over named pipes, which differ from Unix sockets in four ways.** The pipe is
  created with an access list that lets in your account and no one else (administrators included), refuses connections from
  other machines, and each caller's account is checked again against the process behind the pipe. A pipe name is shared by
  everyone on the machine, so Scrigno refuses to listen when another program took the name first, and the command refuses
  to talk to a pipe served by another account. But: (1) there is no terminal session to tell one command prompt's programs
  from another's, so a standing approval covers that program anywhere in your Windows session (the setting says "Windows
  session" there instead of "terminal session"); (2) `scrigno run` has no
  `exec`: it starts the command, wipes its own copy of the secrets and waits, so a `scrigno` process stays beside its
  command; (3) a program is hashed from its file on disk, because the running image cannot be opened any other way. A file that
  changed after its process started (a running program can be renamed away and another put at its path) is not
  identified, so nothing is remembered for it; a replacement made before the process started is what runs; (4) the parent of a process is what
  Windows records, checked to be older than its child and still running, and a parent that cannot be inspected is
  not named.
- **Backups made before a password change or a Secret Key rotation still open with the old password and key,** and
  nothing here can reach them (they keep the contents they had; the vault key changes with the password, so they cannot open
  anything saved later): delete them (the settings page has the button). A backup folder on the same disk as the
  vault protects against a damaged file, not a lost disk. Nothing stops someone who can write the folder from deleting
  the backups, or from filling it; the app only keeps the newest few. Restoring checks that the previewed file has not changed. Its header and content remain
  untrusted until unlock. A lower revision triggers the rollback warning if the newer counter is still available.
- **A merge goes by the clocks of the two computers.** One whose clock is ahead wins with an older version. An item is taken
  whole: what the other version had in other fields, or a restriction set only there (confirm each use, the servers of a
  key, command-line access switched off), is not carried over. The window names every item that differs. Something deleted before both
  copies were saved by a version of Scrigno that records deletions can come back. The `before-merge` files open with
  the same password and key as the vault, and stay until you delete them.
- **Shares are as safe as the people and places that hold them.** Whoever gathers the threshold number recovers the
  Secret Key, so choose a threshold people could not reach by colluding. "Save each share to a file in Downloads" writes plain text files
  (`0600`) into the Downloads folder: move them out at once. Making new shares does not cancel old ones; rotate the
  Secret Key to do that, which cannot reach copies of the vault file or Emergency Kit made before the rotation.
  Shares recover the Secret Key only: a forgotten master password remains unrecoverable by design.
- **Files are owner-only on Unix, not on Windows.** `0600` is a Unix mode; on Windows the files (vault, backups, exports,
  shares, Emergency Kit) get the permissions of the folder they are in, normally your profile. The Emergency Kit is saved
  in plain text into Downloads when you ask, like the shares: move it somewhere safe and delete it there.
- **Attaching a file does not protect the original.** It stays where it was, not encrypted, and "Save a copy in Downloads" makes
  another one (`0600`). Delete both when you no longer need them, with the limits below for what a disk keeps. While the vault is
  unlocked, every attached file is in memory. The size of the vault file tells roughly how much is attached. Scrigno does not check
  a file for malware: one you imported or were given is as dangerous when you open it as it was before.
- **A file exported by another password manager is plain text,** and it was on the disk before Scrigno saw it. Scrigno offers to
  delete it after the import, which removes the file but cannot wipe what an SSD, a backup or a synced folder kept of it.
  From Bitwarden that includes the private keys of passkeys. A site cannot tell an imported passkey from a copy of it: if
  the file may have been read by others, delete the passkey on its site and make a new one.
- **A KeePass database stays where it was after an import,** and Scrigno does not offer to delete it: it is encrypted, with the strength of
  its own password. Nothing of it is written in plain text. What is in it is in memory until you add it or press Cancel, lock the vault or read
  another file. The passwords and the passkeys work from both places: if you leave the other program, delete its file and its copies.
- **The picture of a QR code is a copy of the secret.** A picture file you drop on a login stays where it is, and a clipboard history
  may have kept a copied one before Scrigno read it: the program that copied it decides that. Delete both.
- **An export is plain text by design**, written with `0600` permissions after the master password is typed again. The JSON file, or the
  archive with the attached files, holds everything, with the private keys of SSH keys and passkeys: whoever reads it can sign in as you, and a site cannot tell the copy. Scrigno
  offers to delete it, with the same limits as above. Delete it after use. Opening a CSV file in a spreadsheet can
  evaluate cells that start with `=`, `+`, `-` or `@`.
- **`vault.scrigno.v1.bak`**, kept after upgrading from the old format, is protected by the old, weaker
  derivation. Delete it once you have checked the upgrade.
- **The local rollback counter** can be reset with the vault if the keystore is unavailable or compromised.
  The counter cannot detect two different snapshots at the same revision across a restart.
- **No independent audit, no bug bounty.**

## Out of scope

Defending against a compromised operating system, hardware attacks (cold boot, bus sniffing), coercion, and a
master password or Emergency Kit that you disclose.

## Reporting a problem

See [SECURITY.md](../SECURITY.md).
