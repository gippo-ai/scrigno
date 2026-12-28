//! What to ask the person, and what to do with the answer, when they want a login typed in the browser to be saved, or a
//! password made there for a new login or in place of an old one.
//!
//! Like the other two brokers it never touches the window or the endpoint. What differs, and why:
//! - **Every login is confirmed in the window**, with the address and the names in sight. Nothing is approved in advance:
//!   what arrives here is written to the vault, and may take the place of a password that works.
//! - The logins that can be updated come from the page's address alone, by the rule that fills them in.
//! - Whether the password is one the vault has already is told to the person and never to the browser: otherwise
//!   whoever can ask could try passwords out.
//! - The vault is on disk before the browser hears that the login is saved (`Session::save_login`), and before a password
//!   made here is given to the page: one the site has and the vault does not would lock the person out.
//! - A password is made and chosen in the window. The page says only how long it may be.

use super::address::Address;
use super::broker::{COOLDOWN, Place, log};
use super::passkeys::NOT_SAVED;
use super::protocol::{Browser, Response};
use crate::hub::wire::Code;
use crate::hub::{Incoming, MAX_WAITING, PeerInfo};
use crate::idle::Activity;
use crate::textsafe;
use crate::vault::{ActivityEntry, Category, Item, NewLogin, Session, VaultData, outcome};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[cfg(test)]
mod tests;

/// The longest username and password taken, in characters. `extension/page.js` has the same limits.
const MAX_USERNAME: usize = 200;
const MAX_PASSWORD: usize = 1000;
/// A field that takes fewer characters than this is not one to make a password for. The page's script knows it too.
const SHORTEST: usize = 8;
/// The most logins offered, and how much of each name.
const MAX_LOGINS: usize = 50;
const MAX_NAME: usize = 100;
/// How many replaced passwords can be given as the one in use, and for how many seconds a try counts as part of the same
/// change.
const PAST: usize = 3;
const RETRY_WITHIN: i64 = 15 * 60;

/// A login as it was typed in the page.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Typed {
    /// Empty when the page has no field for it.
    #[serde(default)]
    pub username: String,
    pub password: String,
    /// The page asks for the password in use too: it is there to change the one of a login, not to make a new login.
    #[serde(default)]
    pub change: bool,
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Typed(…)")
    }
}

/// A username without characters that cannot be seen; `None` when it is too long.
fn clean(username: &str) -> Option<String> {
    let shown: String = username.chars().filter(|c| !textsafe::is_hidden(*c)).collect();
    let name = shown.trim();
    (name.chars().count() <= MAX_USERNAME).then(|| name.into())
}

impl Typed {
    /// The same, with a username fit to be shown and kept. The password is left as it is, spaces included. `None` when
    /// there is no password or one of the two is too long.
    pub fn check(mut self) -> Option<Typed> {
        self.username = clean(&self.username)?;
        (!self.password.is_empty() && self.password.chars().count() <= MAX_PASSWORD).then_some(self)
    }
}

/// What a page that asks for a new password says of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    /// Empty when nothing is typed, or there is no field for it.
    #[serde(default)]
    pub username: String,
    /// The page asks for the password in use too, as for a typed login.
    #[serde(default)]
    pub change: bool,
    /// Its field for that is empty.
    #[serde(default)]
    pub current: bool,
    /// The most characters its fields take.
    #[serde(default)]
    pub max: Option<usize>,
}

impl Wanted {
    pub fn check(mut self) -> Option<Wanted> {
        self.username = clean(&self.username)?;
        self.max.is_none_or(|m| m >= SHORTEST).then_some(self)
    }

    /// The most characters a password made for it may have.
    pub fn room(&self) -> usize {
        self.max.unwrap_or(MAX_PASSWORD).min(MAX_PASSWORD)
    }
}

/// A login to keep: typed in the page, or one that a password is to be made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keep {
    Typed(Typed),
    Wanted(Wanted),
}

impl Keep {
    pub fn username(&self) -> &str {
        match self {
            Keep::Typed(t) => &t.username,
            Keep::Wanted(w) => &w.username,
        }
    }

    /// The page is one to change a password.
    pub fn is_change(&self) -> bool {
        match self {
            Keep::Typed(t) => t.change,
            Keep::Wanted(w) => w.change,
        }
    }

    fn typed_password(&self) -> Option<&str> {
        match self {
            Keep::Typed(t) => Some(&t.password),
            Keep::Wanted(_) => None,
        }
    }
}

/// Where the login can go: a login of this address, or a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Empty for a new login.
    pub id: String,
    pub title: String,
    pub username: String,
    /// It has this very password already.
    pub same: bool,
    /// When each of its last passwords was replaced, newest first.
    pub past: Vec<i64>,
}

