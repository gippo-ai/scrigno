//! The "import" and "export" cards of the settings.

use super::{setting_row, settings_card};
use crate::import::{Found, Source};
use crate::ui::import::{Format, ImportUi, Step, contents};
use crate::ui::secret::SecretUi;
use crate::ui::theme::{danger, good, ink, muted, semibold, warn};
use crate::ui::widgets::{check_box, combo_box, primary_button, tonal_button};
use crate::vault::{VaultInfo, data_dir};
use eframe::egui::{self, RichText};

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(muted())
}

fn said(ui: &mut egui::Ui, message: Option<&(bool, String)>) {
    if let Some((ok, m)) = message {
        ui.label(RichText::new(m).color(if *ok { good() } else { danger() }));
    }
}

pub(super) fn import_cards(
    ui: &mut egui::Ui,
    state: &mut ImportUi,
    vaults: &[VaultInfo],
    has_passkeys: bool,
    has_files: bool,
) -> Option<Step> {
    let mut step = None;
    settings_card(
        ui,
        t!(
            "Import from another password manager",
            "Importa da un altro gestore di password"
        ),
        |ui| {
            ui.label(small(t!(
                "Reads the file exported by 1Password (1PUX) or Bitwarden (JSON or ZIP, not encrypted), a KeePass or KeePassXC \
                 database (.kdbx), or a CSV file such as those of Apple Passwords, browsers and other managers. You see what is in \
                 it before anything is added.",
                "Legge il file esportato da 1Password (1PUX) o Bitwarden (JSON o ZIP non cifrati), un archivio di KeePass o \
                 KeePassXC (.kdbx), oppure un file CSV come quelli di Password di Apple, dei browser e di altri gestori. Vedi cosa \
                 contiene prima che venga aggiunto qualcosa."
            )));
            let dropped = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
            if let Some(path) = dropped {
                let named = |end: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(end));
                if state.locked.is_some() && (named("key") || named("keyx")) {
                    state.key_file = path.display().to_string();
                } else {
                    state.path = path.display().to_string();
                    step = Some(Step::Read);
                }
            }
            state.poll();
            ui.horizontal(|ui| {
                let hint = t!(
                    "path of the file, or drop it here",
                    "percorso del file, oppure trascinalo qui"
                );
                let edit = egui::TextEdit::singleline(&mut state.path)
                    .hint_text(hint)
                    .desired_width(320.0);
                let typed = ui.add(edit);
                if typed.changed() {
                    // what was read is of another file
                    state.forget();
                }
                let enter = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !state.path.trim().is_empty();
                let read = ui.add_enabled_ui(ready, |ui| tonal_button(ui, None, t!("Read the file", "Leggi il file")));
                if ready && (enter || read.inner.clicked()) {
                    step = Some(Step::Read);
                }
            });
            if state.locked.is_some() {
                step = unlock(ui, state).or(step);
            }
            if let Some(found) = &state.found {
                summary(ui, found);
                if found.passkeys() > 0 && !has_passkeys {
                    ui.label(RichText::new(t!(
                        "These are the first passkeys of your vault. Once they are in, versions of Scrigno without passkeys \
                         cannot open it: first update every computer that shares it.",
                        "Sono le prime passkey del tuo archivio. Una volta aggiunte, le versioni di Scrigno senza passkey non \
                         potranno aprirlo: prima aggiorna tutti i computer che lo condividono."
                    )).color(warn()));
                }
                if found.files() > 0 && !has_files {
                    ui.label(RichText::new(t!(
                        "These are the first attached files of your vault. Once they are in, versions of Scrigno without them \
                         cannot open it: first update every computer that shares it.",
                        "Sono i primi file allegati del tuo archivio. Una volta aggiunti, le versioni di Scrigno che non li \
                         gestiscono non potranno aprirlo: prima aggiorna tutti i computer che lo condividono."
                    )).color(warn()));
                }
                if found.groups.iter().any(|g| !g.name.is_empty()) {
                    check_box(
                        ui,
                        &mut state.keep_vaults,
                        t!(
                            "Keep its vaults: each item goes into the one with the same name, made if it is not there",
                            "Mantieni i suoi archivi: ogni elemento va in quello con lo stesso nome, creato se non c'è"
                        ),
                    );
                } else {
                    state.keep_vaults = false;
                }
                if !state.keep_vaults && vaults.len() > 1 {
                    let into = vaults.iter().find(|v| v.id == state.into).unwrap_or(&vaults[0]);
                    let shown = into.name.clone();
                    setting_row(ui, t!("Add to the vault", "Aggiungi all'archivio"), |ui| {
                        combo_box("import-into").selected_text(shown).show_ui(ui, |ui| {
                            for v in vaults {
                                ui.selectable_value(&mut state.into, v.id.clone(), &v.name);
                            }
                        });
                    });
                }
                ui.horizontal(|ui| {
                    if primary_button(ui, t!("Add to Scrigno", "Aggiungi a Scrigno")).clicked() {
                        step = Some(Step::Add);
                    }
                    if ui.button(t!("Cancel", "Annulla")).clicked() {
                        step = Some(Step::Cancel);
                    }
                });
            }
            said(ui, state.message.as_ref());
            if let Some(path) = &state.leftover {
                ui.label(RichText::new(t!(
                    "The file you imported holds your secrets in plain text. Check that everything is here, then delete it.",
                    "Il file importato contiene i tuoi segreti in chiaro. Controlla che ci sia tutto, poi eliminalo."
                )).color(warn()));
                ui.label(small(path.display().to_string()));
                if tonal_button(ui, None, t!("Delete the file for good", "Elimina il file per sempre")).clicked() {
                    step = Some(Step::DeleteFile);
                }
            }
        },
    );
    settings_card(ui, t!("Export", "Esporta"), |ui| {
        ui.label(small(t!(
            "Everything goes into a JSON file in Bitwarden's format, which many password managers can import: logins, notes, \
             cards, identities, SSH keys and passkeys. With attached files it is a ZIP archive that has them too. A CSV file \
             has the logins alone. None is encrypted, and the trash is left out. For a copy to keep, use a backup.",
            "Tutto va in un file JSON nel formato di Bitwarden, che molti gestori di password sanno importare: login, note, \
             carte, identità, chiavi SSH e passkey. Se ci sono file allegati è un archivio ZIP che contiene anche quelli. Un \
             file CSV contiene solo i login. Nessuno è cifrato e il cestino resta escluso. Per una copia da conservare usa un backup."
        )));
        ui.label(t!(
            "Confirm with the master password",
            "Conferma con la password principale"
        ));
        let edit = egui::TextEdit::singleline(&mut state.export_password);
        ui.secret_edit(edit.password(true).desired_width(260.0));
        ui.add_enabled_ui(!state.export_password.is_empty(), |ui| {
            ui.horizontal(|ui| {
                let all = t!("Export everything (JSON)", "Esporta tutto (JSON)");
                if tonal_button(ui, None, all).clicked() {
                    step = Some(Step::Export(Format::Json));
                }
                let logins = t!("Export the logins (CSV)", "Esporta i login (CSV)");
                if tonal_button(ui, None, logins).clicked() {
                    step = Some(Step::Export(Format::Csv));
                }
            });
        });
        said(ui, state.export_message.as_ref());
        if let Some(path) = &state.exported {
            ui.label(
                RichText::new(t!(
                    "This file holds your secrets in plain text. Delete it as soon as you have used it.",
                    "Questo file contiene i tuoi segreti in chiaro. Eliminalo appena lo hai usato."
                ))
                .color(warn()),
            );
            ui.label(small(path.display().to_string()));
            if tonal_button(ui, None, t!("Delete the file for good", "Elimina il file per sempre")).clicked() {
                step = Some(Step::DeleteExport);
            }
        }
        let vault = data_dir().join("vault.scrigno");
        ui.label(small(tf!(
            "Encrypted vault: {}",
            "Archivio cifrato: {}",
            vault.display()
        )));
    });
    step
}

