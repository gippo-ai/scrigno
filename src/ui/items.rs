//! The item list's contents and the life of a draft (new, edit, save).

use crate::generator;
use crate::time::now;
use crate::ui::App;
use crate::ui::secret::SecretText;
use crate::ui::state::{Draft, Nav, Sort};
use crate::vault::{Category, Item, Settings};

impl App {
    /// Borrow the filtered rows so searching never duplicates every password and private key.
    pub(super) fn visible_items<'a>(items: &'a [Item], nav: &Nav, query: &str, sort: Sort) -> Vec<&'a Item> {
        let q = query.trim().to_lowercase();
        let mut v: Vec<&Item> = items
            .iter()
            .filter(|i| match nav {
                Nav::All => i.is_active(),
                Nav::Favorites => i.is_active() && i.favorite,
                Nav::Vault(id) => i.is_active() && &i.vault == id,
                Nav::Category(c) => i.is_active() && i.category == *c,
                Nav::Tag(t) => i.is_active() && i.tags.contains(t),
                Nav::Archive => i.archived && i.trashed_at.is_none(),
                Nav::Trash => i.trashed_at.is_some(),
                _ => false,
            })
            .filter(|i| q.is_empty() || i.search_text().contains(&q))
            .collect();
        match sort {
            Sort::Title => v.sort_by_key(|i| i.title.to_lowercase()),
            Sort::Updated => v.sort_by_key(|i| std::cmp::Reverse(i.updated)),
            Sort::Created => v.sort_by_key(|i| std::cmp::Reverse(i.created)),
        }
        v
    }

    pub(super) fn new_draft(item: Item, is_new: bool, s: &Settings) -> Draft {
        Draft {
            tags_text: item.tags.join(", "),
            pristine: item.clone(),
            item,
            is_new,
            ssh_mode_import: false,
            ssh_kind: s.keygen_type,
            ssh_bits: s.rsa_bits,
            ssh_import_text: SecretText::for_key(),
            ssh_import_pass: SecretText::new(),
            ssh_error: None,
            otp_note: None,
            shown_fields: Default::default(),
        }
    }

    pub(super) fn start_new_item(&mut self, cat: Category) {
        if !self.leave_draft() {
            return;
        }
        let Some(d) = self.data() else { return };
        let vault = match &self.nav {
            Nav::Vault(v) => v.clone(),
            _ => d.vaults[0].id.clone(),
        };
        let settings = d.settings.clone();
        let mut item = Item::new(cat, &vault);
        if cat.has_password() {
            item.password = generator::generate(&settings.generator).0;
        }
        if cat == Category::SshKey {
            item.title = t!("SSH key", "Chiave SSH").into();
        }
        self.draft = Some(Self::new_draft(item, true, &settings));
        self.selected = None;
        if matches!(
            self.nav,
            Nav::Home | Nav::Watchtower | Nav::SshAgent | Nav::Settings | Nav::Archive | Nav::Trash
        ) {
            self.nav = Nav::All;
        }
    }

    pub(super) fn edit_item(&mut self, id: &str) {
        if let Some(mut i) = self.item(id).cloned() {
            i.complete();
            let s = self.data().map(|d| d.settings.clone()).unwrap_or_default();
            self.draft = Some(Self::new_draft(i, false, &s));
        }
    }

    pub(super) fn commit_draft(&mut self) {
        let Some(mut d) = self.draft.take() else { return };
        if d.item.category == Category::SshKey && d.item.ssh.is_none() {
            d.ssh_error = Some(
                t!(
                    "Generate or import a key before saving",
                    "Genera o importa una chiave prima di salvare"
                )
                .into(),
            );
            self.draft = Some(d);
            return;
        }
        d.item.tags = d
            .tags_text
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        d.item.urls.retain(|u| !u.trim().is_empty());
        if d.item.title.trim().is_empty() {
            d.item.title = d.item.category.label().to_string();
        }
        d.item.updated = now();
        let id = d.item.id.clone();
        if let Some(s) = self.session.as_mut() {
            if d.is_new {
                s.data.items.push(d.item);
            } else if let Some(old) = s.data.items.iter_mut().find(|i| i.id == id) {
                if !old.password.is_empty() && old.password != d.item.password {
                    d.item.password_history.insert(0, (now(), old.password.clone()));
                    d.item.password_history.truncate(crate::vault::HISTORY);
                }
                put_back(old, d.item);
            }
        }
        self.selected = Some(id);
        self.save();
    }
}

/// Store an edited item over the one it was made from. The edit pane does not touch passkeys or attached files, and one may have
/// been added or deleted since the edit began: those of the stored item are the right ones.
fn put_back(stored: &mut Item, mut edited: Item) {
    edited.trim(stored);
    std::mem::swap(&mut edited.passkeys, &mut stored.passkeys);
    std::mem::swap(&mut edited.attachments, &mut stored.attachments);
    *stored = edited;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Passkey;

    #[test]
    fn saving_an_edit_keeps_the_passkeys_that_changed_meanwhile() {
        let with = |id: &str| {
            let mut p = Passkey::default();
            p.id = id.into();
            p
        };
        let mut stored = Item::new(Category::Login, "v");
        stored.passkeys = vec![with("deleted meanwhile")];
        let mut edited = stored.clone();
        edited.title = "New title".into();
        stored.passkeys = vec![with("added meanwhile")];
        put_back(&mut stored, edited);
        assert_eq!(stored.title, "New title");
        assert_eq!(stored.passkeys, [with("added meanwhile")]);
    }
}
