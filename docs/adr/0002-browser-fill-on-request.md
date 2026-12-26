# 0002. Browser logins: filled on request, by an extension that decides nothing

## Status

Accepted.

## Context

Without a browser extension a person copies the username, the password and the one-time code by hand, through the
clipboard, and nothing checks that the page they paste into is the right one. That is the largest gap in daily use and an
opening for phishing. An extension closes both, but it is also a new way in: it runs beside hostile pages, and whatever
it can read a page may try to trick out of it.

## Decision

- **Fill on request.** The person presses the extension's button (or its shortcut) on the page. The extension asks for
  `activeTab`, `scripting` and `nativeMessaging` only, so before that gesture it can see no page at all, and it draws
  nothing inside a page. It never submits a form.
- **The app decides which address may have which login.** The extension sends the page's origin as the browser reports it.
  Scheme, host and port must be those saved in the login (`src/browser/address.rs`); a subdomain must be saved to count.
- **The first fill of a browser on an address is approved in Scrigno's window**, and the approval lasts until it locks.
- **Values are fetched, not pushed.** The worker starts a script in the page with a one-time number; the script asks for
  the values, and the worker answers only if the browser says that the request comes from the same tab, its top frame and
  the approved origin.
- **The local program is `scrigno` itself**, started by the browser through native messaging. It passes one message to
  the running app over the same owner-only transport as the command line, and keeps no state. There is no local web server.
- **The extension is compiled into the program** and written to the data directory, so it has the release's signature and
  version. Its identifier is fixed by a public key in its manifest, whose private half was destroyed.

## Consequences

- Filling takes one gesture more than an icon inside the fields would.
- Until the extension is on a web store, the person loads it by hand once per browser, in developer mode. The browser
  does not check that folder, so a program of the same user can alter it: the threat model lists this.
- A login saved for `example.com` does not fill `accounts.example.com` until that address is added to it.
- Browsers confined by Snap or Flatpak cannot start the local program and are not supported.
- A web store would give the extension another identifier, to be added to `EXTENSIONS` in `src/browser/mod.rs`.

## Alternatives considered

- **An icon or a menu inside the fields.** Handier, but it needs access to every site at all times, and a page can hide
  the injected element under something else and steal the click.
- **Typing into the front window without an extension.** It works in every program, but Scrigno could not reliably tell
  which site is there, so it would do nothing against phishing.
- **Matching the whole registrable domain.** Fewer misses, but it needs the public suffix list kept current, and it hands a
  company's password to any of its subdomains, including those that host other people's pages.
- **A local web server or WebSocket.** Every page and every local program could knock on it; native messaging names the one
  extension that may start the program.
- **Pinning the script to the document that was looked at.** Tried: a script aimed at a document still ran in the next one
  of the same site. The origin check at delivery is what protects the values.
