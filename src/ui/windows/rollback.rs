//! Warning shown when the vault that was just opened is older than one this device has already opened.

use crate::ui::App;
use crate::ui::theme::{ink, muted};
use crate::ui::widgets::{danger_button, primary_button};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn rollback_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.session.as_ref().and_then(|s| s.rollback.clone()) else {
            return;
        };
        let (mut keep, mut lock) = (false, false);
        egui::Modal::new(egui::Id::unique("rollback")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(RichText::new(t!("Vault older than expected", "Archivio più vecchio del previsto")).color(ink()));
            ui.add_space(6.0);
            ui.label(
                RichText::new(tf!(
                    "This vault is at revision {}, but a newer one ({}) has already been opened on this device.",
                    "Questo archivio è alla revisione {}, ma su questo dispositivo ne hai già aperta una più recente ({}).",
                    r.found,
                    r.seen
                ))
                .color(ink()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(t!(
                    "This happens if the file was restored from a backup, rolled back by a sync service or replaced \
                     with an earlier copy. If you continue you may lose the latest changes; if you did not expect \
                     this, someone may have put old data back.",
                    "Succede se il file è stato ripristinato da un backup, riportato indietro da un servizio di \
                     sincronizzazione o sostituito con una copia precedente. Continuando potresti perdere le \
                     modifiche più recenti; se non te lo aspettavi, qualcuno potrebbe aver reinserito dati vecchi.",
                ))
                .size(12.0)
                .color(muted()),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, t!("Lock", "Blocca")).clicked() {
                    lock = true;
                }
                if danger_button(ui, t!("Continue with this vault", "Continua con questo archivio")).clicked() {
                    keep = true;
                }
            });
        });
        if lock {
            self.lock();
        } else if keep {
            if let Some(s) = self.session.as_mut() {
                if let Err(message) = s.accept_rollback(self.remember_device) {
                    self.lock();
                    self.lock_error = Some(message);
                    return;
                }
                self.refresh_device_key();
            }
            self.sync_agent();
            self.sync_cli();
            self.sync_browser();
        }
    }
}
