//! Items and their fields, by category.

use super::{Attachment, Passkey, known, new_id};
use crate::time::now;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Category {
    Login,
    Password,
    SecureNote,
    CreditCard,
    Identity,
    SshKey,
    ApiCredential,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Login,
        Category::Password,
        Category::SecureNote,
        Category::CreditCard,
        Category::Identity,
        Category::SshKey,
        Category::ApiCredential,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Category::Login => "Login",
            Category::Password => "Password",
            Category::SecureNote => t!("Secure note", "Nota sicura"),
            Category::CreditCard => t!("Credit card", "Carta di credito"),
            Category::Identity => t!("Identity", "Identità"),
            Category::SshKey => t!("SSH key", "Chiave SSH"),
            Category::ApiCredential => t!("API credential", "Credenziale API"),
        }
    }
    pub fn plural(self) -> &'static str {
        match self {
            Category::Login => t!("Logins", "Login"),
            Category::Password => t!("Passwords", "Password"),
            Category::SecureNote => t!("Secure notes", "Note sicure"),
            Category::CreditCard => t!("Credit cards", "Carte di credito"),
            Category::Identity => t!("Identities", "Identità"),
            Category::SshKey => t!("SSH keys", "Chiavi SSH"),
            Category::ApiCredential => t!("API credentials", "Credenziali API"),
        }
    }
    /// Category-specific fields created with a new item, labelled in the current language.
    pub fn has_password(self) -> bool {
        matches!(self, Category::Login | Category::Password)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FieldKind {
    Text,
    Concealed,
    Url,
    Email,
    Phone,
    MonthYear,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Field {
    pub label: String,
    pub value: String,
    #[zeroize(skip)]
    pub kind: FieldKind,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct SshData {
    /// OpenSSH private key (unencrypted; the whole vault is encrypted).
    pub private_key: String,
    pub public_key: String,
    pub fingerprint: String,
    pub key_type: String,
    /// The SSH agent asks the person before every use of this key, and never remembers an approval for it.
    #[serde(default)]
    pub confirm_each_use: bool,
    /// The only servers the SSH agent uses this key for; none means any server and any signature. A version that does not
    /// know these would lift the limit when it saves, so a vault that has one declares a later format
    /// (`storage::WITH_KEY_LIMITS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<SshServer>,
}

/// A server as the agent knows it: by its host key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct SshServer {
    /// What the person called it, to be shown. The agent does not look at it.
    pub name: String,
    /// `SHA256:...` of the host key.
    pub fingerprint: String,
}

/// Every field is wiped when an item is dropped (locking, deleting, closing an edit), so decrypted logins
/// do not linger in freed memory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Item {
    pub id: String,
    pub vault: String,
    #[zeroize(skip)]
    pub category: Category,
    pub title: String,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trashed_at: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub otp: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// The command line (`scrigno read`, `scrigno run`) may ask for this item's fields, each time with the person's
    /// approval. Off unless switched on for this item.
    #[serde(default)]
    pub cli_access: bool,
    #[serde(default)]
    pub ssh: Option<SshData>,
    /// A version that does not know these would drop them when it saves, so a vault that has one declares a later format
    /// (`storage::WITH_PASSKEYS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<Passkey>,
    /// The same goes for these (`storage::WITH_ATTACHMENTS`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub password_history: Vec<(i64, String)>,
    pub created: i64,
    pub updated: i64,
    /// When a save last found it changed in any way (`changes`). `updated` is for the person: a star does not move it.
    #[serde(default, skip_serializing_if = "super::data::is_zero")]
    pub touched: i64,
}

/// The most old passwords an item keeps.
pub const HISTORY: usize = 20;

impl Item {
    /// When it was last changed in any way, as far as it says. Being put in the trash is a change.
    pub(super) fn changed(&self) -> i64 {
        self.touched.max(self.updated).max(self.trashed_at.unwrap_or(0))
    }

    pub fn new(category: Category, vault: &str) -> Self {
        let t = now();
        Item {
            id: new_id(),
            vault: vault.to_string(),
            category,
            title: String::new(),
            favorite: false,
            archived: false,
            trashed_at: None,
            tags: vec![],
            username: String::new(),
            password: String::new(),
            urls: if category == Category::Login {
                vec![String::new()]
            } else {
                vec![]
            },
            otp: String::new(),
            notes: String::new(),
            fields: category.template_fields(),
            cli_access: false,
            ssh: None,
            passkeys: vec![],
            attachments: vec![],
            password_history: vec![],
            created: t,
            updated: t,
            touched: 0,
        }
    }
    /// Another item with the same contents, named and dated as a copy. Passkeys stay with the original: a site knows each
    /// one as a single key.
    pub fn duplicate(&self) -> Item {
        let mut copy = self.clone();
        copy.id = new_id();
        copy.title = tf!("{} (copy)", "{} (copia)", self.title);
        copy.passkeys.clear();
        // a merge knows each by its identifier
        copy.attachments.iter_mut().for_each(|a| a.id = new_id());
        copy.created = now();
        copy.updated = now();
        copy
    }
    pub fn subtitle(&self) -> String {
        match self.category {
            Category::Login => self.username.clone(),
            Category::SshKey => self
                .ssh
                .as_ref()
                .map(|s| format!("{} {}", s.key_type, short_fp(&s.fingerprint)))
                .unwrap_or_default(),
            Category::CreditCard => self
                .field(known::NUMBER)
                .map(|n| {
                    let d: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
                    if d.len() >= 4 {
                        format!("•••• {}", &d[d.len() - 4..])
                    } else {
                        String::new()
                    }
                })
                .unwrap_or_default(),
            Category::Identity => {
                let a = self.field(known::FIRST_NAME).unwrap_or_default();
                let b = self.field(known::LAST_NAME).unwrap_or_default();
                format!("{a} {b}").trim().to_string()
            }
            Category::SecureNote => Category::SecureNote.label().to_string(),
            _ => self.urls.first().cloned().unwrap_or_default(),
        }
    }
    pub fn is_active(&self) -> bool {
        !self.archived && self.trashed_at.is_none()
    }
    pub fn search_text(&self) -> String {
        let mut s = format!(
            "{} {} {} {}",
            self.title,
            self.username,
            self.urls.join(" "),
            self.tags.join(" ")
        );
        for f in &self.fields {
            if f.kind != FieldKind::Concealed {
                s.push(' ');
                s.push_str(&f.value);
            }
        }
        for a in &self.attachments {
            s.push(' ');
            s.push_str(&a.name);
        }
        if let Some(k) = &self.ssh {
            s.push(' ');
            s.push_str(&k.fingerprint);
            s.push(' ');
            s.push_str(&k.key_type);
        }
        s.to_lowercase()
    }
}

pub fn short_fp(fp: &str) -> String {
    let body = fp.strip_prefix("SHA256:").unwrap_or(fp);
    // by characters, not bytes: a fingerprint read from a damaged or foreign vault is not guaranteed ASCII
    if body.chars().count() > 12 {
        format!("SHA256:{}…", body.chars().take(12).collect::<String>())
    } else {
        fp.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_body_is_never_an_item_preview() {
        let mut note = Item::new(Category::SecureNote, "v");
        note.notes = "private recovery phrase".into();
        assert!(!note.subtitle().contains("private"));
        assert!(!note.search_text().contains("private"));
    }

    #[test]
    fn zeroize_reaches_every_secret_field() {
        let mut i = Item::new(Category::SshKey, "v");
        i.username = "anna".into();
        i.password = "segreto".into();
        i.otp = "JBSWY3DPEHPK3PXP".into();
        i.notes = "nota riservata".into();
        i.fields.push(Field {
            label: "PIN".into(),
            value: "1234".into(),
            kind: FieldKind::Concealed,
        });
        i.password_history.push((1, "vecchia".into()));
        i.ssh = Some(SshData {
            private_key: "-----BEGIN OPENSSH PRIVATE KEY-----".into(),
            public_key: "ssh-ed25519 AAAA".into(),
            fingerprint: "SHA256:abc".into(),
            key_type: "Ed25519".into(),
            confirm_each_use: true,
            servers: vec![],
        });
        i.zeroize();
        assert!(i.username.is_empty() && i.password.is_empty() && i.otp.is_empty() && i.notes.is_empty());
        assert!(i.fields.is_empty() && i.password_history.is_empty());
        assert!(i.ssh.as_ref().is_none_or(|s| s.private_key.is_empty()));
    }

    #[test]
    fn short_fingerprints_cut_on_character_boundaries() {
        assert_eq!(short_fp("SHA256:abcdefghijklmnopqrstuv"), "SHA256:abcdefghijkl…");
        assert_eq!(short_fp("SHA256:abc"), "SHA256:abc");
        assert_eq!(short_fp("SHA256:àèìòùàèìòùàèìòù"), "SHA256:àèìòùàèìòùàè…");
    }
}
