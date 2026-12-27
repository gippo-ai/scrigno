# Passkeys in the browser, on request

Status: approved on 2026-12-27 (approach 1, on request).

## Intent

More and more sites replace the password with a passkey. Today Scrigno cannot hold one, so a person who uses it must
keep part of their accounts in the browser or in the system's keychain. This change lets Scrigno create passkeys, keep
them in the vault and sign in with them, through the extension that already fills logins.

## Goals

- Create a passkey on a site and sign in with it later, from Google Chrome, Chromium, Arc and Dia, on the systems where
  the extension works today.
- A passkey never answers a site other than its own, and the private key never leaves the app: the browser gets a
  signature.
- Every creation and every sign-in is approved in Scrigno's window.
- The extension's permissions do not change, and it still sees a page only after the person calls it there.
- A passkey is never lost in silence, not even when an older Scrigno opens the vault.

## Non-goals (this version)

- Being the system's passkey provider (Safari, other apps). On macOS that needs a signed app with an entitlement.
- Answering on every site without the button. See approach 2.
- Importing passkeys (a Bitwarden export has them) and exporting them. Import is the natural next step.
- Requests from frames of another site, passkeys shared between different domains (related origins: the check needs
  the network), the `prf` and `largeBlob` extensions, algorithms other than ES256.
- Passkeys for SSH, and unlocking Scrigno itself with one.

## Anti-goals

It has failed if a site can use a passkey without a decision in Scrigno, if Scrigno claims a check on the person that it
did not make, or if using Scrigno stops the browser's own passkeys and security keys from working.

## What was tried

A throwaway extension with `activeTab` and `scripting` only, in a headless Chrome 159 on macOS with a temporary profile:

- Before the button is pressed the extension cannot run anything in the page. After it, a script in the page's own world
  can stand in for `navigator.credentials.create` and `get`, and the page accepts the objects it returns as real ones.
- The worker sees the true origin of whoever asks. The page cannot choose it.
- The stand-in can hand a request on to the browser's own function, which then works as usual.
- Access lasts on other pages of the same site and after a reload, so the script can be put back without a new press.
  On another site the browser refuses.
- After such a navigation the page's first scripts run before ours. A site that keeps the original function at that
  moment, or asks at once, is not caught.

Not tried: a real site, Arc, Dia, and whether the access outlives the worker, which the browser stops when idle.

## Approaches

1. **On request (proposed).** The person presses Scrigno's button, then the site's own passkey button. No new
   permission and no change to the rule in the decision record on browser logins. It costs one press per site and
   tab. Sites that offer passkeys only inside the username field, with no button, are often missed.
2. **On request, plus sites the person chooses.** After a passkey is created, the extension offers to stay ready on that
   site, and the browser itself asks to confirm the access. It removes the extra press and covers the sites missed above.
   It needs optional access to sites in the manifest. It can be added on top of 1 with nothing thrown away.
3. **Always ready on every site.** The handiest, but the extension could then read every page at any time. That is what
   the browser logins were designed to avoid. Rejected.
4. **Chrome's `webAuthenticationProxy`.** Made for remote desktops: while attached, it suspends the browser's own handling,
   its documentation shows no way to hand a request back, and its events do not name the origin or the tab. Rejected.
5. **The system's provider.** The right answer for Safari and other apps, once releases are signed. Later.

## How it works

```text
page  <-->  stand-in (page's world)  <-->  bridge (extension's world)  <-->  worker  <-->  scrigno  <-->  app
```

1. The person presses the button. As today, a login is filled if the page has fields for it. In every case the worker
   also puts the stand-in and the bridge in the page's top frame. If there was nothing to fill, the small window says
   that Scrigno is ready for passkeys on this page, and to press the site's own button.
2. The site calls `create` or `get`. The stand-in passes on what the answer depends on: kind, challenge, RP ID and
   name, user handle and names, accepted algorithms, credentials to exclude or allow, the kind of authenticator wanted,
   and whether user verification is required. It also answers "yes" to the usual question whether this device can hold
   passkeys, since many sites hide their button otherwise.
