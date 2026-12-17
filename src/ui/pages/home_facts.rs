//! What the Home page reads from the vault: the counts, the review, the recent items and their one-click copy.

use crate::ui::App;
use crate::vault::{Category, Item, Known, known};

/// What the page needs from the vault, copied out so the page can then change the app.
pub(super) struct Facts {
    pub(super) name: String,
    pub(super) total: usize,
    pub(super) vaults: usize,
    pub(super) favs: usize,
    pub(super) cats: Vec<(Category, usize)>,
    pub(super) recent: Vec<Recent>,
    pub(super) score: Option<u32>,
    pub(super) problems: Vec<(&'static str, usize)>,
    /// Items with at least one problem (what the sidebar badge counts).
    pub(super) flagged: usize,
}

/// "anna@example.com" -> "Anna"; "Anna Rossi" -> "Anna".
fn first_name(account: &str) -> String {
    let local = account.split('@').next().unwrap_or(account);
    let first = local
        .split(['.', '_', '-', '+', ' '])
        .find(|s| s.chars().count() > 1)
        .unwrap_or(local);
    let mut c = first.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One of the items changed last, as the page shows it: no secret is copied out until its button is pressed.
pub(super) struct Recent {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) category: Category,
    pub(super) subtitle: String,
    pub(super) vault: String,
    pub(super) vault_color: Option<[u8; 3]>,
    pub(super) updated: i64,
    pub(super) favorite: bool,
    /// The label of the quick action, and what the copy is called in the confirmation.
    pub(super) action: Option<(&'static str, &'static str)>,
}

/// What one tap on an item's quick action copies: the label of the action, what it is called in the confirmation, and
/// the value (read only when needed).
pub(super) fn quick_copy(i: &Item) -> Option<(&'static str, &'static str, &str)> {
    // the label is stored in the language the item was made in: either one is the field
    let field = |k: Known| i.fields.iter().find(|f| k.matches(&f.label)).map(|f| f.value.as_str());
    let v = match i.category {
        Category::Login | Category::Password => {
            (t!("Copy password", "Copia password"), "Password", i.password.as_str())
        }
        Category::CreditCard => (
            t!("Copy number", "Copia numero"),
            t!("Number", "Numero"),
            field(known::NUMBER)?,
        ),
        Category::ApiCredential => (
            t!("Copy credential", "Copia credenziale"),
            t!("Credential", "Credenziale"),
            field(known::CREDENTIAL)?,
        ),
        Category::SshKey => (
            t!("Copy public key", "Copia chiave pubblica"),
            t!("Public key", "Chiave pubblica"),
            i.ssh.as_ref()?.public_key.as_str(),
        ),
        _ => return None,
    };
    (!v.2.is_empty()).then_some(v)
}

impl App {
    pub(super) fn home_facts(&mut self) -> Option<Facts> {
        let review = self.review();
        let flagged = review
            .as_ref()
            .map(|r| {
                r.by_issue
                    .iter()
                    .flat_map(|(_, v)| v.iter())
                    .collect::<std::collections::HashSet<_>>()
                    .len()
            })
            .unwrap_or(0);
        let d = self.data()?;
        let active: Vec<&Item> = d.items.iter().filter(|i| i.is_active()).collect();
        let mut newest: Vec<_> = active
            .iter()
            .copied()
            .filter(|i| !self.home_favorites || i.favorite)
            .collect();
        newest.sort_by_key(|i| std::cmp::Reverse(i.updated));
        let recent = newest
            .iter()
            .take(6)
            .map(|i| Recent {
                id: i.id.clone(),
                title: i.title.clone(),
                category: i.category,
                subtitle: i.subtitle(),
                vault: d.vault_name(&i.vault),
                vault_color: d.vaults.iter().find(|v| v.id == i.vault).map(|v| v.color),
                updated: i.updated,
                favorite: i.favorite,
                action: quick_copy(i).map(|(label, what, _)| (label, what)),
            })
            .collect();
        Some(Facts {
            name: first_name(&d.account_name),
            total: active.len(),
            vaults: d.vaults.len(),
            favs: active.iter().filter(|i| i.favorite).count(),
            cats: Category::ALL
                .iter()
                .map(|c| (*c, active.iter().filter(|i| i.category == *c).count()))
                .filter(|(_, n)| *n > 0)
                .collect(),
            recent,
            score: review.as_ref().map(|r| r.score),
            problems: review
                .map(|r| {
                    r.by_issue
                        .iter()
                        .filter(|(_, ids)| !ids.is_empty())
                        .map(|(i, ids)| (i.title(), ids.len()))
                        .collect()
                })
                .unwrap_or_default(),
            flagged,
        })
    }
}