impl Target {
    /// The password from before the changes of the last few minutes, as an index of `past`. `None` when there were none, and the
    /// site has the one in the login. Otherwise only the person knows whether the site took them: the login is
    /// updated before the site is, so after a change that did not go through it is the one from before the last few tries.
    pub fn before_tries(&self, now: i64) -> Option<usize> {
        self.past.iter().rposition(|t| (0..RETRY_WITHIN).contains(&(now - t)))
    }
}

struct Waiting {
    incoming: Incoming<Browser>,
    keep: Keep,
    targets: Vec<Target>,
    proposed: Option<String>,
}

/// What the approval window shows.
pub struct Prompt<'a> {
    pub serial: u64,
    pub peer: &'a PeerInfo,
    pub page: &'a Address,
    pub keep: &'a Keep,
    pub targets: &'a [Target],
    /// The identifier of the target to propose; `None` when only the person can tell which.
    pub proposed: Option<&'a str>,
}

/// The person's answer.
pub enum Choice {
    /// Save it in the target of this identifier. The username counts for a new login, or for one that has none; `made` is
    /// the password made in the window, when one is wanted.
    Save {
        id: String,
        username: String,
        made: Zeroizing<String>,
        /// The password to give as the one in use: an index of `Target::past`, or `None` for the one the login has.
        past: Option<usize>,
    },
    Deny,
}

/// What came of a decision: a line for the log, and what to tell the person if it went wrong.
#[derive(Default)]
pub struct Outcome {
    pub lines: Vec<ActivityEntry>,
    pub trouble: Option<String>,
}

#[derive(Default)]
pub struct Saving {
    waiting: VecDeque<Waiting>,
    refused: Vec<(Place, Activity)>,
}

/// The name of a new login.
fn title(page: &Address) -> &str {
    let host = page.host();
    host.strip_prefix("www.").filter(|h| h.contains('.')).unwrap_or(host)
}

/// Where a login can go, and which of these to propose.
fn targets(data: &VaultData, page: &Address, keep: &Keep) -> (Vec<Target>, Option<String>) {
    let short = |text: &str| textsafe::short(text, MAX_NAME);
    let covers = |i: &&Item| {
        i.category == Category::Login
            && i.is_active()
            && i.urls.iter().any(|u| Address::saved(u).is_some_and(|a| a.covers(page)))
    };
    let username = keep.username();
    let of_this_name = |i: &Item| !username.is_empty() && i.username.trim().eq_ignore_ascii_case(username);
    let mut logins: Vec<&Item> = data.items.iter().filter(covers).collect();
    logins.sort_by_key(|i| !of_this_name(i));
    logins.truncate(MAX_LOGINS);
    // a page that asks for a password alone does not say whose it is: the only login there is, or nobody can tell
    let update = match logins.as_slice() {
        [only] if username.is_empty() => Some(only.id.clone()),
        [first, ..] if of_this_name(first) => Some(first.id.clone()),
        _ => None,
    };
    let any = !logins.is_empty();
    let mut list: Vec<_> = logins
        .into_iter()
        .map(|i| Target {
            id: i.id.clone(),
            title: short(&i.title),
            username: short(&i.username),
            same: keep.typed_password() == Some(i.password.as_str()),
            past: i.password_history.iter().take(PAST).map(|(t, _)| *t).collect(),
        })
        .collect();
    let new = Target {
        id: String::new(),
        title: t!("New login", "Nuovo login").into(),
        username: String::new(),
        same: false,
        past: vec![],
    };
    // to change a password there must be a login, and proposing a new one would leave the old password in the right one
    let change = keep.is_change() && any;
    list.insert(if update.is_some() || change { list.len() } else { 0 }, new);
    let proposed = update.or((!change).then(String::new));
    (list, proposed)
}

impl Waiting {
    fn line(&self, outcome: &str, detail: &str) -> ActivityEntry {
        let what = match self.keep {
            Keep::Typed(_) => t!("save a login", "salva un login"),
            Keep::Wanted(_) => t!("create a password", "crea una password"),
        };
        let mut line = log(&self.incoming, what.into(), outcome, detail);
        // an address that has no login, and gets none, is not written down: the log must not become a list of the sites a
        // person visits
        if outcome != outcome::ALLOWED && self.targets.iter().all(|t| t.id.is_empty()) {
            line.detail = detail.into();
        }
        line
    }
}

