//! Turning a reference into a secret, and deciding what the command line may see at all.
//!
//! The command line sees only items that have command-line access switched on, never SSH keys, and never an OTP
//! seed (it gets the current code). An item that is not visible answers exactly like one that does not exist, so a
//! caller cannot use the command line to find out what the vault holds.

use super::reference::Reference;
use crate::totp::Totp;
use crate::vault::{Category, Item, VaultData};
use zeroize::Zeroizing;

/// One secret, found and read, with what is needed to ask the person about it.
pub struct Resolved {
    pub item_id: String,
    pub item_title: String,
    pub vault_name: String,
    /// The field as asked for, lower-cased ("password", "otp", a custom label...).
    pub field: String,
    pub value: Zeroizing<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolveError {
    /// No such vault, item or field, or the item is not available to the command line. Deliberately one answer.
    NotFound,
    /// Several visible items have that name; the reference cannot say which.
    Ambiguous,
}

impl ResolveError {
    pub fn message(self) -> &'static str {
        match self {
            ResolveError::NotFound => t!(
                "not found, or not enabled for command-line access",
                "non trovato, oppure non abilitato all'accesso da riga di comando"
            ),
            ResolveError::Ambiguous => t!(
                "several enabled items have this name: use the item's id",
                "più elementi abilitati hanno questo nome: usa l'id dell'elemento"
            ),
        }
    }
}

/// Items the command line may see.
fn visible(item: &Item) -> bool {
    item.cli_access && item.is_active() && item.category != Category::SshKey
}

pub fn resolve(data: &VaultData, r: &Reference) -> Result<Resolved, ResolveError> {
    let vaults: Vec<&str> = data
        .vaults
        .iter()
        .filter(|v| v.name.eq_ignore_ascii_case(&r.vault) || v.id == r.vault)
        .map(|v| v.id.as_str())
        .collect();
    let mut matches = data.items.iter().filter(|i| {
        visible(i) && vaults.contains(&i.vault.as_str()) && (i.title.eq_ignore_ascii_case(&r.item) || i.id == r.item)
    });
    let item = matches.next().ok_or(ResolveError::NotFound)?;
    if matches.next().is_some() {
        return Err(ResolveError::Ambiguous);
    }
    let value = field_value(item, &r.field)
        .filter(|v| !v.is_empty())
        .ok_or(ResolveError::NotFound)?;
    Ok(Resolved {
        item_id: item.id.clone(),
        item_title: item.title.clone(),
        vault_name: data.vault_name(&item.vault),
        field: r.field.to_lowercase(),
        value,
    })
}

