//! SSH key creation, import, export and signing.

use crate::vault::{KeyGenType, SshData};
use rand::rngs::OsRng;
use ssh_encoding::Encode;
use ssh_key::private::{KeypairData, RsaKeypair};
use ssh_key::{Algorithm, HashAlg, LineEnding, PrivateKey};

/// RSA sizes offered and accepted (strings "RSA <2048-bit" / "RSA >4096-bit" mark the rest unsupported).
pub const RSA_SIZES: [u32; 3] = [2048, 3072, 4096];
pub const RSA_MIN: usize = 2048;
pub const RSA_MAX: usize = 4096;

pub fn type_label(k: &PrivateKey) -> String {
    match k.key_data() {
        KeypairData::Ed25519(_) => "Ed25519".into(),
        KeypairData::Rsa(r) => format!("RSA {}", rsa_bits(r)),
        other => other.algorithm().map(|a| a.to_string()).unwrap_or_else(|_| "?".into()),
    }
}

/// The exact size of the modulus in bits (a standard 2048-bit key has its top bit set, so it reads 2048). Never
/// rounded: the minimum-size checks rely on it, and a 2040-bit key is not a 2048-bit one.
fn rsa_bits(r: &RsaKeypair) -> usize {
    let Some(bytes) = r.public.n.as_positive_bytes() else {
        return 0;
    };
    let Some(first) = bytes.first() else { return 0 };
    bytes.len() * 8 - first.leading_zeros() as usize
}

pub fn ssh_data(k: &PrivateKey) -> Result<SshData, String> {
    let private_key = k.to_openssh(LineEnding::LF).map_err(|e| e.to_string())?.to_string();
    let public_key = k.public_key().to_openssh().map_err(|e| e.to_string())?;
    let fingerprint = k.fingerprint(HashAlg::Sha256).to_string();
    Ok(SshData {
        private_key,
        public_key,
        fingerprint,
        key_type: type_label(k),
        confirm_each_use: false,
    })
}

pub fn generate(kind: KeyGenType, rsa_bits: u32, comment: &str) -> Result<SshData, String> {
    let mut key = match kind {
        KeyGenType::Ed25519 => PrivateKey::random(&mut OsRng, Algorithm::Ed25519).map_err(|e| e.to_string())?,
        KeyGenType::Rsa => {
            let bits = rsa_bits.clamp(RSA_MIN as u32, RSA_MAX as u32) as usize;
            let kp = RsaKeypair::random(&mut OsRng, bits).map_err(|e| e.to_string())?;
            PrivateKey::from(kp)
        }
    };
    key.set_comment(comment);
    ssh_data(&key)
}

/// Import an OpenSSH, PKCS#8 or PKCS#1 private key, decrypting it with a passphrase if needed.
pub fn import(text: &str, passphrase: &str, comment: &str) -> Result<SshData, String> {
    let text = text.trim();
    let key = if text.contains("BEGIN OPENSSH PRIVATE KEY") {
        let k = PrivateKey::from_openssh(text)
            .map_err(|e| tf!("Cannot read the key: {e}", "Impossibile leggere la chiave: {e}"))?;
        if k.is_encrypted() {
            if passphrase.is_empty() {
                return Err(t!(
                    "This key is protected: enter its passphrase",
                    "Questa chiave è protetta: inserisci la passphrase"
                )
                .into());
            }
            k.decrypt(passphrase)
                .map_err(|_| t!("Wrong passphrase", "Passphrase errata").to_string())?
        } else {
            k
        }
    } else if text.contains("BEGIN RSA PRIVATE KEY") || text.contains("BEGIN PRIVATE KEY") {
        use rsa::pkcs1::DecodeRsaPrivateKey;
        use rsa::pkcs8::DecodePrivateKey;
        let r = rsa::RsaPrivateKey::from_pkcs1_pem(text)
            .or_else(|_| rsa::RsaPrivateKey::from_pkcs8_pem(text))
            .map_err(|_| {
                t!(
                    "Unsupported format: only RSA in PKCS#1/PKCS#8, or OpenSSH",
                    "Formato non supportato: solo RSA in PKCS#1/PKCS#8, oppure OpenSSH"
                )
                .to_string()
            })?;
        PrivateKey::from(RsaKeypair::try_from(r).map_err(|e| e.to_string())?)
    } else if text.contains("ENCRYPTED PRIVATE KEY") {
        return Err(t!(
            "Encrypted PKCS#8 keys are not supported: convert it to OpenSSH format",
            "Le chiavi PKCS#8 cifrate non sono supportate: convertila in formato OpenSSH"
        )
        .into());
    } else {
        return Err(t!(
            "This does not look like an SSH private key",
            "Non sembra una chiave privata SSH"
        )
        .into());
    };
    match key.key_data() {
        KeypairData::Ed25519(_) => {}
        KeypairData::Rsa(r) => {
            let b = rsa_bits(r);
            if b < RSA_MIN {
                return Err(tf!(
                    "{b}-bit RSA key not supported (minimum {RSA_MIN})",
                    "Chiave RSA a {b} bit non supportata (minimo {RSA_MIN})"
                ));
            }
            if b > RSA_MAX {
                return Err(tf!(
                    "{b}-bit RSA key not supported (maximum {RSA_MAX})",
                    "Chiave RSA a {b} bit non supportata (massimo {RSA_MAX})"
                ));
            }
        }
        _ => {
            return Err(t!(
                "Unsupported key type: use Ed25519 or RSA",
                "Tipo di chiave non supportato: usa Ed25519 o RSA"
            )
            .into());
        }
    }
    let mut key = key;
    if key.comment().is_empty() {
        key.set_comment(comment);
    }
    ssh_data(&key)
}

