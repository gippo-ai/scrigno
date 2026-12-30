//! What to ask the person, and what to give, when a page has fields for a card or for the details of a person.
//!
//! Like the other brokers it never touches the window or the endpoint. What differs, and why:
//! - **Every request is confirmed in the window**, and nothing is approved in advance. A login belongs to an address, a card to
//!   none: nothing here can tell a shop from a false one, so the person has to, with the address in sight.
//! - The page gets the values that the window named, and no other. The PIN has no name in the message at all.
//! - The browser learns nothing of what is in the vault before the person says yes, but that there is nothing to offer.
//! - A card is not given to a page without encryption.
//! - An address goes in the log only when something was given to it: the log must not become a list of the shops visited.

mod values;

use super::address::Address;
use super::broker::{COOLDOWN, Place, belongs, log};
use super::protocol::{Browser, Response};
use crate::hub::wire::Code;
use crate::hub::{Incoming, MAX_WAITING, PeerInfo};
use crate::idle::Activity;
use crate::textsafe;
use crate::vault::{ActivityEntry, Category, Item, VaultData, known, outcome};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::VecDeque;
use zeroize::{Zeroize, ZeroizeOnDrop};

#[cfg(test)]
mod tests;

/// The most cards and people offered, and how much of each name.
const MAX_OFFERS: usize = 50;
const MAX_NAME: usize = 100;

/// Why there is no window: the vault has nothing for these fields.
pub const NO_DETAILS: &str = "no_details";
/// Why there is no window: all the page wants is a card, over a connection that is not encrypted.
pub const INSECURE: &str = "insecure";

/// Something a page has an empty field for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// Of a card, in the order the window names them.
    Number,
    Expiry,
    Code,
    Holder,
    /// Of a person.
    First,
    Last,
    Full,
    Email,
    Phone,
    /// The street and the number, where the city has a field of its own.
    Street,
    /// All of the address, in one field.
    Address,
    Postal,
    City,
    Province,
    Country,
}

impl Detail {
    pub fn is_of_card(self) -> bool {
        matches!(self, Detail::Number | Detail::Expiry | Detail::Code | Detail::Holder)
    }

    pub fn label(self) -> &'static str {
        match self {
            Detail::Number => t!("card number", "numero della carta"),
            Detail::Expiry => t!("expiry", "scadenza"),
            Detail::Code => t!("security code", "codice di sicurezza"),
            Detail::Holder => t!("cardholder", "titolare"),
            Detail::First => t!("first name", "nome"),
            Detail::Last => t!("last name", "cognome"),
            Detail::Full => t!("first and last name", "nome e cognome"),
            Detail::Email => t!("email", "email"),
            Detail::Phone => t!("phone", "telefono"),
            Detail::Street => t!("street and number", "via e numero"),
            Detail::Address => t!("full address", "indirizzo completo"),
            Detail::Postal => t!("postal code", "CAP"),
            Detail::City => t!("city", "città"),
            Detail::Province => t!("province", "provincia"),
            Detail::Country => t!("country", "paese"),
        }
    }
}

/// Which address of the page it is about, when the page says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Shipping,
    Billing,
}

/// What a page has empty fields for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Details {
    pub kinds: Vec<Detail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// The page keeps the card's fields in a frame of another site, where the extension has no access.
    #[serde(default)]
    pub framed: bool,
}

impl Details {
    /// The same, each kind once and in our order. `None` when there is none.
    pub fn check(mut self) -> Option<Details> {
        self.kinds.sort_unstable();
        self.kinds.dedup();
        (!self.kinds.is_empty()).then_some(self)
    }
}

/// One value for the page.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Given {
    #[zeroize(skip)]
    pub kind: Detail,
    pub text: String,
}

impl std::fmt::Debug for Given {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Given({:?})", self.kind)
    }
}

/// A card or a person the window offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub title: String,
    /// What tells it from the others: the last digits, or the name and the city.
    pub detail: String,
    /// What it has of what the page wants, and nothing else will be given.
    pub gives: Vec<Detail>,
    /// A card past its last month.
    pub expired: bool,
    /// Its address is in one line, and the page wants it in parts.
    pub in_one_piece: bool,
}

struct Waiting {
    incoming: Incoming<Browser>,
    details: Details,
    cards: Vec<Offer>,
    people: Vec<Offer>,
    has_login: bool,
}

/// What the window shows.
pub struct Prompt<'a> {
    pub serial: u64,
    pub peer: &'a PeerInfo,
    pub page: &'a Address,
    pub details: &'a Details,
    pub cards: &'a [Offer],
    pub people: &'a [Offer],
    /// A login is saved for this address: some reason to take it for the right one.
    pub has_login: bool,
}

impl Prompt<'_> {
    /// The page has fields for a card, which it does not get because the connection is not encrypted.
    pub fn is_card_refused(&self) -> bool {
        !is_safe(self.page) && self.details.kinds.iter().any(|k| k.is_of_card())
    }
}

/// The person's answer.
pub enum Choice {
    /// Fill in with the card and the person of these identifiers.
    Give {
        card: Option<String>,
        person: Option<String>,
    },
    Deny,
}

#[derive(Default)]
pub struct Filling {
    waiting: VecDeque<Waiting>,
    refused: Vec<(Place, Activity)>,
}

/// Whether what is typed in the page can be read on its way only by the site.
fn is_safe(page: &Address) -> bool {
    let host = page.host();
    page.is_https() || host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" || host == "[::1]"
}

