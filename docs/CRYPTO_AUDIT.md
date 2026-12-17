# Scrigno local cryptography review

**17 December 2026 · Internal engineering review · Scrigno 0.4.0**

The review covered the working tree based on `e97ed52`, including local changes. It used synthetic data on
macOS 27.2.1 (26B131), Apple Silicon, Rust 1.97.1. No personal vault or production Keychain entry was needed.
The tests support local evaluation. Independent review, a stable signing identity and distribution testing remain
open before recommending Scrigno as the sole repository of important secrets.

| Artifact | SHA-256 of the reviewed build |
| --- | --- |
| Cargo.lock | `4cbf85cbb4a8cf5c3cbedb4bb83c112a3343b33cfed02abe2d3fe4527addc835` |
| macOS executable inside the ad hoc signed bundle | `aed948940b529ea7f24159efbf0e08928e8c946580a4292b9d1b122395426b2e` |

The `Cargo.lock` hash is that of the lock file committed with this review. The executable hash identifies the
build that was tested, not a release: the interface was refined after that build, and a macOS build matches
byte for byte only when made from the same checkout path on an Intel Mac (see the supply-chain row of the
[threat model](THREAT_MODEL.md)).

## Findings and changes

Priority reflects impact and prerequisites in the [threat model](THREAT_MODEL.md). The table includes fixes made
during the local redesign and this follow-up review. No exploitation of a personal vault was investigated.

| Priority | Risk | Change and evidence |
| --- | --- | --- |
| High | A plaintext device cache beside the vault lets a directory copy include both the ciphertext and Secret Key. | New accounts default to manual entry. Saving the key requires the OS keystore. Read-back precedes deletion of a matching legacy cache. Failure and stale-key paths have mock tests. Native migration passed on macOS. |
| High | A cached Secret Key retained by the lock screen extends its lifetime. A stale session could delete a replacement credential. | The macOS hint requests only item attributes. The unlock worker fetches the key. Deletion checks the authenticated account and key generation, then checks absence. A pending rollback blocks deletion and caching. |
| High | Losing the new key during setup or rotation can make the only current copy unreadable. | Setup stages the vault until confirmation. Rotation stages the new key and replaces the vault encryption key. Wrong passwords, failed writes, old shares and stale writers have regression tests. Saving the Emergency Kit separately remains essential. |
| Medium | A replaced vault or backup can silently overwrite changes. Checking the encrypted payload alone misses damage to the wrapped key. | Compare the exact SHA-256 of the authenticated snapshot before writes and backups. Verify the wrapped key, authenticate the payload and read back the copy. Bind restore to the exact previewed bytes and preserve the previous vault. Reject changed files before rollback approval. |
| Medium | Pre-authentication reads can consume excessive resources or select malformed Keychain identifiers. | Bound actual reads and output size, reject non-regular files and final symlinks, validate account IDs, salt, nonce and wrapped key dimensions. Handle Argon2 scratch allocation errors and revision overflow. Test oversized files, malformed fields and symlinks. |
| Medium | The dependency policy suppressed two SSH cryptography advisories after fixes became available. | Updated ssh-key to 0.7.0, rsa to 0.10.0 and curve25519-dalek to 5.1.0. Removed both exceptions. Tested RSA blinding, sizes, signing, Ed25519 and OpenSSH integration. |

[RustSec on RSA](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) concerns timing leakage.
Scrigno uses blinded signatures, with no RSA decryption service. The
[Curve25519 advisory](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) concerns an AVX-512 backend
outside this ARM test platform. These are SSH dependencies. Neither primitive encrypts the vault.

## Cryptographic design and checks

- The Secret Key uses OS randomness and rejection sampling. Its public six-character account ID is a lookup hint.
  The independent random suffix has 26 symbols from a 31-symbol alphabet, about 128.8 bits of entropy.
