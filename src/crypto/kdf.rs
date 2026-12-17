//! Turning the master password and the Secret Key into the 32-byte unlock key.
//!
//! Format 2 (current): Argon2id (memory-hard, so GPUs and ASICs gain little) over the password, the
//! Secret Key through HKDF, and both joined by one more HKDF so neither secret alone determines the key.
//! Format 1 (legacy, read-only for migration): PBKDF2-HMAC-SHA256 with the two halves XOR-ed.

use super::secret_key::SECRET_KEY_VERSION;
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use hkdf::Hkdf;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

/// Name of the current derivation.
pub const KDF_ARGON2ID: &str = "argon2id";
/// Name of the legacy derivation (format 1), as the original labels it.
pub const KDF_PBKDF2: &str = "PBES2g-HS256";
/// Argon2id cost for new vaults: RFC 9106 low-memory profile, 64 MiB, 3 passes, 4 lanes.
pub const ARGON2_MEMORY_KIB: u32 = 64 * 1024;
pub const ARGON2_PASSES: u32 = 3;
pub const ARGON2_LANES: u32 = 4;
/// Random salt length in bytes.
pub const SALT_LEN: usize = 16;

/// Bounds a file's KDF parameters must respect. The floor stops a tampered or downgraded file from
/// making guessing cheap; the ceiling stops a hostile file from exhausting memory or time.
const ARGON2_MEMORY_RANGE: std::ops::RangeInclusive<u32> = 19 * 1024..=1024 * 1024;
const ARGON2_PASSES_RANGE: std::ops::RangeInclusive<u32> = 2..=16;
const ARGON2_LANES_RANGE: std::ops::RangeInclusive<u32> = 1..=16;
const PBKDF2_ROUNDS_RANGE: std::ops::RangeInclusive<u32> = 100_000..=10_000_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct KdfParams {
    pub alg: String,
    /// Argon2 passes, or PBKDF2 rounds for the legacy algorithm.
    pub iterations: u32,
    /// Argon2 memory in KiB (absent in format 1 files).
    #[serde(default)]
    pub memory_kib: u32,
    /// Argon2 parallel lanes (absent in format 1 files).
    #[serde(default)]
    pub lanes: u32,
    pub salt: String,
}

fn bad_salt() -> &'static str {
    t!("Invalid vault salt", "Salt dell'archivio non valido")
}

impl KdfParams {
    /// Fresh parameters and a new random salt, at the current cost.
    pub fn fresh() -> Self {
        Self {
            alg: KDF_ARGON2ID.into(),
            iterations: ARGON2_PASSES,
            memory_kib: ARGON2_MEMORY_KIB,
            lanes: ARGON2_LANES,
            salt: random_salt(),
        }
    }

    /// Legacy parameters, only to build format 1 files in migration tests.
    #[cfg(test)]
    pub fn legacy() -> Self {
        Self {
            alg: KDF_PBKDF2.into(),
            iterations: 650_000,
            memory_kib: 0,
            lanes: 0,
            salt: random_salt(),
        }
    }

    pub fn is_legacy(&self) -> bool {
        self.alg == KDF_PBKDF2
    }

    /// Rejects an unknown algorithm, a malformed salt and costs outside the accepted bounds.
    pub fn validate(&self) -> Result<(), String> {
        if self.salt.len() > 88 {
            return Err(bad_salt().into());
        }
        let salt = B64.decode(&self.salt).map_err(|_| bad_salt())?;
        if !(SALT_LEN..=64).contains(&salt.len()) {
            return Err(bad_salt().into());
        }
        let ok = match self.alg.as_str() {
            KDF_ARGON2ID => {
                ARGON2_MEMORY_RANGE.contains(&self.memory_kib)
                    && ARGON2_PASSES_RANGE.contains(&self.iterations)
                    && ARGON2_LANES_RANGE.contains(&self.lanes)
            }
            KDF_PBKDF2 => PBKDF2_ROUNDS_RANGE.contains(&self.iterations),
            _ => {
                return Err(t!(
                    "Unsupported key derivation algorithm",
                    "Algoritmo di derivazione non supportato"
                )
                .into());
            }
        };
        if ok {
            Ok(())
        } else {
            Err(t!(
                "Key derivation parameters outside the accepted bounds",
                "Parametri di derivazione fuori dai limiti accettati"
            )
            .into())
        }
    }
}

