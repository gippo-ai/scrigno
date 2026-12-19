//! Approve or refuse a request from the command line for one or more secrets.

use crate::cli::broker::Grant;
use crate::ui::App;
use crate::ui::theme::{danger, ink, muted};
use crate::ui::widgets::{combo_box, primary_button, prompt_armed, tonal_button};
use eframe::egui::{self, RichText};

fn name_of(path: &str) -> String {
    crate::textsafe::printable(
        &std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| t!("unknown", "sconosciuto").into()),
    )
}

impl App {
    pub(in crate::ui) fn cli_approval_window(&mut self, ctx: &egui::Context) {
        if self.session.is_none() {
            return;
        }
        // copied out, so the window can change `self.cli_grant` while it is open
        let Some((peer, purpose, secrets)) = self
            .broker
            .front()
            .map(|p| (p.peer.clone(), p.purpose.to_string(), p.secrets))
        else {
            return;
        };
        let mut decision: Option<Option<Grant>> = None;
        let prompt_key = format!(
            "cli-{}-{}",
            peer.pid,
            secrets
                .iter()
                .map(|s| format!("{}/{}", s.item, s.field))
                .collect::<Vec<_>>()
                .join(",")
        );
        let armed = prompt_armed(&mut self.cli_prompt_since, &prompt_key, ctx);
        let grant = &mut self.cli_grant;
        egui::Modal::new(egui::Id::unique("cli-approve")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.heading(RichText::new(t!("Command line request", "Richiesta da riga di comando")).color(ink()));
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!(
                    "A program is asking for these secrets:",
                    "Un programma chiede questi segreti:"
                ))
                .color(ink()),
            );
            for s in &secrets {
                ui.label(
                    RichText::new(tf!(
                        "  “{}” › {}   ·   vault {}",
                        "  «{}» › {}   ·   archivio {}",
                        s.item,
                        s.field,
                        s.vault
                    ))
                    .family(crate::ui::theme::semibold())
                    .color(ink()),
                );
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(tf!(
                    "Requested by: {}",
                    "Richiesto da: {}",
                    name_of(&peer.requester_path)
                ))
                .size(15.0)
                .color(ink()),
            );
            if !peer.requester_path.is_empty() {
                ui.label(
                    RichText::new(crate::textsafe::printable(&peer.requester_path))
                        .size(11.0)
                        .color(muted()),
                );
            }
            let mut chain = vec![format!("{} ({})", name_of(&peer.path), peer.pid)];
            chain.extend(peer.chain.iter().map(|(pid, p)| format!("{} ({pid})", name_of(p))));
            ui.label(
                RichText::new(tf!("Process chain: {}", "Catena dei processi: {}", chain.join(" ← ")))
                    .size(11.0)
                    .color(muted()),
            );
            if !purpose.is_empty() {
                ui.label(
                    RichText::new(t!("The program says:", "Il programma dichiara:"))
                        .size(11.0)
                        .color(muted()),
                );
                // whole, however long: the command is what the person is approving
                egui::ScrollArea::vertical()
                    .id_salt("cli-purpose")
                    .max_height(120.0)
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&purpose).monospace().size(11.0).color(ink())).wrap());
                    });
            }
            if !peer.is_scrigno {
                ui.label(
                    RichText::new(t!(
                        "Warning: what is talking to Scrigno is not the “scrigno” command but another program. \
                         The approval is for this time only.",
                        "Attenzione: chi parla con Scrigno non è il comando «scrigno» ma un altro programma. \
                         L'autorizzazione vale solo per questa volta.",
                    ))
                    .size(12.0)
                    .color(danger()),
                );
            }
            ui.add_space(8.0);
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
                    ui.label(
                        RichText::new(t!(
                            "Until then this exact command runs again without asking, whatever the scripts or files it \
                             uses contain by then.",
                            "Fino ad allora questo stesso comando viene eseguito di nuovo senza chiedere, qualunque cosa \
                             contengano a quel punto gli script o i file che usa.",
                        ))
                        .size(11.0)
                        .color(muted()),
                    );
                }
            } else {
                ui.label(
                    RichText::new(t!(
                        "The program could not be identified: the approval is for this time only.",
                        "Non è stato possibile identificare il programma: l'autorizzazione vale solo per questa volta.",
                    ))
                    .size(12.0)
                    .color(muted()),
                );
            }
            ui.add_space(8.0);
            ui.add_enabled_ui(armed, |ui| {
                ui.horizontal(|ui| {
                    if primary_button(ui, t!("Allow", "Consenti")).clicked() {
                        decision = Some(Some(*grant));
                    }
                    if tonal_button(ui, None, t!("Deny", "Rifiuta")).clicked() {
                        decision = Some(None);
                    }
                });
            });
        });
        if let Some(choice) = decision {
            self.cli_decide(choice);
            self.cli_grant = Grant::Once;
        }
    }
}
