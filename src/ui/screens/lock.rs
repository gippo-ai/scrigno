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
        let brand = self.brand.clone();
        let has_device_sk = self.device_sk.is_some();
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
        let hint = self.account_hint.clone();
        let mut new_account = false;
        let mut lost_key = false;
        let mut restore = false;
        let frame = self.frame;
        let error = self.lock_error.clone();
        let reveal = self.lock_reveal;
        let mut toggle_reveal = false;
        let pw = &mut self.pw_input;
        let sk = &mut self.sk_input;
        let remember = &mut self.remember_device;
        Self::centered_card(ui, &brand, 380.0, |ui| {
            ui.vertical_centered(|ui| {
                Self::logo(ui, &brand);
                ui.add_space(12.0);
                ui.label(
                    RichText::new(t!("Scrigno is locked", "Scrigno è bloccato"))
                        .size(26.0)
                        .family(semibold())
                        .color(ink()),
                );
                if !hint.is_empty() {
                    ui.label(RichText::new(&hint).color(muted()));
                }
            });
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
            ui.label(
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
                                top: 8,
                                bottom: 8,
                            })
                            .hint_text(t!("Enter the master password", "Inserisci la password principale")),
                    )
                })
                .inner;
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
            if frame < 3 {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if show_sk {
                ui.add_space(8.0);
                let label = if has_device_sk {
                    t!(
                        "Secret Key to use instead of the remembered one",
                        "Secret Key da usare al posto di quella ricordata"
                    )
                } else {
                    t!(
                        "Secret Key (this device does not remember it)",
                        "Secret Key (questo dispositivo non la ricorda)"
                    )
                };
                ui.label(RichText::new(label).size(13.0).family(semibold()).color(muted()));
                let sk_field = ui.secret_edit(
                    egui::TextEdit::singleline(sk)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8))
                        .hint_text("A3-XXXXXX-XXXXXX-XXXXX-XXXXX-XXXXX-XXXXX")
                        .font(egui::TextStyle::Monospace),
                );
                if sk_field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                check_box(
                    ui,
                    remember,
                    t!(
                        "Remember the Secret Key on this device",
                        "Ricorda la Secret Key su questo dispositivo"
                    ),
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
            if let Some(e) = &error {
                ui.add_space(6.0);
                ui.label(RichText::new(e).color(danger()));
            }
            ui.add_space(16.0);
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t!("Unlocking…", "Sblocco in corso…")).color(muted()));
                });
            } else if primary_button_full(ui, t!("Unlock Scrigno", "Sblocca Scrigno")).clicked() {
                submit = true;
            }
            ui.add_space(6.0);
            // two short links share a row; the third is shown only when it applies, and sits under them
            ui.horizontal_wrapped(|ui| {
                if text_button(ui, t!("New account", "Nuovo account")).clicked() {
                    new_account = true;
                }
                if text_button(ui, t!("Restore from backup", "Ripristina da backup")).clicked() {
                    restore = true;
                }
            });
            if !has_device_sk && text_button(ui, t!("I lost the Secret Key", "Ho perso la Secret Key")).clicked() {
                lost_key = true;
            }
            Self::language_footer(ui);
        });
        if toggle_reveal {
            self.lock_reveal = !self.lock_reveal;
        }
        if toggle_other {
            self.use_other_sk = !self.use_other_sk;
            self.sk_input.clear();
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
        if submit && !busy && !self.pw_input.is_empty() {
            let pw = self.pw_input.to_zeroizing();
            let sk = match &self.device_sk {
                Some(k) if !(self.use_other_sk && !self.sk_input.is_empty()) => k.clone(),
                _ => self.sk_input.to_zeroizing(),
            };
            let remember = self.remember_device;
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(Session::unlock(&pw, &sk, remember));
                ctx.request_repaint();
            });
            self.unlocking = Some(rx);
            self.lock_error = None;
        }
    }
}
