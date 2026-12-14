use rand::seq::{IndexedRandom, SliceRandom};

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SPECIAL: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
const SIMILAR: &str = "Il1O0o|`";

pub struct Recipe {
    pub length: i32,
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub special: bool,
    pub exclude_similar: bool,
}

pub fn generate(recipe: &Recipe) -> String {
    let sets: Vec<Vec<char>> = [(recipe.lower, LOWER), (recipe.upper, UPPER), (recipe.digits, DIGITS), (recipe.special, SPECIAL)]
        .into_iter()
        .filter(|(wanted, _)| *wanted)
        .map(|(_, set)| set.chars().filter(|character| !recipe.exclude_similar || !SIMILAR.contains(*character)).collect::<Vec<char>>())
        .filter(|set| !set.is_empty())
        .collect();
    if sets.is_empty() {
        return String::new();
    }
    let mut random = rand::rng();
    let length = recipe.length.clamp(8, 128) as usize;
    let alphabet: Vec<char> = sets.concat();
    let mut characters: Vec<char> = sets.iter().filter_map(|set| set.choose(&mut random).copied()).collect();
    while characters.len() < length {
        characters.extend(alphabet.choose(&mut random));
    }
    characters.shuffle(&mut random);
    characters.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(length: i32, lower: bool, upper: bool, digits: bool, special: bool, exclude_similar: bool) -> Recipe {
        Recipe { length, lower, upper, digits, special, exclude_similar }
    }

    #[test]
    fn the_generator_honours_length_character_sets_and_exclusions() {
        let password = generate(&recipe(32, true, true, true, true, true));
        assert_eq!(password.chars().count(), 32);
        assert!(password.chars().any(|character| LOWER.contains(character)));
        assert!(password.chars().any(|character| UPPER.contains(character)));
        assert!(password.chars().any(|character| DIGITS.contains(character)));
        assert!(password.chars().any(|character| SPECIAL.contains(character)));
        assert!(!password.chars().any(|character| SIMILAR.contains(character)));
        assert!(generate(&recipe(4, false, false, true, false, false)).chars().all(|character| character.is_ascii_digit()));
        assert_eq!(generate(&recipe(4, false, false, true, false, false)).len(), 8);
        assert_eq!(generate(&recipe(500, true, false, false, false, false)).len(), 128);
        assert_eq!(generate(&recipe(20, false, false, false, false, false)), "");
    }
}
