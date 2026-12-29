//! The decrypted contents of the vault file: vaults, items and settings.

use super::{Attachment, Item, Passkey, Removed, Settings, new_id};
use crate::time::now;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
    /// When a save last found it changed (`changes`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub touched: i64,
}

pub(super) fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// One line of the SSH agent's activity log. The log lives inside the sealed vault, so it is encrypted,
/// authenticated and covered by the revision counter like everything else in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityEntry {
    pub time: i64,
    pub process: String,
    pub key: String,
    /// One of the [`outcome`] codes (older vaults hold the Italian words these replaced).
    pub outcome: String,
    /// What was asked: the login, host or signature kind, in words.
    #[serde(default)]
    pub detail: String,
}

/// What became of a request in the activity log. Stored as a code and put into words when shown, so a log reads in
/// whatever language the window is in.
pub mod outcome {
    pub const ALLOWED: &str = "allowed";
    pub const REFUSED: &str = "refused";
    pub const UNANSWERED: &str = "unanswered";
    pub const SIGN_ERROR: &str = "sign-error";
}

impl ActivityEntry {
    pub fn allowed(&self) -> bool {
        matches!(self.outcome.as_str(), outcome::ALLOWED | "Autorizzata")
    }

    /// The outcome in words, in the current language; an unknown code is shown as it is.
    pub fn outcome_text(&self) -> String {
        match self.outcome.as_str() {
            outcome::ALLOWED | "Autorizzata" => t!("Allowed", "Autorizzata").into(),
            outcome::REFUSED | "Rifiutata" => t!("Refused", "Rifiutata").into(),
            outcome::UNANSWERED | "Senza risposta" => t!("No answer", "Senza risposta").into(),
            outcome::SIGN_ERROR | "Errore di firma" => t!("Signing failed", "Errore di firma").into(),
            other => other.to_string(),
        }
    }
}

/// Which recovery shares of the Secret Key were made: enough to remind the person, never enough to use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryInfo {
    /// The set id shown on every share of the set, six hex digits.
    pub set: String,
    pub threshold: u8,
    pub total: u8,
    pub created: i64,
}

/// The most activity lines kept in the vault.
pub const ACTIVITY_KEEP: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultData {
    pub account_name: String,
    pub vaults: Vec<VaultInfo>,
    pub items: Vec<Item>,
    #[serde(default)]
    pub settings: Settings,
    /// Counts saves. Part of the sealed contents, so it cannot be edited; a file older than the newest one
    /// this device has seen is a rollback (see `revision`).
    #[serde(default)]
    pub revision: u64,
    /// SSH agent activity, oldest first.
    #[serde(default)]
    pub ssh_activity: Vec<ActivityEntry>,
    /// Command-line access requests (granted and refused), oldest first.
    #[serde(default)]
    pub cli_activity: Vec<ActivityEntry>,
    /// Requests to fill a login in the browser (granted and refused), oldest first.
    #[serde(default)]
    pub browser_activity: Vec<ActivityEntry>,
    /// The last set of recovery shares made for the Secret Key, if any.
    #[serde(default)]
    pub recovery: Option<RecoveryInfo>,
    /// What was deleted for good, for the next merge with another copy (`changes`), oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<Removed>,
}