/// The items of `category` with something the page wants: favourites first, then those changed last.
fn offers(data: &VaultData, category: Category, wanted: &[Detail]) -> Vec<Offer> {
    let short = |text: &str| textsafe::short(text, MAX_NAME);
    let mut items: Vec<&Item> = data
        .items
        .iter()
        .filter(|i| i.category == category && i.is_active())
        .collect();
    items.sort_by_key(|i| (!i.favorite, Reverse(i.updated)));
    let offer = |i: &Item| {
        let gives: Vec<Detail> = (wanted.iter().copied())
            .filter(|k| values::value(i, *k).is_some())
            .collect();
        let name = Some(i.subtitle()).filter(|n| !n.is_empty() && *n != i.title);
        let city = i.field(known::CITY).filter(|_| category == Category::Identity);
        let detail: Vec<String> = name.into_iter().chain(city).collect();
        let expiry = i.field(known::EXPIRY).filter(|_| category == Category::CreditCard);
        (!gives.is_empty()).then(|| Offer {
            id: i.id.clone(),
            title: short(&i.title),
            detail: short(&detail.join(", ")),
            gives,
            expired: expiry.is_some_and(|e| crate::watchtower::is_over(&e)),
            in_one_piece: wanted.contains(&Detail::Street) && values::is_in_one_piece(i),
        })
    };
    items.into_iter().filter_map(offer).take(MAX_OFFERS).collect()
}

/// The one to propose: the first, unless it has expired and another has not.
pub fn proposed(offers: &[Offer]) -> Option<&Offer> {
    offers.iter().find(|o| !o.expired).or(offers.first())
}

impl Filling {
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
            details: &w.details,
            cards: &w.cards,
            people: &w.people,
            has_login: w.has_login,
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

    /// What is refused here is not written down: nobody was asked.
    fn take(&mut self, mut inc: Incoming<Browser>, data: &VaultData) {
        let place = Place::of(&inc);
        let refused = self.refused.iter().any(|(p, _)| *p == place);
        let code = match inc.question.details.take() {
            None => Code::BadRequest,
            Some(_) if !inc.peer.is_scrigno => Code::Stranger,
            Some(_) if refused => Code::Denied,
            Some(_) if self.waiting.len() >= MAX_WAITING => Code::Busy,
            Some(details) => {
                let page = &inc.question.page;
                let (card, person): (Vec<_>, Vec<_>) = details.kinds.iter().partition(|k| k.is_of_card());
                let card = if is_safe(page) { card } else { vec![] };
                if card.is_empty() && person.is_empty() {
                    return inc.answer(because(INSECURE));
                }
                let cards = offers(data, Category::CreditCard, &card);
                let people = offers(data, Category::Identity, &person);
                if cards.is_empty() && people.is_empty() {
                    return inc.answer(because(NO_DETAILS));
                }
                let has_login = data.items.iter().any(|i| belongs(i, page));
                self.waiting.push_back(Waiting {
                    incoming: inc,
                    details,
                    cards,
                    people,
                    has_login,
                });
                return;
            }
        };
        inc.fail(code, "");
    }

    /// The person's answer to the request on screen. Returns what to record.
    pub fn decide(&mut self, choice: Choice, data: &VaultData) -> Vec<ActivityEntry> {
        let Some(w) = self.waiting.pop_front() else {
            return vec![];
        };
        let Choice::Give { card, person } = choice else {
            self.refused.push((Place::of(&w.incoming), Activity::now()));
            let line = w.unnamed(outcome::REFUSED, t!("denied by the person", "negata dalla persona"));
            w.incoming.fail(Code::Denied, "");
            return vec![line];
        };
        let mut given: Vec<Given> = Vec::new();
        let mut titles = Vec::new();
        for (picked, offers) in [(card, &w.cards), (person, &w.people)] {
            let Some(offer) = picked.and_then(|id| offers.iter().find(|o| o.id == id)) else {
                continue;
            };
            // it may have been changed or deleted since the window opened
            let item = data.items.iter().find(|i| i.id == offer.id && i.is_active());
            let Some(item) = item else { continue };
            titles.push(offer.title.clone());
            given.extend(
                (offer.gives.iter())
                    .filter_map(|kind| values::value(item, *kind).map(|text| Given { kind: *kind, text })),
            );
        }
        if given.is_empty() {
            let line = w.unnamed(
                outcome::UNANSWERED,
                t!("there was nothing left to give", "non c'era più niente da dare"),
            );
            w.incoming.answer(because(NO_DETAILS));
            return vec![line];
        }
        let kinds: Vec<_> = given.iter().map(|g| g.kind.label()).collect();
        let key = format!("{} › {}", titles.join(", "), kinds.join(", "));
        let line = log(
            &w.incoming,
            key,
            outcome::ALLOWED,
            t!("just this once", "solo questa volta"),
        );
        let mut yes = Response::default();
        yes.ok = true;
        yes.details = given;
        w.incoming.answer(yes);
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
                // like a refusal, so that a window cannot be shown over and over
                self.refused.push((Place::of(&w.incoming), Activity::now()));
                t!("the browser stopped waiting", "il browser ha smesso di aspettare")
            } else {
                self.waiting.push_back(w);
                continue;
            };
            lines.push(w.unnamed(outcome::UNANSWERED, why));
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

impl Waiting {
    /// A line for the log that does not say which address it was.
    fn unnamed(&self, outcome: &str, why: &str) -> ActivityEntry {
        let what = t!("a card or an identity", "una carta o un'identità");
        ActivityEntry {
            detail: why.into(),
            ..log(&self.incoming, what.into(), outcome, why)
        }
    }
}

fn because(code: &str) -> Response {
    let mut no = Response::default();
    no.code = code.into();
    no
}
