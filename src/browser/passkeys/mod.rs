//! What to ask the person, and what to answer on their behalf, when a site wants to make or use a passkey.
//!
//! Like the broker for logins it never touches the window or the endpoint. What differs, and why:
//! - **Nothing is ever approved in advance.** A fill follows a press in the browser; this comes from the page, and the
//!   person's answer is what the signature states ("user present").
//! - "User verified" is stated only when the window says that the master password was typed for this request.
//! - A request the page takes back is not a refusal: sites often cancel one to start another. Only one that does it over
//!   and over is made to wait.
//! - `NotFound` means "not for Scrigno": the extension then lets the browser answer, as if Scrigno were not there.
//! - A new passkey is on disk before the site hears of it (`Session::add_passkey`).

use super::address::Address;
use super::broker::{Place, log};
use super::ceremony::{Ceremony, Kind, Made, Verify};
use super::protocol::{Browser, Response};
use crate::hub::wire::Code;
use crate::hub::{Incoming, MAX_WAITING, PeerInfo};
use crate::idle::Activity;
use crate::passkey::{authenticator, decode, encode};
use crate::textsafe;
use crate::vault::{ActivityEntry, Category, Item, Keep, Passkey, Session, VaultData, outcome};
use std::collections::VecDeque;
use std::time::Duration;

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;

/// How long a refusal lasts.
const COOLDOWN: Duration = Duration::from_secs(30);
/// A page that takes back this many requests within `CANCEL_WITHIN` is refused for a while.
const CANCELS: usize = 5;
const CANCEL_WITHIN: Duration = Duration::from_secs(60);
/// The most accounts offered, and how much of each name.
const MAX_ACCOUNTS: usize = 50;
const MAX_NAME: usize = 100;

/// The answers of this service that are not one of `Code`'s names. The extension acts on them.
pub const USE_BROWSER: &str = "browser";
pub const EXISTS: &str = "exists";
pub const NOT_SAVED: &str = "not_saved";

/// One line to pick from: when signing in, a passkey; when making one, the login to keep it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    /// The passkey's or the login's identifier; empty for a new login.
    pub id: String,
    pub title: String,
    pub name: String,
}

struct Waiting {
    incoming: Incoming<Browser>,
    ceremony: Ceremony,
    accounts: Vec<Account>,
    /// The site named a passkey that is here: it must not get a second one.
    exists: bool,
}

/// What the approval window shows.
pub struct Prompt<'a> {
    pub serial: u64,
    pub peer: &'a PeerInfo,
    pub page: &'a Address,
    pub ceremony: &'a Ceremony,
    pub accounts: &'a [Account],
    pub exists: bool,
}

/// The person's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Go on with the account of this identifier. `verified`: the master password was typed for it, and is right.
    Allow {
        id: String,
        verified: bool,
    },
    /// Let the browser's own passkeys, or a security key, answer.
    Browser,
    Deny,
}

/// What came of a decision: lines for the log, and what to tell the person if it went wrong.
#[derive(Default)]
pub struct Outcome {
    pub lines: Vec<ActivityEntry>,
    pub trouble: Option<String>,
}

#[derive(Default)]
pub struct Passkeys {
    waiting: VecDeque<Waiting>,
    refused: Vec<(Place, Activity)>,
    cancelled: Vec<(Place, Activity)>,
}

fn active_logins(data: &VaultData) -> impl Iterator<Item = &Item> {
    data.items
        .iter()
        .filter(|i| i.category == Category::Login && i.is_active())
}

/// The passkeys that would do: the site's, or those of them it names.
fn usable<'a>(data: &'a VaultData, c: &'a Ceremony) -> impl Iterator<Item = (&'a Item, &'a Passkey)> {
    let named: &[String] = match &c.kind {
        Kind::Get { allow } => allow,
        Kind::Create { .. } => &[],
    };
    active_logins(data)
        .flat_map(|i| i.passkeys.iter().map(move |p| (i, p)))
        .filter(move |(_, p)| p.rp_id == c.rp_id && (named.is_empty() || named.contains(&p.id)))
}

fn accounts(data: &VaultData, page: &Address, c: &Ceremony) -> Vec<Account> {
    let short = |text: &str| textsafe::short(text, MAX_NAME);
    match &c.kind {
        Kind::Get { .. } => {
            let mut list: Vec<_> = usable(data, c).collect();
            // one that was replaced comes last, and says so: it is the one that works if the site never recorded the newer
            list.sort_by_key(|(_, p)| p.replaced);
            list.into_iter()
                .take(MAX_ACCOUNTS)
                .map(|(i, p)| Account {
                    id: p.id.clone(),
                    title: short(&i.title),
                    name: if p.replaced {
                        tf!("{} (the older one)", "{} (la più vecchia)", short(p.account()))
                    } else {
                        short(p.account())
                    },
                })
                .collect()
        }
        Kind::Create { user_name, .. } => {
            let covers = |i: &&Item| i.urls.iter().any(|u| Address::saved(u).is_some_and(|a| a.covers(page)));
            let mut list: Vec<_> = active_logins(data)
                .filter(covers)
                .take(MAX_ACCOUNTS)
                .map(|i| Account {
                    id: i.id.clone(),
                    title: short(&i.title),
                    name: short(&i.username),
                })
                .collect();
            // the login with the name the site uses comes first, and the first is the one proposed. With no such login a
            // new one is: a passkey in another person's login would be hard to find again
            let same = |a: &Account| !user_name.is_empty() && a.name.eq_ignore_ascii_case(user_name);
            list.sort_by_key(|a| !same(a));
            let new = Account {
                id: String::new(),
                title: t!("New login", "Nuovo login").into(),
                name: user_name.clone(),
            };
            let at = if list.first().is_some_and(same) { list.len() } else { 0 };
            list.insert(at, new);
            list
        }
    }
}

