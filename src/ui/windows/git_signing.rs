//! Git commit-signing instructions for an SSH key.

use crate::ssh::agent;
use crate::ui::App;
use crate::ui::theme::{code_bg, ink, muted};
use eframe::egui::{self, CornerRadius, Margin, RichText};

impl App {
    pub(in crate::ui) fn git_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.git_snippet_for.clone() else { return };
        let Some(ssh) = self.item(&id).and_then(|i| i.ssh.clone()) else {
            self.git_snippet_for = None;
            return;
        };
        let sock = agent::socket_path();
        let snippet = format!(
            "[user]\n  signingkey = {}\n[gpg]\n  format = ssh\n[commit]\n  gpgsign = true\n",
            ssh.public_key
        );
        let env = format!("export SSH_AUTH_SOCK=\"{}\"", sock.display());
        let mut open = true;
        let mut copy: Option<(String, &str)> = None;
        let window = egui::Window::new(t!("Git commit signing", "Firma dei commit Git"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]);
        window.show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(t!(
                "Add these lines to ~/.gitconfig to sign commits with this key through the SSH agent:",
                "Aggiungi queste righe a ~/.gitconfig per firmare i commit con questa chiave tramite l'agente SSH:"
            ));
            let code = egui::Frame::new().fill(code_bg()).corner_radius(CornerRadius::same(6));
            code.inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(&snippet).monospace().size(12.0).color(ink())).wrap());
            });
            if ui.button(t!("Copy configuration", "Copia configurazione")).clicked() {
                copy = Some((snippet.clone(), t!("Git configuration", "Configurazione Git")));
            }
            ui.add_space(6.0);
            ui.label(t!("The terminal must use Scrigno's agent:", "Il terminale deve usare l'agente di Scrigno:"));
            ui.label(RichText::new(&env).monospace().size(12.0).color(ink()));
            if ui.button(t!("Copy command", "Copia comando")).clicked() {
                copy = Some((env.clone(), t!("Command", "Comando")));
            }
            ui.add_space(4.0);
            let verified = t!(
                "To see commits as verified, add the same public key as a “signing key” in your Git service.",
                "Per vedere i commit come verificati, aggiungi la stessa chiave pubblica come «chiave di firma» nel tuo \
                 servizio Git."
            );
            ui.label(RichText::new(verified).size(12.0).color(muted()));
        });
        if let Some((t, w)) = copy {
            self.copy(ctx, &t, w);
        }
        if !open {
            self.git_snippet_for = None;
        }
    }
}