3. The worker adds the origin as the browser reports it. A message counts only from this extension's own script, in the
   top frame.
4. The app checks the request, shows the approval window, and does all the cryptography. It writes `clientDataJSON`
   itself, from that origin.
5. The stand-in builds the object that the site expects.

The page's scripts can see, change or call the stand-in. They cannot get a signature with it: the origin is not theirs to
set and each use needs a decision. Nothing secret passes through the page. What they can learn is listed under "What it
does not protect against".

### When the browser answers instead

The stand-in calls the browser's own function, unchanged, when: Scrigno is locked, closed, disabled or not connected;
no saved passkey fits; the site does not accept ES256; a new passkey is asked for with `prf` or `largeBlob`, or on a
separate security key (`cross-platform`); the request is a background one (`mediation: "conditional"`), which must not
open a window; or the person picks **Use the browser** in the window. Signing in with a passkey saved here ignores
extensions Scrigno does not know, as WebAuthn allows: the browser does not have that passkey.

**Deny** ends the request with `NotAllowedError`, as a refusal in the browser does, and passkey requests from that
site then wait 30 seconds, as for logins. The two pauses are separate, so a page cannot block the person's own fills.
A request the site cancels leaves the screen and is **not** a refusal, because sites often cancel one request to start
another. A site that opens and cancels again and again is paused too.

### Which site a passkey belongs to

The app decides. The RP ID must equal the origin's host, or be a parent domain of it that is not a public suffix, as
WebAuthn requires. The origin must be `https`, or `localhost`. An IP address is refused.

This rule needs the public suffix list, which the browser logins did without. The `psl` crate has it compiled in, with
no network and no C code. An outdated list matters little here: the window shows the site, the site checks the origin,
and a passkey only exists where one was created. Logins keep their stricter rule.

### Approval

- Creating: the window shows the site, the account name the site gave, the browser, and where to save: a login already
  saved for that address, or a new one. A site that lists a passkey Scrigno already has gets `InvalidStateError`, only
  after a decision.
- A second passkey for the same site and user handle takes the place of the first, as WebAuthn says. The first is kept,
  marked as replaced, and offered after the new one: if the site failed to record the new one, the person is not locked
  out. Deleting the new one makes the first the account's again.
- Signing in: the site, the account to pick when there are several, and the browser.
- There is **no standing approval**. A login fill may be remembered until lock because it follows a press; a passkey
  request comes from the page, and approving is what the "user present" flag states.
- Requests share the limits, the queue and the log of the browser logins. A site with no passkey here is not logged.

### Saying truthfully that the person was verified

WebAuthn separates "someone was there" from "it was the right person", and names a password as a way to verify it.
Scrigno sets the second flag only when the master password is typed in this very window. If the site **requires** it, the
window asks for the password, every time. If the site only prefers it, the password
is optional there, and the flag is left off without it: many sites say "preferred" and then refuse a passkey without the
flag.
Having unlocked the vault a few minutes earlier does not count: it says nothing about who is there now. Touch ID can
take the password's place once releases are signed.

The other flags say that the passkey can be backed up and is, because it lives in a vault that can be copied. The
counter is always 0, attestation is `none`, and the model identifier is all zeros, so a site is not told which product
is in use.

### In the vault

- A login gets a list of passkeys: credential identifier (random, 32 bytes), RP ID, user handle, user names, private key,
  and creation date. The key is wiped like every other secret, never shown, and not available to the command line or the
  AI tools.
- The login's page shows each passkey's site, account and date, and can delete it, after a warning that the site
  still has to be told. A login in the trash or the archive does not answer. Moving a login with passkeys to the trash
  gives the same warning, and says that it is erased after 30 days. Duplicating a login does not copy its passkeys.
