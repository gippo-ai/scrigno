//! Rules for a new master password.
//!
//! Scrigno ignores spaces at the ends of a password and normalises its Unicode form (so the same password works on every
//! keyboard), which means ten spaces are the empty password and "abc       " is "abc". The length rule therefore counts
//! what the key derivation will actually use.

/// The fewest characters a new master password may have, after trimming.
pub const MIN_CHARS: usize = 15;

/// Whether `password` may be used as a new master password.
pub fn check(password: &str) -> Result<(), String> {
    if password.trim().chars().count() < MIN_CHARS {
        return Err(tf!(
            "The master password needs at least {MIN_CHARS} characters, not counting spaces at the start and end \
             (Scrigno ignores them)",
            "La password principale deve avere almeno {MIN_CHARS} caratteri, senza contare gli spazi all'inizio e \
             alla fine (che Scrigno ignora)"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_does_not_count() {
        assert!(check("una password lunga").is_ok());
        assert!(check("012345678901234").is_ok());
        assert!(check(" 01234567890123 ").is_err());
        for short in [
            "",
            "abc",
            "123456789",
            "          ",
            "abc       ",
            "  abcdefghi  ",
            "\t\t\t\t\t\t\t\t\t\t\t",
        ] {
            assert!(check(short).is_err(), "{short:?}");
        }
    }

    #[test]
    fn counts_characters_not_bytes() {
        assert!(check("àèìòùàèìòùàèìòù").is_ok());
        assert!(check("àèìòùàèìòùàèìò").is_err());
    }
}
