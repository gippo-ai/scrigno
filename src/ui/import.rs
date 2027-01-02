//! Importing from another password manager and exporting: what the window remembers of it, and the steps.

use crate::export;
use crate::import::{self, Added, Found, Keys, Locked, Read};
use crate::ui::App;
use crate::ui::secret::SecretText;
use crate::vault::{Category, VaultData, csv, write_private_bytes};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct ImportUi {
    /// The path typed, or that of a file dropped on the window.
    pub path: String,
    /// A KeePass database, waiting for its password or its key file.
    pub locked: Option<Arc<Locked>>,
    pub password: SecretText,
    /// The path of the key file, when there is one.
    pub key_file: String,
    /// The thread that is opening it. Dropped with the rest when the vault locks: what it finds then goes nowhere.
    pub opening: Option<Receiver<Result<Found, String>>>,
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
    /// The master password, asked for before anything is exported.
    pub export_password: SecretText,
    pub export_message: Option<(bool, String)>,
    /// The file just exported, which can be deleted from here too.
    pub exported: Option<PathBuf>,
}

/// What to export, and as what.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// Everything (`export`).
    Json,
    /// The logins alone.
    Csv,
}

impl ImportUi {
    /// Say what came of the import. The file is offered for deletion only once the vault with its items is on the disk:
    /// until then it may be the only copy.
    fn finish(&mut self, added: Added, saved: bool, plain: bool) {
        if saved {
            self.message = Some((true, outcome(added)));
            // a KeePass database is encrypted, and the person's own archive rather than a file made for this
            self.leftover = plain.then(|| typed_path(&self.path));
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

    /// Forget what was read: another file was named, or the person changed their mind.
    pub fn forget(&mut self) {
        self.found = None;
        self.locked = None;
        self.opening = None;
        self.password.clear();
        self.key_file.clear();
    }

    /// The card with a database waiting for its key, for the check picture.
    pub fn show_locked(&mut self) {
        self.path = "~/Documents/Passwords.kdbx".into();
        self.locked = Some(Arc::new(Locked::sample()));
    }

    fn show(&mut self, found: Result<Found, String>) {
        match found {
            Ok(found) => {
                self.forget();
                self.keep_vaults = found.groups.iter().any(|g| !g.name.is_empty());
                self.found = Some(found);
            }
            Err(e) => self.message = Some((false, e)),
        }
    }

    fn read(&mut self) {
        self.leftover = None;
        self.message = None;
        self.forget();
        match import::read(&typed_path(&self.path)) {
            Ok(Read::Found(found)) => self.show(Ok(found)),
            Ok(Read::Locked(locked)) => self.locked = Some(Arc::new(locked)),
            Err(e) => self.show(Err(e)),
        }
    }

    /// Open the KeePass database with what was typed, on a thread: the file decides how long it takes. `done` is called from there.
    fn open(&mut self, done: impl FnOnce() + Send + 'static) {
        let Some(locked) = self.locked.clone().filter(|_| self.opening.is_none()) else {
            return;
        };
        self.message = None;
        let key_file = match self.key_file.trim() {
            "" => None,
            path => match import::read_key_file(&typed_path(path)) {
                Ok(key) => Some(key),
                Err(e) => return self.message = Some((false, format!("{path}: {e}"))),
            },
        };
        let keys = Keys {
            password: self.password.to_zeroizing(),
            key_file,
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(locked.open(&keys));
            done();
        });
        self.opening = Some(rx);
    }

    /// Take what the thread found, if it is done.
    pub fn poll(&mut self) {
        let Some(rx) = &self.opening else { return };
        let found = match rx.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            // it stopped halfway
            Err(TryRecvError::Disconnected) => Err(t!(
                "This KeePass database cannot be read",
                "Impossibile leggere questo archivio di KeePass"
            )
            .into()),
        };
        self.opening = None;
        self.show(found);
    }
}

/// What the person pressed on the card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Read,
    Open,
    Add,
    Cancel,
    DeleteFile,
    Export(Format),
    DeleteExport,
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
    let files = Some(found.files()).filter(|n| *n > 0).map(files_attached);
    parts.chain(passkeys).chain(files).collect::<Vec<_>>().join(", ")
}

