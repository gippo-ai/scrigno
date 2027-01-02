//! What a file must not be able to do: show a secret in the open, or keep the program busy.

use super::*;
use crate::vault::MAX_FILE;
use base64::{Engine, engine::general_purpose::STANDARD};

#[test]
fn a_password_referred_to_is_never_shown_in_the_open() {
    let first = entry(&[("Title", "First"), ("UserName", "anna"), ("Password", "‹one›")]);
    let asked = "{REF:P@T:First}";
    let second = entry(&[
        ("Title", asked),
        ("UserName", asked),
        ("Password", "‹two›"),
        ("URL", &format!("https://x.example/?p={asked}")),
        ("KP2A_URL", asked),
        ("Notes", asked),
        ("Command", &format!("login {asked}")),
        ("Who", "{REF:U@T:First}"),
    ]);
    let third = entry(&[
        ("Title", "Third"),
        ("Notes", "{REF:N@T:Fourth}"),
        ("Custom", "{REF:N@T:Fourth}"),
    ]);
    let fourth = entry(&[("Title", "Fourth"), ("Notes", asked), ("Password", asked)]);
    let found = with(&V4, &[first, second, third, fourth].concat());
    let items: Vec<&Item> = found.items().collect();
    let item = items[1];
    for open in [&item.title, &item.username, &item.notes, &item.urls[0], &item.urls[1]] {
        assert!(open.contains(asked), "{open}");
    }
    let of = |item: &Item, label| field(item, label).map(|f| (f.value.clone(), f.kind)).unwrap();
    assert_eq!(of(item, "Command"), ("login one".into(), FieldKind::Concealed));
    assert_eq!(of(item, "Who"), ("anna".into(), FieldKind::Text));
    // through another entry too
    assert_eq!(items[2].notes, "{REF:N@T:Fourth}");
    assert_eq!(of(items[2], "Custom"), ("one".into(), FieldKind::Concealed));
    assert_eq!(items[3].password, "one");
}

#[test]
fn the_secret_of_a_code_that_stays_is_hidden() {
    for (key, value) in [
        ("otp", "otpauth://hotp/x?secret=GEZDGNBV&amp;counter=1"),
        ("TOTP Seed", "not base32"),
        ("TimeOtp-Secret-Hex", "zz"),
        ("HmacOtp-Secret", "1234567890"),
        ("HmacOtp-Secret-Base32", "GEZDGNBV"),
    ] {
        let found = with(&V4, &entry(&[("Title", "x"), (key, value), ("HmacOtp-Counter", "4")]));
        let item = found.items().next().unwrap();
        assert_eq!(field(item, key).unwrap().kind, FieldKind::Concealed, "{key}");
        assert_eq!(field(item, "HmacOtp-Counter").unwrap().kind, FieldKind::Text);
    }
}

#[test]
fn a_file_named_again_and_again_is_not_decoded_without_end() {
    let large = STANDARD.encode(vec![1; MAX_FILE + 1]);
    let good = STANDARD.encode(vec![2; MAX_FILE / 2]);
    let packed = STANDARD.encode(writer::gzip(&vec![1; MAX_FILE + 1]));
    assert!(packed.len() < 100_000);
    let meta = format!(
        "<Binaries><Binary ID=\"1\">{large}</Binary><Binary ID=\"2\">{good}</Binary>\
         <Binary ID=\"3\" Compressed=\"True\">{packed}</Binary></Binaries>"
    );
    let refer = |id: u8| format!("<Binary><Key>f</Key><Value Ref=\"{id}\"/></Binary>");
    let read = |id: u8, times: usize| {
        let files = refer(id).repeat(times) + &refer(2) + "</Entry>";
        let xml = database(&meta, &entry(&[("Title", "x")]).replace("</Entry>", &files));
        let found = open(V3.file(&password("a"), &xml), &password("a")).unwrap();
        (found.items().next().unwrap().attachments.len(), found.left_out.files)
    };
    assert_eq!(read(1, 0), (1, 0));
    // the large one takes 14 of the 20 MiB there are in the tests, and this one 7
    assert_eq!(read(1, 1), (0, 2), "what it takes to look is counted");
    assert_eq!(read(1, 1000), (0, 1001));
    // a small one that unpacks to a large one: each look is 10 MiB
    assert_eq!(read(3, 1), (1, 1));
    assert_eq!(read(3, 1000), (0, 1001));
}
