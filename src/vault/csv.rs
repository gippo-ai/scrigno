//! Logins as CSV, for import and export (columns: title, url, username, password, notes, otp).

use super::{Category, Item};

/// Every login and password that is not in the trash, as CSV text. Not encrypted.
pub fn export_logins(items: &[Item]) -> String {
    let mut out = String::from("title,url,username,password,notes,otp\n");
    for i in items
        .iter()
        .filter(|i| i.category.has_password() && i.trashed_at.is_none())
    {
        let row = [
            i.title.as_str(),
            i.urls.first().map(|s| s.as_str()).unwrap_or(""),
            &i.username,
            &i.password,
            &i.notes,
            &i.otp,
        ];
        out.push_str(&row.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn csv_escape(s: &str) -> String {
    // `\r` too: the reader drops a bare one outside quotes (it treats it as half of a CRLF line end)
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut cell)),
                '\n' => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                '\r' => {}
                _ => cell.push(c),
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Logins read from CSV text; the header row names the columns (several spellings accepted).
pub fn items_from_csv(text: &str, vault: &str) -> Vec<Item> {
    let rows = parse_csv(text);
    let header: Vec<String> = rows
        .first()
        .map(|r| r.iter().map(|c| c.trim().to_lowercase()).collect())
        .unwrap_or_default();
    let col = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let ct = col(&["title", "name", "titolo"]);
    let cu = col(&["url", "website", "login_uri"]);
    let cn = col(&["username", "login_username", "nome utente"]);
    let cp = col(&["password", "login_password"]);
    let cno = col(&["notes", "note", "extra"]);
    let co = col(&["otp", "totp", "login_totp", "otpauth", "otpsecret"]);
    let mut out = vec![];
    for r in rows.iter().skip(1) {
        let get = |c: Option<usize>| c.and_then(|c| r.get(c)).cloned().unwrap_or_default();
        if get(cp).is_empty() && get(cn).is_empty() {
            continue;
        }
        let mut item = Item::new(Category::Login, vault);
        item.title = get(ct);
        item.urls = vec![get(cu)].into_iter().filter(|u| !u.is_empty()).collect();
        item.username = get(cn);
        item.password = get(cp);
        item.notes = get(cno);
        item.otp = get(co);
        if item.title.is_empty() {
            item.title = item
                .urls
                .first()
                .cloned()
                .unwrap_or_else(|| t!("Imported login", "Login importato").into());
        }
        out.push(item);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn csv_roundtrip() {
        let items = super::items_from_csv(
            "title,url,username,password\n\"Sito, uno\",https://a.it,u,\"p\"\"w\"\n",
            "v",
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Sito, uno");
        assert_eq!(items[0].password, "p\"w");
    }

    /// The columns other programs write: the one-time code must not get lost over the name of its own.
    #[test]
    fn the_columns_of_other_programs_are_read() {
        let one = |text: &str| super::items_from_csv(text, "v").remove(0);
        let apple = one(
            "Title,URL,Username,Password,Notes,OTPAuth\nShop,https://a.it/,u,p,n,otpauth://totp/a?secret=JBSWY3DP\n",
        );
        assert_eq!(
            (apple.notes.as_str(), apple.otp.as_str()),
            ("n", "otpauth://totp/a?secret=JBSWY3DP")
        );
        let dashlane =
            one("username,username2,title,password,note,url,category,otpSecret\nu,,Shop,p,n,a.it,,JBSWY3DP\n");
        assert_eq!((dashlane.title.as_str(), dashlane.otp.as_str()), ("Shop", "JBSWY3DP"));
    }

    #[test]
    fn carriage_returns_in_a_field_survive_the_roundtrip() {
        use super::super::{Category, Item};
        use super::{export_logins, items_from_csv};
        let mut item = Item::new(Category::Login, "v");
        item.title = "t".into();
        item.password = "a\rb".into();
        item.notes = "riga uno\r\nriga due".into();
        let back = items_from_csv(&export_logins(&[item]), "v");
        assert_eq!(
            back[0].password, "a\rb",
            "a password must come back exactly as it went out"
        );
        assert_eq!(back[0].notes, "riga uno\r\nriga due");
    }

    mod hostile_input {
        use super::super::*;
        use proptest::prelude::*;

        proptest! {
            /// Any file the person points the importer at.
            #[test]
            fn import_never_panics(text in any::<String>()) {
                let _ = items_from_csv(&text, "v");
            }

            /// Exporting and importing again keeps every field, whatever characters they hold.
            #[test]
            fn export_then_import_keeps_every_field(
                title in "\\PC{1,12}",
                url in "\\PC{0,12}",
                // few characters, mostly the ones CSV treats specially, so every combination turns up often
                user in "[ab ,\"\r\n\t=]{0,10}",
                password in "[ab ,\"\r\n\t=]{0,10}",
                notes in "[ab ,\"\r\n\t=]{0,10}",
                otp in "[ab ,\"\r\n\t=]{0,10}",
            ) {
                prop_assume!(!password.is_empty() || !user.is_empty());
                let mut item = Item::new(Category::Login, "v");
                item.title = title.clone();
                item.urls = vec![url.clone()];
                item.username = user.clone();
                item.password = password.clone();
                item.notes = notes.clone();
                item.otp = otp.clone();
                let back = items_from_csv(&export_logins(&[item]), "v");
                prop_assert_eq!(back.len(), 1);
                prop_assert_eq!(&back[0].title, &title);
                prop_assert_eq!(back[0].urls.first().cloned().unwrap_or_default(), url);
                prop_assert_eq!(&back[0].username, &user);
                prop_assert_eq!(&back[0].password, &password);
                prop_assert_eq!(&back[0].notes, &notes);
                prop_assert_eq!(&back[0].otp, &otp);
            }
        }
    }
}
