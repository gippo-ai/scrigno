//! The one-time code of a login being edited: typed, or read from a picture of its QR code (copied, or dropped here).

use crate::qr::{self, Problem};
use crate::textsafe;
use crate::totp::Totp;
use crate::ui::secret::SecretUi;
use crate::ui::state::Draft;
use crate::ui::theme::{danger, good, muted};
use crate::ui::widgets::tonal_button;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use zeroize::Zeroizing;

/// Where the picture with the QR code is.
pub(super) enum Picture {
    Clipboard,
    File(PathBuf),
}

/// What reading a picture gave, and whether the picture was taken off the clipboard.
type Outcome = Result<(Zeroizing<String>, bool), Failure>;

#[derive(Debug, PartialEq)]
pub(super) enum Failure {
    NothingCopied,
    Picture(Problem),
}

/// How a part of the screen is copied as a picture, where there is one way that every computer has.
fn copy_a_part() -> &'static str {
    if cfg!(target_os = "macos") {
        t!(
            "Copy the part of the screen with the QR code (⌃⇧⌘4), then press the button. You can also drop a picture here.",
            "Copia la parte di schermo con il codice QR (⌃⇧⌘4), poi premi il pulsante. Puoi anche trascinare qui un'immagine."
        )
    } else if cfg!(windows) {
        t!(
            "Copy the part of the screen with the QR code (Win+Shift+S), then press the button. You can also drop a picture \
             here.",
            "Copia la parte di schermo con il codice QR (Win+Maiusc+S), poi premi il pulsante. Puoi anche trascinare qui \
             un'immagine."
        )
    } else {
        t!(
            "Copy the part of the screen with the QR code as a picture, then press the button. You can also drop a picture \
             here.",
            "Copia come immagine la parte di schermo con il codice QR, poi premi il pulsante. Puoi anche trascinare qui \
             un'immagine."
        )
    }
}

pub(super) fn otp_editor(ui: &mut egui::Ui, d: &mut Draft, w: f32) -> Option<Picture> {
    let small = |text: &str| RichText::new(text).size(12.0);
    ui.label(
        small(t!(
            "otpauth:// address or secret key",
            "Indirizzo otpauth:// o chiave segreta"
        ))
        .color(muted()),
    );
    let mut picture = None;
    let edit = egui::TextEdit::singleline(&mut d.item.otp)
        .desired_width(w)
        .hint_text("otpauth://totp/…");
    if ui.secret_edit(edit).changed() {
        // what was said is about the code that was there
        d.otp_note = None;
    }
    if !d.item.otp.trim().is_empty() && Totp::parse(&d.item.otp).is_none() {
        ui.label(small(t!("Not a valid code", "Codice non valido")).color(danger()));
    }
    ui.add_space(4.0);
    if tonal_button(ui, None, t!("Read the copied QR code", "Leggi il codice QR copiato")).clicked() {
        picture = Some(Picture::Clipboard);
    }
    match &d.otp_note {
        Some((ok, note)) => ui.label(small(note).color(if *ok { good() } else { danger() })),
        None => ui.label(small(copy_a_part()).color(muted())),
    };
    let dropped = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
    dropped.map(Picture::File).or(picture)
}

/// Read the picture. One that was copied is taken off the clipboard once read, if `clear`: it holds the secret.
pub(super) fn read(picture: &Picture, clipboard: Option<&mut arboard::Clipboard>, clear: bool) -> Outcome {
    let failed = |p| Err(Failure::Picture(p));
    let clipboard = match picture {
        Picture::File(path) => return qr::from_file(path).map_or_else(failed, |a| Ok((a, false))),
        Picture::Clipboard => clipboard.ok_or(Failure::NothingCopied)?,
    };
    // a file copied in the file manager comes first: with it some systems copy its icon, as a picture
    if let Some(path) = clipboard
        .get()
        .file_list()
        .ok()
        .and_then(|files| files.into_iter().next())
    {
        return qr::from_file(&path).map_or_else(failed, |a| Ok((a, false)));
    }
    let copied = clipboard.get_image().map_err(|_| Failure::NothingCopied)?;
    let address = qr::from_rgba(copied.width, copied.height, &copied.bytes).map_err(Failure::Picture)?;
    let cleared = clear && clipboard.clear().is_ok();
    Ok((address, cleared))
}

/// Put what was read into the draft, and say what happened.
pub(super) fn take(d: &mut Draft, outcome: Outcome) {
    d.otp_note = Some(match outcome {
        Err(failure) => (false, why(&failure).to_string()),
        Ok((address, cleared)) => {
            let replaced = !d.item.otp.trim().is_empty() && d.item.otp.trim() != address.as_str();
            let mut note = whose(&address);
            if replaced {
                note += t!(
                    " It replaces the code that was here: Cancel brings that one back.",
                    " Sostituisce il codice che c'era: con Annulla torna quello di prima."
                );
            }
            note += if cleared {
                t!(
                    " The picture was taken off the clipboard.",
                    " L'immagine è stata tolta dagli appunti."
                )
            } else {
                t!(
                    " Whoever has the picture has the code too: delete it.",
                    " Chi ha l'immagine ha anche il codice: eliminala."
                )
            };
            d.item.otp = address.to_string();
            (true, note)
        }
    });
}

