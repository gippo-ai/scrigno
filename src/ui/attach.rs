//! Attaching files to an item, and saving them outside the vault: reading and writing the disk, and what to say of it.

use crate::textsafe::short;
use crate::ui::App;
use crate::vault::{Attachment, MAX_FILE, MAX_TOTAL, free_name, no_room, read_file, too_large, write_private_bytes};
use std::path::{Path, PathBuf};

/// Files read and waiting for a yes: the first ones of a vault, which older versions will not open any more. They may be
/// secret, and go when the vault locks.
pub(super) struct Waiting {
    pub item: String,
    pub files: Vec<Attachment>,
}

/// "340 KB", "2.5 MB".
pub(super) fn human_size(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => {
            let tenths = bytes * 10 / 1_048_576;
            let point = t!(".", ",");
            format!("{}{point}{} MB", tenths / 10, tenths % 10)
        }
    }
}

/// The files at `paths`, all or none.
fn read_all(paths: &[PathBuf]) -> Result<Vec<Attachment>, String> {
    let mut files = Vec::new();
    let mut total = 0;
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let shown = short(&name, 60);
        let meta = std::fs::metadata(path).map_err(|e| format!("{shown}: {e}"))?;
        if meta.is_dir() {
            return Err(tf!(
                "“{shown}” is a folder: attach the files in it, or an archive of it",
                "«{shown}» è una cartella: allega i file che contiene, o un suo archivio"
            ));
        }
        if meta.len() > MAX_FILE as u64 {
            return Err(too_large(&shown));
        }
        let file = Attachment::new(
            &name,
            read_file(path, MAX_FILE as u64).map_err(|e| format!("{shown}: {e}"))?,
        );
        total += file.size();
        if total > MAX_TOTAL {
            return Err(no_room());
        }
        files.push(file);
    }
    Ok(files)
}

/// Write a copy of `file` in `dir`, over nothing that is there.
fn save_in(dir: &Path, file: &Attachment) -> Result<String, String> {
    let name = free_name(&file.name, |n| dir.join(n).symlink_metadata().is_err());
    write_private_bytes(&dir.join(&name), file.content.bytes()).map_err(|e| e.to_string())?;
    Ok(name)
}

impl App {
    /// Attach the files copied in the file manager.
    pub(super) fn attach_copied(&mut self, item: &str) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let copied = self.clipboard.as_mut().and_then(|c| c.get().file_list().ok());
        match copied.filter(|c| !c.is_empty()) {
            Some(paths) => self.attach_files(item, &paths),
            None => self.toast(t!(
                "No file is copied: copy one in its folder, then try again",
                "Nessun file copiato: copiane uno dalla sua cartella, poi riprova"
            )),
        }
    }

    pub(super) fn attach_files(&mut self, item: &str, paths: &[PathBuf]) {
        let files = match read_all(paths) {
            Ok(files) => files,
            Err(why) => return self.toast(why),
        };
        let waiting = Waiting {
            item: item.into(),
            files,
        };
        if self.data().is_some_and(|d| d.has_attachments()) {
            self.attach_now(waiting);
        } else {
            self.attaching = Some(waiting);
        }
    }

    pub(super) fn attach_now(&mut self, waiting: Waiting) {
        let Some(s) = self.session.as_mut() else { return };
        let text = match s.attach(&waiting.item, waiting.files) {
            Ok(names) => match names.as_slice() {
                [] => t!("Already attached to this item", "Già allegato a questo elemento").to_string(),
                [name] => tf!(
                    "Attached: {}. The original stays where it was, not encrypted",
                    "Allegato: {}. L'originale resta dov'era, non cifrato",
                    short(name, 60)
                ),
                names => tf!(
                    "{} files attached. The originals stay where they were, not encrypted",
                    "{} file allegati. Gli originali restano dov'erano, non cifrati",
                    names.len()
                ),
            },
            Err(why) => {
                // the vault's file may have been changed by another computer
                self.offer_merge();
                tf!("Nothing was attached: {why}", "Nessun file allegato: {why}")
            }
        };
        self.toast(text);
    }

    pub(super) fn save_attached(&mut self, file: &Attachment) {
        let done = super::screens::export_dir().and_then(|dir| save_in(&dir, file));
        self.toast(match done {
            Ok(name) => tf!(
                "Saved in Downloads: {}. This copy is not encrypted: delete it after use",
                "Salvato in Download: {}. Questa copia non è cifrata: eliminala dopo l'uso",
                short(&name, 60)
            ),
            Err(e) => tf!("Not saved: {e}", "Non salvato: {e}"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = PathBuf::from("target/attach-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sizes_are_ones_people_read() {
        let shown = [0, 1023, 1024, 1025, 1_048_576, 2_700_000].map(human_size);
        assert_eq!(shown, ["0 B", "1023 B", "1 KB", "2 KB", "1.0 MB", "2.5 MB"]);
    }

    #[test]
    fn files_are_read_all_or_none() {
        let dir = folder("read");
        let (a, big) = (dir.join("a.txt"), dir.join("big"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&big, vec![0; MAX_FILE + 1]).unwrap();
        let read = read_all(std::slice::from_ref(&a)).unwrap();
        assert_eq!((read[0].name.as_str(), read[0].content.bytes()), ("a.txt", &b"a"[..]));
        assert!(read_all(&[a.clone(), big]).unwrap_err().contains("too large"));
        assert!(read_all(&[a.clone(), dir.clone()]).unwrap_err().contains("is a folder"));
        assert!(
            read_all(&[a, dir.join("missing")])
                .unwrap_err()
                .starts_with("missing: ")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_and_a_pipe_does_not_stop_the_window() {
        let dir = folder("special");
        std::fs::write(dir.join("real"), "x").unwrap();
        std::os::unix::fs::symlink("real", dir.join("link.txt")).unwrap();
        let read = read_all(&[dir.join("link.txt")]).unwrap();
        assert_eq!((read[0].name.as_str(), read[0].size()), ("link.txt", 1));
        let pipe = dir.join("pipe");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );
        assert!(read_all(std::slice::from_ref(&pipe)).is_err());
        assert!(crate::import::read(&pipe).is_err());
        assert!(crate::qr::from_file(&pipe).is_err());
    }

    #[test]
    fn a_saved_copy_never_takes_the_place_of_a_file() {
        let dir = folder("save");
        std::fs::write(dir.join("scan.pdf"), "mine").unwrap();
        let file = Attachment::new("scan.pdf", b"attached".to_vec());
        assert_eq!(save_in(&dir, &file).unwrap(), "scan (2).pdf");
        assert_eq!(save_in(&dir, &file).unwrap(), "scan (3).pdf");
        assert_eq!(std::fs::read(dir.join("scan.pdf")).unwrap(), b"mine");
        assert_eq!(std::fs::read(dir.join("scan (3).pdf")).unwrap(), b"attached");
    }
}
