//! Saving a login typed in the browser: on disk or not kept at all, because the browser is about to say that it is safe.

use super::Session;
use crate::vault::{Category, HISTORY, Item};

/// What was typed, and what a login made of it is called.
pub struct NewLogin<'a> {
    pub title: &'a str,
    pub url: &'a str,
    pub username: &'a str,
    pub password: &'a str,
}

impl Session {
    /// Save `typed` as a new login, or put its password in the login `into`, whose old password goes to its history.
    /// Returns the login's title. When it cannot be saved, nothing has changed.
    pub fn save_login(&mut self, into: Option<&str>, typed: &NewLogin) -> std::io::Result<String> {
        let now = crate::time::now();
        let Some(id) = into else {
            let vault = self.data.vaults.first().map(|v| v.id.clone()).unwrap_or_default();
            let mut item = Item::new(Category::Login, &vault);
            item.title = typed.title.into();
            item.username = typed.username.into();
            item.password = typed.password.into();
            item.urls = vec![typed.url.into()];
            let id = item.id.clone();
            self.data.items.push(item);
            return match self.save() {
                Ok(()) => Ok(typed.title.into()),
                Err(e) => {
                    self.data.items.retain(|i| i.id != id);
                    Err(e)
                }
            };
        };
        let there = |i: &Item| i.id == id && i.category == Category::Login && i.is_active();
        let Some(at) = self.data.items.iter().position(there) else {
            let gone = t!("the login is not there any more", "il login non c'è più");
            return Err(std::io::Error::other(gone));
        };
        let before = self.data.items[at].clone();
        let item = &mut self.data.items[at];
        if item.username.is_empty() {
            item.username = typed.username.into();
        }
        if item.password != typed.password {
            let old = std::mem::replace(&mut item.password, typed.password.into());
            if !old.is_empty() {
                item.password_history.insert(0, (now, old));
                item.password_history.truncate(HISTORY);
            }
        }
        if item.password == before.password && item.username == before.username {
            return Ok(before.title.clone());
        }
        item.updated = now;
        match self.save() {
            Ok(()) => Ok(before.title.clone()),
            Err(e) => {
                self.data.items[at] = before;
                Err(e)
            }
        }
    }
}
