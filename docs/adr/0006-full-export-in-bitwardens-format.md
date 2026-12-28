# 0006. The full export is Bitwarden's JSON, in plain text

## Status

Accepted.

## Context

Only logins could leave Scrigno, as CSV. Notes, cards, identities, SSH keys and passkeys could not, so a person who wanted to
change program was tied to this one. A backup is complete but only Scrigno opens it.

## Decision

- **One file, in the format of Bitwarden's unencrypted JSON export.** It is documented, many password managers import it, it has a
  place for every kind of item Scrigno has but API credentials, and it carries the private key of a passkey.
- **What has no place in it becomes a named field** of the item, hidden if it was hidden. Items in the trash are left out.
- **Scrigno reads its own export back** and finds every item there already. A property test holds this.
- **The master password is asked for every export**, CSV included. An unlocked window left alone must not be enough to take
  everything away in one file.
- **The file is not encrypted**, because the programs that must read it could not. The window says so and offers to delete it.

## Consequences

- For a moment every secret is on the disk in plain text. The threat model says what deleting it cannot undo.
- A passkey can now exist in two programs. That works, because Scrigno's passkeys state no signature count.
- What belongs to Scrigno alone does not travel: the servers an SSH key is limited to, asking at each use, command-line access.
- The format is another project's and can change. It is written from its published source.

## Alternatives considered

- **A format of our own.** Complete, but nobody else would read it, and a backup does that already.
- **CXF**, the FIDO Alliance's exchange format. It is made for this, but it travels between programs through the system, which
  needs a signed app, and password managers do not offer it as a file.
- **1PUX.** Documented, but it has no published place for the private key of a passkey.
- **Bitwarden's encrypted export.** Fewer programs read it, and the password for it would have to be passed on too.
