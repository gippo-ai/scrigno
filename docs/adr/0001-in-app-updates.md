# 0001. In-app updates: opt-in, signed with a CI-held key, fetched with the system's curl

## Status

Accepted.

## Context

Scrigno made no network connections, so people learned about new releases only by visiting GitHub, and an
experimental security tool that is not kept current keeps its known bugs. Updating by hand also means checking a
checksum, which few people do. An updater, though, is a way in for anyone who can tamper with the download, the
release, or the update logic itself, and it is the first network code in an app that promised none.

## Decision

- **Opt-in.** The app checks only when the person clicks **Check now** in Settings, or once a day if they turn that
  on (off by default). It installs only after they read the release notes and choose **Install**, and restarts only
  when they choose **Restart now**.
- **Trust comes from a signature, not from the connection.** The release job signs `SHA256SUMS` with minisign
  (Ed25519, pre-hashed) and the trusted comment `scrigno v<version>`. The public key is compiled into the app
  (`TRUSTED_KEYS` in `src/update/verify.rs`) and committed as `minisign.pub`. The app refuses a bad signature, a
  comment naming another version, a version that is not newer than its own, an archive whose SHA-256 differs from the
  list, and an archive that does not hold exactly one regular program file at the expected path. Nothing on disk
  changes before every check has passed.
- **The private key lives in a GitHub environment** (`release-signing`, deployable from `main` only), used by one
  job that installs minisign from Ubuntu's archive and runs nothing from the repository or its dependencies.
  Releases stay automatic: no person has to be at a keyboard to publish one.
- **HTTPS is done by the system's `curl`**, called by absolute path with `--disable` (no configuration file),
  `--proto =https` on every redirect, TLS 1.2 or later, timeouts and a size limit on every answer.
- **Replacing the program** is a write beside it and one rename (on Windows the running `.exe` is first renamed aside, since it cannot be overwritten); inside `Scrigno.app` the
  bundle's version strings are updated and the bundle is signed again ad hoc, as `scripts/make-macos-app.sh` does.

## Consequences

- The release key is the root of trust for updates: whoever holds it, or can push to `main`, can ship an update the
  app installs. The threat model lists this as a known gap.
- Changing the key takes two releases: one that adds the new public key to `TRUSTED_KEYS`, then the switch.
- A network attacker who can forge HTTPS can hide a new release (a freeze) but cannot install anything.
- The first release with the updater can only be installed by hand; it updates itself from then on.
- No TLS code is compiled in. The app depends on `curl` being present, which it is on macOS, on Windows 10 (1803) and
  later, and on mainstream Linux distributions; where it is missing, the check says that curl is needed.

## Alternatives considered

- **Notify only, link to the release page.** Simpler and with no code that replaces the binary, but it leaves
  checksum verification to the person, which in practice means none.
- **A Rust HTTP client with rustls.** Its crypto providers compile C (`ring`, `aws-lc-rs`), which broke the
  cross-target checks and widened what the reproducible build depends on, for a job the operating system already
  does.
- **Trusting HTTPS and the GitHub release alone, or the build attestations.** Either makes GitHub's TLS and storage,
  or a Sigstore verification stack inside the app, the root of trust. A small signature checked against a compiled-in
  key is simpler to audit.
- **A key on the maintainer's machine, signing each release by hand.** It keeps the key away from CI, but every
  release would wait for a person, and a lost laptop is as likely as a leaked secret.
- **minisign's default post-quantum (SLH-DSA) keys.** The minisign shipped by Ubuntu, which the signing job uses,
  only makes and checks Ed25519 signatures.
