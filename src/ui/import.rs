//! Importing from another password manager and exporting to CSV: what the window remembers of it, and the steps.

use crate::import::{self, Added, Found};
use crate::ui::App;
use crate::vault::{Category, csv, write_private};
use std::path::PathBuf;
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct ImportUi {
    /// The path typed, or that of a file dropped on the window.
    pub path: String,
    /// What was read, waiting for a yes. It holds secrets: it goes when the vault locks.
    pub found: Option<Found>,
    /// Put the items in vaults named as in the file.
    pub keep_vaults: bool,
    /// The vault for them otherwise; the first one when it is empty or gone.
    pub into: String,
    /// The outcome of the last step, good or bad.
    pub message: Option<(bool, String)>,
    /// The file just imported, which holds every secret in plain text and can be deleted from here.
    pub leftover: Option<PathBuf>,
    pub export_message: Option<(bool, String)>,
}

impl ImportUi {
    /// Say what came of the import. The file is offered for deletion only once the vault with its items is on the disk:
    /// until then it may be the only copy.
    fn finish(&mut self, added: Added, saved: bool) {
        if saved {
            self.message = Some((true, outcome(added)));
            self.leftover = Some(typed_path(&self.path));
            self.path.clear();
        } else {
            self.message = Some((
                false,
                t!(
                    "The items were added but the vault could not be saved: keep the file and try again",
                    "Gli elementi sono stati aggiunti ma l'archivio non è stato salvato: conserva il file e riprova"
                )
                .into(),
            ));
        }
    }
}

/// What the person pressed on the card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Read,
    Add,
    Cancel,
    DeleteFile,
    Export,
}