fn random_salt() -> String {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    B64.encode(salt)
}

/// The master password as typed, normalised (NFKD, outer whitespace trimmed) so the same password
/// derives the same key on every platform and keyboard.
fn normalized(password: &str) -> Zeroizing<String> {
    Zeroizing::new(password.trim().nfkd().collect())
}

fn hkdf32(salt: &[u8], ikm: &[u8], info: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, &mut *out)
        .expect("hkdf output length");
    out
}

/// Derive the 32-byte unlock key from both secrets, with the algorithm the parameters name.
/// `secret_key_norm` must come from `normalize_secret_key`.
pub fn derive_unlock_key(
    password: &str,
    secret_key_norm: &str,
    account_name: &str,
    kdf: &KdfParams,
) -> Result<Zeroizing<[u8; 32]>, String> {
    kdf.validate()?;
    let salt = B64.decode(&kdf.salt).map_err(|_| bad_salt())?;
    let account_lc = account_name.trim().to_lowercase();
    let account_id = secret_key_norm
        .get(2..8)
        .ok_or(t!("Invalid Secret Key", "Secret Key non valida"))?;
    let pw = normalized(password);
    if kdf.is_legacy() {
        Ok(legacy_key(&pw, secret_key_norm, account_id, &account_lc, &salt, kdf))
    } else {
        argon2id_key(&pw, secret_key_norm, account_id, &account_lc, &salt, kdf)
    }
}

/// Format 2: key = HKDF(argon2id(password) || HKDF(secret key)).
fn argon2id_key(
    pw: &str,
    secret_key_norm: &str,
    account_id: &str,
    account_lc: &str,
    salt: &[u8],
    kdf: &KdfParams,
) -> Result<Zeroizing<[u8; 32]>, String> {
    // salt bound to the account, so the same password on two accounts never shares a derivation
    let salt2 = hkdf32(account_lc.as_bytes(), salt, b"scrigno/v2/password-salt");
    let params = Params::new(kdf.memory_kib, kdf.iterations, kdf.lanes, Some(32))
        .map_err(|e| tf!("KDF parameters: {e}", "Parametri KDF: {e}"))?;
    let mut km = Zeroizing::new([0u8; 32]);
    // The file chooses the cost within our limits. Handle allocation failure before hashing.
    let mut blocks = Zeroizing::new(Vec::new());
    blocks.try_reserve_exact(params.block_count()).map_err(|_| {
        t!(
            "Insufficient memory for key derivation",
            "Memoria insufficiente per derivare la chiave"
        )
    })?;
    blocks.resize(params.block_count(), argon2::Block::default());
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(pw.as_bytes(), &*salt2, &mut *km, &mut *blocks)
        .map_err(|e| {
            tf!(
                "Key derivation failed: {e}",
                "Derivazione della chiave non riuscita: {e}"
            )
        })?;

    let ka = hkdf32(
        account_id.as_bytes(),
        secret_key_norm.as_bytes(),
        b"scrigno/v2/secret-key",
    );
    let mut joined = Zeroizing::new([0u8; 64]);
    joined[..32].copy_from_slice(&*km);
    joined[32..].copy_from_slice(&*ka);
    Ok(hkdf32(b"scrigno/v2/unlock", &*joined, b"unlock-key"))
}

