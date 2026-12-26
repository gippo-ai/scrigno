//! Approve or refuse a request from the command line for one or more secrets.

use super::decision;
use crate::cli::broker::Grant;
use crate::peer::display_name as name_of;
use crate::ui::App;
use crate::ui::icons::Icon;
use crate::ui::theme::ink;
use crate::ui::widgets::{combo_box, prompt_armed};
use eframe::egui::{self, RichText};

impl App {
    pub(in crate::ui) fn cli_approval_window(&mut self, ctx: &egui::Context) {
        // one decision at a time: a signature comes first, and then this one is read from the start
        if self.session.is_none() || self.ssh_asks() {
            self.cli_prompt_since = None;
            return;
        }
        // copied out, so the window can change `self.cli_grant` while it is open
        let Some((serial, peer, purpose, secrets)) = self
            .broker
            .front()
            .map(|p| (p.serial, p.peer.clone(), p.purpose.to_string(), p.secrets))
        else {
            return;
        };
        let mut decision: Option<Option<Grant>> = None;
        // one key, and one set of widget ids, per request: nothing aimed at the last prompt can land on this one
        let armed = prompt_armed(&mut self.cli_prompt_since, &format!("cli-{serial}"), ctx);
        let grant = &mut self.cli_grant;
        egui::Modal::new(egui::Id::unique(("cli-approve", serial))).show(ctx, |ui| {
            ui.set_width(480.0);
            decision::padded(ui, |ui| {
                let who = name_of(&peer.requester_path);
                let sentence = if secrets.len() == 1 {
                    tf!("“{}” is asking for a secret", "«{}» chiede un segreto", who)
                } else {
                    tf!(
                        "“{}” is asking for {} secrets",
                        "«{}» chiede {} segreti",
                        who,
                        secrets.len()
                    )
                };
                let title = t!("Command line request", "Richiesta da riga di comando");
                decision::head(ui, Icon::Terminal, !peer.is_scrigno, title, &sentence);
                let mut chain = vec![format!("{} ({})", name_of(&peer.path), peer.pid)];
                chain.extend(peer.chain.iter().map(|(pid, p)| format!("{} ({pid})", name_of(p))));
                decision::facts(ui, |f| {
                    f.row(t!("Secrets", "Segreti"), |ui| {
                        for s in &secrets {
                            let what = tf!("“{}” › {}", "«{}» › {}", s.item, s.field);
                            ui.add(egui::Label::new(decision::value(what)).wrap());
                            ui.label(decision::detail(tf!("Vault {}", "Archivio {}", s.vault)));
                        }
                    });
                    f.row(t!("Requested by", "Richiesto da"), |ui| {
                        ui.label(decision::value(who.clone()));
                        if !peer.requester_path.is_empty() {
                            let path = crate::textsafe::printable(&peer.requester_path);
                            ui.add(egui::Label::new(decision::detail(path)).wrap());
                        }
                        let chain = tf!("Process chain: {}", "Catena dei processi: {}", chain.join(" ← "));
                        ui.add(egui::Label::new(decision::detail(chain)).wrap());
                    });
                    if !purpose.is_empty() {
                        f.row(t!("It says", "Dichiara"), |ui| {
                            // whole, however long: the command is what the person is approving
                            egui::ScrollArea::vertical()
                                .id_salt("cli-purpose")
                                .max_height(120.0)
                                .show(ui, |ui| {
                                    let text = RichText::new(&purpose).monospace().size(11.5).color(ink());
                                    ui.add(egui::Label::new(text).wrap());
                                });
                        });
                    }
                });
                if !peer.is_scrigno {
                    decision::warning(
                        ui,
                        t!(
                            "Warning: what is talking to Scrigno is not the “scrigno” command but another program. \
                             The approval is for this time only.",
                            "Attenzione: chi parla con Scrigno non è il comando «scrigno» ma un altro programma. \
                             L'autorizzazione vale solo per questa volta.",
                        ),
                    );
                }
                ui.add_space(12.0);
                if peer.is_scrigno && peer.requester_exe.is_some() {
                    ui.horizontal(|ui| {
                        ui.label(t!("Remember the approval", "Ricorda l'autorizzazione"));
                        combo_box("cli-grant").selected_text(grant.label()).show_ui(ui, |ui| {
                            for g in Grant::ALL {
                                ui.selectable_value(grant, g, g.label());
                            }
                        });
                    });
                    if *grant != Grant::Once {
                        decision::note(
                            ui,
                            t!(
                                "Until then this exact command runs again without asking, whatever the scripts or \
                                 files it uses contain by then.",
                                "Fino ad allora questo stesso comando viene eseguito di nuovo senza chiedere, \
                                 qualunque cosa contengano a quel punto gli script o i file che usa.",
                            ),
                        );
                    }
                } else {
                    decision::note(
                        ui,
                        t!(
                            "The program could not be identified: the approval is for this time only.",
                            "Non è stato possibile identificare il programma: l'autorizzazione vale solo per questa \
                             volta.",
                        ),
                    );
                }
                let answer = decision::answers(ui, armed, t!("Allow", "Consenti"), t!("Deny", "Rifiuta"));
                if let Some(allow) = answer {
                    decision = Some(allow.then_some(*grant));
                }
            });
        });
        if let Some(choice) = decision {
            self.cli_decide(choice);
            self.cli_grant = Grant::Once;
        }
    }
}
