//! The offline breach check in the window: starting it in the background, keeping the result for Watchtower, and
//! forgetting it at lock. The search itself is `crate::breach`; nothing here uses the network.

use crate::breach::{self, Outcome};
use crate::ui::App;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::channel;

/// What the last check found.
pub(super) struct BreachResult {
    /// When it ran (Unix seconds).
    pub(super) at: i64,
    pub(super) checked: usize,
    /// Item id → how often that password appears in the list.
    pub(super) hits: HashMap<String, u64>,
}

impl App {
    /// Ids of the items whose password the last check found in the list.
    pub(super) fn breached_ids(&self) -> HashSet<String> {
        match &self.breach_result {
            Some(Ok(r)) => r.hits.keys().cloned().collect(),
            _ => HashSet::new(),
        }
    }

    /// Check every password in the vault against the list named in the settings, on another thread.
    pub(super) fn start_breach_check(&mut self) {
        if self.breach_rx.is_some() {
            return;
        }
        let Some(s) = self.session.as_ref() else { return };
        let path = s.data.settings.breach_file.trim().to_string();
        if path.is_empty() {
            self.breach_result = Some(Err(t!(
                "Choose the list file first",
                "Scegli prima il file dell'elenco"
            )
            .into()));
            return;
        }
        // only the hashes go to the thread, and they are wiped when it is done
        let hashes: Vec<_> = s
            .data
            .items
            .iter()
            .filter(|i| i.is_active() && i.category.has_password() && !i.password.is_empty())
            .map(|i| (i.id.clone(), breach::sha1_hex(&i.password)))
            .collect();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(breach::check_all(&PathBuf::from(path), &hashes));
        });
        self.breach_rx = Some(rx);
        self.breach_result = None;
    }

    /// Take the result of a running check, if it has finished.
    pub(super) fn poll_breach(&mut self) {
        let Some(rx) = &self.breach_rx else { return };
        if let Ok(outcome) = rx.try_recv() {
            self.breach_rx = None;
            self.breach_result = Some(outcome.map(|Outcome { hits, checked }| BreachResult {
                at: crate::time::now(),
                checked,
                hits: hits.into_iter().collect(),
            }));
        }
    }

    /// Forget the result (at lock, or when the list changes): it says which items have leaked passwords.
    pub(super) fn clear_breach(&mut self) {
        self.breach_rx = None;
        self.breach_result = None;
    }
}
