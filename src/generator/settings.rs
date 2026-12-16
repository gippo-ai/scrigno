//! Generator options: password type, sizes, separators and their defaults.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GenType {
    Random,
    Memorable,
    Pin,
}

impl GenType {
    pub fn label(self) -> &'static str {
        match self {
            GenType::Random => t!("Random password", "Password casuale"),
            GenType::Memorable => t!("Memorable password", "Password facile da ricordare"),
            GenType::Pin => t!("PIN code", "Codice PIN"),
        }
    }
    /// Allowed size range.
    pub fn range(self) -> (usize, usize) {
        match self {
            GenType::Random => (8, 100),
            GenType::Memorable => (3, 15),
            GenType::Pin => (3, 12),
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            GenType::Random => t!("characters", "caratteri"),
            GenType::Memorable => t!("words", "parole"),
            GenType::Pin => t!("digits", "cifre"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Separator {
    Hyphens,
    Spaces,
    Periods,
    Commas,
    Underscores,
    Numbers,
    NumbersAndSymbols,
}

impl Separator {
    pub const ALL: [Separator; 7] = [
        Separator::Hyphens,
        Separator::Spaces,
        Separator::Periods,
        Separator::Commas,
        Separator::Underscores,
        Separator::Numbers,
        Separator::NumbersAndSymbols,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Separator::Hyphens => t!("Hyphens", "Trattini"),
            Separator::Spaces => t!("Spaces", "Spazi"),
            Separator::Periods => t!("Periods", "Punti"),
            Separator::Commas => t!("Commas", "Virgole"),
            Separator::Underscores => t!("Underscores", "Trattini bassi"),
            Separator::Numbers => t!("Numbers", "Numeri"),
            Separator::NumbersAndSymbols => t!("Numbers and symbols", "Numeri e simboli"),
        }
    }
    /// Fixed separator character.
    pub(super) fn fixed(self) -> Option<char> {
        match self {
            Separator::Hyphens => Some('-'),
            Separator::Spaces => Some(' '),
            Separator::Periods => Some('.'),
            Separator::Commas => Some(','),
            Separator::Underscores => Some('_'),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum WordLanguage {
    Italiano,
    English,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GeneratorSettings {
    pub kind: GenType,
    pub characters: usize,
    pub words: usize,
    pub pin: usize,
    pub include_numbers: bool,
    pub include_symbols: bool,
    pub separator: Separator,
    pub capitalize: bool,
    pub full_words: bool,
    pub language: WordLanguage,
}

impl Default for GeneratorSettings {
    /// Defaults: a 20-character random password, or four words for a memorable one.
    fn default() -> Self {
        GeneratorSettings {
            kind: GenType::Random,
            characters: 20,
            words: 4,
            pin: 6,
            include_numbers: true,
            include_symbols: false,
            separator: Separator::Hyphens,
            capitalize: false,
            full_words: true,
            language: WordLanguage::Italiano,
        }
    }
}

impl GeneratorSettings {
    pub fn size(&self) -> usize {
        let v = match self.kind {
            GenType::Random => self.characters,
            GenType::Memorable => self.words,
            GenType::Pin => self.pin,
        };
        let (lo, hi) = self.kind.range();
        v.clamp(lo, hi)
    }
    pub fn size_mut(&mut self) -> &mut usize {
        match self.kind {
            GenType::Random => &mut self.characters,
            GenType::Memorable => &mut self.words,
            GenType::Pin => &mut self.pin,
        }
    }
}
