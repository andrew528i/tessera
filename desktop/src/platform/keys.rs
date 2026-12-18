const RETURN: i32 = 0xFF0D;
const TAB: i32 = 0xFF09;
const UNICODE: i32 = 0x0100_0000;

pub fn supported(character: char) -> bool {
    character == '\n' || character == '\t' || !character.is_control()
}

pub fn keysym(character: char) -> i32 {
    match character {
        '\n' => RETURN,
        '\t' => TAB,
        character if (0x20..=0x7E).contains(&(character as u32)) || (0xA0..=0xFF).contains(&(character as u32)) => character as i32,
        character => UNICODE + character as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_keeps_its_own_keysym() {
        for character in (0x20u8..=0x7E).map(char::from) {
            assert_eq!(keysym(character), character as i32, "{character:?}");
        }
        assert_eq!(keysym('@'), 0x40);
        assert_eq!(keysym('"'), 0x22);
        assert_eq!(keysym('#'), 0x23);
        assert_eq!(keysym('$'), 0x24);
        assert_eq!(keysym('&'), 0x26);
        assert_eq!(keysym(':'), 0x3A);
        assert_eq!(keysym('<'), 0x3C);
        assert_eq!(keysym('>'), 0x3E);
        assert_eq!(keysym('?'), 0x3F);
        assert_eq!(keysym('A'), 0x41);
        assert_eq!(keysym('а'), UNICODE + 0x430);
        assert_eq!(keysym('Я'), UNICODE + 0x042F);
        assert_eq!(keysym('é'), 0xE9);
        assert_eq!(keysym('€'), UNICODE + 0x20AC);
        assert_eq!(keysym('\n'), RETURN);
        assert_eq!(keysym('\t'), TAB);
    }

    #[test]
    fn control_characters_are_refused_rather_than_typed_as_keys() {
        assert!(supported('\n') && supported('\t') && supported('a') && supported('я') && supported('€'));
        assert!(!supported('\u{0000}') && !supported('\u{0001}') && !supported('\u{007f}') && !supported('\u{0085}'));
    }

    #[test]
    fn a_login_with_symbols_capitals_and_cyrillic_maps_one_to_one() {
        let text = "@\"#$&:<>?AaZzПароль123";
        let symbols: Vec<i32> = text.chars().map(keysym).collect();
        assert_eq!(symbols.len(), text.chars().count());
        assert_eq!(symbols[0], 0x40);
        assert_eq!(symbols[1], 0x22);
        assert_eq!(symbols[2], 0x23);
        assert_eq!(symbols[3], 0x24);
        assert_eq!(symbols[4], 0x26);
        assert_eq!(symbols[5], 0x3A);
        assert_eq!(symbols[6], 0x3C);
        assert_eq!(symbols[7], 0x3E);
        assert_eq!(symbols[8], 0x3F);
        assert_eq!(symbols[9], 0x41);
        assert_eq!(symbols[10], 0x61);
        assert_eq!(symbols[11], 0x5A);
        assert_eq!(symbols[12], 0x7A);
        assert_eq!(symbols[13], UNICODE + 0x041F);
        assert!(symbols.iter().all(|symbol| *symbol != 0xFFE1), "no synthetic Shift is sent");
    }
}
