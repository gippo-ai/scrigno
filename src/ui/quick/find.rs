//! What the quick search finds, and what can be copied from it.

use crate::totp::Totp;
use crate::vault::{Category, Item, Known, known};
use zeroize::Zeroizing;

/// The most items listed: past these, typing one more letter is quicker.
const MOST: usize = 50;

/// How items are put in order: closeness, not a favourite, when it changed (the last first), title.
type Order = (u8, bool, i64, String);

/// What a key copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum What {
    /// The one thing the item is there for: a password, a card's number, a public key.
    Main,
    Username,
    Code,
}

/// The items in use that have every word of `query`, those it describes best first. With no words: favourites, then the ones
/// changed last.
pub(super) fn found<'a>(items: &'a [Item], query: &str) -> Vec<&'a Item> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(Order, &Item)> = items
        .iter()
        .filter(|i| i.is_active())
        .filter_map(|i| {
            let title = i.title.to_lowercase();
            let (closeness, changed) = if words.is_empty() {
                (0, -i.updated)
            } else {
                (closeness(i, &title, &query, &words)?, 0)
            };
            Some(((closeness, !i.favorite, changed, title), i))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| a.cmp(b));
    found.into_iter().take(MOST).map(|(_, item)| item).collect()
}

/// How far the item is from what was typed, zero being the closest; `None` if a word is missing.
fn closeness(item: &Item, title: &str, query: &str, words: &[&str]) -> Option<u8> {
    let starts_a_word = |word: &str| title.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(word));
    if title.starts_with(query) {
        return Some(0);
    }
    if words.iter().all(|w| starts_a_word(w)) {
        return Some(1);
    }
    if words.iter().all(|w| title.contains(w)) {
        return Some(2);
    }
    let text = item.search_text();
    words.iter().all(|w| text.contains(w)).then_some(3)
}

/// The name of what `what` would copy from the item; `None` if it has none.
pub(super) fn name(item: &Item, what: What) -> Option<&'static str> {
    let has = |field: Known| {
        item.fields
            .iter()
            .any(|f| field.matches(&f.label) && !f.value.is_empty())
    };
    match what {
        What::Main => match item.category {
            Category::SshKey => (item.ssh.is_some()).then_some(t!("public key", "chiave pubblica")),
            _ if !item.password.is_empty() => Some("password"),
            Category::CreditCard => has(known::NUMBER).then_some(t!("card number", "numero della carta")),
            Category::ApiCredential => has(known::CREDENTIAL).then_some(t!("credential", "credenziale")),
            _ => None,
        },
        What::Username => (!item.username.is_empty()).then_some(t!("username", "nome utente")),
        What::Code => (!item.otp.is_empty()).then_some(t!("one-time code", "codice monouso")),
    }
}

/// What `what` copies from the item.
pub(super) fn value(item: &Item, what: What) -> Option<Zeroizing<String>> {
    name(item, what)?;
    let value = match what {
        What::Main => match item.category {
            Category::SshKey => item.ssh.as_ref()?.public_key.clone(),
            _ if !item.password.is_empty() => item.password.clone(),
            Category::CreditCard => item.field(known::NUMBER)?,
            _ => item.field(known::CREDENTIAL)?,
        },
        What::Username => item.username.clone(),
        What::Code => Totp::parse(&item.otp)?.now().0,
    };
    Some(Zeroizing::new(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::SshData;
    use proptest::prelude::*;

    fn login(title: &str, username: &str) -> Item {
        let mut i = Item::new(Category::Login, "v");
        i.title = title.into();
        i.username = username.into();
        i
    }

    fn titles(items: &[Item], query: &str) -> Vec<String> {
        found(items, query).iter().map(|i| i.title.clone()).collect()
    }

    #[test]
    fn the_title_that_starts_with_the_words_comes_first() {
        let items = [
            login("Work mail", "anna@github.example"),
            login("Digithub", ""),
            login("My GitHub", ""),
            login("GitHub", ""),
        ];
        assert_eq!(titles(&items, "gith"), ["GitHub", "My GitHub", "Digithub", "Work mail"]);
        assert_eq!(titles(&items, " GITHUB my "), ["My GitHub"], "every word, in any order");
        assert!(titles(&items, "gitlab").is_empty());
    }

    #[test]
    fn with_nothing_typed_favourites_then_what_changed_last() {
        let mut items = [login("Old", ""), login("New", ""), login("Loved", "")];
        (items[0].updated, items[1].updated, items[2].updated) = (1, 9, 0);
        items[2].favorite = true;
        assert_eq!(titles(&items, "  "), ["Loved", "New", "Old"]);
    }

    #[test]
    fn what_is_archived_or_deleted_is_not_found() {
        let mut items = [login("Bank", ""), login("Bank old", ""), login("Bank gone", "")];
        items[1].archived = true;
        items[2].trashed_at = Some(1);
        assert_eq!(titles(&items, "bank"), ["Bank"]);
    }

    #[test]
    fn a_password_is_never_what_an_item_is_found_by() {
        let mut item = login("Shop", "");
        item.password = "correct horse".into();
        assert!(titles(&[item], "horse").is_empty());
    }

    #[test]
    fn each_kind_of_item_gives_what_it_is_for() {
        let given = |i: &Item, what| value(i, what).map(|v| v.to_string());
        let mut l = login("Shop", "anna");
        assert_eq!((given(&l, What::Main), given(&l, What::Code)), (None, None));
        l.password = "pw".into();
        l.otp = "JBSWY3DPEHPK3PXP".into();
        assert_eq!(given(&l, What::Main).as_deref(), Some("pw"));
        assert_eq!(given(&l, What::Username).as_deref(), Some("anna"));
        assert_eq!(given(&l, What::Code).unwrap().len(), 6);
        l.otp = "not a secret!".into();
        assert_eq!(given(&l, What::Code), None);

        let mut card = Item::new(Category::CreditCard, "v");
        assert_eq!(name(&card, What::Main), None, "no number yet");
        let number = card.fields.iter_mut().find(|f| f.label == known::NUMBER.en).unwrap();
        number.value = "4111 1111 1111 1111".into();
        assert_eq!(given(&card, What::Main).as_deref(), Some("4111 1111 1111 1111"));

        let mut key = Item::new(Category::SshKey, "v");
        let mut ssh = SshData::default();
        (ssh.public_key, ssh.private_key) = ("ssh-ed25519 AAAA".into(), "PRIVATE".into());
        key.ssh = Some(ssh);
        assert_eq!(
            given(&key, What::Main).as_deref(),
            Some("ssh-ed25519 AAAA"),
            "never the private one"
        );
        assert_eq!(name(&Item::new(Category::SecureNote, "v"), What::Main), None);
    }

    proptest! {
        #[test]
        fn any_words_are_searched_for(query in "\\PC{0,20}", title in "\\PC{0,20}") {
            let items = [login(&title, "anna")];
            let all = found(&items, &query);
            prop_assert!(all.len() <= 1);
            prop_assert_eq!(found(&items, &title).len(), 1, "an item is found by its own title");
        }
    }
}
