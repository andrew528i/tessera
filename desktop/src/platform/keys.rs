const RETURN: i32 = 0xFF0D;
const TAB: i32 = 0xFF09;
const UNICODE: i32 = 0x0100_0000;
pub const SHIFT: i32 = 0xFFE1;
const SHIFTED: [(char, char); 21] = [
    ('~', '`'),
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('_', '-'),
    ('+', '='),
    ('{', '['),
    ('}', ']'),
    ('|', '\\'),
    (':', ';'),
    ('"', '\''),
    ('<', ','),
    ('>', '.'),
    ('?', '/'),
];

pub fn keysym(character: char) -> (i32, bool) {
    match character {
        '\n' => (RETURN, false),
        '\t' => (TAB, false),
        'A'..='Z' => (character.to_ascii_lowercase() as i32, true),
        _ => match SHIFTED.iter().find(|(shifted, _)| *shifted == character) {
            Some((_, base)) => (*base as i32, true),
            None if character.is_ascii() => (character as i32, false),
            None => (UNICODE + character as i32, false),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keysyms() {
        assert_eq!(keysym('a'), ('a' as i32, false));
        assert_eq!(keysym('A'), ('a' as i32, true));
        assert_eq!(keysym('?'), ('/' as i32, true));
        assert_eq!(keysym('я'), (UNICODE + 'я' as i32, false));
        assert_eq!(keysym('\n'), (RETURN, false));
        assert_eq!(keysym('\t'), (TAB, false));
    }

    #[test]
    fn uppercase_unicode_uses_unicode_keysym() {
        assert_eq!(keysym('Я'), (UNICODE + 'Я' as i32, false));
        assert_eq!(keysym('İ'), (UNICODE + 'İ' as i32, false));
    }
}