/// Format 1:
/// k_m = PBKDF2-HMAC-SHA256(password, HKDF(salt, account), rounds), k_a = HKDF(secret key), key = k_m XOR k_a.
fn legacy_key(
    pw: &str,
    secret_key_norm: &str,
    account_id: &str,
    account_lc: &str,
    salt: &[u8],
    kdf: &KdfParams,
) -> Zeroizing<[u8; 32]> {
    let mut salt2 = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(account_lc.as_bytes()), salt)
        .expand(kdf.alg.as_bytes(), &mut *salt2)
        .expect("hkdf");
    let mut km = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<Sha256>(pw.as_bytes(), &*salt2, kdf.iterations, &mut *km);
    let mut ka = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(account_id.as_bytes()), secret_key_norm.as_bytes())
        .expand(SECRET_KEY_VERSION.as_bytes(), &mut *ka)
        .expect("hkdf");
    let mut out = Zeroizing::new([0u8; 32]);
    for i in 0..32 {
        out[i] = km[i] ^ ka[i];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{new_account_id, new_secret_key, normalize_secret_key};

    fn sk() -> String {
        normalize_secret_key(&new_secret_key(&new_account_id())).unwrap()
    }

    #[test]
    fn argon2id_is_deterministic_and_depends_on_every_input() {
        let kdf = KdfParams::fresh();
        let s = sk();
        let base = derive_unlock_key("password lunga", &s, "a@x.it", &kdf).unwrap();
        assert_eq!(*base, *derive_unlock_key("password lunga", &s, "a@x.it", &kdf).unwrap());
        // normalisation: outer whitespace and Unicode forms do not matter, the account is case-insensitive
        assert_eq!(
            *base,
            *derive_unlock_key("  password lunga ", &s, " A@X.it", &kdf).unwrap()
        );
        assert_ne!(*base, *derive_unlock_key("password lungo", &s, "a@x.it", &kdf).unwrap());
        assert_ne!(
            *base,
            *derive_unlock_key("password lunga", &sk(), "a@x.it", &kdf).unwrap()
        );
        assert_ne!(*base, *derive_unlock_key("password lunga", &s, "b@x.it", &kdf).unwrap());
        assert_ne!(
            *base,
            *derive_unlock_key("password lunga", &s, "a@x.it", &KdfParams::fresh()).unwrap()
        );
        let mut costlier = kdf.clone();
        costlier.iterations += 1;
        assert_ne!(
            *base,
            *derive_unlock_key("password lunga", &s, "a@x.it", &costlier).unwrap()
        );
    }

    #[test]
    fn unicode_forms_of_the_same_password_agree() {
        let kdf = KdfParams::fresh();
        let s = sk();
        // "è" precomposed (U+00E8) versus "e" + combining grave (U+0065 U+0300)
        let a = derive_unlock_key("perch\u{e8} s\u{ec}", &s, "a@x.it", &kdf).unwrap();
        let b = derive_unlock_key("perche\u{300} si\u{300}", &s, "a@x.it", &kdf).unwrap();
        assert_eq!(*a, *b);
    }

    #[test]
    fn legacy_derivation_is_still_readable() {
        let kdf = KdfParams::legacy();
        assert!(kdf.is_legacy());
        let s = sk();
        let k = derive_unlock_key("vecchia", &s, "a@x.it", &kdf).unwrap();
        assert_eq!(*k, *derive_unlock_key("vecchia", &s, "a@x.it", &kdf).unwrap());
        assert_ne!(
            *k,
            *derive_unlock_key("vecchia", &s, "a@x.it", &KdfParams::fresh()).unwrap()
        );
    }

    #[test]
    fn out_of_bounds_parameters_are_refused() {
        let s = sk();
        for tweak in [
            |k: &mut KdfParams| k.memory_kib = 1024,     // far below the floor
            |k: &mut KdfParams| k.memory_kib = u32::MAX, // would exhaust memory
            |k: &mut KdfParams| k.iterations = 1,        // a single pass
            |k: &mut KdfParams| k.iterations = 0,
            |k: &mut KdfParams| k.lanes = 0,
            |k: &mut KdfParams| k.lanes = 1000,
            |k: &mut KdfParams| k.alg = "md5".into(),
            |k: &mut KdfParams| k.salt = "AAAA".into(), // 3 bytes
            |k: &mut KdfParams| k.salt = "not base64!".into(),
        ] {
            let mut kdf = KdfParams::fresh();
            tweak(&mut kdf);
            assert!(derive_unlock_key("x", &s, "a@x.it", &kdf).is_err());
        }
        let mut weak_legacy = KdfParams::legacy();
        weak_legacy.iterations = 1;
        assert!(derive_unlock_key("x", &s, "a@x.it", &weak_legacy).is_err());
    }
}
