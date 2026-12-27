//! Tests of SSH key creation, import, export and signing.

use super::*;

#[test]
fn ed25519_roundtrip() {
    let d = generate(KeyGenType::Ed25519, 0, "test").unwrap();
    assert!(d.public_key.starts_with("ssh-ed25519 "));
    assert!(d.fingerprint.starts_with("SHA256:"));
    let again = import(&d.private_key, "", "x").unwrap();
    assert_eq!(again.fingerprint, d.fingerprint);
    let enc = export_private(&d, "segreto").unwrap();
    assert!(import(&enc, "", "x").is_err());
    assert_eq!(import(&enc, "segreto", "x").unwrap().fingerprint, d.fingerprint);
    let k = PrivateKey::from_openssh(&d.private_key).unwrap();
    assert!(!sign(&k, b"hello", 0).unwrap().is_empty());
}
#[test]
fn an_rsa_key_reports_its_exact_size_so_a_short_one_fails_the_minimum() {
    // rsa 0.10 also rejects short keys on generation. Test our own import boundary on a
    // synthetic short public modulus in an otherwise well-formed OpenSSH container.
    let pair = RsaKeypair::random(&mut UnwrapErr(SysRng), 2048).unwrap();
    let mut bytes = pair.public().n().as_bytes().to_vec();
    bytes[0] = 0x7f;
    let public =
        ssh_key::public::RsaPublicKey::new(pair.public().e().clone(), ssh_key::Mpint::from_bytes(&bytes).unwrap())
            .unwrap();
    let short = RsaKeypair::new(public, pair.private().clone()).unwrap();
    assert_eq!(rsa_bits(&short), 2047, "not rounded up to 2048");
    let pem = PrivateKey::from(short).to_openssh(LineEnding::LF).unwrap();
    assert!(import(&pem, "", "x").is_err(), "below the 2048-bit minimum");
    let normal = RsaKeypair::try_from(rsa::PrivateKey::new(&mut SysRng, 2048).unwrap()).unwrap();
    assert_eq!(rsa_bits(&normal), 2048);
}

/// An RNG that counts the bytes asked of it, to see whether a signature drew any randomness at all.
struct Counting {
    inner: SysRng,
    bytes: usize,
}

impl rsa::rand_core::TryRng for Counting {
    type Error = <SysRng as rsa::rand_core::TryRng>::Error;
    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        self.bytes += 4;
        self.inner.try_next_u32()
    }
    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        self.bytes += 8;
        self.inner.try_next_u64()
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
        self.bytes += dest.len();
        self.inner.try_fill_bytes(dest)
    }
}
impl rsa::rand_core::TryCryptoRng for Counting {}

#[test]
fn rsa_signatures_are_blinded_for_every_hash_and_still_verify() {
    use signature::Verifier;
    let d = generate(KeyGenType::Rsa, 2048, "r").unwrap();
    let k = PrivateKey::from_openssh(&d.private_key).unwrap();
    for (flags, name) in [
        (FLAG_RSA_SHA2_256, "rsa-sha2-256"),
        (FLAG_RSA_SHA2_512, "rsa-sha2-512"),
        (0, "ssh-rsa"),
    ] {
        let mut rng = Counting {
            inner: SysRng,
            bytes: 0,
        };
        let blob = sign_with_rng(&k, b"dati scelti da chi chiede", flags, &mut rng).unwrap();
        assert!(
            rng.bytes > 0,
            "{name}: no randomness was drawn, so the exponentiation was not blinded"
        );
        assert_eq!(&blob[4..4 + name.len()], name.as_bytes());
    }
    // blinding changes how the signature is computed, not what it is: it verifies as before
    let blob = sign_with_rng(&k, b"hello", FLAG_RSA_SHA2_256, &mut SysRng).unwrap();
    let sig = rsa::pkcs1v15::Signature::try_from(&blob[4 + 12 + 4..]).unwrap();
    let vk =
        rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(to_rsa(k.key_data().rsa().unwrap()).unwrap().to_public_key());
    assert!(vk.verify(b"hello", &sig).is_ok());
}

#[test]
fn rsa_sign_flags() {
    let d = generate(KeyGenType::Rsa, 2048, "r").unwrap();
    let k = PrivateKey::from_openssh(&d.private_key).unwrap();
    let r = k.key_data().rsa().unwrap();
    assert!(to_rsa(r).is_ok());
    assert!(export_pkcs8(&d).unwrap().contains("BEGIN PRIVATE KEY"));
    for f in [0, FLAG_RSA_SHA2_256, FLAG_RSA_SHA2_512] {
        assert!(
            sign(&k, b"hello", f).is_ok(),
            "flag {f}: {:?}",
            sign(&k, b"hello", f).err()
        );
    }
    // no flag: legacy ssh-rsa with SHA-1, verifiable with the public key
    use signature::Verifier;
    let blob = sign(&k, b"hello", 0).unwrap();
    assert_eq!(&blob[4..11], b"ssh-rsa");
    let sig = rsa::pkcs1v15::Signature::try_from(&blob[15..]).unwrap();
    let vk = rsa::pkcs1v15::VerifyingKey::<sha1::Sha1>::new(to_rsa(r).unwrap().to_public_key());
    assert!(vk.verify(b"hello", &sig).is_ok());
}

