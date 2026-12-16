use std::sync::LazyLock;

use zeroize::Zeroizing;

use crate::crypto::fill_random;
use crate::error::{Result, invalid};

const CONSONANTS: &[u8] = b"bcdfghjkmnpqrstvwxz";
const VOWELS: &[u8] = b"aeiuy";
const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &[u8] = b"23456789";
const ALL_DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!#$%&*+-.:;=?@^_~";

pub const MIN_LENGTH: usize = 8;
pub const MAX_LENGTH: usize = 128;
pub const MIN_PIN: usize = 4;
pub const MIN_WORDS: usize = 4;
pub const DEFAULT_WORDS: usize = 4;
pub const MAX_WORDS: usize = 8;
const TAIL: usize = 5;

static WORDS: LazyLock<Vec<&str>> = LazyLock::new(|| include_str!("words.txt").lines().collect());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Strong,
    Letters,
    Symbols,
    Pin,
    Words,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lengths {
    pub min: usize,
    pub max: usize,
    pub default: usize,
}

impl Kind {
    pub fn lengths(self) -> Option<Lengths> {
        match self {
            Self::Strong => None,
            Self::Letters | Self::Symbols => Some(Lengths { min: MIN_LENGTH, max: 64, default: 20 }),
            Self::Pin => Some(Lengths { min: MIN_PIN, max: 12, default: 6 }),
            Self::Words => Some(Lengths { min: MIN_WORDS, max: MAX_WORDS, default: DEFAULT_WORDS }),
        }
    }

    pub fn length(self, wanted: usize) -> usize {
        self.lengths().map_or(0, |lengths| if (lengths.min..=lengths.max).contains(&wanted) { wanted } else { lengths.default })
    }

    pub fn style(self, wanted: usize) -> Style {
        let length = self.length(wanted);
        match self {
            Self::Strong => Style::Strong,
            Self::Letters => Style::Letters { length },
            Self::Symbols => Style::Symbols { length },
            Self::Pin => Style::Pin { length },
            Self::Words => Style::Words { count: length },
        }
    }

