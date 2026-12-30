//! Security review of the vault: weak, reused, leaked and expiring credentials, insecure sites, weak keys, and an
//! overall score.

use crate::generator::{Strength, strength_of};
use crate::vault::{Category, VaultData};
use sha2::Digest;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Issue {
    Breached,
    Weak,
    Reused,
    Unsecured,
    Expiring,
    Expired,
    WeakSshKey,
}

impl Issue {
    pub const ALL: [Issue; 7] = [
        Issue::Breached,
        Issue::Weak,
        Issue::Reused,
        Issue::Unsecured,
        Issue::Expired,
        Issue::Expiring,
        Issue::WeakSshKey,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Issue::Breached => t!("Breached passwords", "Password in violazioni note"),
            Issue::Weak => t!("Weak passwords", "Password deboli"),
            Issue::Reused => t!("Reused passwords", "Password riutilizzate"),
            Issue::Unsecured => t!("Unsecured websites", "Siti web non protetti"),
            Issue::Expiring => t!("Expiring items", "Elementi in scadenza"),
            Issue::Expired => t!("Expired items", "Elementi scaduti"),
            Issue::WeakSshKey => t!("Weak SSH keys", "Chiavi SSH deboli"),
        }
    }
    /// The problem in words, for the item it was found in (the Security page speaks of many items, this of one).
    pub fn about_item(self) -> &'static str {
        match self {
            Issue::Breached => t!(
                "This password appears in known breaches: change it now, wherever you use it.",
                "Questa password compare in violazioni note: cambiala subito, ovunque la usi."
            ),
            Issue::Weak => t!(
                "This password is easy to guess: replace it with a generated one.",
                "Questa password è facile da indovinare: sostituiscila con una generata."
            ),
            Issue::Reused => t!(
                "The same password is used in several places: use a different one for each.",
                "La stessa password è usata in più posti: usane una diversa per ognuno."
            ),
            Issue::Unsecured => t!(
                "This site uses http://: data travels unencrypted.",
                "Questo sito usa http://: i dati viaggiano in chiaro."
            ),
            Issue::Expiring => t!(
                "This item expires within 30 days.",
                "Questo elemento scade entro 30 giorni."
            ),
            Issue::Expired => t!("This item has already expired.", "Questo elemento è già scaduto."),
            Issue::WeakSshKey => t!(
                "This RSA key has fewer than 2048 bits: it is no longer considered secure.",
                "Questa chiave RSA ha meno di 2048 bit: non è più considerata sicura."
            ),
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Issue::Breached => t!(
                "These passwords appear in lists of leaked data (checked against the file you chose): \
                 change them now, wherever you use them.",
                "Queste password compaiono in elenchi di dati trapelati (controllo sul file che hai scelto): \
                 cambiale subito, ovunque le usi."
            ),
            Issue::Weak => t!(
                "These passwords are easy to guess. Replace them with generated passwords.",
                "Queste password sono facili da indovinare. Sostituiscile con password generate."
            ),
            Issue::Reused => t!(
                "The same password is used in several places: if one site is breached, so are the others.",
                "La stessa password è usata in più posti: se un sito viene violato, lo sono anche gli altri."
            ),
            Issue::Unsecured => t!(
                "These addresses use http:// instead of https://: data travels unencrypted.",
                "Questi indirizzi usano http:// invece di https://: i dati viaggiano in chiaro."
            ),
            Issue::Expiring => t!(
                "These items expire within 30 days.",
                "Questi elementi scadono entro 30 giorni."
            ),
            Issue::Expired => t!("These items have already expired.", "Questi elementi sono già scaduti."),
            Issue::WeakSshKey => t!(
                "RSA keys under 2048 bits are no longer considered secure.",
                "Chiavi RSA sotto i 2048 bit non sono più considerate sicure."
            ),
        }
    }
}