/// An OpenSSH Ed25519 key really encrypted with `password` at 16 bcrypt rounds, as `ssh-keygen` writes it.
fn encrypted_key(password: &str) -> String {
    use ssh_key::{Cipher, Kdf};
    let plain = PrivateKey::random(&mut UnwrapErr(SysRng), Algorithm::Ed25519).unwrap();
    let kdf = Kdf::Bcrypt {
        salt: vec![7; 16],
        rounds: 16,
    };
    let encrypted = plain.encrypt_with(Cipher::Aes256Ctr, kdf, 1, password).unwrap();
    encrypted.to_openssh(LineEnding::LF).unwrap().to_string()
}

/// The same key text, rewritten to say it needs `rounds` of bcrypt-pbkdf (the file says how many; really
/// encrypting with that many would make the test as slow as the attack).
fn claiming_rounds(text: &str, rounds: u32) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD as B64};
    let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
    let mut raw = B64.decode(body).unwrap();
    // "openssh-key-v1\0", string cipher, string kdf name, string kdf options = string salt + u32 rounds
    let string_end = |at: usize| at + 4 + u32::from_be_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
    let options_end = string_end(string_end(string_end(15)));
    raw[options_end - 4..options_end].copy_from_slice(&rounds.to_be_bytes());
    let lines: Vec<String> = B64
        .encode(raw)
        .as_bytes()
        .chunks(70)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----\n",
        lines.join("\n")
    )
}

#[test]
fn a_key_asking_for_far_too_many_rounds_is_refused_at_once() {
    // each round is about 5 ms and a file can ask for a million: the window would freeze for minutes
    let key = encrypted_key("pw");
    let started = std::time::Instant::now();
    let err = import(&claiming_rounds(&key, 983_064), "pw", "c").unwrap_err();
    assert!(
        err.contains("983064") && err.contains(&MAX_KDF_ROUNDS.to_string()),
        "{err}"
    );
    // asked for no passphrase either: the key is not worth typing one for
    assert!(
        import(&claiming_rounds(&key, MAX_KDF_ROUNDS + 1), "", "c")
            .unwrap_err()
            .contains("rounds")
    );
    assert!(
        started.elapsed().as_secs() < 2,
        "the refusals took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_key_with_an_ordinary_cost_still_imports_and_a_wrong_passphrase_is_still_wrong() {
    let key = encrypted_key("pw");
    assert!(import(&key, "pw", "c").is_ok());
    assert!(import(&key, "other", "c").is_err());
    // the cap itself is accepted as far as the cost goes: it gets to the passphrase check (the file lies about
    // its rounds, so the passphrase fails, which is the point: it was not refused for its cost)
    let err = import(&claiming_rounds(&key, MAX_KDF_ROUNDS), "pw", "c").unwrap_err();
    assert!(!err.contains("rounds"), "{err}");
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// Text pasted into the import box.
        #[test]
        fn import_never_panics_on_text(text in any::<String>(), pass in any::<String>()) {
            let _ = import(&text, &pass, "c");
        }

        /// Right markers around garbage: the parsers behind them must refuse it, not crash.
        #[test]
        fn import_never_panics_inside_pem_markers(
            kind in prop::sample::select(vec!["OPENSSH PRIVATE KEY", "RSA PRIVATE KEY", "PRIVATE KEY", "ENCRYPTED PRIVATE KEY"]),
            body in "[A-Za-z0-9+/=\\n]{0,400}",
        ) {
            let text = format!("-----BEGIN {kind}-----\n{body}\n-----END {kind}-----\n");
            prop_assert!(import(&text, "", "c").is_err());
        }
    }
}

/// Every kind signs as its own algorithm says, with a signature its public key accepts, and survives an export under a
/// passphrase.
#[test]
fn every_kind_of_key_signs_and_comes_back_from_an_export() {
    use signature::Verifier;
    for (kind, algorithm, label) in [
        (KeyGenType::Ed25519, "ssh-ed25519", "Ed25519"),
        (KeyGenType::PostQuantum, "ssh-mldsa44-ed25519", "Ed25519 + ML-DSA-44"),
        (KeyGenType::EcdsaP256, "ecdsa-sha2-nistp256", "ECDSA P-256"),
        (KeyGenType::EcdsaP384, "ecdsa-sha2-nistp384", "ECDSA P-384"),
        (KeyGenType::Rsa, "ssh-rsa", "RSA 2048"),
    ] {
        let data = generate(kind, 2048, "c").unwrap();
        assert_eq!(data.key_type, label);
        assert!(data.public_key.starts_with(&format!("{algorithm} ")), "{label}");
        let locked = export_private(&data, "segreto").unwrap();
        assert!(import(&locked, "sbagliata", "x").is_err(), "{label}");
        let back = import(&locked, "segreto", "x").unwrap();
        assert_eq!(back.fingerprint, data.fingerprint, "{label}");

        let key = PrivateKey::from_openssh(&back.private_key).unwrap();
        let blob = sign(&key, b"hello", FLAG_RSA_SHA2_512).unwrap();
        let signature = ssh_key::Signature::try_from(blob.as_slice()).unwrap();
        assert!(
            key.public_key().key_data().verify(b"hello", &signature).is_ok(),
            "{label}"
        );
        assert!(
            key.public_key().key_data().verify(b"hallo", &signature).is_err(),
            "{label}"
        );
    }
    assert_eq!(KeyGenType::ALL.len(), 5, "a new kind needs a line above");
}

