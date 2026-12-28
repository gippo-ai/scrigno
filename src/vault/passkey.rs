//! A passkey as the vault keeps it, inside the login it belongs to.

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Bytes are kept as base64url text, the way WebAuthn writes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Passkey {
    /// The credential's identifier, random.
    pub id: String,
    /// The site it signs in to, a domain.
    pub rp_id: String,
    /// What the site calls the account. Not a secret, and not a name a person would know.
    pub user_handle: String,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub display_name: String,
    /// The private half, a number of 32 bytes. Never shown or given to the command line; `export` alone writes it out.
    pub private_key: String,
    pub created: i64,
    /// A newer one was made for the same account. It is kept, and offered after the newer one, because the site may have
    /// failed to record that.
    #[serde(default)]
    pub replaced: bool,
}

impl Passkey {
    /// The account's name, as far as the site gave one.
    pub fn account(&self) -> &str {
        if self.user_name.is_empty() {
            &self.display_name
        } else {
            &self.user_name
        }
    }

    /// Whether the two are for the same account of the same site, so that the newer takes the other's place.
    pub fn same_account(&self, other: &Passkey) -> bool {
        self.rp_id == other.rp_id && self.user_handle == other.user_handle
    }

    /// The site and the account, which two passkeys for the same account share.
    pub fn of_account(&self) -> (String, String) {
        (self.rp_id.clone(), self.user_handle.clone())
    }
}
