//! The vault domain: items, vaults, settings, and the encrypted file they live in.
//!
//! Nothing here depends on the user interface.

pub mod backup;
pub mod csv;
mod data;
mod device_key;
mod item;
pub mod lock;
pub mod password;
mod revision;
mod session;
mod settings;
mod storage;

pub use data::{ACTIVITY_KEEP, ActivityEntry, RecoveryInfo, VaultData, VaultInfo, outcome};
pub use device_key::{Location, device_key_location, device_secret_key, forget_device_key};
pub use item::{Category, Field, FieldKind, Item, Known, SshData, known, short_fp};
pub use session::Session;
pub use settings::{ApprovalDuration, AuthModel, CLIPBOARD_CLEAR_SECS, KeyGenType, Settings};
pub use storage::{data_dir, stored_account_id_here, stored_account_name, vault_exists, write_private};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
