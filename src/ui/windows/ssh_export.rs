//! Export an SSH private key (OpenSSH or PKCS#8).

use crate::ui::App;
use crate::ui::secret::SecretUi;
use crate::ui::theme::{ink, muted};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn export_window(&mut self, ctx: &egui::Context) {
        let Some(item_id) = self.export.as_ref().map(|e| e.item_id.clone()) else {
            return;
        };
        let Some(ssh) = self.item(&item_id).and_then(|i| i.ssh.clone()) else {
            self.export = None;
            return;
        };
        let mut open = true;
        let mut copy_text: Option<String> = None;
        let Some(ex) = self.export.as_mut() else { return };
        egui::Window::new(t!("Export SSH key", "Esporta chiave SSH"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    ui.label(t!("Format", "Formato"));
                    ui.selectable_value(&mut ex.pkcs8, false, "OpenSSH");
                    if ssh.key_type.starts_with("RSA") {
                        ui.selectable_value(&mut ex.pkcs8, true, "PKCS#8");
                    }
                });
                if !ex.pkcs8 {
                    ui.horizontal(|ui| {
                        ui.label(t!(
                            "Protect with a passphrase (optional)",
                            "Proteggi con passphrase (facoltativa)"
                        ));
                        ui.secret_edit(
                            egui::TextEdit::singleline(&mut ex.passphrase)
                                .password(true)
                                .desired_width(180.0),
                        );
                    });
                }
                if ui.button(t!("Prepare private key", "Prepara chiave privata")).clicked() {
                    let r = if ex.pkcs8 {
                        crate::ssh::keys::export_pkcs8(&ssh)
                    } else {
                        crate::ssh::keys::export_private(&ssh, &ex.passphrase)
                    };
                    match r {
                        Ok(t) => {
                            ex.output = t;
                            ex.message = None;
                        }
                        Err(e) => ex.message = Some(e),
                    }
                }
                if !ex.output.is_empty() {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&ex.output).monospace().size(11.0).color(ink())).wrap());
                    });
                    ui.horizontal(|ui| {
                        if ui.button(t!("Copy", "Copia")).clicked() {
                            copy_text = Some(ex.output.clone());
                        }
                        ui.label(t!("Save in ~/.ssh/ as", "Salva in ~/.ssh/ come"));
                        ui.add(egui::TextEdit::singleline(&mut ex.file_name).desired_width(140.0));
                        if ui.button(t!("Save", "Salva")).clicked() {
                            let name = ex.file_name.trim().to_string();
                            let dir = dirs::home_dir().unwrap_or_default().join(".ssh");
                            let path = dir.join(&name);
                            let pubpath = dir.join(format!("{name}.pub"));
                            ex.message = Some(if name.is_empty() || name.contains('/') {
                                t!("Invalid file name", "Nome di file non valido").into()
                            } else if path.exists() || pubpath.exists() {
                                tf!(
                                    "{} already exists: choose another name",
                                    "{} esiste già: scegli un altro nome",
                                    path.display()
                                )
                            } else {
                                let r = std::fs::create_dir_all(&dir)
                                    .and_then(|_| crate::vault::write_private(&path, &ex.output))
                                    .and_then(|_| std::fs::write(&pubpath, format!("{}\n", ssh.public_key)));
                                match r {
                                    Ok(_) => tf!("Saved to {} (and .pub)", "Salvata in {} (e .pub)", path.display()),
                                    Err(e) => tf!("Could not save: {e}", "Impossibile salvare: {e}"),
                                }
                            });
                        }
                    });
                }
                if let Some(m) = &ex.message {
                    ui.label(RichText::new(m).color(muted()));
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t!(
                        "A key exported without a passphrase can be read by anyone with access to the file.",
                        "Una chiave esportata senza passphrase è leggibile da chiunque acceda al file."
                    ))
                    .size(12.0)
                    .color(muted()),
                );
            });
        if let Some(t) = copy_text {
            self.copy(ctx, &t, t!("Private key", "Chiave privata"));
        }
        if !open {
            self.export = None;
        }
    }
}