#[derive(Clone)]
pub struct Report {
    pub by_issue: Vec<(Issue, Vec<String>)>,
    /// 0..=100
    pub score: u32,
    pub counted: usize,
}

/// Parse "MM/AAAA" or "MM/AA" into (year, month).
pub fn parse_month_year(s: &str) -> Option<(i32, u32)> {
    let (m, y) = s.trim().split_once('/')?;
    let m: u32 = m.trim().parse().ok()?;
    let mut y: i32 = y.trim().parse().ok()?;
    if y < 100 {
        y += 2000;
    }
    // a free-text field: anything outside a plausible year is not a date (and keeps the month arithmetic in range)
    if (1..=12).contains(&m) && (1900..=9999).contains(&y) {
        Some((y, m))
    } else {
        None
    }
}

/// Whether the last month of a card has passed. What is not a month and a year is not over.
pub fn is_over(expiry: &str) -> bool {
    parse_month_year(expiry).is_some_and(|last| last < current_year_month())
}

fn current_year_month() -> (i32, u32) {
    // days since epoch -> civil date (Howard Hinnant's algorithm)
    let days = crate::time::now().div_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((if m <= 2 { y + 1 } else { y }) as i32, m as u32)
}

/// `breached` holds the ids of items whose password was found in a leaked-password list (see `breach`); it is empty
/// until a check has been run.
pub fn review(data: &VaultData, breached: &std::collections::HashSet<String>) -> Report {
    let mut map: HashMap<Issue, Vec<String>> = HashMap::new();
    // keyed by a hash of the password, so no copy of the password text is kept just to compare
    let mut seen: HashMap<[u8; 32], Vec<String>> = HashMap::new();
    let mut total_pct = 0u64;
    let mut counted = 0usize;
    let (cy, cm) = current_year_month();
    for item in data.items.iter().filter(|i| i.is_active()) {
        if item.category.has_password() && !item.password.is_empty() {
            let (s, pct) = strength_of(&item.password);
            total_pct += pct as u64;
            counted += 1;
            if breached.contains(&item.id) {
                map.entry(Issue::Breached).or_default().push(item.id.clone());
            }
            if s <= Strength::Fair {
                map.entry(Issue::Weak).or_default().push(item.id.clone());
            }
            let key: [u8; 32] = sha2::Sha256::digest(item.password.as_bytes()).into();
            seen.entry(key).or_default().push(item.id.clone());
        }
        if item.urls.iter().any(|u| u.trim().to_lowercase().starts_with("http://")) {
            map.entry(Issue::Unsecured).or_default().push(item.id.clone());
        }
        // an item counts once, as its worst date, however many date fields it has
        let (mut expired, mut expiring) = (false, false);
        for f in &item.fields {
            if f.kind == crate::vault::FieldKind::MonthYear
                && let Some((y, m)) = parse_month_year(&f.value)
            {
                // a card is valid through the end of its month
                let months_left = (y - cy) * 12 + (m as i32 - cm as i32);
                expired |= months_left < 0;
                expiring |= (0..=1).contains(&months_left);
            }
        }
        if expired {
            map.entry(Issue::Expired).or_default().push(item.id.clone());
        } else if expiring {
            map.entry(Issue::Expiring).or_default().push(item.id.clone());
        }
        if item.category == Category::SshKey
            && let Some(k) = &item.ssh
            && let Some(bits) = k.key_type.strip_prefix("RSA ").and_then(|b| b.parse::<u32>().ok())
            && bits < 2048
        {
            map.entry(Issue::WeakSshKey).or_default().push(item.id.clone());
        }
    }
    for ids in seen.values() {
        if ids.len() > 1 {
            map.entry(Issue::Reused).or_default().extend(ids.iter().cloned());
        }
    }
    let mut score = if counted == 0 {
        100
    } else {
        (total_pct / counted as u64) as u32
    };
    let problems: usize = map
        .iter()
        .filter(|(k, _)| **k != Issue::Expiring)
        .map(|(_, v)| v.len())
        .sum();
    score = score.saturating_sub((problems as u32) * 3);
    let by_issue = Issue::ALL
        .iter()
        .map(|i| (*i, map.remove(i).unwrap_or_default()))
        .collect();
    Report {
        by_issue,
        score,
        counted,
    }
}

