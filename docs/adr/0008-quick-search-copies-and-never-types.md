# 8. The quick search copies, and never types

## Status

Accepted.

## Context

A search that opens over any program can hand over a secret in two ways: leave it on the clipboard, or type it into the program in
front. It also needs a shortcut that works everywhere, and there are two ways for that too: ask the system for one combination, or
watch every key.

## Decision

The quick search copies to the clipboard, with the same marks and the same timer as every other copy. The system is asked for one
combination (`RegisterEventHotKey` on macOS, `RegisterHotKey` on Windows), which the person turns on and may change.

## Consequences

- Scrigno needs no Accessibility or Input Monitoring permission, and never sees the keys typed in other programs.
- The person pastes by hand, and decides where. Nothing checks that the place is the right one: for sites the browser extension does,
  and stays the better way.
- What is on the clipboard can be read by other programs until it is cleared.
- A combination held by another program may not work: the person chooses another.
- Linux has no such search for now.

## Alternatives considered

- **Typing into the program in front.** It takes the Accessibility permission, which also lets a program read and drive all the
  others: much to ask, and to lose if Scrigno had a flaw. And Scrigno cannot tell which field, or which site, would get the secret.
- **Watching every key for the combination.** Works with any key, but it is what a keylogger does.