/// Our own RSA conversion: ssh-key 0.6.7's TryFrom passes p twice instead of p and q.
fn to_rsa(r: &RsaKeypair) -> Result<rsa::RsaPrivateKey, String> {
    let big = |m: &ssh_key::Mpint| {
        m.as_positive_bytes()
            .map(rsa::BigUint::from_bytes_be)
            .ok_or_else(|| t!("invalid RSA key", "chiave RSA non valida").to_string())
    };
    let mut k = rsa::RsaPrivateKey::from_components(
        big(&r.public.n)?,
        big(&r.public.e)?,
        big(&r.private.d)?,
        vec![big(&r.private.p)?, big(&r.private.q)?],
    )
    .map_err(|e| e.to_string())?;
    k.precompute().map_err(|e| e.to_string())?;
    Ok(k)
}

/// Export the private key, encrypted with a passphrase when one is given.
pub fn export_private(data: &SshData, passphrase: &str) -> Result<String, String> {
    let k = PrivateKey::from_openssh(&data.private_key).map_err(|e| e.to_string())?;
    if passphrase.is_empty() {
        return Ok(data.private_key.clone());
    }
    let enc = k.encrypt(&mut OsRng, passphrase).map_err(|e| e.to_string())?;
    Ok(enc.to_openssh(LineEnding::LF).map_err(|e| e.to_string())?.to_string())
}

pub fn export_pkcs8(data: &SshData) -> Result<String, String> {
    use rsa::pkcs8::EncodePrivateKey;
    let k = PrivateKey::from_openssh(&data.private_key).map_err(|e| e.to_string())?;
    match k.key_data() {
        KeypairData::Rsa(r) => {
            let pk = to_rsa(r)?;
            Ok(pk
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .map_err(|e| e.to_string())?
                .to_string())
        }
        _ => Err(t!(
            "PKCS#8 is only available for RSA keys in this version",
            "PKCS#8 disponibile solo per chiavi RSA in questa versione"
        )
        .into()),
    }
}

/// The wire-format public key blob the SSH agent protocol uses.
pub fn public_blob(k: &PrivateKey) -> Vec<u8> {
    let mut v = Vec::new();
    let _ = k.public_key().key_data().encode(&mut v);
    v
}

/// SSH_AGENT_RSA_SHA2_256 / _512 flags.
#[cfg_attr(not(unix), allow(dead_code, reason = "used by the Unix-only SSH agent"))]
pub const FLAG_RSA_SHA2_256: u32 = 2;
#[cfg_attr(not(unix), allow(dead_code, reason = "used by the Unix-only SSH agent"))]
pub const FLAG_RSA_SHA2_512: u32 = 4;

/// Sign data for the agent; returns the encoded signature blob.
#[cfg_attr(not(unix), allow(dead_code, reason = "used by the Unix-only SSH agent"))]
pub fn sign(k: &PrivateKey, data: &[u8], flags: u32) -> Result<Vec<u8>, String> {
    sign_with_rng(k, data, flags, &mut OsRng)
}