/// "Read: Shop, anna." The names come from the picture.
fn whose(address: &str) -> String {
    let code = Totp::parse(address);
    let names = code.iter().flat_map(|c| [c.issuer.as_str(), c.account.as_str()]);
    let names: Vec<String> = names
        .filter(|n| !n.trim().is_empty())
        .map(|n| textsafe::short(n, 60))
        .collect();
    if names.is_empty() {
        t!("Code read.", "Codice letto.").to_string()
    } else {
        let names = names.join(", ");
        tf!("Code read: {names}.", "Codice letto: {names}.")
    }
}

fn why(failure: &Failure) -> &'static str {
    let problem = match failure {
        Failure::NothingCopied => {
            return t!(
                "There is no picture on the clipboard.",
                "Negli appunti non c'è un'immagine."
            );
        }
        Failure::Picture(problem) => problem,
    };
    match problem {
        Problem::Unreadable => t!("The file cannot be read.", "Impossibile leggere il file."),
        Problem::NotAPicture => t!(
            "This is not a picture Scrigno can read: use a PNG or a JPEG.",
            "Non è un'immagine che Scrigno sa leggere: usa un PNG o un JPEG."
        ),
        Problem::TooLarge => t!("The picture is too large.", "L'immagine è troppo grande."),
        Problem::NoCode => t!(
            "No QR code was found. Copy all of it, with a little of the page around it.",
            "Nessun codice QR trovato. Copialo per intero, con un po' della pagina attorno."
        ),
        Problem::SomethingElse => t!(
            "This QR code is not for one-time codes.",
            "Questo codice QR non serve per i codici monouso."
        ),
        Problem::Counter => t!(
            "This code goes by a counter instead of the time: Scrigno does not support it.",
            "Questo codice va a contatore invece che a tempo: Scrigno non lo supporta."
        ),
        Problem::Transfer => t!(
            "This QR code moves accounts from one authenticator app to another. Use the one the site shows.",
            "Questo codice QR sposta gli account da un'app di autenticazione a un'altra. Usa quello che mostra il sito."
        ),
        Problem::Several => t!(
            "There are codes of more than one account in the picture: copy one alone.",
            "Nell'immagine ci sono i codici di più account: copiane uno solo."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::App;
    use crate::vault::{Category, Item, Settings};

    fn draft(otp: &str) -> Draft {
        let mut item = Item::new(Category::Login, "v");
        item.otp = otp.into();
        App::new_draft(item, false, &Settings::default())
    }

    fn address() -> Zeroizing<String> {
        Zeroizing::new("otpauth://totp/Shop:anna?secret=JBSWY3DPEHPK3PXP".into())
    }

    #[test]
    fn a_code_read_goes_into_the_draft_and_is_named() {
        let mut d = draft("");
        take(&mut d, Ok((address(), true)));
        assert_eq!(d.item.otp, *address());
        assert!(d.has_changes(), "closing the edit must ask first");
        let (ok, note) = d.otp_note.unwrap();
        assert!(ok && note.starts_with("Code read: Shop, anna."), "{note}");
        assert!(
            note.contains("off the clipboard") && !note.contains("replaces"),
            "{note}"
        );
        assert!(!note.contains("JBSWY3DP"), "the secret is not shown");
    }

    #[test]
    fn replacing_a_code_is_said() {
        let mut d = draft("GEZDGNBVGY3TQOJQ");
        take(&mut d, Ok((address(), false)));
        let (_, note) = d.otp_note.take().unwrap();
        assert!(note.contains("replaces") && note.contains("delete it"), "{note}");
        // the same one again replaces nothing
        take(&mut d, Ok((address(), false)));
        assert!(!d.otp_note.unwrap().1.contains("replaces"));
    }

    #[test]
    fn a_picture_without_a_code_leaves_the_draft_as_it_was() {
        let mut d = draft("GEZDGNBVGY3TQOJQ");
        for failure in [Failure::NothingCopied, Failure::Picture(Problem::NoCode)] {
            take(&mut d, Err(failure));
            assert_eq!(d.item.otp, "GEZDGNBVGY3TQOJQ");
            assert!(!d.has_changes());
            assert!(!d.otp_note.take().unwrap().0);
        }
        let missing = Picture::File("/nonexistent/code.png".into());
        assert_eq!(read(&missing, None, true), Err(Failure::Picture(Problem::Unreadable)));
        assert_eq!(read(&Picture::Clipboard, None, true), Err(Failure::NothingCopied));
    }
}