fn files_attached(n: usize) -> String {
    match n {
        1 => t!("1 attached file", "1 file allegato").into(),
        n => tf!("{n} attached files", "{n} file allegati"),
    }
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
    if added.files > 0 {
        text += &format!(", {}", files_attached(added.files));
    }
    match added.vaults {
        0 => {}
        1 => text += t!(", 1 vault made", ", 1 archivio creato"),
        n => text += &tf!(", {n} vaults made", ", {n} archivi creati"),
    }
    if added.no_room > 0 {
        text += &tf!(
            ". No room for the attached files left out: {}",
            ". File allegati esclusi perché non c'è posto: {}",
            added.no_room
        );
    }
    text
}

fn delete(path: &Path) -> (bool, String) {
    match std::fs::remove_file(path) {
        Ok(()) => (true, t!("File deleted", "File eliminato").into()),
        Err(e) => (false, format!("{}: {e}", path.display())),
    }
}

/// The name of the file, what goes in it, and what to say of that.
fn exported(data: &VaultData, format: Format) -> Result<(&'static str, Zeroizing<Vec<u8>>, String), String> {
    let items = |n: usize| match n {
        1 => t!("1 item exported", "1 elemento esportato").to_string(),
        n => tf!("{n} items exported", "{n} elementi esportati"),
    };
    match format {
        Format::Json => {
            let out = export::everything(data);
            let mut what = items(out.items);
            match out.passkeys {
                0 => {}
                1 => what += t!(", with 1 passkey", ", con 1 passkey"),
                n => what += &tf!(", with {n} passkeys", ", con {n} passkey"),
            }
            if out.left_out > 0 {
                what += &tf!(
                    ". Passkeys that cannot be read, not in the file: {}",
                    ". Passkey illeggibili, assenti dal file: {}",
                    out.left_out
                );
            }
            if out.files() > 0 {
                what += &format!(", {}", files_attached(out.files()));
                let name = t!("Scrigno - export.zip", "Scrigno - esportazione.zip");
                return Ok((name, out.archive()?, what));
            }
            let name = t!("Scrigno - export.json", "Scrigno - esportazione.json");
            Ok((name, Zeroizing::new(out.text.as_bytes().to_vec()), what))
        }
        Format::Csv => {
            let kept = || data.items.iter().filter(|i| i.trashed_at.is_none());
            let mut what = items(kept().filter(|i| i.category.has_password()).count());
            let left: usize = kept().map(|i| i.passkeys.len()).sum();
            if left > 0 {
                what += &tf!(
                    ". Passkeys have no place in a CSV file: {left} left out",
                    ". Le passkey non hanno posto in un file CSV: {left} escluse"
                );
            }
            let files: usize = kept().map(|i| i.attachments.len()).sum();
            if files > 0 {
                what += &tf!(
                    ". Neither have attached files: {files} left out",
                    ". Nemmeno i file allegati: {files} esclusi"
                );
            }
            let name = t!("Scrigno - export.csv", "Scrigno - esportazione.csv");
            Ok((name, Zeroizing::new(csv::export_logins(&data.items).into_bytes()), what))
        }
    }
}

impl App {
    pub(super) fn import_step(&mut self, ctx: &egui::Context, step: Step) {
        let ui = &mut self.import;
        match step {
            Step::Read => ui.read(),
            Step::Open => {
                let ctx = ctx.clone();
                ui.open(move || ctx.request_repaint());
            }
            Step::Add => {
                let (Some(found), Some(s)) = (ui.found.take(), self.session.as_mut()) else {
                    return;
                };
                let plain = found.source.is_plain();
                let into = match s.data.vaults.iter().find(|v| v.id == ui.into) {
                    Some(v) => v.id.clone(),
                    None => s.data.vaults[0].id.clone(),
                };
                let added = import::add(&mut s.data, found, &into, ui.keep_vaults);
                // even with nothing new: what is there already may be so only in memory, after a save that failed
                let saved = self.save();
                self.import.finish(added, saved, plain);
            }
            Step::Cancel => ui.forget(),
            Step::DeleteFile => {
                if let Some(path) = ui.leftover.take() {
                    ui.message = Some(delete(&path));
                }
            }
            Step::Export(format) => self.export_items(format),
            Step::DeleteExport => {
                if let Some(path) = ui.exported.take() {
                    ui.export_message = Some(delete(&path));
                }
            }
        }
    }

