//! View state: where the person is and what they are in the middle of.

use super::secret::SecretText;
use crate::vault::{Category, Item, KeyGenType};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Clone, PartialEq)]
pub(super) enum Nav {
    /// The landing page: where things stand, and the way into everything else.
    Home,
    All,
    Favorites,
    Watchtower,
    Vault(String),
    Category(Category),
    Tag(String),
    SshAgent,
    Archive,
    Trash,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(super) enum SettingsTab {
    #[default]
    Protection,
    Recovery,
    Data,
    Browser,
    Developer,
    General,
}

#[derive(PartialEq)]
pub(super) enum Screen {
    Lock,
    Create,
    EmergencyKit,
    Main,
    /// Another Scrigno has this data directory.
    Busy,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sort {
    Title,
    Updated,
    Created,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum GenTarget {
    None,
    DraftPassword,
}

/// What is about to be deleted, once the person confirms.
#[derive(Clone)]
pub(super) enum Doomed {
    Item(String),
    Passkey { item: String, id: String },
    Attachment { item: String, id: String },
}

pub(super) struct Draft {
    pub(super) item: Item,
    /// The item as the edit began, to tell whether anything was changed.
    pub(super) pristine: Item,
    pub(super) is_new: bool,
    pub(super) tags_text: String,
    pub(super) ssh_mode_import: bool,
    pub(super) ssh_kind: KeyGenType,
    pub(super) ssh_bits: u32,
    pub(super) ssh_import_text: SecretText,
    pub(super) ssh_import_pass: SecretText,
    pub(super) ssh_error: Option<String>,
    /// What reading a QR code gave, and whether it went well.
    pub(super) otp_note: Option<(bool, String)>,
    /// Concealed custom fields the person chose to show while editing (by index); gone with the draft.
    pub(super) shown_fields: std::collections::HashSet<usize>,
}

impl Draft {
    /// Whether the person changed anything since the edit began (typed, generated or imported).
    pub(super) fn has_changes(&self) -> bool {
        self.item != self.pristine
            || self.tags_text != self.pristine.tags.join(", ")
            || !self.ssh_import_text.is_empty()
            || !self.ssh_import_pass.is_empty()
    }
}

pub(super) struct ExportState {
    pub(super) item_id: String,
    pub(super) passphrase: SecretText,
    pub(super) pkcs8: bool,
    pub(super) output: String,
    pub(super) file_name: String,
    pub(super) message: Option<String>,
}

/// What the `--screenshot` flag asked for: where to write, which view to show, and in which theme.
pub struct ShotArgs {
    pub path: PathBuf,
    /// `item` (default), `home`, `login`, `security`, `ssh`, `settings`, `lock` or `create`.
    pub view: String,
    pub dark: bool,
    /// Pixels per point to draw at, whatever the screen the window opens on (`--ppp 1` shows a 1x monitor).
    pub ppp: Option<f32>,
    /// The window size in points.
    pub size: [f32; 2],
}

pub(super) struct Screenshot {
    pub(super) path: PathBuf,
    pub(super) ppp: Option<f32>,
    pub(super) size: [f32; 2],
    /// When the window opened: the picture waits for entrance animations to finish.
    pub(super) started: std::time::Instant,
    /// Show the account menu open.
    pub(super) open_menu: bool,
    pub(super) requested: bool,
    pub(super) done: Arc<AtomicBool>,
}

/// Shares just made, shown once.
pub(super) struct Made {
    pub(super) set: String,
    pub(super) shares: Vec<zeroize::Zeroizing<String>>,
    pub(super) saved: Option<String>,
}

/// The recovery window: making shares, rotating the Secret Key, or putting the key back from shares.
pub(super) enum RecoveryUi {
    Create {
        threshold: u8,
        total: u8,
        password: super::secret::SecretText,
        error: Option<String>,
        made: Option<Made>,
    },
    Rotate {
        password: super::secret::SecretText,
        error: Option<String>,
        new_key: Option<zeroize::Zeroizing<String>>,
    },
    Recover {
        text: super::secret::SecretText,
        error: Option<String>,
        key: Option<zeroize::Zeroizing<String>>,
        found: usize,
    },
}

/// The restore-from-backup window.
pub(super) struct RestoreUi {
    pub(super) path: String,
    pub(super) error: Option<String>,
    /// What the chosen file says about itself, once checked.
    pub(super) found: Option<crate::vault::backup::Header>,
}
