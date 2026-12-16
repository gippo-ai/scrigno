//! Watchtower's review, computed once per change instead of once per frame.
//!
//! Rating every password costs milliseconds each, and the sidebar and the Watchtower page both want the result on every
//! repaint, so a vault of a few hundred items (or a large import) would freeze the window. The review only changes when
//! the vault, the breach result or the day does.

use crate::ui::App;
use crate::watchtower::{self, Report};

/// What the review depends on: what the review reads of the items, when the breach check last ran, and the day (cards
/// expire). Not the vault's revision: every SSH or command line activity line is a save, and re-rating every password
/// for each of them would cost the window a frame each time.
pub(super) type ReviewKey = (u64, Option<i64>, i64);

/// A hash of the parts of the items the review looks at. Kept in memory only, never stored or shown.
fn items_key(data: &crate::vault::VaultData) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for i in &data.items {
        (&i.id, i.category, &i.password, &i.urls, i.archived, i.trashed_at).hash(&mut h);
        for f in &i.fields {
            (std::mem::discriminant(&f.kind), &f.value).hash(&mut h);
        }
        i.ssh.as_ref().map(|k| &k.key_type).hash(&mut h);
    }
    h.finish()
}

impl App {
    pub(super) fn review(&mut self) -> Option<Report> {
        let s = self.session.as_ref()?;
        let breach_at = match &self.breach_result {
            Some(Ok(r)) => Some(r.at),
            _ => None,
        };
        let key: ReviewKey = (items_key(&s.data), breach_at, crate::time::now().div_euclid(86_400));
        if self.review_cache.as_ref().is_none_or(|(k, _)| *k != key) {
            let report = watchtower::review(&s.data, &self.breached_ids());
            self.review_cache = Some((key, report));
        }
        self.review_cache.as_ref().map(|(_, r)| r.clone())
    }

    /// The items with at least one problem (what the badges count).
    pub(super) fn flagged_ids(&mut self) -> std::collections::HashSet<String> {
        self.review()
            .map(|r| r.by_issue.into_iter().flat_map(|(_, ids)| ids).collect())
            .unwrap_or_default()
    }

    /// The problems found in one item.
    pub(super) fn item_issues(&mut self, id: &str) -> Vec<crate::watchtower::Issue> {
        self.review()
            .map(|r| {
                r.by_issue
                    .into_iter()
                    .filter(|(_, ids)| ids.iter().any(|i| i == id))
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    }
}
