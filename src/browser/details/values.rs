//! What an item has for each kind of field.

use super::Detail;
use crate::vault::{Item, known};
use crate::watchtower::parse_month_year;

/// The longest value given, in bytes: more is no name and no street.
const MAX_VALUE: usize = 500;

/// The digits of a card's number, if they are as many as a card has.
fn number(text: &str) -> Option<String> {
    let plain: String = text.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    ((8..=19).contains(&plain.len()) && plain.bytes().all(|b| b.is_ascii_digit())).then_some(plain)
}

/// The whole address is in the field for the street: the identity is from before the others.
pub(super) fn is_in_one_piece(i: &Item) -> bool {
    i.field(known::ADDRESS).is_some() && i.field(known::POSTAL_CODE).is_none() && i.field(known::CITY).is_none()
}

/// What goes together, with `between` where both are there.
fn together(parts: [Option<String>; 3], between: &str) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(between))
}

/// The address as it is written on an envelope, a line for each part.
fn whole(i: &Item) -> Option<String> {
    let town = [known::POSTAL_CODE, known::CITY, known::PROVINCE].map(|k| i.field(k));
    together(
        [i.field(known::ADDRESS), together(town, " "), i.field(known::COUNTRY)],
        "\n",
    )
}

/// What the item has for `kind`, ready for the page; `None` when it has nothing.
pub(super) fn value(i: &Item, kind: Detail) -> Option<String> {
    let text = match kind {
        Detail::Number => number(&i.field(known::NUMBER)?)?,
        Detail::Expiry => {
            let (year, month) = parse_month_year(&i.field(known::EXPIRY)?)?;
            format!("{month:02}/{year}")
        }
        Detail::Code => i.field(known::SECURITY_CODE)?,
        Detail::Holder => i.field(known::CARDHOLDER)?,
        Detail::First => i.field(known::FIRST_NAME)?,
        Detail::Last => i.field(known::LAST_NAME)?,
        Detail::Full => together([i.field(known::FIRST_NAME), i.field(known::LAST_NAME), None], " ")?,
        Detail::Email => i.field(known::EMAIL)?,
        Detail::Phone => i.field(known::PHONE)?,
        Detail::Street if is_in_one_piece(i) => return None,
        Detail::Street => i.field(known::ADDRESS)?,
        Detail::Address => whole(i)?,
        Detail::Postal => i.field(known::POSTAL_CODE)?,
        Detail::City => i.field(known::CITY)?,
        Detail::Province => i.field(known::PROVINCE)?,
        Detail::Country => i.field(known::COUNTRY)?,
    };
    let text = text.trim();
    (!text.is_empty() && text.len() <= MAX_VALUE).then(|| text.into())
}
