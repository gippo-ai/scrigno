//! Merging another copy of the vault: when the window offers it, and the steps. The rules are `vault::merge`.

use crate::ui::App;
use crate::ui::import::typed_path;
use crate::vault::{Copy, Merged};

/// A copy that was read, and what merging it would do.
pub(super) struct Offer {
    pub copy: Copy,
    pub preview: Merged,
    /// It is the vault file itself, changed elsewhere while this one was open.
    pub conflict: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub(super) struct MergeUi {
    /// The path typed in the settings.
    pub path: String,
    pub message: Option<(bool, String)>,
    /// Waiting for a yes. It holds secrets: it goes when the vault locks.
    pub offer: Option<Offer>,
    /// The file on disk the person said no to: it is not offered at every save.
    refused: Option<[u8; 32]>,
}

impl App {
    /// A save failed: if that is because another computer saved too, offer to merge the two.
    pub(super) fn offer_merge(&mut self) {
        if self.merge.offer.is_some() {
            return;
        }
        let Some(s) = self.session.as_ref() else { return };
        let Some(copy) = s.conflicting_copy() else { return };
        if self.merge.refused == Some(copy.fingerprint()) {
            return;
        }
        let preview = s.preview_merge(&copy);
        self.merge.offer = Some(Offer {
            copy,
            preview,
            conflict: true,
            error: None,
        });
    }

    /// Read the file whose path was typed, and show what merging it would do.
    pub(super) fn read_copy(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        self.merge.message = None;
        match s.read_copy(&typed_path(&self.merge.path)) {
            Ok(copy) => {
                let preview = s.preview_merge(&copy);
                self.merge.offer = Some(Offer {
                    copy,
                    preview,
                    conflict: false,
                    error: None,
                });
            }
            Err(e) => self.merge.message = Some((false, e)),
        }
    }

    pub(super) fn refuse_merge(&mut self) {
        if let Some(offer) = self.merge.offer.take().filter(|o| o.conflict) {
            self.merge.refused = Some(offer.copy.fingerprint());
        }
    }

    pub(super) fn accept_merge(&mut self) {
        let (Some(mut offer), Some(s)) = (self.merge.offer.take(), self.session.as_mut()) else {
            return;
        };
        match s.merge(&offer.copy) {
            Ok(_) => {
                self.merge.path.clear();
                self.review_cache = None;
                self.toast(t!("The two copies are merged", "Le due copie sono unite"));
                self.sync_agent();
                self.sync_cli();
                self.sync_browser();
            }
            Err(e) => {
                offer.error = Some(e);
                // the file may have changed again: what is shown must be what would happen
                if offer.conflict
                    && let Some(copy) = s.conflicting_copy()
                {
                    offer.preview = s.preview_merge(&copy);
                    offer.copy = copy;
                }
                self.merge.offer = Some(offer);
            }
        }
    }
}