    fn export_items(&mut self, format: Format) {
        let Some(s) = self.session.as_ref() else { return };
        let ui = &mut self.import;
        let sure = s.verify_password(&ui.export_password);
        ui.export_password.clear();
        ui.exported = None;
        if !sure {
            let wrong = t!("Wrong master password", "Password principale errata");
            ui.export_message = Some((false, wrong.into()));
            return;
        }
        let done = exported(&s.data, format).and_then(|(name, bytes, what)| {
            let path = crate::ui::screens::export_dir()?.join(name);
            write_private_bytes(&path, &bytes).map_err(|e| e.to_string())?;
            Ok((path, what))
        });
        ui.export_message = Some(match done {
            Ok((path, what)) => {
                ui.exported = Some(path);
                (true, what)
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
            export_message: Some((true, tf!("{} items exported", "{} elementi esportati", 12))),
            exported: Some("~/Downloads/Scrigno - export.json".into()),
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
                ..Default::default()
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
    fn what_was_exported_is_said_and_what_was_not() {
        let mut data = crate::demo::sample();
        let count = data.items.len();
        let (name, text, what) = exported(&data, Format::Json).unwrap();
        assert_eq!(
            (name, what),
            ("Scrigno - export.json", format!("{count} items exported"))
        );
        assert!(text.starts_with(b"{"));
        let login = data.items.iter_mut().find(|i| i.category == Category::Login).unwrap();
        login.passkeys = crate::demo::passkeys("example.com", "me");
        let (_, _, what) = exported(&data, Format::Json).unwrap();
        assert!(
            what.ends_with("Passkeys that cannot be read, not in the file: 2"),
            "{what}"
        );
        let (_, text, what) = exported(&data, Format::Csv).unwrap();
        assert_eq!(
            what.split(". ").nth(1),
            Some("Passkeys have no place in a CSV file: 2 left out")
        );
        assert!(text.starts_with(b"title,"));
        data.items[0].attachments = vec![crate::vault::Attachment::new("a.pdf", vec![1])];
        let (name, archive, what) = exported(&data, Format::Json).unwrap();
        assert!(name.ends_with(".zip") && archive.starts_with(b"PK"));
        assert!(what.ends_with(", 1 attached file"), "{what}");
        assert!(
            exported(&data, Format::Csv)
                .unwrap()
                .2
                .ends_with("attached files: 1 left out")
        );
    }

    #[test]
    fn the_file_is_offered_for_deletion_only_when_its_items_are_on_the_disk() {
        let mut ui = ImportUi {
            path: "/tmp/a.1pux".into(),
            ..Default::default()
        };
        ui.finish(Added::default(), false, true);
        assert_eq!((ui.leftover.clone(), ui.path.as_str()), (None, "/tmp/a.1pux"));
        assert!(ui.message.as_ref().is_some_and(|(ok, _)| !ok));
        ui.finish(Added::default(), true, true);
        assert_eq!(ui.leftover, Some(PathBuf::from("/tmp/a.1pux")));
        ui.path = "/tmp/mine.kdbx".into();
        ui.finish(Added::default(), true, false);
        assert_eq!(ui.leftover, None, "a database is the person's own archive");
    }

    #[test]
    fn a_keepass_database_waits_for_its_password_and_opens_on_a_thread() {
        let mut ui = ImportUi {
            path: format!(
                "{}/src/import/keepass/testdata/keepassxc.kdbx",
                env!("CARGO_MANIFEST_DIR")
            ),
            ..Default::default()
        };
        ui.read();
        assert!(ui.locked.is_some() && ui.found.is_none());
        let mut open = |password: &str| {
            ui.password.set(password);
            let (tx, rx) = channel();
            ui.open(move || tx.send(()).unwrap());
            rx.recv().unwrap();
            ui.poll();
            assert!(ui.opening.is_none());
            (ui.locked.is_some(), ui.found.is_some(), ui.message.take())
        };
        let (locked, found, said) = open("wrong");
        assert!(locked && !found, "another try");
        assert!(said.is_some_and(|(ok, text)| !ok && text.starts_with("Wrong password")));
        assert_eq!(open("correct horse"), (false, true, None));
        assert!(ui.password.is_empty(), "not needed any more");
    }
}
