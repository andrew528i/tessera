use std::sync::{Arc, LazyLock};

use resvg::usvg::fontdb::{Database, Family, Query, Style, Weight, ID};
use resvg::usvg::{Font, FontData, FontKey, FontResolver, FontdbResolver};

const SANS: [&str; 9] = ["Arial", "Helvetica", "Segoe UI", "Roboto", "Noto Sans", "DejaVu Sans", "Liberation Sans", "Inter", "Cantarell"];
const FIRST_EMOJI: char = '\u{2190}';

static SYSTEM: LazyLock<SystemFonts> = LazyLock::new(|| SystemFonts::new(installed()));

pub struct SystemFonts {
    fonts: FontdbResolver,
    plain: Option<FontKey>,
    bold: Option<FontKey>,
    emoji: Vec<(FontKey, ID)>,
    database: Arc<Database>,
}

fn installed() -> Database {
    let mut database = Database::new();
    database.load_system_fonts();
    if cfg!(target_os = "android") {
        database.load_fonts_dir("/system/fonts");
    }
    database
}

pub fn system() -> &'static SystemFonts {
    &SYSTEM
}

impl SystemFonts {
    fn new(database: Database) -> Self {
        let database = Arc::new(database);
        let shared = database.clone();
        let position = |id: ID| database.faces().position(|face| face.id == id).map(|index| FontKey(index as u64));
        let families = SANS.map(Family::Name);
        let any = || database.faces().find(|face| face.style == Style::Normal).map(|face| face.id);
        let chosen = |weight| database.query(&Query { families: &families, weight, ..Query::default() }).or_else(any).and_then(position);
        let emoji = database
            .faces()
            .enumerate()
            .filter(|(_, face)| face.families.iter().any(|(name, _)| name.contains("Emoji")))
            .map(|(index, face)| (FontKey(index as u64), face.id))
            .collect();
        Self { fonts: FontdbResolver::new(move || shared), plain: chosen(Weight::NORMAL), bold: chosen(Weight::BOLD), emoji, database }
    }

    fn draws(&self, id: ID, letter: char) -> bool {
        self.database
            .with_face_data(id, |data, index| ttf_parser::Face::parse(data, index).is_ok_and(|face| face.glyph_index(letter).is_some()))
            .unwrap_or(false)
    }
}

impl FontResolver for SystemFonts {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        self.fonts.select_font(font).or(if font.weight() >= Weight::SEMIBOLD.0 { self.bold } else { self.plain })
    }

    fn select_fallback(&self, letter: char, font: &Font, used: &[FontKey]) -> Option<FontKey> {
        let colored = (letter >= FIRST_EMOJI).then(|| self.emoji.iter().find(|(key, id)| !used.contains(key) && self.draws(*id, letter))).flatten();
        colored.map(|(key, _)| *key).or_else(|| self.fonts.select_fallback(letter, font, used))
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        self.fonts.load(key)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn colors(text: &str) -> usize {
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><text x="10" y="75" font-size="70" fill="#d01020">{text}</text></svg>"##);
        let image = crate::drawn(&svg).unwrap();
        image.pixels().filter(|pixel| pixel[3] == 255).map(|pixel| [pixel[0] / 32, pixel[1] / 32, pixel[2] / 32]).collect::<HashSet<_>>().len()
    }

    #[test]
    fn letters_and_emoji_are_drawn_with_the_fonts_of_the_system() {
        let fonts = system();
        assert!(!cfg!(target_os = "android") || (fonts.plain.is_some() && fonts.bold.is_some() && !fonts.emoji.is_empty()), "Android always has its fonts");
        if fonts.plain.is_some() {
            assert_eq!(colors("G"), 1, "a letter has the colour of the icon");
        }
        if !fonts.emoji.is_empty() {
            for emoji in ["🚀", "🔒", "❤️", "👩‍💻"] {
                assert!(colors(emoji) > 1, "{emoji} has its own colours");
            }
        }
    }
}
