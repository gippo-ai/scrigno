# 0007. Attached files are part of the vault's contents

## Status

Accepted.

## Context

Some secrets are files: a scan of a passport, a list of recovery codes, a certificate. Scrigno left them out of an import and had
no place for them. The vault is one sealed file, written again as a whole at each save. A backup, a restore, a copy in a
synced folder and a merge all work on that one file.

## Decision

- **A file goes inside the vault's contents**, in the item it belongs to, sealed with everything else.
- **10 MB for one file, 25 MB for all of a vault.** With 500 logins, on an Apple Silicon Mac, a save took 19 ms without files, 95 ms with
  10 MB of them, 212 ms with 25 MB and 407 ms with 50 MB. Past 25 MB every change to any item would be felt. The vault file grows by about 1.8 times
  the size of the files, because they are written as text twice.
- **The vault gets format 5 while it has a file attached.** A version without attached files would drop them at its next save, so it
  must not open the vault. The window says so before the first one.
- **Attaching saves at once, or attaches nothing.** The person may delete the original right after.
- **Files are saved outside, never opened.** Scrigno writes a copy to the Downloads folder and shows no preview: a viewer is
  one more parser of untrusted data in the program that holds the secrets.
- **The command line and the browser cannot see them.**

## Consequences

- Backups, restores, copies and merges have the files without any code of their own, and a save has them or fails as a whole.
- Each backup holds the files again: ten backups of a vault with 25 MB of files take about 440 MB.
- All the files are in memory while the vault is unlocked.
- A merge keeps the files of both copies, and can go over the limit. Then nothing more can be attached until some are deleted.
- The full export is an archive when there are files: `data.json` as before, with the files beside it.

## Alternatives considered

- **A sealed file for each attachment, in a folder beside the vault.** No limit and quick saves. But a backup, a merge and a synced
  folder would each have to carry a set of files that belong together, a missing or older one would have to be found and
  explained, and what no item uses any more would have to be cleaned up. The number and size of the files would show too.
- **Higher limits.** They make every save slower for the sake of files that can live, encrypted, elsewhere.
- **The path of a file outside.** Nothing would be protected.