/// Label for the overall score, with the same percent bands as the strength meter
/// (<27 Terrible, <45 Weak, <54 Fair, <61 Good, <74 Very good, <86 Excellent, else Fantastic).
pub fn score_strength(score: u32) -> Strength {
    match score {
        0..=26 => Strength::Terrible,
        27..=44 => Strength::Weak,
        45..=53 => Strength::Fair,
        54..=60 => Strength::Good,
        61..=73 => Strength::VeryGood,
        74..=85 => Strength::Excellent,
        _ => Strength::Fantastic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn an_item_with_two_expired_dates_is_one_problem() {
        use crate::vault::{Category, Field, FieldKind, Item};
        let mut d = VaultData::new("t");
        let v = d.vaults[0].id.clone();
        let mut card = Item::new(Category::CreditCard, &v);
        for label in ["Scadenza", "Altra scadenza"] {
            card.fields.push(Field {
                label: label.into(),
                value: "01/2001".into(),
                kind: FieldKind::MonthYear,
            });
        }
        d.items.push(card);
        let r = review(&d, &std::collections::HashSet::new());
        let expired = &r.by_issue.iter().find(|(i, _)| *i == Issue::Expired).unwrap().1;
        assert_eq!(expired.len(), 1);
    }

    #[test]
    fn a_password_found_in_a_leak_is_its_own_problem_and_costs_score() {
        use crate::vault::{Category, Item};
        let mut d = VaultData::new("t");
        let v = d.vaults[0].id.clone();
        let mut leaked = Item::new(Category::Login, &v);
        leaked.title = "Vecchio sito".into();
        leaked.password = "Tq7!vR2#pLx9@mWz4sK".into(); // strong, so only the leak makes it a problem
        let mut fine = Item::new(Category::Login, &v);
        fine.title = "Altro".into();
        fine.password = "Zk3$nB8&cYd5!hQa1xP".into();
        let leaked_id = leaked.id.clone();
        d.items.extend([leaked, fine]);

        let none = std::collections::HashSet::new();
        let clean = review(&d, &none);
        assert!(
            clean
                .by_issue
                .iter()
                .all(|(i, ids)| *i != Issue::Breached || ids.is_empty())
        );

        let found: std::collections::HashSet<String> = [leaked_id.clone()].into();
        let r = review(&d, &found);
        let ids = &r.by_issue.iter().find(|(i, _)| *i == Issue::Breached).unwrap().1;
        assert_eq!(ids, &vec![leaked_id], "only the item that leaked");
        assert!(r.score < clean.score, "a leaked password lowers the score");
        // an id that is not in the vault, or a trashed item, is not reported
        let stale: std::collections::HashSet<String> = ["gone".to_string()].into();
        assert!(
            review(&d, &stale)
                .by_issue
                .iter()
                .all(|(i, ids)| *i != Issue::Breached || ids.is_empty())
        );
    }

    #[test]
    fn month_year_formats() {
        assert_eq!(parse_month_year("03/2027"), Some((2027, 3)));
        assert_eq!(parse_month_year(" 3 / 27 "), Some((2027, 3)));
        assert_eq!(parse_month_year("13/2027"), None);
        assert_eq!(
            parse_month_year("01/2147483647"),
            None,
            "not a year: and no overflow later"
        );
        assert_eq!(parse_month_year("03-2027"), None);
    }

    proptest! {
        /// Expiry dates are free text typed into a card or API field.
        #[test]
        fn month_year_never_panics(s in any::<String>()) {
            let _ = parse_month_year(&s);
        }
    }
}
