# Import from KeePass: design

Status: approved 2027-01-02.

## Why

KeePass and KeePassXC are where many people who keep their passwords on their own computer have them today. They can already come
over with a CSV file, but it leaves every password on the disk in plain text and has no attached files, passkeys, old passwords or
one-time codes. Their own file, `.kdbx`, has all of that and is encrypted.

## Goals

- The person gives Scrigno the same `.kdbx` file they open in KeePass or KeePassXC, its password and its key file if it has one.
- As for every other import, they see what is in it before anything is added, and what does not come over is counted and said.
- Nothing decrypted is written to the disk, at any time.
- A wrong password, a damaged file and a file of a kind Scrigno does not read each say so, in different words.

## Non-goals (this version)

- KeePass 1 files (`.kdb`), a hardware key (challenge and response), the Windows account as a key, Twofish, KeePass 1's ArcFour
  stream. The window says which it is when the file itself tells, and names the two that it does not tell.
- Writing a `.kdbx` file. Exporting stays as it is.
- Keeping two programs in step. It is an import, done once or again; what is there already is not added twice.

## Anti-goals

It has failed if it leaves a plain copy of anything on the disk, if a made-up file can take all the memory or keep the program busy for
minutes before the password is even checked, or if something is missing and nobody is told.

## Approaches

1. **A reader of our own on the cryptographic crates already in the program (chosen).** KDBX is a documented container around AES,
   ChaCha20, Argon2, HMAC and SHA-2, all of which Scrigno already builds. New are two small crates of the same family, `cbc` (already in
   the Linux build) and `salsa20`. It reads and never writes. More work, and more tests of our own.
2. **The `keepass` crate.** Quicker to write. It brings a second cipher family, a date library, another XML parser and an ordered map,
   writes as well as reads, and changes very often: a lot to follow in the one place that handles every password of a person.
3. **KeePass's own XML or CSV export.** No cryptography at all, but every secret is then on the disk in plain text, and the attached
   files are left out.

## The file

Versions 2 to 4.1: 2 is laid out like 3.1, and 4.1 only adds values to the contents. The header is read before anything is asked, so a file that
cannot be opened is refused before the person types a password.

| | 3.1 | 4 |
| --- | --- | --- |
| Key from the password | AES-KDF | AES-KDF, Argon2d, Argon2id |
| Cipher | AES-256-CBC, ChaCha20 | AES-256-CBC, ChaCha20 |
| What says the key is right | 32 known bytes at the start | HMAC of the header |
| What says it is whole | SHA-256 of each block, and of the header inside | HMAC-SHA-256 of each block |
| Protected values | Salsa20 | ChaCha20 or Salsa20 |
| Attached files | in the XML | before it |

**Limits.** The cost of the key is chosen by the file and paid before the key can be checked. Argon2 may ask for 1 GiB and 64 GiB of
passes over memory in all; AES-KDF for a thousand million rounds. The file and its unpacked contents may each take 256 MiB. Past a
limit the file is refused, with the limit in the message.

**Key files**, as the two programs read them: XML version 1 and 2 (with its check), 32 bytes, 64 hexadecimal digits, or the SHA-256 of any other file.

The work is done on a thread of its own: the window goes on drawing, and locking the vault throws the result away.

## What comes over

| In KeePass | In Scrigno |
| --- | --- |
| title, username, password, address, notes | the same |
| more addresses (`KP2A_URL…`) | more addresses |
| other strings | fields, hidden when they are protected |
| folder, tags | tags; a folder in a folder is written `Work/Servers` |
| one-time code, in each of the ways KeePass, KeePassXC and the KeeOtp plug-in write it | the one-time code |
| attached files | attached files, within the limits of the vault |
| passkey (KeePassXC) | passkey |
| SSH key for the agent (KeePassXC, KeeAgent) | stays attached, and becomes an SSH key too |
| history | the old passwords |
| `{REF:…}` to another entry | the value it stands for |
| expiry | a field with the date |
| notes of a folder | a secure note with the folder's name |
| an entry with no username, password, address, code or passkey | a secure note |

A one-time code Scrigno cannot make (Steam's, a counter, ten digits) stays as a hidden field: a wrong code would be worse than none.

**Left out and counted:** the recycle bin, files with no room, passkeys Scrigno could not sign in with.

**Left out without a count, and said in the README:** what is a setting of the other program rather than something of the person's: icons, colours,
auto-type sequences, a browser plug-in's own data, and older versions of an entry beyond its passwords.

## The window

The import card stays one card. After **Read the file**, a `.kdbx` shows two fields, the database's password and the path of a key file, and
**Open**. Then it is as for the others: what is in it, which vault, **Add to Scrigno**.

After the import **the file is not offered for deletion**: unlike the others it is encrypted, and it is the person's archive rather than an export
made for the occasion.

## Checks

- Files made by KeePassXC itself, with made-up contents, for each cipher and key derivation.
- A writer in the tests, apart from the reader, for the cases no program makes.
- Property tests and a fuzz target of its own: one entry for the file, and one for the contents, which a fuzzer could not reach through the HMAC.
- By hand, outside the repository: the sample databases of KeePassXC and of pykeepass.