/// A label inside a sentence: "secure notes", "SSH keys".
fn in_a_sentence(label: &str) -> String {
    let word = |w: &str| {
        let acronym = w.len() > 1 && w.chars().all(char::is_uppercase);
        if acronym { w.to_string() } else { w.to_lowercase() }
    };
    label.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// The path as typed, with the `~` of a shell standing for the home folder.
pub(super) fn typed_path(text: &str) -> PathBuf {
    let text = text.trim();
    match (text.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => text.into(),
    }
}

/// "3 logins, 1 credit card": what a file holds, by kind.
pub(super) fn contents(found: &Found) -> String {
    let count = |c: Category| found.items().filter(|i| i.category == c).count();
    let parts = Category::ALL.into_iter().filter_map(|c| match count(c) {
        0 => None,
        1 => Some(format!("1 {}", in_a_sentence(c.label()))),
        n => Some(format!("{n} {}", in_a_sentence(c.plural()))),
    });
    let passkeys = match found.passkeys() {
        0 => None,
        1 => Some("1 passkey".to_string()),
        n => Some(tf!("{n} passkeys", "{n} passkey")),
    };
    parts.chain(passkeys).collect::<Vec<_>>().join(", ")
}

fn outcome(added: Added) -> String {
    let mut text = match added.items {
        1 => t!("1 item added", "1 elemento aggiunto").to_string(),
        n => tf!("{n} items added", "{n} elementi aggiunti"),
    };
    if added.already > 0 {
        text += &tf!(", {} already there", ", {} già presenti", added.already);
    }
    match added.passkeys {
        0 => {}
        1 => text += t!(", 1 passkey added", ", 1 passkey aggiunta"),
        n => text += &tf!(", {n} passkeys added", ", {n} passkey aggiunte"),
    }
    match added.vaults {
        0 => {}
        1 => text += t!(", 1 vault made", ", 1 archivio creato"),
        n => text += &tf!(", {n} vaults made", ", {n} archivi creati"),
    }
    text
}

impl App {
    pub(super) fn import_step(&mut self, step: Step) {
        let ui = &mut self.import;
        match step {
            Step::Read => {
                ui.leftover = None;
                ui.message = None;
                match import::read(&typed_path(&ui.path)) {
                    Ok(found) => {
                        ui.keep_vaults = found.groups.iter().any(|g| !g.name.is_empty());
                        ui.found = Some(found);
                    }
                    Err(e) => {
                        ui.found = None;
                        ui.message = Some((false, e));
                    }
                }
            }
            Step::Add => {
                let (Some(found), Some(s)) = (ui.found.take(), self.session.as_mut()) else {
                    return;
                };
                let into = match s.data.vaults.iter().find(|v| v.id == ui.into) {
                    Some(v) => v.id.clone(),
                    None => s.data.vaults[0].id.clone(),
                };
                let added = import::add(&mut s.data, found, &into, ui.keep_vaults);
                // even with nothing new: what is there already may be so only in memory, after a save that failed
                let saved = self.save();
                self.import.finish(added, saved);
            }
            Step::Cancel => ui.found = None,
            Step::DeleteFile => {
                if let Some(path) = ui.leftover.take() {
                    ui.message = Some(match std::fs::remove_file(&path) {
                        Ok(()) => (true, t!("File deleted", "File eliminato").into()),
                        Err(e) => (false, format!("{}: {e}", path.display())),
                    });
                }
            }
            Step::Export => self.export_csv(),
        }
    }

    fn export_csv(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        self.import.export_message = Some(match crate::ui::screens::export_dir() {
            Ok(dir) => {
                let path = dir.join(t!("Scrigno - export.csv", "Scrigno - esportazione.csv"));
                let out = Zeroizing::new(csv::export_logins(&s.data.items));
                match write_private(&path, &out) {
                    Ok(_) => {
                        let mut text = tf!("Exported to {}", "Esportato in {}", path.display());
                        let left = s.data.items.iter().filter(|i| i.trashed_at.is_none());
                        let left: usize = left.map(|i| i.passkeys.len()).sum();
                        if left > 0 {
                            text += &tf!(
                                ". Passkeys have no place in a CSV file: {left} left out",
                                ". Le passkey non hanno posto in un file CSV: {left} escluse"
                            );
                        }
                        (true, text)
                    }
                    Err(e) => (false, e.to_string()),
                }
            }
            Err(e) => (false, e),
        });
    }

    /// The import card with something read, for the check picture.
    pub(super) fn show_import(&mut self) {
        let mut items = crate::demo::sample().items;
        if let Some(login) = items.iter_mut().find(|i| i.category == Category::Login) {
            login.passkeys = crate::demo::passkeys("example.com", &login.username);
        }
        self.import = ImportUi {
            path: "~/Downloads/bitwarden_export.json".into(),
            found: Some(Found {
                source: import::Source::Bitwarden,
                groups: vec![import::Group {
                    name: String::new(),
                    items,
                }],
                left_out: import::LeftOut {
                    passkeys: 1,
                    ..Default::default()
                },
            }),
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_found_and_what_came_of_it_read_as_sentences() {
        assert_eq!(in_a_sentence("Secure notes"), "secure notes");
        assert_eq!(in_a_sentence("SSH keys"), "SSH keys");
        assert_eq!(in_a_sentence("Credenziali API"), "credenziali API");
        let added = |items, already, vaults| {
            outcome(Added {
                items,
                already,
                vaults,
                passkeys: 0,
            })
        };
        assert_eq!(added(1, 0, 0), "1 item added");
        assert_eq!(added(12, 3, 1), "12 items added, 3 already there, 1 vault made");
        let passkeys = Added {
            already: 4,
            passkeys: 2,
            ..Default::default()
        };
        assert_eq!(outcome(passkeys), "0 items added, 4 already there, 2 passkeys added");
        assert_eq!(typed_path(" /tmp/a b.1pux "), PathBuf::from("/tmp/a b.1pux"));
        assert_eq!(typed_path("~/a.csv"), dirs::home_dir().unwrap().join("a.csv"));
    }

    #[test]
    fn the_file_is_offered_for_deletion_only_when_its_items_are_on_the_disk() {
        let mut ui = ImportUi {
            path: "/tmp/a.1pux".into(),
            ..Default::default()
        };
        ui.finish(Added::default(), false);
        assert_eq!((ui.leftover.clone(), ui.path.as_str()), (None, "/tmp/a.1pux"));
        assert!(ui.message.as_ref().is_some_and(|(ok, _)| !ok));
        ui.finish(Added::default(), true);
        assert_eq!(ui.leftover, Some(PathBuf::from("/tmp/a.1pux")));
    }
}
