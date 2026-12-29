# Quick search, from any program

Status: approved on 2026-12-29 (approach 1, a small window of its own).

## Intent

Outside the browser a login is still used by hand: go to Scrigno, look the item up, copy, go back. A shortcut that works in
every program makes that one gesture, and leaves the person where they were.

## Goals

- A system-wide shortcut opens a small search over the program in use, with the keyboard ready.
- Enter copies the password, ⌘Enter the username, ⌥Enter the one-time code (Ctrl and Alt on Windows). The window goes away
  and the program from before is in front again, ready for a paste.
- It works while Scrigno's window is covered or minimised.
- macOS and Windows.

## Non-goals (this version)

- Linux: X11 has such shortcuts and Wayland only through a portal that few desktops offer. Nothing is shown there.
- Opening Scrigno when it is not running, a menu bar icon, starting at login.
- Remembering what is used most, editing, cards and identities field by field.

## Anti-goals

It has failed, even if it copies, when a secret is on screen, when something is typed into another program, when the vault
opens without the master password, or when a shortcut is taken from other programs without being asked for.

## What was tried

A throwaway window with eframe 0.38 on macOS 27, 2026-12-29: a second window, always on top, was in front with the keyboard
105 ms after the request (177 ms with the main window minimised). The main window never came forward, and the program from
before was in front again when it was handed the front **before** the small window closed.

The person's trial then found that nothing appeared over a program in full screen. Measured with a program made for it: macOS shows no
ordinary window there, wherever its collection behaviour lets it go and however early that is set. Making Scrigno an
accessory application works only when it is done before the window opens, and takes the Dock icon away meanwhile. A panel that does
not activate its application (`NSPanel`, `nonactivatingPanel`) is shown at once with the keyboard, and the program below stays in front.
With it the person's second trial, over a program in full screen, went well.

## Approaches

1. **A small window of its own (chosen).** Covers little and leaves at once.
2. **The main window comes forward with a search in it.** Simpler, but hides what the person is doing.
3. **Typing the secret into the program in front.** No paste needed, but it takes the system's Accessibility permission, which
   lets a program read and drive every other one, and Scrigno cannot tell what it is typing into. Rejected.

## How it works

- **Shortcut.** Off until turned on in **Settings → General**. ⇧⌥Space on macOS, Ctrl+Alt+Space on Windows, or another one the
  person presses: two modifiers at least and a letter, a digit, Space or a function key, so that nobody loses ⌘C. The system
  tells Scrigno only about that combination: no other key is seen, and no permission is needed. The choice is in a file beside
  the vault, like the theme: it belongs to the computer, and it is needed while the vault is locked.
- **Locked vault.** Scrigno's window comes forward for the master password; the search opens after it. If that takes more than
  two minutes the request is forgotten.
- **What is found.** Items that are not archived or deleted, by the same text the main search uses. Every word must be there;
  a title that starts with the words comes first. With nothing typed: favourites, then the ones changed last.
- **What Enter copies.** The password; for an API credential the credential, for a card its number, for an SSH key the public
  key. An item with none of these opens in Scrigno.
- **Copying** is the one Scrigno has: marked as a secret for clipboard managers, cleared after 90 seconds if that is on.
- **Leaving.** Esc, the shortcut again, or a click elsewhere. After a copy the window says what was copied for a moment,
  while the other program is already in front.
- **Locking** closes it and wipes what was typed. It is kept out of screen captures like the main window. Typing in it counts
  as activity.
- A request for approval (SSH, command line, browser) goes first: the search does not open over it.

## Order of work

1. `hotkey/`: the combination as text and as system codes, registering on macOS and Windows.
2. `ui/quick/`: finding and what can be copied (pure), the window's content and keys, its life (open, hand back, close).
3. Settings card, check pictures (`--view quick`), docs.
4. The person's trial, with a made-up vault, before anything is published. To look at: another program in full screen, two
   screens, the shortcut taken by another program.