/// Keys written by OpenSSH's own `ssh-keygen` (throwaway ones: they are also what the fuzzer starts from).
#[test]
fn keys_made_by_openssh_are_imported() {
    for (text, label) in [
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/ed25519-openssh"),
            "Ed25519",
        ),
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/rsa2048-openssh"),
            "RSA 2048",
        ),
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/ecdsa-p256-openssh"),
            "ECDSA P-256",
        ),
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/ecdsa-p384-openssh"),
            "ECDSA P-384",
        ),
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/ecdsa-p521-openssh"),
            "ECDSA P-521",
        ),
        (
            include_str!("../../../fuzz/seeds/ssh_key_import/mldsa44-ed25519-openssh"),
            "Ed25519 + ML-DSA-44",
        ),
    ] {
        let data = import(text, "", "c").unwrap();
        assert_eq!(data.key_type, label);
        let key = PrivateKey::from_openssh(&data.private_key).unwrap();
        assert!(sign(&key, b"hello", 0).is_ok(), "{label}");
    }
}

#[test]
fn a_post_quantum_signature_is_hedged_with_randomness() {
    let data = generate(KeyGenType::PostQuantum, 0, "c").unwrap();
    let key = PrivateKey::from_openssh(&data.private_key).unwrap();
    let mut rng = Counting {
        inner: SysRng,
        bytes: 0,
    };
    sign_with_rng(&key, b"hello", 0, &mut rng).unwrap();
    assert!(rng.bytes >= 32, "FIPS 204 asks for 32 random bytes, got {}", rng.bytes);
}

#[test]
fn a_key_that_cannot_be_used_says_why() {
    // the private half of a FIDO key is a handle that only the device can use
    let handle = ssh_key::private::SkEd25519::new(
        ssh_key::public::SkEd25519::new(ssh_key::public::Ed25519PublicKey([7; 32]), "ssh:"),
        1,
        vec![9; 32],
    )
    .unwrap();
    let text = PrivateKey::from(handle).to_openssh(LineEnding::LF).unwrap();
    assert!(import(&text, "", "c").unwrap_err().contains("FIDO"));
    // only the marker matters here, there is no key inside
    let kind = "EC PRIVATE KEY";
    let old = format!("-----BEGIN {kind}-----\nnone\n-----END {kind}-----\n");
    assert!(import(&old, "", "c").unwrap_err().contains("ssh-keygen -p"));
}

/// RFC 8410, section 10.3: the same key alone and with its public key after it (there with an attribute, left out here).
#[test]
fn an_ed25519_key_in_pkcs8_is_imported() {
    let pem = |der: &[u8]| {
        use base64::Engine;
        let body = base64::engine::general_purpose::STANDARD.encode(der);
        format!("-----BEGIN PRIVATE KEY-----\n{body}\n-----END PRIVATE KEY-----\n")
    };
    let seed = data_encoding::HEXLOWER
        .decode(b"d4ee72dbf913584ad5b6d8f1f769f8ad3afe7c28cbf1d4fbe097a88f44755842")
        .unwrap();
    let public = data_encoding::HEXLOWER
        .decode(b"19bf44096984cdfe8541bac167dc3b96c85086aa30b6b6cb0c5c38ad703166e1")
        .unwrap();
    let head = [0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
    let alone = [&head[..], &seed].concat();
    let d = import(&pem(&alone), "", "me").unwrap();
    assert_eq!(d.key_type, "Ed25519");
    let key = ssh_key::PublicKey::from_openssh(&d.public_key).unwrap();
    assert_eq!(key.key_data().ed25519().unwrap().0[..], public[..]);

    let mut both = [&alone[..], &[0x81, 0x21, 0], &public].concat();
    (both[1], both[4]) = (0x51, 1);
    assert_eq!(import(&pem(&both), "", "me").unwrap().public_key, d.public_key);
    // damaged: a public key that is not its own, a byte too many, one too few
    *both.last_mut().unwrap() ^= 1;
    assert!(import(&pem(&both), "", "").is_err());
    assert!(import(&pem(&[&alone[..], &[0]].concat()), "", "").is_err());
    assert!(import(&pem(&alone[..47]), "", "").is_err());
}