fn field_value(item: &Item, field: &str) -> Option<Zeroizing<String>> {
    let value = match field.to_lowercase().as_str() {
        "password" => item.password.clone(),
        "username" => item.username.clone(),
        "url" => item.urls.first().cloned().unwrap_or_default(),
        "notes" => item.notes.clone(),
        // the current code, never the seed it is made from
        "otp" => Totp::parse(&item.otp)?.now().0,
        // a field by its label; a template field also by its name in the other language, so a script keeps working
        // whatever language the item was made in
        other => {
            let same_field = |label: &str| {
                let label = label.to_lowercase();
                label == other
                    || crate::vault::known::ALL.iter().any(|k| {
                        let names = [k.en.to_lowercase(), k.it.to_lowercase()];
                        names.contains(&label) && names.iter().any(|n| n == other)
                    })
            };
            let exact = item.fields.iter().find(|f| f.label.to_lowercase() == other);
            exact
                .or_else(|| item.fields.iter().find(|f| same_field(&f.label)))?
                .value
                .clone()
        }
    };
    Some(Zeroizing::new(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{Field, FieldKind, VaultInfo};

    fn data() -> VaultData {
        let mut d = VaultData::new("t");
        let personal = d.vaults[0].id.clone();
        d.vaults.push(VaultInfo {
            id: "w".into(),
            name: "Lavoro".into(),
            color: [0, 0, 0],
            touched: 0,
        });
        let mut login = Item::new(Category::Login, &personal);
        login.title = "GitHub".into();
        login.username = "anna".into();
        login.password = "pw-github".into();
        login.otp = "JBSWY3DPEHPK3PXP".into();
        login.urls = vec!["https://github.com".into()];
        login.cli_access = true;
        let mut api = Item::new(Category::ApiCredential, "w");
        api.title = "Stripe".into();
        api.cli_access = true;
        api.fields = vec![Field {
            label: "Credenziale".into(),
            value: "sk_test_123".into(),
            kind: FieldKind::Concealed,
        }];
        let mut hidden = Item::new(Category::Login, &personal);
        hidden.title = "Banca".into();
        hidden.password = "pw-banca".into();
        let mut key = Item::new(Category::SshKey, &personal);
        key.title = "Chiave".into();
        key.cli_access = true;
        key.password = "sbagliato".into();
        d.items.extend([login, api, hidden, key]);
        d
    }

    fn get(d: &VaultData, text: &str) -> Result<String, ResolveError> {
        resolve(d, &Reference::parse(text).unwrap()).map(|r| r.value.to_string())
    }

    #[test]
    fn enabled_items_resolve_by_name_ignoring_case() {
        let d = data();
        assert_eq!(
            get(&d, "scrigno://personal/github/password").as_deref(),
            Ok("pw-github")
        );
        assert_eq!(get(&d, "scrigno://Personal/GitHub/username").as_deref(), Ok("anna"));
        assert_eq!(
            get(&d, "scrigno://Personal/GitHub/url").as_deref(),
            Ok("https://github.com")
        );
        assert_eq!(
            get(&d, "scrigno://Lavoro/Stripe/credenziale").as_deref(),
            Ok("sk_test_123")
        );
    }

    #[test]
    fn a_template_field_answers_to_its_name_in_either_language() {
        // the item was made in Italian ("Credenziale"); a script written for English asks for "credential"
        let d = data();
        assert_eq!(
            get(&d, "scrigno://Lavoro/Stripe/credential").as_deref(),
            Ok("sk_test_123")
        );
        assert_eq!(
            get(&d, "scrigno://Lavoro/Stripe/CREDENTIAL").as_deref(),
            Ok("sk_test_123")
        );
        // only template fields cross over: an unknown name is still not found
        assert_eq!(get(&d, "scrigno://Lavoro/Stripe/number"), Err(ResolveError::NotFound));
    }

    #[test]
    fn an_item_can_be_named_by_id() {
        let d = data();
        let id = d.items[0].id.clone();
        assert_eq!(
            get(&d, &format!("scrigno://Personal/{id}/password")).as_deref(),
            Ok("pw-github")
        );
    }

    #[test]
    fn otp_returns_the_current_code_and_never_the_seed() {
        let d = data();
        let code = get(&d, "scrigno://Personal/GitHub/otp").unwrap();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(code, "JBSWY3DPEHPK3PXP");
    }

    #[test]
    fn what_is_not_enabled_answers_like_what_does_not_exist() {
        let d = data();
        // an item without command-line access, an SSH key, a missing item, a missing vault, a missing field
        for text in [
            "scrigno://Personal/Banca/password",
            "scrigno://Personal/Chiave/password",
            "scrigno://Personal/Inesistente/password",
            "scrigno://Inesistente/GitHub/password",
            "scrigno://Personal/GitHub/nessuncampo",
            "scrigno://Lavoro/GitHub/password", // right item, wrong vault
        ] {
            assert_eq!(get(&d, text), Err(ResolveError::NotFound), "{text}");
        }
    }

    #[test]
    fn trashed_and_archived_items_are_invisible_and_empty_fields_are_not_found() {
        let mut d = data();
        d.items[0].archived = true;
        assert_eq!(
            get(&d, "scrigno://Personal/GitHub/password"),
            Err(ResolveError::NotFound)
        );
        d.items[0].archived = false;
        d.items[0].trashed_at = Some(1);
        assert_eq!(
            get(&d, "scrigno://Personal/GitHub/password"),
            Err(ResolveError::NotFound)
        );
        d.items[0].trashed_at = None;
        d.items[0].notes.clear();
        assert_eq!(get(&d, "scrigno://Personal/GitHub/notes"), Err(ResolveError::NotFound));
    }

    #[test]
    fn two_enabled_items_with_one_name_are_ambiguous_but_a_disabled_twin_is_not_counted() {
        let mut d = data();
        let mut twin = Item::new(Category::Login, &d.vaults[0].id);
        twin.title = "github".into();
        twin.password = "altro".into();
        d.items.push(twin);
        // the twin is not enabled, so it is invisible and does not make the name ambiguous
        assert_eq!(
            get(&d, "scrigno://Personal/GitHub/password").as_deref(),
            Ok("pw-github")
        );
        d.items.last_mut().unwrap().cli_access = true;
        assert_eq!(
            get(&d, "scrigno://Personal/GitHub/password"),
            Err(ResolveError::Ambiguous)
        );
    }
}
