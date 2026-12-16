//! SSH key part of the draft editor: generate a key or import one.

use crate::ui::icons::Icon;
use crate::ui::secret::SecretUi;
use crate::ui::state::Draft;
use crate::ui::theme::{accent, danger, ink, muted};
use crate::ui::widgets::{card_frame, combo_box, primary_button, segmented, tonal_button};
use crate::vault::KeyGenType;
use eframe::egui::{self, Margin, RichText};

pub(super) fn ssh_editor(ui: &mut egui::Ui, d: &mut Draft, w: f32) {
    ui.add_space(6.0);
    if let Some(ssh) = &d.item.ssh {
        card_frame().inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(w);
            ui.label(
                RichText::new(t!("public key", "chiave pubblica"))
                    .size(12.0)
                    .color(accent()),
            );
            ui.add(egui::Label::new(RichText::new(&ssh.public_key).monospace().size(12.0).color(ink())).wrap());
            ui.label(
                RichText::new(format!("{} · {}", ssh.key_type, ssh.fingerprint))
                    .size(12.0)
                    .color(muted()),
            );
        });
        if d.is_new && tonal_button(ui, None, t!("Replace key", "Sostituisci chiave")).clicked() {
            d.item.ssh = None;
        }
        return;
    }
    card_frame().inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(w);
        segmented(
            ui,
            &mut d.ssh_mode_import,
            &[
                (false, Icon::Dices, t!("Generate a new key", "Genera una nuova chiave")),
                (true, Icon::Download, t!("Import a key", "Importa una chiave")),
            ],
        );
        ui.add_space(8.0);
        if !d.ssh_mode_import {
            ui.horizontal(|ui| {
                ui.label(t!("Key type", "Tipo di chiave"));
                combo_box("kt")
                    .selected_text(match d.ssh_kind {
                        KeyGenType::Ed25519 => "Ed25519",
                        KeyGenType::Rsa => "RSA",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.ssh_kind, KeyGenType::Ed25519, "Ed25519");
                        ui.selectable_value(&mut d.ssh_kind, KeyGenType::Rsa, "RSA");
                    });
                if d.ssh_kind == KeyGenType::Rsa {
                    combo_box("bits")
                        .selected_text(format!("{} bit", d.ssh_bits))
                        .show_ui(ui, |ui| {
                            for b in crate::ssh::keys::RSA_SIZES {
                                ui.selectable_value(&mut d.ssh_bits, b, format!("{b} bit"));
                            }
                        });
                }
            });
            ui.label(
                RichText::new(match d.ssh_kind {
                    KeyGenType::Ed25519 => {
                        t!(
                            "Ed25519 is modern, fast and compact: recommended for most services.",
                            "Ed25519 è moderna, veloce e compatta: consigliata per la maggior parte dei servizi."
                        )
                    }
                    KeyGenType::Rsa => {
                        t!(
                            "RSA works with older servers too. More bits = safer but slower.",
                            "RSA è compatibile anche con server più vecchi. Più bit = più sicura ma più lenta."
                        )
                    }
                })
                .size(12.0)
                .color(muted()),
            );
            ui.add_space(6.0);
            if primary_button(ui, t!("Generate key", "Genera chiave")).clicked() {
                let comment = if d.item.title.trim().is_empty() {
                    "Scrigno".to_string()
                } else {
                    d.item.title.clone()
                };
                match crate::ssh::keys::generate(d.ssh_kind, d.ssh_bits, &comment) {
                    Ok(k) => {
                        d.item.ssh = Some(k);
                        d.ssh_error = None;
                    }
                    Err(e) => d.ssh_error = Some(e),
                }
            }
        } else {
            ui.label(
                RichText::new(t!(
                    "Paste the private key (OpenSSH, PKCS#1 or PKCS#8)",
                    "Incolla la chiave privata (OpenSSH, PKCS#1 o PKCS#8)"
                ))
                .size(12.0)
                .color(muted()),
            );
            ui.secret_edit(
                egui::TextEdit::multiline(&mut d.ssh_import_text)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .hint_text("-----BEGIN OPENSSH PRIVATE KEY-----"),
            );
            ui.horizontal(|ui| {
                ui.label(t!(
                    "Passphrase (if the key is protected)",
                    "Passphrase (se la chiave è protetta)"
                ));
                ui.secret_edit(
                    egui::TextEdit::singleline(&mut d.ssh_import_pass)
                        .password(true)
                        .desired_width(200.0),
                );
            });
            ui.horizontal(|ui| {
                if primary_button(ui, t!("Import", "Importa")).clicked() {
                    match crate::ssh::keys::import(&d.ssh_import_text, &d.ssh_import_pass, &d.item.title) {
                        Ok(k) => {
                            d.item.ssh = Some(k);
                            d.ssh_error = None;
                            d.ssh_import_text.clear();
                            d.ssh_import_pass.clear();
                        }
                        Err(e) => d.ssh_error = Some(e),
                    }
                }
                for name in ["id_ed25519", "id_rsa"] {
                    if tonal_button(ui, None, &tf!("Read ~/.ssh/{name}", "Leggi ~/.ssh/{name}")).clicked() {
                        let p = dirs::home_dir().unwrap_or_default().join(".ssh").join(name);
                        match std::fs::read_to_string(&p) {
                            Ok(t) => d.ssh_import_text.set(&t),
                            Err(e) => d.ssh_error = Some(format!("{}: {e}", p.display())),
                        }
                    }
                }
            });
        }
        if let Some(e) = &d.ssh_error {
            ui.label(RichText::new(e).color(danger()));
        }
    });
}
