//! Making a passkey and signing with one: WebAuthn's client data, authenticator data and attestation object.
//!
//! The client data is written here, from the origin the browser reported, and not by the page or the extension: it is
//! what makes a signature useless on any other site.

use super::encode;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

// the flags of the authenticator data (section 6.1)
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
/// The key can be backed up, and is: it lives in a vault that can be copied.
const BACKED_UP: u8 = 0x08 | 0x10;
const HAS_KEY: u8 = 0x40;

/// What both ceremonies start from.
pub struct Ceremony<'a> {
    pub rp_id: &'a str,
    /// The page's origin, as the browser reports it.
    pub origin: &'a str,
    pub challenge: &'a [u8],
    /// The person typed the master password for this very request.
    pub verified: bool,
}

/// A new key pair, and what the site is told about it.
pub struct Created {
    /// The random name of the new passkey.
    pub id: [u8; 32],
    pub private_key: Zeroizing<[u8; 32]>,
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub attestation: Vec<u8>,
    /// The public key as a SubjectPublicKeyInfo.
    pub public_key: Vec<u8>,
}

/// The proof that the holder of a passkey is here now.
pub struct Signed {
    pub client_data: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    /// DER.
    pub signature: Vec<u8>,
}

impl Ceremony<'_> {
    /// Section 5.8.1.1: the members in this order, with nothing between them, so that a site may compare the text.
    fn client_data(&self, kind: &str) -> Vec<u8> {
        let origin = serde_json::Value::from(self.origin);
        let challenge = encode(self.challenge);
        format!(r#"{{"type":"webauthn.{kind}","challenge":"{challenge}","origin":{origin},"crossOrigin":false}}"#)
            .into_bytes()
    }

    fn authenticator_data(&self, more: u8) -> Vec<u8> {
        let verified = if self.verified { USER_VERIFIED } else { 0 };
        let mut data = Sha256::digest(self.rp_id.as_bytes()).to_vec();
        data.push(USER_PRESENT | BACKED_UP | verified | more);
        // the counter: always 0, which means there is none. Copies of the vault could not agree on one
        data.extend([0; 4]);
        data
    }

    /// Make a passkey.
    pub fn create(&self) -> Created {
        let (key, private_key) = loop {
            let mut bytes = Zeroizing::new([0u8; 32]);
            crate::crypto::random::fill(&mut *bytes);
            // zero, or past the order of the curve: about once in 2^32
            if let Ok(key) = SigningKey::from_slice(&*bytes) {
                break (key, bytes);
            }
        };
        let mut id = [0u8; 32];
        crate::crypto::random::fill(&mut id);
        self.describe(&key, private_key, id)
    }

    /// The rest of `create`, with nothing random in it.
    pub(super) fn describe(&self, key: &SigningKey, private_key: Zeroizing<[u8; 32]>, id: [u8; 32]) -> Created {
        let point = key.verifying_key().to_sec1_point(false);
        // 0x04, then x and y, 32 bytes each
        let point = point.as_bytes();
        let (x, y) = (&point[1..33], &point[33..65]);

        let mut authenticator_data = self.authenticator_data(HAS_KEY);
        authenticator_data.extend([0; 16]);
        authenticator_data.extend((id.len() as u16).to_be_bytes());
        authenticator_data.extend(id);
        // COSE: {1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}
        authenticator_data.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        authenticator_data.extend(x);
        authenticator_data.extend([0x22, 0x58, 0x20]);
        authenticator_data.extend(y);

        // CBOR: {"fmt": "none", "attStmt": {}, "authData": bytes}
        let mut attestation = vec![0xa3];
        for part in ["fmt", "none", "attStmt"] {
            attestation.push(0x60 | part.len() as u8);
            attestation.extend(part.as_bytes());
        }
        attestation.push(0xa0);
        attestation.push(0x68);
        attestation.extend(b"authData");
        attestation.push(0x58);
        // 164 bytes: the parts above all have a fixed length
        attestation.push(authenticator_data.len() as u8);
        attestation.extend(&authenticator_data);

        // the same key as an X.509 SubjectPublicKeyInfo: a fixed head for "EC, P-256", then the point
        let mut public_key = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
            0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        public_key.extend(point);
        Created {
            id,
            private_key,
            client_data: self.client_data("create"),
            authenticator_data,
            attestation,
            public_key,
        }
    }

    /// Sign in with a passkey. `None` when `private_key` is not a key.
    pub fn sign(&self, private_key: &[u8]) -> Option<Signed> {
        let key = SigningKey::from_slice(private_key).ok()?;
        let client_data = self.client_data("get");
        let authenticator_data = self.authenticator_data(0);
        let signed = [&authenticator_data[..], &Sha256::digest(&client_data)].concat();
        let signature: Signature = key.try_sign(&signed).ok()?;
        Some(Signed {
            client_data,
            authenticator_data,
            signature: signature.to_der().as_bytes().to_vec(),
        })
    }
}
