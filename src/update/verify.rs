//! Whether a downloaded release is the one the release job signed.
//!
//! The release job signs `SHA256SUMS` with minisign (Ed25519, pre-hashed) and the trusted comment `scrigno vX.Y.Z`.
//! The signature covers the comment too, so a valid signature of an older release cannot be passed off as a newer one.
//! `SHA256SUMS` then gives the SHA-256 of each archive.

use super::Version;
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

/// Public keys of the release signing key (minisign, Ed25519). The private half lives only in the `release-signing`
/// environment of the GitHub repository; `minisign.pub` at the repository root is the same key as a file, for people
/// checking a download by hand and for the release job, which checks its signature against it. To change keys, add the
/// new one here a release before the job starts signing with it (and then replace `minisign.pub`), so that every
/// installed version can still check the release that follows.
pub(super) const TRUSTED_KEYS: &[&str] = &["RWReUpAY0RSegEN/PXrLOzxfa6XpwUPwk3L/eQAWMi0tg5H3pH3w7CgN"];

/// The trusted comment the release job signs, naming the version.
pub(super) fn trusted_comment(v: Version) -> String {
    format!("scrigno v{v}")
}

/// `sums` (the bytes of `SHA256SUMS`) carries a valid signature `sig` (the text of `SHA256SUMS.minisig`) by one of
/// `keys`, for release `version`.
pub(super) fn signed_sums(sums: &[u8], sig: &str, keys: &[&str], version: Version) -> Result<(), String> {
    let refuse = || {
        tf!(
            "The signature of version {version} does not match Scrigno's release key: the download was not installed.",
            "La firma della versione {version} non corrisponde alla chiave delle release di Scrigno: il download non è \
             stato installato."
        )
    };
    let sig = Signature::decode(sig).map_err(|_| refuse())?;
    // `verify` checks the signature of the file and, separately, of the trusted comment; legacy (not pre-hashed)
    // signatures are refused: the release job never makes them
    let valid = keys
        .iter()
        .filter_map(|k| PublicKey::from_base64(k).ok())
        .any(|k| k.verify(sums, &sig, false).is_ok());
    if !valid || sig.trusted_comment() != trusted_comment(version) {
        return Err(refuse());
    }
    Ok(())
}

/// The SHA-256 that `sums` lists for the file `name` (lines `<64 hex digits>  <name>`). None when the file is not
/// listed exactly once with a well-formed hash.
pub(super) fn listed_sha256(sums: &str, name: &str) -> Option<[u8; 32]> {
    let mut found = None;
    for line in sums.lines() {
        let Some((hash, file)) = line.split_once("  ") else {
            continue;
        };
        if file != name {
            continue;
        }
        let bytes = data_encoding::HEXLOWER_PERMISSIVE.decode(hash.as_bytes()).ok()?;
        let hash: [u8; 32] = bytes.try_into().ok()?;
        if found.replace(hash).is_some() {
            return None;
        }
    }
    found
}

