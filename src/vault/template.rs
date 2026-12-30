//! The fields each category starts with, and finding them again in an item.

use super::{Category, Field, FieldKind, Item};

/// A field the templates create, by its label in each language. The label is stored in the item when it is made, so
/// an item keeps the language it was created in: code that looks such a field up must accept either label.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Known {
    pub en: &'static str,
    pub it: &'static str,
}

impl Known {
    /// The label for a field made now.
    pub fn label(self) -> &'static str {
        crate::i18n::pick(crate::i18n::lang(), self.en, self.it)
    }
    /// Whether a stored label is this field, in either language.
    pub fn matches(self, label: &str) -> bool {
        label == self.en || label == self.it
    }
}

/// The fields the category templates create.
pub mod known {
    use super::Known;
    const fn k(en: &'static str, it: &'static str) -> Known {
        Known { en, it }
    }
    pub const CARDHOLDER: Known = k("Cardholder", "Titolare");
    pub const NUMBER: Known = k("Number", "Numero");
    pub const EXPIRY: Known = k("Expiry (MM/YYYY)", "Scadenza (MM/AAAA)");
    pub const SECURITY_CODE: Known = k("Security code", "Codice di sicurezza");
    pub const PIN: Known = k("PIN", "PIN");
    pub const FIRST_NAME: Known = k("First name", "Nome");
    pub const LAST_NAME: Known = k("Last name", "Cognome");
    pub const BIRTH_DATE: Known = k("Date of birth", "Data di nascita");
    pub const EMAIL: Known = k("Email", "Email");
    pub const PHONE: Known = k("Phone", "Telefono");
    /// The street and the number; in an identity made before the four fields that follow, the whole address.
    pub const ADDRESS: Known = k("Address", "Indirizzo");
    pub const POSTAL_CODE: Known = k("Postal code", "CAP");
    pub const CITY: Known = k("City", "Città");
    pub const PROVINCE: Known = k("Province", "Provincia");
    pub const COUNTRY: Known = k("Country", "Paese");
    pub const CREDENTIAL: Known = k("Credential", "Credenziale");
    pub const HOST: Known = k("Host", "Host");
    pub const ALL: [Known; 17] = [
        CARDHOLDER, NUMBER, EXPIRY, SECURITY_CODE, PIN, FIRST_NAME, LAST_NAME, BIRTH_DATE, EMAIL, PHONE, ADDRESS,
        POSTAL_CODE, CITY, PROVINCE, COUNTRY, CREDENTIAL, HOST,
    ];
}

impl Category {
    pub fn template_fields(self) -> Vec<Field> {
        use FieldKind::*;
        use known::*;
        let f = |k: Known, kind| Field {
            label: k.label().into(),
            value: String::new(),
            kind,
        };
        match self {
            Category::CreditCard => vec![
                f(CARDHOLDER, Text),
                f(NUMBER, Concealed),
                f(EXPIRY, MonthYear),
                f(SECURITY_CODE, Concealed),
                f(PIN, Concealed),
            ],
            Category::Identity => vec![
                f(FIRST_NAME, Text),
                f(LAST_NAME, Text),
                f(BIRTH_DATE, Text),
                f(EMAIL, Email),
                f(PHONE, Phone),
                f(ADDRESS, Text),
                f(POSTAL_CODE, Text),
                f(CITY, Text),
                f(PROVINCE, Text),
                f(COUNTRY, Text),
            ],
            Category::ApiCredential => vec![f(CREDENTIAL, Concealed), f(HOST, Url), f(EXPIRY, MonthYear)],
            _ => vec![],
        }
    }
}

impl Item {
    /// The value of a template field, whichever language its label was stored in; `None` when empty.
    pub fn field(&self, k: Known) -> Option<String> {
        self.fields
            .iter()
            .find(|f| k.matches(&f.label))
            .map(|f| f.value.clone())
            .filter(|v| !v.is_empty())
    }
    /// The fields of the template it has not: it was made by an earlier version, or they were removed.
    fn lacks(&self) -> Vec<(usize, Field)> {
        let mut missing = Vec::new();
        let mut at = 0;
        for field in self.category.template_fields() {
            let known = known::ALL.iter().find(|k| k.matches(&field.label));
            let there = self
                .fields
                .iter()
                .position(|f| known.map_or(f.label == field.label, |k| k.matches(&f.label)));
            match there {
                // never back: one the person moved up does not take the others with it
                Some(n) => at = at.max(n + 1),
                None => missing.push((at, field)),
            }
        }
        missing
    }

    /// Add the fields of the template it has not, empty and in their place, for the person to fill in.
    pub fn complete(&mut self) {
        // from the last, so that the places of the others stay true
        for (at, field) in self.lacks().into_iter().rev() {
            self.fields.insert(at, field);
        }
    }

    /// Take away the fields that `complete` added to `before` and nobody filled in.
    pub fn trim(&mut self, before: &Item) {
        let added = before.lacks();
        self.fields
            .retain(|f| !f.value.is_empty() || added.iter().all(|(_, a)| a.label != f.label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_fields_are_found_in_either_language() {
        let mut i = Item::new(Category::CreditCard, "v");
        let number = i
            .fields
            .iter_mut()
            .find(|f| f.label == known::NUMBER.en)
            .expect("made in English");
        number.value = "4111 1111 1111 1234".into();
        assert_eq!(i.subtitle(), "•••• 1234");
        // an item made when the window was in Italian keeps its Italian labels
        let mut old = Item::new(Category::Identity, "v");
        old.fields = vec![
            Field {
                label: "Nome".into(),
                value: "Anna".into(),
                kind: FieldKind::Text,
            },
            Field {
                label: "Cognome".into(),
                value: "Rossi".into(),
                kind: FieldKind::Text,
            },
        ];
        assert_eq!(old.subtitle(), "Anna Rossi");
        assert_eq!(old.field(known::FIRST_NAME).as_deref(), Some("Anna"));
        assert_eq!(old.field(known::ADDRESS), None);
    }

    #[test]
    fn an_older_identity_gets_the_fields_it_lacks_in_their_place() {
        let mut old = Item::new(Category::Identity, "v");
        old.fields.retain(|f| {
            ![known::POSTAL_CODE, known::CITY, known::PROVINCE, known::COUNTRY]
                .iter()
                .any(|k| k.matches(&f.label))
        });
        old.fields.push(Field {
            label: "Fax".into(),
            value: String::new(),
            kind: FieldKind::Text,
        });
        // made by hand when there was none, in the other language
        old.fields.insert(
            0,
            Field {
                label: "Città".into(),
                value: "Milano".into(),
                kind: FieldKind::Text,
            },
        );
        let mut now = old.clone();
        now.complete();
        let labels = |i: &Item| i.fields.iter().map(|f| f.label.clone()).collect::<Vec<_>>();
        assert_eq!(now.fields.len(), old.fields.len() + 3);
        let at = |label: &str| labels(&now).iter().position(|l| l == label).unwrap();
        assert_eq!(at("Postal code"), at("Address") + 1);
        assert!(at("Fax") > at("Postal code"));
        let code = at("Postal code");
        now.fields[code].value = "20100".into();
        now.trim(&old);
        assert_eq!(
            now.fields.len(),
            old.fields.len() + 1,
            "what was filled in stays, and so does an old empty one"
        );
        let mut whole = Item::new(Category::CreditCard, "v");
        let before = whole.clone();
        whole.complete();
        assert_eq!(whole, before);
        whole.trim(&before);
        assert_eq!(whole, before);
    }
}