- Format 2 uses Argon2id v1.3 with a random 16-byte salt expanded in the account context. New vaults use
  64 MiB, three passes and four lanes, matching the second profile in [RFC 9106 §4](https://www.rfc-editor.org/rfc/rfc9106.html#section-4).
  The password is trimmed and NFKD-normalized for compatibility. Separate [HKDF-SHA-256](https://www.rfc-editor.org/rfc/rfc5869.html)
  contexts derive the Secret Key contribution and combine the two 32-byte contributions.
- A 32-byte unlock key wraps a random 32-byte vault key. Each [AES-256-GCM](https://csrc.nist.gov/pubs/sp/800/38/d/final)
  seal uses a fresh random 96-bit nonce and a 128-bit tag. Length-prefixed associated data binds the format,
  purpose, account name, ID, algorithm, costs and salt. This authenticates field values, not JSON whitespace or
  ignored fields. Changing the password or rotating the Secret Key replaces the vault key and salt.
- With a remembered key the password may be the only secret a person supplies. The new minimum of 15 Unicode
  characters after trimming draws on the single-factor guidance in
  [NIST SP 800-63B-4 §3.1.1.2](https://pages.nist.gov/800-63-4/sp800-63b.html#passwordver).
  This local design has no NIST conformance claim. Long, unique passphrases remain important.
  The rule applies only on creation and password change. A regression test upgrades and reopens a vault
  protected by an existing ten-character password.
- Format 1 uses PBKDF2-HMAC-SHA-256, HKDF and XOR, with no header AAD. Successful migration preserves the
  original and rekeys the contents. The older backup retains its original security properties.
- Public [format 1](../tests/vectors/format-1.json) and [format 2](../tests/vectors/format-2.json) fixtures use
  fixed test-only keys and nonces. A [Python implementation](../scripts/verify-vault-vectors.py) uses argon2-cffi
  and cryptography. Rust authenticated both fixtures, migrated the old one and re-saved both. Python independently
  authenticated both Rust outputs, including expected revisions and contents. Tests also cover equivalent
  Unicode password encodings and authenticated header and nonce changes. This checks interoperability of
  two implementations of the custom format. It provides no formal security proof.

## macOS Keychain evidence

The [opt-in native test](../src/vault/device_key/real_keychain.rs) exercised the real user login Keychain through
apple-native-keyring-store 1.0.2. See [Apple TN3137](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains)
for macOS Keychain implementations. The test binary uses a random service name beginning with `Scrigno.tests.`.
Only its opt-in thread can enable native storage. Each run verified that both test entries were absent before writing.

1. Created a disposable account, stored the Secret Key and revision, verified the hint and checked that no
   plaintext cache was created. Reopened through another native store handle after dropping the session.
2. Rejected a wrong password, rotated the key, rejected the old key and confirmed that the cached replacement
   could open the vault. The final run also checked the account filter and refused deletion with the stale key.
3. Removed the temporary revision file. The Keychain alone still supplied the high-water mark. Opening an older
   snapshot triggered rollback protection and left the current Keychain secret intact.
4. Exercised Forget, migrated a synthetic legacy cache, checked read-back, then deleted both native entries.
   The native API returned NoEntry. A separate macOS security CLI lookup limited to each of the three isolated
   services returned item not found (exit 44) for all three. No credential value was printed.

The test ran in a Rust test process. It leaves access prompts across signed app upgrades, interaction with a
locked login Keychain, explicit denial in the OS dialog, biometric policies and other operating systems unverified.
Mock tests cover unavailable and denied storage. No Secure Enclave or Touch ID assurance is implied.

## Reproduction and results

Run from the repository root. The ignored test writes two temporary native credentials on macOS.
The optional Python checker reads only the synthetic fixtures and Rust test output.

```sh
cargo test --locked
cargo test --locked real_keychain -- --ignored --nocapture
python3 -m venv /tmp/scrigno-vector-check
/tmp/scrigno-vector-check/bin/python -m pip install argon2-cffi==25.1.0 cryptography==51.0.1
/tmp/scrigno-vector-check/bin/python scripts/verify-vault-vectors.py
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo deny check
bash scripts/check-loc.sh
python3 scripts/check-docs.py
bash scripts/make-macos-app.sh
codesign --verify --strict target/Scrigno.app
```

The standard suite passed 266 unit and 8 CLI integration tests. The one ignored native test passed separately.
The dependency policy passed advisories, bans, licenses and sources using advisory database `34c4348`
(2026-12-16), with duplicate-version warnings. The local release bundle passed strict signature verification.
A separate data directory was used to render the Italian creation screen. No installation was performed.

## Remaining risks and release work

- **Local compromise.** Malware in an unlocked session can capture plaintext. Keychain access depends on OS
  policy. Wiping Rust buffers and freed allocations cannot cover registers, OS copies, swap or screen capture.
  The account alias, ID, sizes and KDF parameters remain visible. Emergency Kits, recovery share exports and CSV
  files are plaintext. A share checksum detects accidental damage and provides no proof of origin.
- **History and backups.** Older copies can still be opened with their old credentials. Removing a legacy file
  cannot erase past snapshots. A restored file is authenticated only on unlock. The preview hash protects against
  replacement after inspection. It cannot establish the origin of the selected file. Retain the previous copy
  until successful unlock and inspection.
- **Availability and concurrency.** Regular vault files are limited to 256 MiB and aliases to 4096 UTF-8 bytes.
  Final symlinks are refused. Previously created files outside those limits need a compatible reader. The reader
  accepts bounded historic KDF costs up to 1 GiB and 16 passes for Argon2id, or 10 million PBKDF2 iterations.
  Large inputs can still consume considerable memory and time. File checks and rename are separate operations.
  Rollback detection requires an intact reference counter and cannot detect all same-revision forks.
- **Distribution.** Use a stable Developer ID, hardened runtime and notarization before distribution. Repeat
  native tests across signed upgrades, including revoked access, and commission independent review of the
  vault format, recovery and release artifacts. Windows and Linux storage need native integration testing.