/// Whether `bytes` hash to `expected`.
pub(super) fn sha256_is(bytes: &[u8], expected: &[u8; 32]) -> bool {
    let got: [u8; 32] = Sha256::digest(bytes).into();
    got == *expected
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    // a throwaway key: its private half was deleted after signing testdata/SHA256SUMS with Ubuntu's minisign 0.11,
    // the same tool and options as the release job (`minisign -S -t "scrigno v9.9.9"`). The first line of that
    // file is the real SHA-256 of testdata/scrigno-v9.9.9-aarch64-apple-darwin.tar.gz.
    pub(in crate::update) const TEST_KEY: &str = "RWSCjWB7brBbXV+BnjPTXC9zhLlXjpje8QzyB/P+a+3qZTS+wRIBahew";
    const SUMS: &str = include_str!("testdata/SHA256SUMS");
    const SIG: &str = include_str!("testdata/SHA256SUMS.minisig");

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn the_release_job_signature_is_accepted() {
        assert_eq!(signed_sums(SUMS.as_bytes(), SIG, &[TEST_KEY], v("9.9.9")), Ok(()));
        // any of the trusted keys will do
        assert_eq!(
            signed_sums(SUMS.as_bytes(), SIG, &[TRUSTED_KEYS[0], TEST_KEY], v("9.9.9")),
            Ok(())
        );
    }

    #[test]
    fn a_changed_file_another_key_or_another_version_is_refused() {
        let mut tampered = SUMS.as_bytes().to_vec();
        tampered[0] ^= 1;
        assert!(signed_sums(&tampered, SIG, &[TEST_KEY], v("9.9.9")).is_err());
        assert!(
            signed_sums(SUMS.as_bytes(), SIG, TRUSTED_KEYS, v("9.9.9")).is_err(),
            "not the release key"
        );
        // a genuine signature of 9.9.9 cannot be presented as the signature of another version
        assert!(signed_sums(SUMS.as_bytes(), SIG, &[TEST_KEY], v("9.9.10")).is_err());
        // a forged trusted comment breaks the signature over it
        let forged = SIG.replace("scrigno v9.9.9", "scrigno v9.9.10");
        assert!(signed_sums(SUMS.as_bytes(), &forged, &[TEST_KEY], v("9.9.10")).is_err());
        assert!(signed_sums(SUMS.as_bytes(), "", &[TEST_KEY], v("9.9.9")).is_err());
        assert!(signed_sums(SUMS.as_bytes(), SIG, &[], v("9.9.9")).is_err());
    }

    #[test]
    fn the_release_key_is_well_formed() {
        for k in TRUSTED_KEYS {
            assert!(PublicKey::from_base64(k).is_ok(), "{k}");
        }
    }

    #[test]
    fn the_published_public_key_is_one_the_app_trusts() {
        let file = include_str!("../../minisign.pub");
        let key = file.lines().nth(1).unwrap_or_default().trim();
        assert!(TRUSTED_KEYS.contains(&key), "minisign.pub holds {key:?}");
    }

    #[test]
    fn a_listed_hash_is_found_by_exact_name_only() {
        let a = listed_sha256(SUMS, "scrigno-v9.9.9-aarch64-apple-darwin.tar.gz").unwrap();
        assert!(sha256_is(
            include_bytes!("testdata/scrigno-v9.9.9-aarch64-apple-darwin.tar.gz"),
            &a
        ));
        assert_eq!(
            listed_sha256(SUMS, "scrigno-v9.9.9-x86_64-pc-windows-msvc.zip"),
            Some([0x22; 32])
        );
        assert_eq!(listed_sha256(SUMS, "scrigno-v9.9.9-aarch64-apple-darwin"), None);
        assert_eq!(listed_sha256(SUMS, "aarch64-apple-darwin.tar.gz"), None);
        let twice = format!("{SUMS}{}  scrigno-v9.9.9-x86_64-pc-windows-msvc.zip\n", "3".repeat(64));
        assert_eq!(listed_sha256(&twice, "scrigno-v9.9.9-x86_64-pc-windows-msvc.zip"), None);
        assert_eq!(listed_sha256("abc  x.zip\n", "x.zip"), None, "short hash");
    }

    #[test]
    fn a_hash_matches_only_its_bytes() {
        let h: [u8; 32] = Sha256::digest(b"scrigno").into();
        assert!(sha256_is(b"scrigno", &h));
        assert!(!sha256_is(b"scrigno!", &h));
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_signature_text_is_refused_not_a_panic(sig in ".{0,400}") {
                prop_assert!(signed_sums(SUMS.as_bytes(), &sig, &[TEST_KEY], v("9.9.9")).is_err());
            }

            #[test]
            fn any_sums_text_is_read_without_panicking(sums in ".{0,600}", name in ".{0,40}") {
                let _ = listed_sha256(&sums, &name);
            }
        }
    }
}
