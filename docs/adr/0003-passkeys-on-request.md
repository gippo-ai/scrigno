# 0003. Passkeys: made and used on request, in the page

## Status

Accepted.

## Context

More and more sites replace the password with a passkey, and a password manager that cannot hold one loses those
accounts. A site asks for a passkey by calling `navigator.credentials` in its own page. Something has to answer there in
the browser's place, and [ADR 0002](0002-browser-fill-on-request.md) decided that the extension may see a page only after
the person calls it on that page.

## Decision

- **The extension stands in for the browser's functions only where the person called it.** Pressing Scrigno's button puts
  a script among the page's own (`extension/passkeys.js`), and the browser lets it stay while the tab is on that site. The
  extension's permissions do not change.
- **The app does everything that matters.** The extension passes the request on, and the worker adds the origin the browser
  reports. The app checks that this origin may name the site, writes the client data itself, asks the person, and signs.
  The private key never leaves it.
- **Every use is approved in Scrigno's window.** Nothing is remembered, unlike a login: the request comes from the page and
  not from a press, and the signature states that a person was there.
- **"User verified" is stated only when the master password is typed in that very window**, which is asked when the site
  requires it, and offered as optional when the site only prefers it: many sites say that and then refuse a passkey
  without it. Having unlocked the vault earlier says nothing about who is there now.
- **What Scrigno cannot do is left to the browser**, which then answers as if Scrigno were not there: no passkey here,
  Scrigno locked or closed, a security key wanted, a background request, or the person's own choice in the window.
- **A vault with a passkey is written as format 3**, and one without stays in format 2. A version that does not know
  passkeys would drop them at its next save, so it must not open such a vault.

## Consequences

- A newer passkey for the same account does not erase the older one, which is offered after it: if the site failed to record
  the newer, the older is the only one that works.
- One press per site and tab comes before the site's own passkey button. A site that asks as soon as its page opens, or that
  offers passkeys only inside the username field, is often missed.
- Another extension that handles passkeys can hold the browser's functions so that nobody else replaces them. Scrigno does
  not force its way in: two programs that keep taking the place from each other would leave the person not knowing who
  answers. It says so, and takes the place once the other lets go.
- Every computer that opens a vault with a passkey needs a Scrigno that knows format 3.
- A parent domain is accepted when it is not a public suffix, as WebAuthn requires, so the program carries a copy of the
  public suffix list (the `psl` crate). An old copy matters little: the window names the site and the site checks the origin.
- A passkey in a vault can be copied with it, and the authenticator data says so. A hardware key cannot.
- The site learns that Scrigno is there once the person calls it. The threat model says what else it can tell.

## Alternatives considered

- **Always ready on every site.** No extra press, but the extension could read every page at all times.
- **Ready on the sites the person chooses**, with an access the browser asks to confirm. It can be added to this one later.
- **Chrome's `webAuthenticationProxy`.** While attached it takes over every request of the browser, with no documented way
  to hand one back, and its events name neither the origin nor the tab.
- **The system's passkey provider.** It would cover Safari and other programs, but on macOS it needs a signed program with an
  entitlement.
