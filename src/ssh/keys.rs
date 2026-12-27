//! SSH key creation, import, export and signing.

use crate::vault::{KeyGenType, SshData};
use base64::Engine;
use getrandom::SysRng;
use rsa::rand_core::UnwrapErr;
use rsa::sha2;
use ssh_encoding::Encode;
use ssh_key::private::{Ed25519Keypair, KeypairData, RsaKeypair};
use ssh_key::{Algorithm, EcdsaCurve, HashAlg, LineEnding, PrivateKey};
use zeroize::Zeroizing;

/// RSA sizes offered and accepted (strings "RSA <2048-bit" / "RSA >4096-bit" mark the rest unsupported).
pub const RSA_SIZES: [u32; 3] = [2048, 3072, 4096];
pub const RSA_MIN: usize = 2048;
pub const RSA_MAX: usize = 4096;
/// The most bcrypt-pbkdf rounds an encrypted key may ask for. `ssh-keygen` writes 16 and `-a 100` is the usual advice;
/// a round costs about 5 ms, and a file may ask for a million, which would keep the window frozen for minutes.
const MAX_KDF_ROUNDS: u32 = 256;

pub fn type_label(k: &PrivateKey) -> String {
    match k.key_data() {
        KeypairData::Ed25519(_) => "Ed25519".into(),
        KeypairData::Rsa(r) => format!("RSA {}", rsa_bits(r)),
        KeypairData::MlDsa44Ed25519(_) => "Ed25519 + ML-DSA-44".into(),
        KeypairData::Ecdsa(pair) => match pair.curve() {
            EcdsaCurve::NistP256 => "ECDSA P-256".into(),
            EcdsaCurve::NistP384 => "ECDSA P-384".into(),
            EcdsaCurve::NistP521 => "ECDSA P-521".into(),
        },
        other => other.algorithm().map(|a| a.to_string()).unwrap_or_else(|_| "?".into()),
    }
}

/// The exact size of the modulus in bits (a standard 2048-bit key has its top bit set, so it reads 2048). Never
/// rounded: the minimum-size checks rely on it, and a 2040-bit key is not a 2048-bit one.
fn rsa_bits(r: &RsaKeypair) -> usize {
    let bytes = r.public().n().as_bytes();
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
        servers: vec![],
    })
}

pub fn generate(kind: KeyGenType, rsa_bits: u32, comment: &str) -> Result<SshData, String> {
    let of = |algorithm| PrivateKey::random(&mut UnwrapErr(SysRng), algorithm).map_err(|e| e.to_string());
    let ecdsa = |curve| of(Algorithm::Ecdsa { curve });
    let mut key = match kind {
        KeyGenType::Ed25519 => of(Algorithm::Ed25519)?,
        KeyGenType::PostQuantum => of(Algorithm::MlDsa44Ed25519)?,
        KeyGenType::EcdsaP256 => ecdsa(EcdsaCurve::NistP256)?,
        KeyGenType::EcdsaP384 => ecdsa(EcdsaCurve::NistP384)?,
        KeyGenType::Rsa => {
            let bits = rsa_bits.clamp(RSA_MIN as u32, RSA_MAX as u32) as usize;
            let kp = RsaKeypair::random(&mut UnwrapErr(SysRng), bits).map_err(|e| e.to_string())?;
            PrivateKey::from(kp)
        }
    };
    key.set_comment(comment);
    ssh_data(&key)
}

