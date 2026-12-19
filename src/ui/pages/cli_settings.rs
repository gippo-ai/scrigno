//! The "command line" card of the settings page: the switch, how to use it, and what was recently asked.

use super::settings_card;
use crate::time::fmt_time;
use crate::ui::theme::{danger, good, ink, muted};
use crate::ui::widgets::check_box;
use crate::vault::{ActivityEntry, Settings};
use eframe::egui::{self, RichText};

pub(super) fn cli_card(ui: &mut egui::Ui, st: &mut Settings, recent: &[ActivityEntry], error: Option<&str>) {
    settings_card(ui, t!("Command line", "Riga di comando"), |ui| {
        check_box(
            ui,
            &mut st.cli_enabled,
            t!(
                "Let scripts and AI agents ask for secrets (scrigno read / run / mcp)",
                "Consenti a script e agenti AI di chiedere segreti (scrigno read / run / mcp)"
            ),
        );
        ui.label(
            RichText::new(t!(
                "When off, it listens to no one. When on, it sees only the items where you turn on “Allow command-line \
                 access”, and every request must be approved here. SSH keys are never reachable; one-time codes come out \
                 as the code.",
                "Spenta, non ascolta nessuno. Accesa, vede solo gli elementi per cui abiliti «Consenti l'accesso da riga di \
                 comando» e ogni richiesta va approvata qui. Le chiavi SSH non sono mai accessibili; i codici monouso escono \
                 come codice."
            ))
            .size(12.0)
            .color(muted()),
        );
        if let Some(e) = error {
            ui.label(RichText::new(e).color(danger()));
        }
        if st.cli_enabled && cfg!(unix) {
            ui.label(
                RichText::new(t!(
                    "Examples:  scrigno read \"scrigno://Personal/GitHub/password\"   ·   \
                     scrigno run --env TOKEN=\"scrigno://Work/API/credential\" -- ./deploy.sh",
                    "Esempi:  scrigno read \"scrigno://Personale/GitHub/password\"   ·   \
                     scrigno run --env TOKEN=\"scrigno://Lavoro/API/credenziale\" -- ./deploy.sh"
                ))
                .monospace()
                .size(11.0)
                .color(ink()),
            );
        }
        if !recent.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!("Recent requests", "Richieste recenti"))
                    .family(crate::ui::theme::semibold())
                    .color(ink()),
            );
            for a in recent {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(fmt_time(a.time)).size(12.0).color(muted()));
                    ui.label(
                        RichText::new(&a.process)
                            .family(crate::ui::theme::semibold())
                            .color(ink()),
                    );
                    ui.label(RichText::new(&a.key).color(ink()));
                    ui.label(RichText::new(a.outcome_text()).color(if a.allowed() { good() } else { danger() }));
                });
                ui.label(RichText::new(format!("    {}", a.detail)).size(11.0).color(muted()));
            }
        }
    });
}