    pub fn for_signup(self) -> Self {
        if self == Self::Pin { Self::Strong } else { self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Strong,
    Letters { length: usize },
    Symbols { length: usize },
    Pin { length: usize },
    Words { count: usize },
}

pub fn generate(style: Style) -> Result<Zeroizing<String>> {
    let bytes = match style {
        Style::Strong => strong()?,
        Style::Letters { length } => mixed(length, &[LOWER, UPPER, DIGITS])?,
        Style::Symbols { length } => mixed(length, &[LOWER, UPPER, DIGITS, SYMBOLS])?,
        Style::Pin { length } => {
            if !(MIN_PIN..=MAX_LENGTH).contains(&length) {
                return Err(invalid(format!("a PIN has {MIN_PIN} to {MAX_LENGTH} digits")));
            }
            let mut pin = Zeroizing::new(Vec::with_capacity(length));
            for _ in 0..length {
                pin.push(pick(ALL_DIGITS)?);
            }
            pin
        }
        Style::Words { count } => words(count)?,
    };
    Ok(Zeroizing::new(String::from_utf8(bytes.to_vec()).expect("generated passwords are ASCII")))
}

fn strong() -> Result<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(Vec::with_capacity(20));
    for group in 0..3 {
        if group > 0 {
            out.push(b'-');
        }
        for class in [CONSONANTS, VOWELS, CONSONANTS, CONSONANTS, VOWELS, CONSONANTS] {
            out.push(pick(class)?);
        }
    }
    let group = below(3)? * 7;
    let digit = group + if below(2)? == 0 { 0 } else { 5 };
    out[digit] = pick(DIGITS)?;
    let letters: Vec<usize> = (0..out.len()).filter(|index| UPPER.contains(&out[*index].to_ascii_uppercase())).collect();
    let upper = letters[below(letters.len())?];
    out[upper] = out[upper].to_ascii_uppercase();
    Ok(out)
}

fn words(count: usize) -> Result<Zeroizing<Vec<u8>>> {
    if !(MIN_WORDS..=MAX_WORDS).contains(&count) {
        return Err(invalid(format!("passphrases have {MIN_WORDS} to {MAX_WORDS} words")));
    }
    let mut out = Zeroizing::new(Vec::with_capacity(count * 10 + TAIL));
    for _ in 0..count {
        out.extend_from_slice(WORDS[below(WORDS.len())?].as_bytes());
        out.push(b'-');
    }
    out.extend_from_slice(&tail()?);
    Ok(out)
}

fn tail() -> Result<Zeroizing<Vec<u8>>> {
    let pool = [LOWER, UPPER, DIGITS].concat();
    loop {
        let mut out = Zeroizing::new(Vec::with_capacity(TAIL));
        for _ in 0..TAIL {
            out.push(pick(&pool)?);
        }
        if [UPPER, DIGITS].iter().all(|class| out.iter().any(|byte| class.contains(byte))) {
            return Ok(out);
        }
    }
}

fn mixed(length: usize, classes: &[&[u8]]) -> Result<Zeroizing<Vec<u8>>> {
    if !(MIN_LENGTH..=MAX_LENGTH).contains(&length) {
        return Err(invalid(format!("passwords have {MIN_LENGTH} to {MAX_LENGTH} characters")));
    }
    let pool: Vec<u8> = classes.iter().flat_map(|class| class.iter().copied()).collect();
    loop {
        let mut out = Zeroizing::new(Vec::with_capacity(length));
        for _ in 0..length {
            out.push(pick(&pool)?);
        }
        if classes.iter().all(|class| out.iter().any(|byte| class.contains(byte))) {
            return Ok(out);
        }
    }
}

fn pick(set: &[u8]) -> Result<u8> {
    Ok(set[below(set.len())?])
}

fn below(bound: usize) -> Result<usize> {
    let bound = bound as u32;
    let limit = u32::MAX - u32::MAX % bound;
    loop {
        let mut bytes = [0u8; 4];
        fill_random(&mut bytes)?;
        let value = u32::from_ne_bytes(bytes);
        if value < limit {
            return Ok((value % bound) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_passwords_look_like_apples() {
        for _ in 0..500 {
            let password = generate(Style::Strong).unwrap();
            let bytes = password.as_bytes();
            assert_eq!(bytes.len(), 20);
            assert_eq!((bytes[6], bytes[13]), (b'-', b'-'));
            assert_eq!(bytes.iter().filter(|byte| byte.is_ascii_digit()).count(), 1);
            assert_eq!(bytes.iter().filter(|byte| byte.is_ascii_uppercase()).count(), 1);
            let digit = bytes.iter().position(|byte| byte.is_ascii_digit()).unwrap();
            assert!([0, 5, 7, 12, 14, 19].contains(&digit), "{}", password.as_str());
        }
    }

    #[test]
    fn mixed_passwords_contain_every_class() {
        for _ in 0..200 {
            let password = generate(Style::Symbols { length: 8 }).unwrap();
            assert_eq!(password.len(), 8);
            assert!(password.bytes().any(|byte| SYMBOLS.contains(&byte)));
            assert!(password.bytes().any(|byte| byte.is_ascii_digit()));
            assert!(password.bytes().any(|byte| byte.is_ascii_uppercase()));
            assert!(password.bytes().any(|byte| byte.is_ascii_lowercase()));
            let letters = generate(Style::Letters { length: 12 }).unwrap();
            assert!(letters.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        }
    }

    #[test]
    fn only_pins_use_characters_that_look_alike() {
        let look_alike = |password: &str| password.chars().any(|character| "Il1O0o|`".contains(character));
        for _ in 0..300 {
            for style in [Style::Strong, Style::Letters { length: 64 }, Style::Symbols { length: 64 }] {
                let password = generate(style).unwrap();
                assert!(!look_alike(&password), "{}", password.as_str());
            }
            let passphrase = generate(Style::Words { count: MIN_WORDS }).unwrap();
            assert!(!look_alike(passphrase.rsplit_once('-').unwrap().1), "{}", passphrase.as_str());
        }
        for set in [CONSONANTS, VOWELS, LOWER, UPPER, DIGITS, SYMBOLS] {
            assert!(!look_alike(std::str::from_utf8(set).unwrap()));
        }
    }

    #[test]
    fn each_kind_offers_its_lengths_and_falls_back_to_its_default() {
        assert_eq!(Kind::Strong.lengths(), None);
        assert_eq!(Kind::Strong.style(40), Style::Strong);
        assert_eq!(Kind::Words.style(7), Style::Words { count: 7 });
        assert_eq!(Kind::Words.style(20), Style::Words { count: DEFAULT_WORDS }, "twenty is a letters length, not a word count");
        assert_eq!(Kind::Pin.style(40), Style::Pin { length: 6 });
        assert_eq!(Kind::Letters.style(4), Style::Letters { length: 20 });
        assert_eq!(Kind::Symbols.length(32), 32);
        for kind in [Kind::Letters, Kind::Symbols, Kind::Pin, Kind::Words] {
            let lengths = kind.lengths().unwrap();
            assert!(generate(kind.style(lengths.min)).is_ok() && generate(kind.style(lengths.max)).is_ok(), "{kind:?}");
        }
        assert_eq!(Kind::Pin.for_signup(), Kind::Strong);
        assert_eq!(Kind::Words.for_signup(), Kind::Words);
    }

    #[test]
    fn pins_are_digits() {
        let pin = generate(Style::Pin { length: 6 }).unwrap();
        assert!(pin.len() == 6 && pin.bytes().all(|byte| byte.is_ascii_digit()));
    }

    #[test]
    fn passphrases_join_lowercase_words_from_the_list() {
        assert_eq!(WORDS.len(), 7772);
        assert!(WORDS.iter().all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase())));
        for count in [MIN_WORDS, 6, MAX_WORDS] {
            for _ in 0..100 {
                let passphrase = generate(Style::Words { count }).unwrap();
                let (words, tail) = passphrase.rsplit_once('-').unwrap();
                let words: Vec<&str> = words.split('-').collect();
                assert_eq!(words.len(), count, "{}", passphrase.as_str());
                assert!(words.iter().all(|word| WORDS.contains(word)), "{}", passphrase.as_str());
                assert_eq!(tail.len(), TAIL, "{}", passphrase.as_str());
                assert!(tail.bytes().all(|byte| byte.is_ascii_alphanumeric()), "{}", passphrase.as_str());
                assert!(tail.bytes().any(|byte| byte.is_ascii_uppercase()) && tail.bytes().any(|byte| byte.is_ascii_digit()), "{}", passphrase.as_str());
            }
        }
    }

    #[test]
    fn lengths_are_bounded() {
        assert!(generate(Style::Letters { length: MIN_LENGTH - 1 }).is_err());
        assert!(generate(Style::Symbols { length: MAX_LENGTH + 1 }).is_err());
        assert!(generate(Style::Pin { length: MIN_PIN - 1 }).is_err());
        assert!(generate(Style::Words { count: MIN_WORDS - 1 }).is_err());
        assert!(generate(Style::Words { count: MAX_WORDS + 1 }).is_err());
    }

    #[test]
    fn sampling_is_roughly_uniform() {
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[below(6).unwrap()] += 1;
        }
        assert!(counts.iter().all(|count| (9_000..11_000).contains(count)), "{counts:?}");
    }
}