fn is_known(data: &VaultData, c: &Ceremony) -> bool {
    let Kind::Create { exclude, .. } = &c.kind else {
        return false;
    };
    active_logins(data)
        .flat_map(|i| &i.passkeys)
        .any(|p| p.rp_id == c.rp_id && exclude.contains(&p.id))
}

impl Waiting {
    fn what(&self) -> String {
        match self.ceremony.kind {
            Kind::Create { .. } => tf!("new passkey › {}", "nuova passkey › {}", self.ceremony.rp_id),
            Kind::Get { .. } => format!("passkey › {}", self.ceremony.rp_id),
        }
    }

    fn line(&self, outcome: &str, detail: &str) -> ActivityEntry {
        log(&self.incoming, self.what(), outcome, detail)
    }

    fn answer(self, code: &str, made: Option<Made>) {
        let mut r = Response::default();
        r.ok = made.is_some();
        r.code = code.into();
        r.passkey = made;
        self.incoming.answer(r);
    }
}

impl Passkeys {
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
            ceremony: &w.ceremony,
            accounts: &w.accounts,
            exists: w.exists,
        })
    }

    /// Handle new requests against the unlocked vault. Returns what to record in the activity log.
    pub fn intake(&mut self, incoming: Vec<Incoming<Browser>>, data: &VaultData) -> Vec<ActivityEntry> {
        let mut lines = self.expire();
        for inc in incoming {
            if !inc.is_gone() {
                lines.extend(self.take(inc, data));
            }
        }
        lines
    }

    fn take(&mut self, inc: Incoming<Browser>, data: &VaultData) -> Option<ActivityEntry> {
        let Some(ceremony) = inc.question.passkey.clone() else {
            inc.fail(Code::BadRequest, "");
            return None;
        };
        if !inc.peer.is_scrigno {
            inc.fail(Code::Stranger, "");
            return None;
        }
        let accounts = accounts(data, &inc.question.page, &ceremony);
        if accounts.is_empty() {
            // not written down: the log must not become a list of the sites a person visits
            inc.fail(Code::NotFound, "");
            return None;
        }
        let place = Place::of(&inc);
        if self.refused.iter().any(|(p, _)| *p == place) {
            // the person knows: it was their answer, or the page's own doing
            inc.fail(Code::Denied, "");
            return None;
        }
        let w = Waiting {
            exists: is_known(data, &ceremony),
            incoming: inc,
            ceremony,
            accounts,
        };
        if self.waiting.len() >= MAX_WAITING {
            let line = w.line(
                outcome::REFUSED,
                t!("too many requests waiting", "troppe richieste in attesa"),
            );
            w.answer(Code::Busy.as_str(), None);
            return Some(line);
        }
        self.waiting.push_back(w);
        None
    }

    /// The person's answer to the request on screen.
    pub fn decide(&mut self, choice: Choice, session: &mut Session) -> Outcome {
        let Some(w) = self.waiting.pop_front() else {
            return Outcome::default();
        };
        let done = |line| Outcome {
            lines: vec![line],
            trouble: None,
        };
        let (id, verified) = match choice {
            Choice::Browser => {
                w.answer(USE_BROWSER, None);
                return Outcome::default();
            }
            Choice::Deny => {
                self.refused.push((Place::of(&w.incoming), Activity::now()));
                let line = w.line(outcome::REFUSED, t!("denied by the person", "negata dalla persona"));
                // what else the same page has in the queue is refused with it
                let place = Place::of(&w.incoming);
                let (same, others) = self.waiting.drain(..).partition(|o| Place::of(&o.incoming) == place);
                self.waiting = others;
                for w in std::iter::once(w).chain::<VecDeque<Waiting>>(same) {
                    w.answer(Code::Denied.as_str(), None);
                }
                return done(line);
            }
            Choice::Allow { id, verified } => (id, verified),
        };
        if w.incoming.is_gone() {
            // taken back while the person was answering: a passkey nobody hears about must not be made
            return done(w.line(outcome::UNANSWERED, stopped()));
        }
        if w.exists {
            let line = w.line(outcome::REFUSED, t!("there is one already", "ce n'è già una"));
            w.answer(EXISTS, None);
            return done(line);
        }
        if w.ceremony.verify == Verify::Required && !verified {
            let line = w.line(
                outcome::REFUSED,
                t!("the password was not typed", "la password non è stata digitata"),
            );
            w.answer(Code::Denied.as_str(), None);
            return done(line);
        }
        let origin = w.incoming.question.page.to_string();
        let ceremony = authenticator::Ceremony {
            rp_id: &w.ceremony.rp_id,
            origin: &origin,
            challenge: &w.ceremony.challenge,
            verified,
        };
        let made = match &w.ceremony.kind {
            Kind::Create {
                user_handle,
                user_name,
                display_name,
                ..
            } => {
                let new = ceremony.create();
                let passkey = Passkey {
                    id: encode(&new.id),
                    rp_id: w.ceremony.rp_id.clone(),
                    user_handle: user_handle.clone(),
                    user_name: user_name.clone(),
                    display_name: display_name.clone(),
                    private_key: encode(&*new.private_key),
                    created: crate::time::now(),
                    replaced: false,
                };
                let keep = if id.is_empty() {
                    Keep::New {
                        title: w.ceremony.rp_id.clone(),
                        username: passkey.account().to_string(),
                        url: origin.clone(),
                    }
                } else {
                    Keep::In(id)
                };
                session.add_passkey(keep, passkey).map(|title| {
                    let made = Made {
                        id: encode(&new.id),
                        client_data: encode(&new.client_data),
                        authenticator_data: encode(&new.authenticator_data),
                        attestation: Some(encode(&new.attestation)),
                        public_key: Some(encode(&new.public_key)),
                        ..Default::default()
                    };
                    (title, made)
                })
            }
            Kind::Get { .. } => sign(&session.data, &w.ceremony, &ceremony, &id).ok_or_else(|| {
                std::io::Error::other(t!("the passkey is not there any more", "la passkey non c'è più"))
            }),
        };
        match made {
            Ok((title, made)) => {
                let how = if verified {
                    t!("with the master password", "con la password principale")
                } else {
                    t!("just this once", "solo questa volta")
                };
                let mut line = w.line(outcome::ALLOWED, how);
                line.key = format!("{title} › {}", line.key);
                w.answer("", Some(made));
                done(line)
            }
            Err(e) => {
                let line = w.line(outcome::UNANSWERED, &e.to_string());
                w.answer(NOT_SAVED, None);
                Outcome {
                    lines: vec![line],
                    trouble: Some(e.to_string()),
                }
            }
        }
    }

    /// Drop waiting requests past their deadline or taken back by the page, and old refusals. Returns what to record.
    pub fn expire(&mut self) -> Vec<ActivityEntry> {
        self.refused.retain(|(_, since)| since.elapsed() < COOLDOWN);
        self.cancelled.retain(|(_, since)| since.elapsed() < CANCEL_WITHIN);
        let now = std::time::Instant::now();
        let mut lines = Vec::new();
        for w in std::mem::take(&mut self.waiting) {
            // the time first: when it runs out the hub withdraws the request too, and that is not the page's doing
            if w.incoming.deadline <= now {
                let why = t!("no answer in time", "nessuna risposta in tempo");
                lines.push(w.line(outcome::UNANSWERED, why));
                w.answer(Code::Timeout.as_str(), None);
            } else if w.incoming.is_gone() {
                let place = Place::of(&w.incoming);
                self.cancelled.push((place.clone(), Activity::now()));
                if self.cancelled.iter().filter(|(p, _)| *p == place).count() >= CANCELS {
                    self.cancelled.retain(|(p, _)| *p != place);
                    self.refused.push((place, Activity::now()));
                    lines.push(w.line(outcome::UNANSWERED, stopped()));
                }
            } else {
                self.waiting.push_back(w);
            }
        }
        lines
    }

    /// The vault was locked: answer everything waiting with "locked" and forget every refusal.
    pub fn lock(&mut self) {
        for w in self.waiting.drain(..) {
            w.answer(Code::Locked.as_str(), None);
        }
        self.refused.clear();
        self.cancelled.clear();
    }
}

fn stopped() -> &'static str {
    t!("the page stopped waiting", "la pagina ha smesso di aspettare")
}

/// Sign in with the passkey `id`, if it is still one that would do. Returns the login's title too.
fn sign(data: &VaultData, asked: &Ceremony, c: &authenticator::Ceremony, id: &str) -> Option<(String, Made)> {
    let (item, passkey) = usable(data, asked).find(|(_, p)| p.id == id)?;
    let key = zeroize::Zeroizing::new(decode(&passkey.private_key)?);
    let signed = c.sign(&key)?;
    let made = Made {
        id: passkey.id.clone(),
        client_data: encode(&signed.client_data),
        authenticator_data: encode(&signed.authenticator_data),
        signature: Some(encode(&signed.signature)),
        user_handle: Some(passkey.user_handle.clone()),
        ..Default::default()
    };
    Some((item.title.clone(), made))
}