/// What a KeePass database asks for.
fn unlock(ui: &mut egui::Ui, state: &mut ImportUi) -> Option<Step> {
    let mut step = None;
    ui.add_space(4.0);
    ui.label(RichText::new(Source::KeePass.label()).family(semibold()).color(ink()));
    let busy = state.opening.is_some();
    ui.add_enabled_ui(!busy, |ui| {
        let edit = egui::TextEdit::singleline(&mut state.password)
            .hint_text(t!(
                "password of the KeePass database",
                "password dell'archivio di KeePass"
            ))
            .desired_width(320.0);
        let typed = ui.secret_edit(edit.password(true));
        let edit = egui::TextEdit::singleline(&mut state.key_file)
            .hint_text(t!(
                "path of the key file, if you use one",
                "percorso del file chiave, se ne usi uno"
            ))
            .desired_width(320.0);
        let file = ui.add(edit);
        let enter = (typed.lost_focus() || file.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            if primary_button(ui, t!("Open", "Apri")).clicked() || enter {
                step = Some(Step::Open);
            }
            if ui.button(t!("Cancel", "Annulla")).clicked() {
                step = Some(Step::Cancel);
            }
        });
    });
    if busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(small(t!(
                "Opening: the database decides how long it takes",
                "Apertura in corso: quanto dura lo decide l'archivio"
            )));
        });
    }
    step
}

