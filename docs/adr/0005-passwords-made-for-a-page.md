# 0005. A password made for a page: in Scrigno's window, saved before it is given

## Status

Accepted.

## Context

[ADR 0004](0004-browser-save-on-request.md) lets a person save what they typed in a page. For a new account the better password is
one nobody typed, but making it meant opening Scrigno, copying it, pasting it twice and then saving the login. The
gap invites a weak password, or a strong one that is on the site and not in the vault.

## Decision

- **The app makes the password, in the window that asks for the decision.** The generator, its settings and the random source
  stay in one place, and the person sees the password, the address and the login before anything happens.
- **It is on disk before the page gets it.** If the save fails, the page gets nothing.
- **The page says only how long the password may be.** Its other rules are the person's to meet, with the length and the
  symbols in the window: a page must not be able to talk the generator into something weak. A field that takes fewer than 8
  characters gets none.
- **On a page to change a password the old one is filled in with the new one**, if there is an empty field for it, because after the save
  Scrigno would fill in the new one there. The window says so.
- **Such a page never gets a new login proposed when the address has some**, whether the password is made or typed: with several and no
  username on the page the person has to say which. This narrows what ADR 0004 says of the login proposed.
- **The extension offers it where a page has fields for a new password**, or a single password field on an address with no
  login. If something is typed there already, it is offered beside saving that, and writes over it. A current password that is
  typed already is left as it is, and the window says so; one that Scrigno wrote there is not, since the site may have another by now. Nothing is asked of Scrigno before the person chooses.

## Consequences

- A login is saved even if the person then leaves without sending the form, or the site refuses the password. For a change, the
  old password is in the login's history.
- A change that the site did not take leaves the login ahead of the site. At the next try the window offers the passwords the login had
  before. If one was replaced in the last 15 minutes it proposes none: only the person knows whether the site took that change.
- If the page changes before the password can be written, it is in the vault and the extension says so.
- On a page with fields for a new password, filling in the current one takes one more click.

## Alternatives considered

- **Making it in the extension.** Quicker, but it needs a second generator, and a password that exists only in the browser until
  it is saved.
- **Saving after the site accepted it.** The vault would hold only passwords that work, but the extension cannot tell when that
  is, and a crash in between loses the password.
- **Reading the site's rules** (`passwordrules`, `pattern`). Few sites have them, and they are the page's word.
