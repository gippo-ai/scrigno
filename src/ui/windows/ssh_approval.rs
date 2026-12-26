//! Approve or refuse an SSH signing request, with what is being asked spelled out.

use super::decision;
use crate::ssh::agent::SignKind;
use crate::ssh::agent::{PendingKind, SignRequest};
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::warn;
use crate::ui::widgets::check_box;
use crate::ui::widgets::{combo_box, prompt_armed};
use crate::vault::ApprovalDuration;
use eframe::egui::{self, RichText};

impl App {
    /// Whether the window for a signature is on screen.
    pub(super) fn ssh_asks(&self) -> bool {
        let sign = |p: &crate::ssh::agent::Pending| matches!(p.kind, PendingKind::Sign(_));
        self.agent.with(|s| s.pending.iter().any(sign))
    }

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
            decision::padded(ui, |ui| {
                let sentence = tf!(
                    "“{}” wants to use the key “{}”",
                    "«{}» vuole usare la chiave «{}»",
                    crate::textsafe::printable(&req.process),
                    sign.key_title
                );
                decision::head(
                    ui,
                    Icon::Key,
                    needs_care(sign),
                    t!("SSH request", "Richiesta SSH"),
                    &sentence,
                );
                decision::facts(ui, |f| {
                    f.row(t!("Request", "Richiesta"), |ui| what_is_asked(ui, sign));
                    f.row(t!("Key", "Chiave"), |ui| {
                        ui.label(decision::value(sign.key_title.clone()));
                        ui.label(decision::detail(tf!("Vault {}", "Archivio {}", sign.vault)));
                        ui.label(decision::code(crate::vault::short_fp(&sign.fingerprint)));
                    });
                    f.row(t!("Program", "Programma"), |ui| {
                        ui.label(decision::value(crate::textsafe::printable(&req.process)));
                        if !req.process_path.is_empty() {
                            let path = crate::textsafe::printable(&req.process_path);
                            ui.label(decision::detail(format!("{path} (pid {})", req.pid)));
                        }
                        match &req.exe_sha256 {
                            Some(h) => ui.label(decision::code(format!("SHA-256 {}…", h.get(..16).unwrap_or(h)))),
                            None => ui.label(
                                RichText::new(t!(
                                    "The program could not be identified: the approval will not be remembered.",
                                    "Non è stato possibile identificare il programma: l'autorizzazione non verrà \
                                     ricordata.",
                                ))
                                .size(12.0)
                                .color(warn()),
                            ),
                        };
                    });
                });
                warnings(ui, sign);
                ui.add_space(12.0);
                if sign.always_ask {
                    decision::note(ui, sign.ask_reason);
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
                decision = decision::answers(ui, armed, t!("Allow", "Autorizza"), t!("Deny", "Rifiuta"));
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

/// A login on a server nothing vouches for: no fingerprint came with the request, or `known_hosts` has no name for it.
fn unknown_server(sign: &SignRequest) -> bool {
    matches!(sign.what, SignKind::Login { .. }) && sign.host.as_ref().is_none_or(|h| h.names.is_empty())
}

/// Whether something about the request is out of the ordinary, so the window says so before it is read.
fn needs_care(sign: &SignRequest) -> bool {
    sign.forwarded || sign.what == SignKind::Other || unknown_server(sign)
}

/// What is being signed and for whom.
fn what_is_asked(ui: &mut egui::Ui, sign: &SignRequest) {
    ui.add(egui::Label::new(decision::value(capitalized(&sign.summary()))).wrap());
    if unknown_server(sign) {
        decision::caution(ui, t!("Server not verified", "Server non verificato"));
    }
    if let Some(host) = &sign.host {
        ui.label(decision::detail(t!("Server fingerprint", "Impronta del server")));
        ui.add(egui::Label::new(decision::code(host.fingerprint.clone())).wrap());
    }
}

/// What the person must know before answering: a request that came from another computer, a signature of a kind the
/// agent cannot name.
fn warnings(ui: &mut egui::Ui, sign: &SignRequest) {
    if sign.forwarded {
        decision::warning(
            ui,
            t!(
                "Forwarded connection (agent forwarding): the request comes from another computer, which could use \
                 your key.",
                "Connessione inoltrata (agent forwarding): la richiesta arriva da un altro computer, che potrebbe \
                 usare la tua chiave.",
            ),
        );
    }
    if sign.what == SignKind::Other {
        decision::warning(
            ui,
            t!(
                "Allow only if you know what you are signing.",
                "Autorizza solo se sai cosa stai firmando."
            ),
        );
    }
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
