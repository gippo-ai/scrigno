//! Lock screen: master password (and Secret Key on a new device).

use crate::ssh::agent::PendingKind;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::secret::SecretUi;
use crate::ui::state::Screen;
use crate::ui::theme::{accent, danger, ink, muted, semibold};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{icon_button, primary_button_full, text_button};
use crate::vault::Session;
use eframe::egui::{self, CornerRadius, Margin, RichText};

impl App {
    pub(in crate::ui) fn lock_screen(&mut self, ui: &mut egui::Ui) {
        let brand = self.brand;
        let legacy = self.device_loc == Some(crate::vault::Location::File);
        let has_device_sk = self.device_loc.is_some();
        // typed when the device remembers none, or when the person wants a different one (an older backup, a rotated key)
        let show_sk = !has_device_sk || self.use_other_sk;
        let mut toggle_other = false;
        let pending_unlock = self.agent.with(|s| {
            s.pending
                .iter()
                .find(|p| matches!(p.kind, PendingKind::Unlock))
                .map(|p| p.process.clone())
        });
        let mut submit = false;
        let busy = self.unlocking.is_some();
        let blocked = self.modal_open();
        let hint = self.account_hint.clone();
        let mut new_account = false;
        let mut lost_key = false;
        let mut restore = false;
        let focus = self.frame < 3 || self.focus_unlock;
        self.focus_unlock = false;
        let error = self.lock_error.clone();
        let reveal = self.lock_reveal;
        let mut toggle_reveal = false;
        let pw = &mut self.pw_input;
        let sk = &mut self.sk_input;
        let remember = &mut self.remember_device;
        Self::centered_card(ui, &brand, 398.0, |ui| {
            if busy || blocked {
                ui.disable();
            }
            ui.horizontal(|ui| {
                Icon::LockKeyhole.art(ui.painter(), ui.cursor().min + egui::vec2(16.0, 18.0), 30.0, false);
                ui.add_space(38.0);
                ui.label(
                    RichText::new(t!("Unlock Scrigno", "Sblocca Scrigno"))
                        .size(26.0)
                        .family(semibold())
                        .color(ink()),
                );
            });
            if !hint.is_empty() {
                ui.add(egui::Label::new(RichText::new(crate::textsafe::short(&hint, 100)).color(muted())).truncate());
            }
            if legacy {
                ui.label(RichText::new(t!("A previous version stored the key in plaintext. Unlock to try moving it to the system keychain.", "Una versione precedente ha salvato la chiave in chiaro. Allo sblocco Scrigno proverà a spostarla nel portachiavi di sistema.")).color(crate::ui::theme::pal().warn));
            }
            if let Some(p) = &pending_unlock {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(accent().linear_multiply(0.18))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(tf!(
                                "SSH request waiting from “{}”: unlock to continue.",
                                "Richiesta SSH in attesa da «{}»: sblocca per continuare.",
                                crate::textsafe::printable(p)
                            ))
                            .color(ink()),
                        );
                    });
            }
            ui.add_space(16.0);
            let pw_label = ui.label(
                RichText::new(t!("Master password", "Password principale"))
                    .size(13.0)
                    .family(semibold())
                    .color(muted()),
            );
            // the eye sits inside the field, so this field lines up with the Secret Key one under it
            let r = ui
                .add_enabled_ui(!busy, |ui| {
                    ui.secret_edit(
                        egui::TextEdit::singleline(pw)
                            .password(!reveal)
                            .desired_width(f32::INFINITY)
                            .margin(Margin {
                                left: 10,
                                right: 40,
                                top: 12,
                                bottom: 12,
                            })
                            .hint_text(t!("Enter the master password", "Inserisci la password principale")),
                    )
                })
                .inner
                .labelled_by(pw_label.id);
            let (icon, tip) = if reveal {
                (Icon::EyeOff, t!("Hide the password", "Nascondi la password"))
            } else {
                (Icon::Eye, t!("Show the password", "Mostra la password"))
            };
            let side = r.rect.height().min(ui.spacing().interact_size.y);
            let eye = egui::Rect::from_center_size(
                egui::pos2(r.rect.right() - side / 2.0 - 2.0, r.rect.center().y),
                egui::Vec2::splat(side),
            );
            if ui.put(eye, |ui: &mut egui::Ui| icon_button(ui, icon, tip)).clicked() {
                toggle_reveal = true;
            }
            if focus && !busy && !blocked {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if show_sk {
                ui.add_space(8.0);
                let label = if has_device_sk {
                    t!("Alternative Secret Key", "Secret Key alternativa")
                } else {
                    "Secret Key"
                };
                let key_label = ui.label(RichText::new(label).size(13.0).family(semibold()).color(muted()));
                let sk_field = ui
                    .secret_edit(
                        egui::TextEdit::singleline(sk)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(10, 12))
                            .hint_text(t!("Paste from your Emergency Kit", "Incolla dal Kit di emergenza"))
                            .font(egui::TextStyle::Monospace),
                    )
                    .labelled_by(key_label.id);
                if sk_field.changed() {
                    self.lock_error = None;
                }
                if submit && sk.is_empty() {
                    sk_field.request_focus();
                    submit = false;
                }
                if sk_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                check_box(
                    ui,
                    remember,
                    t!("Save in the system keychain", "Salva nel portachiavi di sistema"),
                );
            }
            if has_device_sk
                && text_button(
                    ui,
                    if show_sk {
                        t!("Use the remembered one", "Usa quella ricordata")
                    } else {
                        t!("Use another Secret Key…", "Usa un'altra Secret Key…")
                    },
                )
                .clicked()
            {
                toggle_other = true;
            }
            if r.changed() {
                self.lock_error = None;
            }
            if let Some(e) = &error {
                ui.add_space(6.0);
                ui.label(RichText::new(e).color(danger()));
            }
            ui.add_space(16.0);
            ui.spacing_mut().interact_size.y = 42.0;
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t!("Unlocking…", "Sblocco in corso…")).color(muted()));
                });
            } else if primary_button_full(ui, t!("Unlock", "Sblocca")).clicked() {
                submit = true;
            }
            ui.spacing_mut().interact_size.y = 36.0;
            ui.add_space(6.0);
            ui.separator();
            // two short links share a row; the third is shown only when it applies, and sits under them
            ui.horizontal_wrapped(|ui| {
                if text_button(ui, t!("New account", "Nuovo account")).clicked() {
                    new_account = true;
                }
                if text_button(ui, t!("Restore from backup", "Ripristina da backup")).clicked() {
                    restore = true;
                }
            });
            if show_sk && text_button(ui, t!("I lost the Secret Key", "Ho perso la Secret Key")).clicked() {
                lost_key = true;
            }
            Self::language_footer(ui);
        });
        if blocked || busy {
            return;
        }
        if toggle_reveal {
            self.lock_reveal = !self.lock_reveal;
        }
        if toggle_other {
            self.use_other_sk = !self.use_other_sk;
            self.sk_input.clear();
        }
        if new_account || restore || lost_key {
            self.remember_device = false;
            self.pw_input.clear();
            self.sk_input.clear();
            self.lock_reveal = false;
            self.lock_error = None;
        }
        if new_account {
            self.screen = Screen::Create;
        }
        if lost_key {
            self.open_recover();
        }
        if restore {
            self.open_restore();
        }
        if submit && !new_account && !restore && !lost_key {
            if self.pw_input.trim().is_empty() || (show_sk && self.sk_input.trim().is_empty()) {
                self.focus_unlock = true;
                self.lock_error = Some(t!("Fill in the required fields.", "Compila i campi richiesti.").into());
                return;
            }
            let pw = self.pw_input.to_zeroizing();
            self.pw_input.clear();
            self.lock_reveal = false;
            let sk = show_sk.then(|| self.sk_input.to_zeroizing());
            self.sk_input.clear();
            let remember = !show_sk || self.remember_device;
            self.remember_device = remember;
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Session::unlock(&pw, sk.as_ref().map(|s| s.as_str()), remember));
                ctx.request_repaint();
            });
            self.unlocking = Some(rx);
            self.lock_error = None;
        }
    }
}
