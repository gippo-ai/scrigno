//! Attaching files to an item: saved to disk or not attached at all, because the person may delete the original after.

use super::Session;
use crate::vault::{Attachment, MAX_FILE, MAX_TOTAL};

impl Session {
    /// Attach `files` to the item `id` and save. A file the item has already is not added twice. Gives the names of those
    /// added. When one does not fit, or they cannot be saved, nothing has changed.
    pub fn attach(&mut self, id: &str, files: Vec<Attachment>) -> Result<Vec<String>, String> {
        let mut room = MAX_TOTAL.saturating_sub(self.data.attached());
        let item = self
            .data
            .items
            .iter_mut()
            .find(|i| i.id == id && i.trashed_at.is_none());
        let Some(item) = item else {
            return Err(t!("the item is not there any more", "l'elemento non c'è più").into());
        };
        let before = (item.attachments.clone(), item.updated);
        let mut names = Vec::new();
        for file in files {
            if item.attachments.iter().any(|a| a.same_file(&file)) {
                continue;
            }
            let why = if file.size() > MAX_FILE {
                Some(too_large(&file.name))
            } else if file.size() > room {
                Some(no_room())
            } else {
                None
            };
            if let Some(why) = why {
                item.attachments = before.0;
                return Err(why);
            }
            room -= file.size();
            names.push(file.name.clone());
            item.attachments.push(file);
        }
        if names.is_empty() {
            return Ok(names);
        }
        item.updated = crate::time::now();
        if let Err(e) = self.save() {
            if let Some(item) = self.data.items.iter_mut().find(|i| i.id == id) {
                (item.attachments, item.updated) = before;
            }
            return Err(e.to_string());
        }
        Ok(names)
    }
}

pub fn too_large(name: &str) -> String {
    tf!(
        "“{name}” is too large: a file can have {} MB at most",
        "«{name}» è troppo grande: un file può avere al massimo {} MB",
        MAX_FILE >> 20
    )
}

pub fn no_room() -> String {
    tf!(
        "There is no room: the attached files of a vault can have {} MB in all",
        "Non c'è posto: i file allegati di un archivio possono avere {} MB in tutto",
        MAX_TOTAL >> 20
    )
}