fn summary(ui: &mut egui::Ui, found: &Found) {
    ui.add_space(4.0);
    ui.label(RichText::new(found.source.label()).family(semibold()).color(ink()));
    ui.label(RichText::new(contents(found)).color(ink()));
    let left = found.left_out;
    let mut lost = |n: usize, one: &str, many: String| {
        if n > 0 {
            ui.label(RichText::new(if n == 1 { one.to_string() } else { many }).color(warn()));
        }
    };
    let n = left.files;
    lost(
        n,
        t!(
            "1 attached file cannot be imported: it is too large, not in the export, or of no item",
            "1 file allegato non si può importare: è troppo grande, manca dall'esportazione o non è di nessun elemento"
        ),
        tf!(
            "{n} attached files cannot be imported: they are too large, not in the export, or of no item",
            "{n} file allegati non si possono importare: sono troppo grandi, mancano dall'esportazione o non sono di nessun \
             elemento"
        ),
    );
    let n = left.passkeys;
    lost(
        n,
        t!(
            "1 passkey cannot be imported: keep it in the other program until you have made a new one on its site",
            "1 passkey non si può importare: tienila nell'altro programma finché non ne crei una nuova sul suo sito"
        ),
        tf!(
            "{n} passkeys cannot be imported: keep them in the other program until you have made new ones on their sites",
            "{n} passkey non si possono importare: tienile nell'altro programma finché non ne crei di nuove sui loro siti"
        ),
    );
    let n = left.keys;
    lost(
        n,
        t!(
            "1 SSH key is not one Scrigno can use: it is kept as it is, inside its item",
            "1 chiave SSH non è tra quelle che Scrigno può usare: resta com'è, dentro il suo elemento"
        ),
        tf!(
            "{n} SSH keys are not ones Scrigno can use: they are kept as they are, inside their items",
            "{n} chiavi SSH non sono tra quelle che Scrigno può usare: restano come sono, dentro i loro elementi"
        ),
    );
    let n = left.binned;
    lost(
        n,
        t!(
            "1 item is in the recycle bin: it is not imported",
            "1 elemento è nel cestino: non viene importato"
        ),
        tf!(
            "{n} items are in the recycle bin: they are not imported",
            "{n} elementi sono nel cestino: non vengono importati"
        ),
    );
}
