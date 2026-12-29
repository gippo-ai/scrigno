//! Items and their fields, by category.

use super::{Attachment, Passkey, new_id};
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
    pub fn template_fields(self) -> Vec<Field> {
        use FieldKind::*;
        use known::*;
        let f = |k: Known, kind| Field {
            label: k.label().into(),
            value: String::new(),
            kind,
        };
        match self {
            Category::CreditCard => vec![
                f(CARDHOLDER, Text),
                f(NUMBER, Concealed),
                f(EXPIRY, MonthYear),
                f(SECURITY_CODE, Concealed),
                f(PIN, Concealed),
            ],
            Category::Identity => vec![
                f(FIRST_NAME, Text),
                f(LAST_NAME, Text),
                f(BIRTH_DATE, Text),
                f(EMAIL, Email),
                f(PHONE, Phone),
                f(ADDRESS, Text),
            ],
            Category::ApiCredential => vec![f(CREDENTIAL, Concealed), f(HOST, Url), f(EXPIRY, MonthYear)],
            _ => vec![],
        }
    }
    pub fn has_password(self) -> bool {
        matches!(self, Category::Login | Category::Password)
    }
}

/// A field the templates create, by its label in each language. The label is stored in the item when it is made, so
/// an item keeps the language it was created in: code that looks such a field up must accept either label.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Known {
    pub en: &'static str,
    pub it: &'static str,
}

impl Known {
    /// The label for a field made now.
    pub fn label(self) -> &'static str {
        crate::i18n::pick(crate::i18n::lang(), self.en, self.it)
    }
    /// Whether a stored label is this field, in either language.
    pub fn matches(self, label: &str) -> bool {
        label == self.en || label == self.it
    }
}

/// The fields the category templates create.
pub mod known {
    use super::Known;
    const fn k(en: &'static str, it: &'static str) -> Known {
        Known { en, it }
    }
    pub const CARDHOLDER: Known = k("Cardholder", "Titolare");
    pub const NUMBER: Known = k("Number", "Numero");
    pub const EXPIRY: Known = k("Expiry (MM/YYYY)", "Scadenza (MM/AAAA)");
    pub const SECURITY_CODE: Known = k("Security code", "Codice di sicurezza");
    pub const PIN: Known = k("PIN", "PIN");
    pub const FIRST_NAME: Known = k("First name", "Nome");
    pub const LAST_NAME: Known = k("Last name", "Cognome");
    pub const BIRTH_DATE: Known = k("Date of birth", "Data di nascita");
    pub const EMAIL: Known = k("Email", "Email");
    pub const PHONE: Known = k("Phone", "Telefono");
    pub const ADDRESS: Known = k("Address", "Indirizzo");
    pub const CREDENTIAL: Known = k("Credential", "Credenziale");
    pub const HOST: Known = k("Host", "Host");
    pub const ALL: [Known; 13] = [
        CARDHOLDER, NUMBER, EXPIRY, SECURITY_CODE, PIN, FIRST_NAME, LAST_NAME, BIRTH_DATE, EMAIL, PHONE, ADDRESS,
        CREDENTIAL, HOST,
    ];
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
    /// The value of a template field, whichever language its label was stored in; `None` when empty.
    pub fn field(&self, k: Known) -> Option<String> {
        self.fields
            .iter()
            .find(|f| k.matches(&f.label))
            .map(|f| f.value.clone())
            .filter(|v| !v.is_empty())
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
    fn template_fields_are_found_in_either_language() {
        let mut i = Item::new(Category::CreditCard, "v");
        let number = i
            .fields
            .iter_mut()
            .find(|f| f.label == known::NUMBER.en)
            .expect("made in English");
        number.value = "4111 1111 1111 1234".into();
        assert_eq!(i.subtitle(), "•••• 1234");
        // an item made when the window was in Italian keeps its Italian labels
        let mut old = Item::new(Category::Identity, "v");
        old.fields = vec![
            Field {
                label: "Nome".into(),
                value: "Anna".into(),
                kind: FieldKind::Text,
            },
            Field {
                label: "Cognome".into(),
                value: "Rossi".into(),
                kind: FieldKind::Text,
            },
        ];
        assert_eq!(old.subtitle(), "Anna Rossi");
        assert_eq!(old.field(known::FIRST_NAME).as_deref(), Some("Anna"));
        assert_eq!(old.field(known::ADDRESS), None);
    }

    #[test]
    fn short_fingerprints_cut_on_character_boundaries() {
        assert_eq!(short_fp("SHA256:abcdefghijklmnopqrstuv"), "SHA256:abcdefghijkl…");
        assert_eq!(short_fp("SHA256:abc"), "SHA256:abc");
        assert_eq!(short_fp("SHA256:àèìòùàèìòùàèìòù"), "SHA256:àèìòùàèìòùàè…");
    }
}