- A new passkey is **saved before the site is answered**. If the save fails, the passkey is taken back and the site gets
  an error, so it never holds the public half of a key that is lost. Saving a login open for editing keeps the passkeys
  that were added to it, or deleted from it, in the meantime.
- CSV has no place for passkeys: the export says how many were left out.
- **Older versions.** Scrigno 0.14 would open such a vault, not know the new list, and drop it at the next save. So a
  vault that holds a passkey is written as **format 3**, which older versions refuse to open, saying so. A vault without
  passkeys stays in format 2 and nothing changes for it.
- 0.14 explains this badly: its lock screen seems to have forgotten the Secret Key, and names the format only after the
  Secret Key and the password are typed. So a small release comes first, which says at once that the vault was written
  by a newer Scrigno. The window for the first passkey also says that every computer sharing the vault must be updated.
- Format 3 has the same layout. Its number is bound to the sealed contents. The wrapped vault key stays bound to the
  format 2 header, because wrapping it again would need the master password. Changing the number by hand still makes the
  contents fail to open. Backups and the check on them accept both formats.

### Where the code goes

- `src/passkey/`: `rp` (site rule), `authenticator` (client data, authenticator data, CBOR for the few fixed shapes
  needed, signature). Pure code, with no dependency on `vault` or `ui`.
- `src/browser/`: a second kind of request in `protocol` and `broker`. The local program passes it on as it does now.
- `src/ui/windows/passkey_approval.rs`, and a section in the login's page.
- `extension/`: the stand-in and the bridge in files of their own.
- Signatures use `p256`, already in the program for SSH keys. The only new crate is `psl`.

## What it does not protect against

These go into the threat model with the change:

- A passkey in a vault can be copied by whoever can open the vault. A hardware security key cannot. For the accounts
  that matter most, a hardware key stays the better choice.
- A program running as the same user, with the vault unlocked, can alter the extension or start the local program and
  name any site. The window still names the program and the site, and each use needs a decision.
- A script injected in a site can ask for a sign-in to that site, as it can with the browser's own passkeys.
- After the button is pressed, a site can tell that Scrigno is there, and, from whether a request goes straight to the
  browser, whether Scrigno is unlocked and holds one of that site's own passkeys. It learns nothing about other sites.
  Asking the person before each hand-over would hide this, at the price of a window for every passkey kept elsewhere.

## Checks

- Unit tests for the site rule (equal, parent, public suffix, look-alike, IP address, `localhost`, `http`).
- Signatures and attestations checked by code that is not ours: fixed vectors in the normal suite, accepted by an
  independent WebAuthn server library when they were made, and a public test site tried by hand with a script.
- Property tests and a fuzz target with seeds for the new message.
- Broker: no use without a decision, no standing approval, the flags for each case, locked, refused, cancelled and asked
  again, a save that fails, a login being edited.
- Vault: format 2 untouched without passkeys, format 3 with one, a format 2 reader refuses it, a changed number does not
  open, and backup, restore, master password change and Secret Key change work in both.
- In a real Chrome: create, sign in, hand over to the browser (with Chrome's virtual authenticator), another page of the
  site, another site, a frame, a cancelled request.
- By hand, before release, with a throwaway vault: a public WebAuthn test site and one real site, in Chrome and Dia.

## Order of work

1. By hand in Dia, the throwaway extension on a public test site. If real sites do not accept the stand-in, stop here.
2. The small release that recognises a vault from a newer version.
3. Site rule and authenticator, with vectors and the independent check.
4. Vault: the list, format 3, the login's page.
5. Messages, broker and approval window.
6. Extension and its tests.
7. In the same change: README, threat model, architecture, a decision record, `CLAUDE.md`.

Passkeys ship as one `feat` release. Every push waits for approval.

## Left to the builder

Message fields, texts, window layout, the size limits of what a site may send, how the bridge and the stand-in find each
other, and how the script is put back after a navigation.
