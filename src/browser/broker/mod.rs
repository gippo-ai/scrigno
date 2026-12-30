//! What to ask the person, and what to answer on their behalf, when a browser wants a login.
//!
//! It never touches the window or the endpoint, so all of its rules can be tested directly.
//!
//! Rules that matter:
//! - The logins come from the page's address alone. Neither the page nor the extension can name one it does not cover.
//! - Only the real `scrigno` program is heard here; anything else is refused without troubling the person.
//! - An approval is for one browser (path and SHA-256) and one address, and ends at lock. A browser that cannot be
//!   identified is asked about every time.
//! - After a refusal, the same browser is refused for the same address for a short while without asking again. Hanging
//!   up while the person is being asked counts as one, so prompts cannot be shown over and over.
//! - An address with no login is not written down: the log must not become a list of the sites a person visits.

use super::address::Address;
use super::protocol::{Browser, Login, Question, Response, Want};
use crate::hub::wire::Code;
use crate::hub::{Incoming, MAX_WAITING, PeerInfo};
use crate::idle::Activity;
use crate::totp::Totp;
use crate::vault::{ActivityEntry, Category, Item, VaultData, outcome};
use std::collections::VecDeque;
use std::time::Duration;

/// How long a refusal lasts.
pub const COOLDOWN: Duration = Duration::from_secs(30);
/// How often a refusal that nobody was asked about is written down, for each reason: these cost nothing to produce, and
/// must not push real lines out of the log.
const LOG_EVERY: Duration = Duration::from_secs(10);
/// The most logins offered for one address, and how much of each name: together they must fit in one message.
const MAX_LOGINS: usize = 50;
const MAX_NAME: usize = 100;

/// One browser on one address.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Place {
    browser: String,
    exe: Option<[u8; 32]>,
    page: Address,
}

impl Place {
    pub(super) fn of(inc: &Incoming<Browser>) -> Place {
        Place {
            browser: inc.peer.requester_path.clone(),
            exe: inc.peer.requester_exe,
            page: inc.question.page.clone(),
        }
    }
}

struct Waiting {
    incoming: Incoming<Browser>,
    logins: Vec<Login>,
}

/// What the approval window shows.
pub struct Prompt<'a> {
    pub serial: u64,
    pub peer: &'a PeerInfo,
    pub question: &'a Question,
    pub logins: &'a [Login],
}

#[derive(Default)]
pub struct Broker {
    waiting: VecDeque<Waiting>,
    approved: Vec<Place>,
    refused: Vec<(Place, Activity)>,
    /// When a refusal nobody was asked about was last written down, by reason.
    quiet: Vec<(Code, Activity)>,
}

/// What an item has for a field, or nothing when it is empty.
fn value(item: &Item, want: Want) -> Option<String> {
    let v = match want {
        Want::Username => item.username.clone(),
        Want::Password => item.password.clone(),
        // the current code, never the seed it is made from
        Want::Otp => Totp::parse(&item.otp)?.now().0,
    };
    (!v.is_empty()).then_some(v)
}

/// Whether `i` is a login saved for `page`: the one rule for what an address may have.
pub(super) fn belongs(i: &Item, page: &Address) -> bool {
    let covers = |u: &String| Address::saved(u).is_some_and(|a| a.covers(page));
    i.category == Category::Login && i.is_active() && i.urls.iter().any(covers)
}

/// The logins saved for `page` that have something the page asks for.
fn matching<'a>(data: &'a VaultData, q: &'a Question) -> impl Iterator<Item = &'a Item> {
    (data.items.iter()).filter(|i| belongs(i, &q.page) && q.want.iter().any(|w| value(i, *w).is_some()))
}

fn logins(data: &VaultData, q: &Question) -> Vec<Login> {
    let short = |text: &str| crate::textsafe::short(text, MAX_NAME);
    let login = |i: &Item| Login {
        id: i.id.clone(),
        title: short(&i.title),
        username: short(&i.username),
    };
    matching(data, q).take(MAX_LOGINS).map(login).collect()
}

/// The values of login `id`, if it is still one for this page, with the words for the log.
fn fill(data: &VaultData, q: &Question, id: &str) -> Option<(Response, String)> {
    let item = matching(data, q).find(|i| i.id == id)?;
    let mut r = Response::default();
    r.ok = true;
    let mut given = Vec::new();
    for want in &q.want {
        let Some(v) = value(item, *want) else { continue };
        given.push(want.label());
        match want {
            Want::Username => r.username = Some(v),
            Want::Password => r.password = Some(v),
            Want::Otp => r.otp = Some(v),
        }
    }
    Some((r, format!("{} › {}", item.title, given.join(", "))))
}

pub(super) fn log(inc: &Incoming<Browser>, key: String, outcome: &str, detail: &str) -> ActivityEntry {
    ActivityEntry {
        time: crate::time::now(),
        process: crate::peer::display_name(&inc.peer.requester_path),
        key,
        outcome: outcome.into(),
        detail: format!("{} ({detail})", inc.question.page),
    }
}

fn gone() -> &'static str {
    t!("the login is not there any more", "il login non c'è più")
}

