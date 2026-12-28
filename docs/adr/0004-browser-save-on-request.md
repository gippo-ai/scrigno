# 0004. Saving a login from the browser: on request, before the form is sent

## Status

Accepted.

## Context

The extension fills in the logins that are in the vault, but a login made on a site had to be typed a second time in
Scrigno. People then skip it, or choose a password they can type twice. Password managers usually watch every form
and offer to save after it is sent. [ADR 0002](0002-browser-fill-on-request.md) decided that the extension sees a page only
after the person calls it there, draws nothing in it, and decides nothing.

## Decision

- **Save on request, with the button that is there already.** When a password is typed in the page, Scrigno's button asks
  what to do: save it, or fill in from Scrigno. The extension's permissions do not change.
- **The page is read only after the person chose to save.** Before that the extension's script says only that a password is
  typed. The values go from that script to the worker that started it, and to the app.
- **The app asks every time**, in its own window, with the address, the username and where the login will go. An approval to
  fill in says nothing about saving: this writes to the vault, and may replace a password that works.
- **The logins that can be updated are those of the page's address**, by the same rule that fills them in. The one with the
  username typed is proposed, else a new login. The old password goes to the login's history.
- **The browser learns only whether it was saved**, not whether the password was known already.

## Consequences

- A login has to be saved before its form is sent. Afterwards the page is gone, and the password with it.
- Nothing reminds the person to save a new login.
- On a page that asks for the username and the password one after the other, the username may be missing: the person types it in
  Scrigno's window.
- Pressing the button where a password is already typed takes one more click to fill in.
- Scrigno cannot tell whether the site accepted the password. An update keeps the old one in the history for that reason.

## Alternatives considered

- **Watching forms and offering to save after they are sent.** It catches every login, but the extension would need access to
  every site at all times, and would see every password typed, those the person does not want to save included.
- **Watching only the tab where the person pressed the button.** No new permission, but the person who remembers to press it can
  save there and then.
- **Saving without a window on an address already approved for filling in.** One click less, but a script in the page or
  another program could then replace passwords unseen.
- **Making the password in the extension.** The generator is in the app; it can be joined to this later.