impl Saving {
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The request the window should show.
    pub fn front(&self) -> Option<Prompt<'_>> {
        let w = self.waiting.front()?;
        Some(Prompt {
            serial: w.incoming.serial,
            peer: &w.incoming.peer,
            page: &w.incoming.question.page,
            keep: &w.keep,
            targets: &w.targets,
            proposed: w.proposed.as_deref(),
        })
    }

    /// Handle new requests against the unlocked vault. Returns what to record in the activity log.
    pub fn intake(&mut self, incoming: Vec<Incoming<Browser>>, data: &VaultData) -> Vec<ActivityEntry> {
        let lines = self.expire();
        for inc in incoming {
            if !inc.is_gone() {
                self.take(inc, data);
            }
        }
        lines
    }

    /// What is refused here is not written down: nobody was asked, and the address may be one with no login.
    fn take(&mut self, mut inc: Incoming<Browser>, data: &VaultData) {
        let place = Place::of(&inc);
        let refused = self.refused.iter().any(|(p, _)| *p == place);
        let code = match inc.question.keep.take() {
            None => Code::BadRequest,
            Some(_) if !inc.peer.is_scrigno => Code::Stranger,
            Some(_) if refused => Code::Denied,
            Some(_) if self.waiting.len() >= MAX_WAITING => Code::Busy,
            Some(keep) => {
                let (targets, proposed) = targets(data, &inc.question.page, &keep);
                self.waiting.push_back(Waiting {
                    incoming: inc,
                    keep,
                    targets,
                    proposed,
                });
                return;
            }
        };
        inc.fail(code, "");
    }

    /// The person's answer to the request on screen.
    pub fn decide(&mut self, choice: Choice, session: &mut Session) -> Outcome {
        let Some(w) = self.waiting.pop_front() else {
            return Outcome::default();
        };
        let Choice::Save {
            id,
            username,
            made,
            past,
        } = choice
        else {
            self.refused.push((Place::of(&w.incoming), Activity::now()));
            let line = w.line(outcome::REFUSED, t!("denied by the person", "negata dalla persona"));
            w.incoming.fail(Code::Denied, "");
            return Outcome {
                lines: vec![line],
                trouble: None,
            };
        };
        let password = w.keep.typed_password().unwrap_or(made.as_str());
        if password.is_empty() {
            w.incoming.fail(Code::BadRequest, "");
            return Outcome::default();
        }
        let mut yes = Response::default();
        yes.ok = true;
        if let Keep::Wanted(wanted) = &w.keep {
            yes.fresh = Some(made.to_string());
            // only what the page has an empty field for
            let item = session.data.items.iter().find(|i| i.id == id);
            let old = item.and_then(|i| match past {
                None => Some(i.password.clone()),
                Some(n) => i.password_history.get(n).map(|(_, p)| p.clone()),
            });
            yes.password = old.filter(|p| wanted.current && !p.is_empty());
            yes.username = Some(username.trim().to_string()).filter(|u| wanted.username.is_empty() && !u.is_empty());
        }
        // what the person confirmed is saved even if the browser has stopped waiting: it may be the only copy
        let page = &w.incoming.question.page;
        let new = NewLogin {
            title: title(page),
            url: &page.to_string(),
            username: username.trim(),
            password,
        };
        match session.save_login((!id.is_empty()).then_some(id.as_str()), &new) {
            Ok(title) => {
                let how = if id.is_empty() {
                    t!("new login", "nuovo login")
                } else if w.targets.iter().any(|t| t.id == id && t.same) {
                    t!("it was there already", "c'era già")
                } else {
                    t!("updated", "aggiornato")
                };
                let mut line = w.line(outcome::ALLOWED, how);
                line.key = format!("{title} › {}", line.key);
                w.incoming.answer(yes);
                Outcome {
                    lines: vec![line],
                    trouble: None,
                }
            }
            Err(e) => {
                let line = w.line(outcome::UNANSWERED, &e.to_string());
                let mut no = Response::default();
                no.code = NOT_SAVED.into();
                w.incoming.answer(no);
                Outcome {
                    lines: vec![line],
                    trouble: Some(e.to_string()),
                }
            }
        }
    }

    /// Drop waiting requests past their deadline or whose browser hung up, and old refusals. Returns what to record.
    pub fn expire(&mut self) -> Vec<ActivityEntry> {
        self.refused.retain(|(_, since)| since.elapsed() < COOLDOWN);
        let now = std::time::Instant::now();
        let mut lines = Vec::new();
        for w in std::mem::take(&mut self.waiting) {
            let why = if w.incoming.deadline <= now {
                t!("no answer in time", "nessuna risposta in tempo")
            } else if w.incoming.is_gone() {
                // like a refusal, so that a window cannot be shown over and over
                self.refused.push((Place::of(&w.incoming), Activity::now()));
                t!("the browser stopped waiting", "il browser ha smesso di aspettare")
            } else {
                self.waiting.push_back(w);
                continue;
            };
            lines.push(w.line(outcome::UNANSWERED, why));
            w.incoming.fail(Code::Timeout, "");
        }
        lines
    }

    /// The vault was locked: answer everything waiting with "locked" and forget every refusal.
    pub fn lock(&mut self) {
        for w in self.waiting.drain(..) {
            w.incoming.fail(Code::Locked, "");
        }
        self.refused.clear();
    }
}