fn titles(logins: &[Login]) -> String {
    let shown: Vec<_> = logins.iter().take(3).map(|l| l.title.as_str()).collect();
    let more = if logins.len() > shown.len() { ", …" } else { "" };
    format!("{}{more}", shown.join(", "))
}

impl Broker {
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The request the window should show.
    pub fn front(&self) -> Option<Prompt<'_>> {
        let w = self.waiting.front()?;
        Some(Prompt {
            serial: w.incoming.serial,
            peer: &w.incoming.peer,
            question: &w.incoming.question,
            logins: &w.logins,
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
        if !inc.peer.is_scrigno {
            let why = t!("not the scrigno program", "non è il programma scrigno");
            // without the address: no login was looked for, so it may be one that has none
            let line = self.may_log(Code::Stranger).then(|| ActivityEntry {
                detail: why.into(),
                ..log(&inc, "—".into(), outcome::REFUSED, why)
            });
            inc.fail(Code::Stranger, "");
            return line;
        }
        let place = Place::of(&inc);
        let logins = logins(data, &inc.question);
        if logins.is_empty() {
            inc.fail(Code::NotFound, "");
            return None;
        }
        if self.refused.iter().any(|(p, _)| *p == place) {
            let why = t!("refused a moment ago", "rifiutata da poco");
            return self.refuse(inc, &logins, Code::Denied, why);
        }
        if self.approved.contains(&place) {
            let id = match (&inc.question.login, logins.as_slice()) {
                (Some(id), _) => id.clone(),
                (None, [only]) => only.id.clone(),
                (None, _) => {
                    let why = t!("names to choose from", "nomi tra cui scegliere");
                    let line = log(&inc, titles(&logins), outcome::ALLOWED, why);
                    let mut names = Response::default();
                    names.ok = true;
                    names.logins = logins;
                    inc.answer(names);
                    return Some(line);
                }
            };
            return match fill(data, &inc.question, &id) {
                Some((response, key)) => {
                    let line = log(&inc, key, outcome::ALLOWED, t!("already approved", "già approvata"));
                    inc.answer(response);
                    Some(line)
                }
                None => self.refuse(inc, &logins, Code::NotFound, gone()),
            };
        }
        if self.waiting.len() >= MAX_WAITING {
            let why = t!("too many requests waiting", "troppe richieste in attesa");
            return self.refuse(inc, &logins, Code::Busy, why);
        }
        self.waiting.push_back(Waiting { incoming: inc, logins });
        None
    }

    /// Say no without asking the person. `logins` are those saved for the address.
    fn refuse(&mut self, inc: Incoming<Browser>, logins: &[Login], code: Code, why: &str) -> Option<ActivityEntry> {
        let line = self
            .may_log(code)
            .then(|| log(&inc, titles(logins), outcome::REFUSED, why));
        inc.fail(code, "");
        line
    }

    fn may_log(&mut self, code: Code) -> bool {
        self.quiet.retain(|(_, at)| at.elapsed() < LOG_EVERY);
        let first = self.quiet.iter().all(|(c, _)| *c != code);
        if first {
            self.quiet.push((code, Activity::now()));
        }
        first
    }

    /// The person's answer to the request on screen: the login to fill in, or `None` to refuse.
    pub fn decide(&mut self, login: Option<&str>, data: &VaultData) -> Vec<ActivityEntry> {
        let Some(w) = self.waiting.pop_front() else {
            return vec![];
        };
        let place = Place::of(&w.incoming);
        let Some(id) = login else {
            self.refused.push((place, Activity::now()));
            let why = t!("denied by the person", "negata dalla persona");
            let line = log(&w.incoming, titles(&w.logins), outcome::REFUSED, why);
            w.incoming.fail(Code::Denied, "");
            return vec![line];
        };
        // read now and not when it was asked: the code may have changed meanwhile
        let Some((response, key)) = fill(data, &w.incoming.question, id) else {
            let line = log(&w.incoming, titles(&w.logins), outcome::UNANSWERED, gone());
            w.incoming.fail(Code::NotFound, "");
            return vec![line];
        };
        let how = if place.exe.is_some() {
            if !self.approved.contains(&place) {
                self.approved.push(place);
            }
            t!("until Scrigno locks", "fino al blocco di Scrigno")
        } else {
            t!("just this once", "solo questa volta")
        };
        let line = log(&w.incoming, key, outcome::ALLOWED, how);
        w.incoming.answer(response);
        vec![line]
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
                self.refused.push((Place::of(&w.incoming), Activity::now()));
                t!("the browser stopped waiting", "il browser ha smesso di aspettare")
            } else {
                self.waiting.push_back(w);
                continue;
            };
            lines.push(log(&w.incoming, titles(&w.logins), outcome::UNANSWERED, why));
        }
        lines
    }

    /// The vault was locked: answer everything waiting with "locked" and forget every approval and refusal.
    pub fn lock(&mut self) {
        for w in self.waiting.drain(..) {
            w.incoming.fail(Code::Locked, "");
        }
        self.approved.clear();
        self.refused.clear();
    }
}

#[cfg(test)]
mod tests;
