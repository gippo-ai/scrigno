//! The vault domain: items, vaults, settings, and the encrypted file they live in.
//!
//! Nothing here depends on the user interface.

mod attachment;
pub mod backup;
mod changes;
pub mod csv;
mod data;
mod device_key;
mod item;
pub mod lock;
mod merge;
mod passkey;
pub mod password;
mod revision;
mod session;
mod settings;
pub(crate) mod storage;
mod template;

pub use attachment::{Attachment, MAX_FILE, MAX_TOTAL, free_name, safe_name};
pub use changes::Removed;
pub use data::{ACTIVITY_KEEP, ActivityEntry, RecoveryInfo, VaultData, VaultInfo, outcome};
pub use device_key::{Location, device_key_hint};
pub use item::{Category, Field, FieldKind, HISTORY, Item, SshData, SshServer, short_fp};
pub use merge::Merged;
pub use passkey::Passkey;
pub use session::{Copy, Keep, NewLogin, Session, no_room, too_large};
pub use settings::{ApprovalDuration, AuthModel, CAPTURE_PROTECTION, CLIPBOARD_CLEAR_SECS, KeyGenType, Settings};
pub use storage::{
    data_dir, read_file, stored_account_id_here, stored_account_name, vault_exists, write_private, write_private_bytes,
    written_by_newer_version,
};
pub use template::{Known, known};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
