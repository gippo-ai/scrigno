//! The files attached to an item: each can be saved outside the vault or deleted, and more are added by copying or dropping
//! them. What a file holds is never shown or opened here.

use super::field_row::{field_group, labelled_row};
use crate::textsafe::printable;
use crate::time::fmt_date;
use crate::ui::App;
use crate::ui::attach::human_size;
use crate::ui::icons::Icon;
use crate::ui::state::Doomed;
use crate::ui::theme::{ink, muted};
use crate::ui::widgets::{icon_button, tonal_button};
use crate::vault::{Attachment, Item};
use eframe::egui::{self, RichText};
use std::path::PathBuf;

enum Act {
    Save(Attachment),
    Delete(String),
    AttachCopied,
    Attach(Vec<PathBuf>),
}

impl App {
    pub(super) fn attachment_rows(&mut self, ui: &mut egui::Ui, item: &Item) {
        let trashed = item.trashed_at.is_some();
        if trashed && item.attachments.is_empty() {
            return;
        }
        let mut act = None;
        if !item.attachments.is_empty() {
            ui.add_space(12.0);
            field_group(ui, |ui| {
                for file in &item.attachments {
                    labelled_row(
                        ui,
                        t!("Attached file", "File allegato"),
                        76.0,
                        |ui| {
                            ui.add(egui::Label::new(RichText::new(printable(&file.name)).color(ink())).wrap());
                            let about = format!("{}  ·  {}", human_size(file.size()), fmt_date(file.added));
                            ui.label(RichText::new(about).size(12.0).color(muted()));
                        },
                        |ui| {
                            if icon_button(ui, Icon::Trash, t!("Delete the file", "Elimina il file")).clicked() {
                                act = Some(Act::Delete(file.id.clone()));
                            }
                            let save = t!("Save a copy in Downloads", "Salva una copia in Download");
                            if icon_button(ui, Icon::Download, save).clicked() {
                                act = Some(Act::Save(file.clone()));
                            }
                        },
                    );
                }
            });
        }
        if !trashed {
            ui.add_space(10.0);
            let copied = t!("Attach the copied file", "Allega il file copiato");
            if tonal_button(ui, Some(Icon::Plus), copied).clicked() {
                act = Some(Act::AttachCopied);
            }
            let how = t!(
                "Copy a file in its folder first, or drop it on this window.",
                "Prima copia un file dalla sua cartella, oppure trascinalo su questa finestra."
            );
            ui.label(RichText::new(how).size(12.0).color(muted()));
            let dropped: Vec<PathBuf> =
                ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
            // a window in front is asking about something else
            if !dropped.is_empty() && !self.modal_open() {
                act = Some(Act::Attach(dropped));
            }
        }
        match act {
            Some(Act::Save(file)) => self.save_attached(&file),
            Some(Act::Delete(id)) => {
                self.confirm_delete = Some(Doomed::Attachment {
                    item: item.id.clone(),
                    id,
                });
            }
            Some(Act::AttachCopied) => self.attach_copied(&item.id),
            Some(Act::Attach(paths)) => self.attach_files(&item.id, &paths),
            None => {}
        }
    }
}
