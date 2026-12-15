const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn is_position(key: &str) -> bool {
    !key.is_empty() && !key.ends_with('0') && key.bytes().all(|byte| DIGITS.contains(&byte))
}

pub fn between(lower: Option<&str>, upper: Option<&str>) -> String {
    let key = midpoint(lower.unwrap_or_default().as_bytes(), upper.map(str::as_bytes));
    String::from_utf8(key).expect("positions are ASCII")
}

fn midpoint(lower: &[u8], upper: Option<&[u8]>) -> Vec<u8> {
    if let Some(upper) = upper {
        let common = upper.iter().enumerate().take_while(|(index, byte)| lower.get(*index).unwrap_or(&DIGITS[0]) == *byte).count();
        if common > 0 {
            let mut key = upper[..common].to_vec();
            key.extend(midpoint(lower.get(common..).unwrap_or_default(), Some(&upper[common..])));
            return key;
        }
    }
    let low = lower.first().map_or(0, |byte| digit(*byte));
    let high = upper.map_or(DIGITS.len(), |upper| digit(upper[0]));
    if high - low > 1 {
        return vec![DIGITS[(low + high).div_ceil(2)]];
    }
    if let Some(upper) = upper.filter(|upper| upper.len() > 1) {
        return vec![upper[0]];
    }
    let mut key = vec![DIGITS[low]];
    key.extend(midpoint(lower.get(1..).unwrap_or_default(), None));
    key
}

fn digit(byte: u8) -> usize {
    DIGITS.iter().position(|candidate| *candidate == byte).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_fall_strictly_between_their_neighbours() {
        let first = between(None, None);
        let mut keys = vec![first.clone()];
        let mut top = first.clone();
        let mut bottom = first.clone();
        let mut middle = (first.clone(), between(Some(&first), None));
        for _ in 0..200 {
            top = between(None, Some(&top));
            bottom = between(Some(&bottom), None);
            let squeezed = between(Some(&middle.0), Some(&middle.1));
            assert!(middle.0 < squeezed && squeezed < middle.1, "{middle:?} {squeezed}");
            middle.1 = squeezed;
            keys.extend([top.clone(), bottom.clone(), middle.1.clone()]);
        }
        assert!(keys.iter().all(|key| is_position(key)), "{keys:?}");
        assert!(top < first && first < bottom);
        assert!([&top, &bottom, &middle.1].iter().all(|key| key.len() <= 50), "{top} {bottom} {}", middle.1);
    }

    #[test]
    fn only_well_formed_keys_are_positions() {
        assert!(is_position("V") && is_position("0V") && is_position("az9"));
        assert!(!is_position("") && !is_position("V0") && !is_position("a b") && !is_position("ä"));
    }
}
