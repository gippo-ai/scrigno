//! Adding a passkey: saved to disk or not added at all, because the site is about to be told that it exists.

use super::Session;
use crate::vault::{Category, Item, Passkey};

/// The login a new passkey goes into.
pub enum Keep {
    /// One that is there, by its identifier.
    In(String),
    /// A new one.
    New {
        title: String,
        username: String,
        url: String,
    },
}

impl Session {
    /// Put `passkey` in a login and save. Returns the login's title. When it cannot be saved, nothing has changed.
    pub fn add_passkey(&mut self, keep: Keep, passkey: Passkey) -> std::io::Result<String> {
        let mut before = Vec::new();
        // the one it takes the place of may be in another login
        for item in &mut self.data.items {
            if item.passkeys.iter().any(|p| !p.replaced && p.same_account(&passkey)) {
                before.push((item.id.clone(), item.passkeys.clone(), item.updated));
                for p in item.passkeys.iter_mut().filter(|p| p.same_account(&passkey)) {
                    p.replaced = true;
                }
            }
        }
        let (id, new) = match keep {
            Keep::In(id) => (id, false),
            Keep::New { title, username, url } => {
                let vault = self.data.vaults.first().map(|v| v.id.clone()).unwrap_or_default();
                let mut item = Item::new(Category::Login, &vault);
                item.title = title;
                item.username = username;
                item.urls = vec![url];
                let id = item.id.clone();
                self.data.items.push(item);
                (id, true)
            }
        };
        let item = self
            .data
            .items
            .iter_mut()
            .find(|i| i.id == id && i.category == Category::Login && i.is_active());
        let added = match item {
            None => Err(std::io::Error::other(t!(
                "the login is not there any more",
                "il login non c'è più"
            ))),
            Some(item) => {
                if !new && before.iter().all(|(of, ..)| *of != id) {
                    before.push((id.clone(), item.passkeys.clone(), item.updated));
                }
                item.passkeys.push(passkey);
                item.updated = crate::time::now();
                Ok(item.title.clone())
            }
        };
        let done = added.and_then(|title| self.save().map(|()| title));
        if done.is_err() {
            if new {
                self.data.items.retain(|i| i.id != id);
            }
            for (of, passkeys, updated) in before {
                if let Some(item) = self.data.items.iter_mut().find(|i| i.id == of) {
                    item.passkeys = passkeys;
                    item.updated = updated;
                }
            }
        }
        done
    }
}