/// `sign` with the source of randomness given. RSA signatures are blinded with it: the private exponentiation then works on
/// a random value instead of one the requester controls, so timing many signatures of chosen data (a program with a standing
/// approval may ask for as many as it likes) reveals nothing about the key. The plain `Signer::try_sign` of the `rsa` crate
/// passes no randomness and so does not blind.
pub(crate) fn sign_with_rng(
    k: &PrivateKey,
    data: &[u8],
    flags: u32,
    rng: &mut impl rsa::rand_core::CryptoRngCore,
) -> Result<Vec<u8>, String> {
    use signature::{RandomizedSigner, Signer};
    let sig: ssh_key::Signature = match k.key_data() {
        KeypairData::Rsa(r) => {
            // flag 4 -> SHA-512, flag 2 -> SHA-256, no flag -> legacy ssh-rsa/SHA-1 (RFC 8332, draft-miller-ssh-agent)
            let (name, bytes): (&str, Vec<u8>) = if flags & FLAG_RSA_SHA2_512 != 0 {
                let sk = rsa::pkcs1v15::SigningKey::<sha2::Sha512>::new(to_rsa(r)?);
                let s: rsa::pkcs1v15::Signature = sk.try_sign_with_rng(rng, data).map_err(|e| e.to_string())?;
                ("rsa-sha2-512", Box::<[u8]>::from(s).to_vec())
            } else if flags & FLAG_RSA_SHA2_256 != 0 {
                let sk = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(to_rsa(r)?);
                let s: rsa::pkcs1v15::Signature = sk.try_sign_with_rng(rng, data).map_err(|e| e.to_string())?;
                ("rsa-sha2-256", Box::<[u8]>::from(s).to_vec())
            } else {
                let sk = rsa::pkcs1v15::SigningKey::<sha1::Sha1>::new(to_rsa(r)?);
                let s: rsa::pkcs1v15::Signature = sk.try_sign_with_rng(rng, data).map_err(|e| e.to_string())?;
                ("ssh-rsa", Box::<[u8]>::from(s).to_vec())
            };
            // SSH signature blob: string(algorithm name) + string(signature)
            let mut v = Vec::with_capacity(bytes.len() + 24);
            for part in [name.as_bytes(), bytes.as_slice()] {
                v.extend_from_slice(&(part.len() as u32).to_be_bytes());
                v.extend_from_slice(part);
            }
            return Ok(v);
        }
        _ => k.try_sign(data).map_err(|e| e.to_string())?,
    };
    let mut v = Vec::new();
    sig.encode(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

#[cfg(test)]
mod tests {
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
        let short = rsa::RsaPrivateKey::new(&mut OsRng, 2040).unwrap();
        let short = RsaKeypair::try_from(short).unwrap();
        assert_eq!(rsa_bits(&short), 2040, "not rounded up to 2048");
        let pem = PrivateKey::from(short).to_openssh(LineEnding::LF).unwrap();
        assert!(import(&pem, "", "x").is_err(), "below the 2048-bit minimum");
        let normal = RsaKeypair::try_from(rsa::RsaPrivateKey::new(&mut OsRng, 2048).unwrap()).unwrap();
        assert_eq!(rsa_bits(&normal), 2048);
    }

    /// An RNG that counts the bytes asked of it, to see whether a signature drew any randomness at all.
    struct Counting {
        inner: OsRng,
        bytes: usize,
    }

    impl rand::RngCore for Counting {
        fn next_u32(&mut self) -> u32 {
            self.bytes += 4;
            self.inner.next_u32()
        }
        fn next_u64(&mut self) -> u64 {
            self.bytes += 8;
            self.inner.next_u64()
        }
        fn fill_bytes(&mut self, dest: &mut [u8]) {
            self.bytes += dest.len();
            self.inner.fill_bytes(dest)
        }
        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand::Error> {
            self.bytes += dest.len();
            self.inner.try_fill_bytes(dest)
        }
    }
    impl rand::CryptoRng for Counting {}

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
            let mut rng = Counting { inner: OsRng, bytes: 0 };
            let blob = sign_with_rng(&k, b"dati scelti da chi chiede", flags, &mut rng).unwrap();
            assert!(
                rng.bytes > 0,
                "{name}: no randomness was drawn, so the exponentiation was not blinded"
            );
            assert_eq!(&blob[4..4 + name.len()], name.as_bytes());
        }
        // blinding changes how the signature is computed, not what it is: it verifies as before
        let blob = sign_with_rng(&k, b"hello", FLAG_RSA_SHA2_256, &mut OsRng).unwrap();
        let sig = rsa::pkcs1v15::Signature::try_from(&blob[4 + 12 + 4..]).unwrap();
        let vk = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(
            to_rsa(k.key_data().rsa().unwrap()).unwrap().to_public_key(),
        );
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
}