/// The seed of an Ed25519 key in PKCS#8 (RFC 8410, section 7). Its DER has one form, with the public key after it or not,
/// so the bytes around the seed are compared as they are: anything else is not such a key.
fn pkcs8_ed25519(text: &str) -> Option<Zeroizing<[u8; 32]>> {
    const ALONE: [u8; 16] = [0x30, 0x2e, 2, 1, 0, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
    const WITH_PUBLIC: [u8; 16] = [0x30, 0x51, 2, 1, 1, 0x30, 5, 6, 3, 0x2b, 0x65, 0x70, 4, 0x22, 4, 0x20];
    const PUBLIC: [u8; 3] = [0x81, 0x21, 0];
    let body = text
        .trim()
        .strip_prefix("-----BEGIN PRIVATE KEY-----")?
        .strip_suffix("-----END PRIVATE KEY-----")?;
    let body: Zeroizing<String> = Zeroizing::new(body.split_whitespace().collect());
    let der = Zeroizing::new(base64::engine::general_purpose::STANDARD.decode(body.as_bytes()).ok()?);
    let (head, rest) = der.split_first_chunk::<16>()?;
    let (seed, after) = rest.split_first_chunk::<32>()?;
    let seed = Zeroizing::new(*seed);
    let good = match *head {
        ALONE => after.is_empty(),
        // the public key must be this seed's, or the file is damaged
        WITH_PUBLIC => after.strip_prefix(&PUBLIC) == Some(&Ed25519Keypair::from_seed(&seed).public.0[..]),
        _ => false,
    };
    good.then_some(seed)
}

/// Import an OpenSSH, PKCS#8 or PKCS#1 private key, decrypting it with a passphrase if needed.
pub fn import(text: &str, passphrase: &str, comment: &str) -> Result<SshData, String> {
    let text = text.trim();
    let key = if text.contains("BEGIN OPENSSH PRIVATE KEY") {
        let k = PrivateKey::from_openssh(text)
            .map_err(|e| tf!("Cannot read the key: {e}", "Impossibile leggere la chiave: {e}"))?;
        if k.is_encrypted() {
            if let ssh_key::Kdf::Bcrypt { rounds, .. } = k.kdf()
                && *rounds > MAX_KDF_ROUNDS
            {
                return Err(tf!(
                    "This key needs {rounds} rounds of key stretching to unlock, more than Scrigno accepts ({MAX_KDF_ROUNDS}). Re-encrypt it with `ssh-keygen -p -a 100` and import it again.",
                    "Questa chiave richiede {rounds} cicli di derivazione per essere sbloccata, più di quelli che Scrigno accetta ({MAX_KDF_ROUNDS}). Ricifrala con `ssh-keygen -p -a 100` e importala di nuovo."
                ));
            }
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
        if let Some(seed) = pkcs8_ed25519(text) {
            PrivateKey::from(Ed25519Keypair::from_seed(&seed))
        } else {
            let r = rsa::PrivateKey::from_pkcs1_pem(text)
                .or_else(|_| rsa::PrivateKey::from_pkcs8_pem(text))
                .map_err(|_| {
                    t!(
                        "Unsupported format: only RSA in PKCS#1/PKCS#8, Ed25519 in PKCS#8, or OpenSSH",
                        "Formato non supportato: solo RSA in PKCS#1/PKCS#8, Ed25519 in PKCS#8, oppure OpenSSH"
                    )
                    .to_string()
                })?;
            PrivateKey::from(RsaKeypair::try_from(r).map_err(|e| e.to_string())?)
        }
    } else if text.contains("ENCRYPTED PRIVATE KEY") {
        return Err(t!(
            "Encrypted PKCS#8 keys are not supported: convert it to OpenSSH format",
            "Le chiavi PKCS#8 cifrate non sono supportate: convertila in formato OpenSSH"
        )
        .into());
    } else if text.contains("BEGIN EC PRIVATE KEY") {
        return Err(t!(
            "This ECDSA key is in the old PEM format: convert a copy with `ssh-keygen -p -f <file>` and import that",
            "Questa chiave ECDSA è nel vecchio formato PEM: convertine una copia con `ssh-keygen -p -f <file>` e importa quella"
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
        KeypairData::Ed25519(_) | KeypairData::Ecdsa(_) | KeypairData::MlDsa44Ed25519(_) => {}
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
        KeypairData::SkEd25519(_) | KeypairData::SkEcdsaSha2NistP256(_) => {
            return Err(t!(
                "This key belongs to a FIDO security key: the secret is inside the device, so Scrigno cannot sign with it",
                "Questa chiave appartiene a un dispositivo FIDO: il segreto è dentro il dispositivo, quindi Scrigno non può usarla per firmare"
            )
            .into());
        }
        _ => {
            return Err(t!(
                "Unsupported key type: use Ed25519, ECDSA, RSA or ssh-mldsa44-ed25519",
                "Tipo di chiave non supportato: usa Ed25519, ECDSA, RSA o ssh-mldsa44-ed25519"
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

/// ssh-key 0.7 validates both primes through rsa's component conversion.
fn to_rsa(r: &RsaKeypair) -> Result<rsa::PrivateKey, String> {
    rsa::PrivateKey::try_from(r).map_err(|e| e.to_string())
}

/// Export the private key, encrypted with a passphrase when one is given.
pub fn export_private(data: &SshData, passphrase: &str) -> Result<String, String> {
    let k = PrivateKey::from_openssh(&data.private_key).map_err(|e| e.to_string())?;
    if passphrase.is_empty() {
        return Ok(data.private_key.clone());
    }
    let enc = k.encrypt(&mut SysRng, passphrase).map_err(|e| e.to_string())?;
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
pub const FLAG_RSA_SHA2_256: u32 = 2;
pub const FLAG_RSA_SHA2_512: u32 = 4;

/// Sign data for the agent; returns the encoded signature blob.
pub fn sign(k: &PrivateKey, data: &[u8], flags: u32) -> Result<Vec<u8>, String> {
    sign_with_rng(k, data, flags, &mut SysRng)
}

/// Pass OS randomness to RSA signing for blinding, and to ML-DSA signing as its hedged variant asks (FIPS 204,
/// section 3.4). Both reduce exposure to side channels. The tests check that randomness is consumed.
pub(crate) fn sign_with_rng(
    k: &PrivateKey,
    data: &[u8],
    flags: u32,
    rng: &mut impl rsa::rand_core::TryCryptoRng,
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
        KeypairData::MlDsa44Ed25519(pair) => pair.try_sign_with_rng(rng, data).map_err(|e| e.to_string())?,
        _ => k.try_sign(data).map_err(|e| e.to_string())?,
    };
    let mut v = Vec::new();
    sig.encode(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

#[cfg(test)]
mod tests;
