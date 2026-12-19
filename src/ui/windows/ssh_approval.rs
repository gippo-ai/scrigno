//! Approve or refuse an SSH signing request, with what is being asked spelled out.

use crate::ssh::agent::SignKind;
use crate::ssh::agent::{PendingKind, SignRequest};
use crate::ui::App;
use crate::ui::theme::{danger, ink, muted, warn};
use crate::ui::widgets::check_box;
use crate::ui::widgets::{combo_box, primary_button, prompt_armed, tonal_button};
use crate::vault::ApprovalDuration;
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn approval_window(&mut self, ctx: &egui::Context) {
        if self.session.is_none() {
            return;
        }
        let req = self.agent.with(|s| {
            s.pending
                .iter()
                .find(|p| matches!(p.kind, PendingKind::Sign(_)))
                .cloned()
        });
        let Some(req) = req else { return };
        let PendingKind::Sign(sign) = &req.kind else {
            return;
        };
        let mut decision: Option<bool> = None;
        let armed = prompt_armed(&mut self.ssh_prompt_since, &format!("ssh-{}", req.id), ctx);
        let dur = &mut self.approve_duration;
        let all = &mut self.approve_all_apps;
        egui::Modal::new(egui::Id::unique(("ssh-approve", req.id))).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(RichText::new(t!("SSH request", "Richiesta SSH")).color(ink()));
            ui.add_space(6.0);
            ui.label(
                RichText::new(tf!(
                    "“{}” wants to use the key “{}”",
                    "«{}» vuole usare la chiave «{}»",
                    crate::textsafe::printable(&req.process),
                    sign.key_title
                ))
                .size(15.0)
                .color(ink()),
            );
            ui.label(
                RichText::new(tf!(
                    "Vault {} · {}",
                    "Archivio {} · {}",
                    sign.vault,
                    crate::vault::short_fp(&sign.fingerprint)
                ))
                .size(12.0)
                .color(muted()),
            );
            ui.add_space(6.0);
            what_is_asked(ui, sign);
            ui.add_space(4.0);
            if !req.process_path.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "{} (pid {})",
                        crate::textsafe::printable(&req.process_path),
                        req.pid
                    ))
                    .size(11.0)
                    .color(muted()),
                );
            }
            match &req.exe_sha256 {
                Some(h) => ui.label(
                    RichText::new(tf!(
                        "program SHA-256 {}…",
                        "programma SHA-256 {}…",
                        h.get(..16).unwrap_or(h)
                    ))
                    .size(11.0)
                    .color(muted()),
                ),
                None => ui.label(
                    RichText::new(t!(
                        "The program could not be identified: the approval will not be remembered.",
                        "Non è stato possibile identificare il programma: l'autorizzazione non verrà ricordata.",
                    ))
                    .size(11.0)
                    .color(warn()),
                ),
            };
            ui.add_space(10.0);
            if sign.always_ask {
                ui.label(RichText::new(sign.ask_reason).size(12.0).color(muted()));
            } else {
                ui.horizontal(|ui| {
                    ui.label(t!("Remember the approval", "Ricorda l'autorizzazione"));
                    combo_box("dur").selected_text(dur.label()).show_ui(ui, |ui| {
                        for d in ApprovalDuration::ALL {
                            ui.selectable_value(dur, d, d.label());
                        }
                    });
                });
                check_box(
                    ui,
                    all,
                    t!("Allow for all applications", "Autorizza per tutte le applicazioni"),
                );
            }
            ui.add_space(10.0);
            ui.add_enabled_ui(armed, |ui| {
                ui.horizontal(|ui| {
                    if primary_button(ui, t!("Allow", "Autorizza")).clicked() {
                        decision = Some(true);
                    }
                    if tonal_button(ui, None, t!("Deny", "Rifiuta")).clicked() {
                        decision = Some(false);
                    }
                });
            });
        });
        if let Some(ok) = decision {
            self.agent
                .decide(req.id, ok, self.approve_duration, self.approve_all_apps);
            // what was chosen for this request is not the starting point for the next one, from whoever it is
            self.approve_all_apps = false;
            if let Some(d) = self.data().map(|d| d.settings.approval_duration) {
                self.approve_duration = d;
            }
        }
    }
}

/// The part of the window that says what is being signed and for whom, with warnings where they apply.
fn what_is_asked(ui: &mut egui::Ui, sign: &SignRequest) {
    ui.label(
        RichText::new(capitalized(&sign.summary()))
            .family(crate::ui::theme::semibold())
            .color(ink()),
    );
    if let Some(host) = &sign.host {
        ui.label(
            RichText::new(tf!(
                "Server fingerprint: {}",
                "Impronta del server: {}",
                host.fingerprint
            ))
            .monospace()
            .size(11.0)
            .color(muted()),
        );
    }
    if sign.forwarded {
        ui.label(
            RichText::new(t!(
                "Forwarded connection (agent forwarding): the request comes from another computer, which could use \
                 your key.",
                "Connessione inoltrata (agent forwarding): la richiesta arriva da un altro computer, che potrebbe \
                 usare la tua chiave.",
            ))
            .size(12.0)
            .color(danger()),
        );
    }
    if sign.what == SignKind::Other {
        ui.label(
            RichText::new(t!(
                "Allow only if you know what you are signing.",
                "Autorizza solo se sai cosa stai firmando."
            ))
            .size(12.0)
            .color(danger()),
        );
    }
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