impl VaultData {
    pub fn new(account_name: &str) -> Self {
        VaultData {
            account_name: account_name.to_string(),
            vaults: vec![VaultInfo {
                id: new_id(),
                name: t!("Personal", "Personale").into(),
                color: [0x1a, 0x8c, 0xff],
                touched: 0,
            }],
            items: vec![],
            settings: Settings::default(),
            revision: 0,
            ssh_activity: vec![],
            cli_activity: vec![],
            browser_activity: vec![],
            recovery: None,
            removed: vec![],
        }
    }
    /// Make a vault called `name`, in the next of a few colours, and give its identifier.
    pub fn add_vault(&mut self, name: &str) -> String {
        const COLORS: [[u8; 3]; 5] = [
            [0x8e, 0x5c, 0xf7],
            [0x2e, 0xb8, 0x72],
            [0xf5, 0xa6, 0x23],
            [0xe5, 0x4b, 0x6a],
            [0x00, 0xb2, 0xc2],
        ];
        let id = new_id();
        self.vaults.push(VaultInfo {
            id: id.clone(),
            name: name.into(),
            color: COLORS[self.vaults.len() % COLORS.len()],
            touched: 0,
        });
        id
    }
    pub fn vault_name(&self, id: &str) -> String {
        self.vaults
            .iter()
            .find(|v| v.id == id)
            .map(|v| v.name.clone())
            .unwrap_or_else(|| "?".into())
    }
    pub fn all_tags(&self) -> Vec<String> {
        let mut t: Vec<String> = self
            .items
            .iter()
            .filter(|i| i.is_active())
            .flat_map(|i| i.tags.clone())
            .collect();
        t.sort_by_key(|s| s.to_lowercase());
        t.dedup();
        t
    }
    /// Of the passkeys each of these accounts has, the newest is in use and the others were replaced, wherever they came from.
    pub fn settle_passkeys(&mut self, accounts: &HashSet<(String, String)>) {
        let mut newest: HashMap<(String, String), &mut Passkey> = HashMap::new();
        let live = self.items.iter_mut().filter(|i| i.trashed_at.is_none());
        for p in live.flat_map(|i| &mut i.passkeys) {
            let of = p.of_account();
            if !accounts.contains(&of) {
                continue;
            }
            p.replaced = true;
            match newest.get(&of) {
                Some(n) if (n.created, &n.id) > (p.created, &p.id) => {}
                _ => {
                    newest.insert(of, p);
                }
            }
        }
        newest.into_values().for_each(|p| p.replaced = false);
    }

    /// Delete a passkey. If it had taken the place of an older one of that account, the older is the account's again.
    pub fn remove_passkey(&mut self, item: &str, id: &str) {
        let Some(item) = self.items.iter_mut().find(|i| i.id == item) else {
            return;
        };
        let Some(at) = item.passkeys.iter().position(|p| p.id == id) else {
            return;
        };
        let gone = item.passkeys.remove(at);
        item.updated = crate::time::now();
        let rest = || {
            self.items
                .iter()
                .flat_map(|i| &i.passkeys)
                .filter(|p| p.same_account(&gone))
        };
        if rest().any(|p| !p.replaced) {
            return;
        }
        let Some(latest) = rest().max_by_key(|p| p.created).map(|p| p.id.clone()) else {
            return;
        };
        for p in self
            .items
            .iter_mut()
            .flat_map(|i| &mut i.passkeys)
            .filter(|p| p.id == latest)
        {
            p.replaced = false;
        }
    }

    /// Whether any SSH key is for some servers only.
    pub fn has_key_limits(&self) -> bool {
        self.items
            .iter()
            .any(|i| i.ssh.as_ref().is_some_and(|k| !k.servers.is_empty()))
    }

    /// Whether any item, wherever it is, has a file attached.
    pub fn has_attachments(&self) -> bool {
        self.items.iter().any(|i| !i.attachments.is_empty())
    }

    /// The bytes of all the files attached.
    pub fn attached(&self) -> usize {
        self.items
            .iter()
            .flat_map(|i| &i.attachments)
            .map(Attachment::size)
            .sum()
    }

    /// Whether any item, wherever it is, holds a passkey.
    pub fn has_passkeys(&self) -> bool {
        self.items.iter().any(|i| !i.passkeys.is_empty())
    }
    /// Items deleted more than 30 days ago are purged.
    pub fn purge_trash(&mut self) {
        let cutoff = now() - 30 * 24 * 3600;
        self.items.retain(|i| i.trashed_at.map(|t| t > cutoff).unwrap_or(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(outcome: &str) -> ActivityEntry {
        ActivityEntry {
            time: 0,
            process: "ssh".into(),
            key: "k".into(),
            outcome: outcome.into(),
            detail: String::new(),
        }
    }

    #[test]
    fn outcomes_from_older_vaults_read_like_the_codes_that_replaced_them() {
        for (old, code) in [
            ("Autorizzata", outcome::ALLOWED),
            ("Rifiutata", outcome::REFUSED),
            ("Senza risposta", outcome::UNANSWERED),
            ("Errore di firma", outcome::SIGN_ERROR),
        ] {
            assert_eq!(entry(old).outcome_text(), entry(code).outcome_text(), "{old}");
            assert_eq!(entry(old).allowed(), entry(code).allowed(), "{old}");
        }
        assert!(entry(outcome::ALLOWED).allowed() && !entry(outcome::REFUSED).allowed());
        assert_eq!(entry(outcome::REFUSED).outcome_text(), "Refused");
        assert_eq!(entry("something new").outcome_text(), "something new");
    }
}
