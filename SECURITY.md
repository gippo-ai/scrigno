# Security policy

Scrigno is experimental and has not been independently audited. What it protects, from whom, and where it stops
is written down in [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md); read the known gaps there before reporting
something that is already listed.

## Report a vulnerability

Open a **private security advisory** on the repository (Security → Advisories → Report a vulnerability). Please
do not open a public issue or pull request for a vulnerability.

Include what you did, what you expected and what happened, the version (it is in the release archive name,
`scrigno-v<version>-<target>`), your operating system, and, if you can, a minimal file or
input that triggers it. Use a throwaway data directory (`SCRIGNO_HOME=<dir>`), never your real vault, and never
send a real vault, Secret Key or password.

Only the latest release is supported: fixes land there.

## What is in scope

- Anything that lets someone without the master password **and** the Secret Key read a vault.
- Anything that corrupts or silently alters a vault, or defeats its integrity checks (tampering, downgrade, rollback).
- Secrets that leak outside the places the threat model names (logs, files, clipboard history, other processes).
- Crashes or hangs on hostile input: a CSV or another manager's export, an `otpauth://` address, a pasted key, `agent.toml`, bytes on the
  SSH agent socket.
- SSH agent approvals that can be bypassed or confused.
- Supply-chain weaknesses in the build and release pipeline.

Out of scope: an attacker who already controls the operating system or runs as root, hardware attacks, and the
gaps listed in the threat model.

## Verify a download

Releases ship a `SHA256SUMS` file (it covers the archives and the CycloneDX SBOMs) and its signature,
`SHA256SUMS.minisig`, made with the release key whose public half is `minisign.pub` in this repository and is built
into the app, which checks it before installing an update. Check the list with `minisign -Vm SHA256SUMS -p minisign.pub`
(the trusted comment names the version, `scrigno v<version>`) and an archive with
`grep <archive> SHA256SUMS | shasum -a 256 -c`. When the
repository is public, releases also carry build provenance attestations
(`gh attestation verify <archive> --repo gippo-ai/scrigno`).

To check that a binary was built from the published source, rebuild it from the tag and compare. On Linux the
build is reproducible from any directory; on macOS only from the same checkout path, on an Intel Mac like
the release runner; on Windows from any directory, with the same version of the Visual Studio Build Tools (see the
header of `scripts/repro-build.sh`).

```sh
git clone https://github.com/gippo-ai/scrigno.git && cd scrigno && git checkout v<version>
bash scripts/repro-build.sh                      # the binary lands in target/release/scrigno
shasum -a 256 target/release/scrigno             # compare with the binary inside the release archive
```

The compiler is pinned by `rust-toolchain.toml`; the C toolchain (linker, libc) must match the release runner's
for the bytes to match.
