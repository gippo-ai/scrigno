# 0010. KeePass databases are read as they are, with a reader of our own

## Status

Accepted.

## Context

KeePass and KeePassXC keep everything in one encrypted file, `.kdbx`. Scrigno could take logins from their CSV export, which leaves every
password on the disk in plain text and has no attached files, passkeys, one-time codes or old passwords.

The file is untrusted input, and it decides how much memory and time its key costs before the key can be checked. The reader has the
person's password and every secret in the file in its hands.

## Decision

- **The `.kdbx` file itself is imported**, with its password and key file. Nothing of it is written to the disk outside the vault.
- **The container is read by code of our own** (`src/import/keepass/`) on the cryptographic crates of the RustCrypto project, which Scrigno
  already uses. `cbc` and `salsa20`, of the same family, are the only ones added for every system. The reader never writes a database.
- **Versions 2 to 4, with AES-256 or ChaCha20, AES-KDF or Argon2.** Anything else is refused with its name.
- **The cost of the key has a limit**: 1 GiB of memory, 64 GiB gone over in all the passes, a thousand million rounds of AES. On an
  Apple Silicon Mac the most that is accepted takes about a minute. It runs on a thread of its own.
- **The file is not offered for deletion** after the import, as plain-text exports are: it is encrypted, and it is the person's archive.
- **A password is never moved where it is shown.** A reference to one in a title, a user name, an address or the notes stays as
  written, and a field with one in it is hidden, whatever the file says.
- **A code or a passkey that would not work is not imported as one.** A code stays as a hidden field, a passkey is counted.

## Consequences

- The format is ours to follow. Version 4 is from 2017 and has only had values added since.
- Mistakes in the container can only make a file fail to open: what is read is authenticated by the file's own HMAC in version 4, and
  checked by hashes in 3.1.
- The tests have two files written by KeePassXC, and a writer of their own for the combinations no program makes. A fuzz target goes at the
  file and, past the encryption, at what is inside.

## Alternatives considered

- **The `keepass` crate.** Less code here, but it also writes, brings a second cipher family, a date library and another XML parser, and
  changes very often: a lot to follow in a place that sees every password.
- **KeePass's XML export.** No cryptography, and every secret on the disk in plain text.
- **No limit on the cost.** A file made on purpose could take all the memory of the computer, or hours.
