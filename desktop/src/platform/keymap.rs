use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};

const EVDEV_OFFSET: u32 = 8;
const RETURN: u32 = 0xFF0D;
const TAB: u32 = 0xFF09;
const SPACE: u32 = 0x20;
const SHIFT_L: u32 = 0xFFE1;
const LEVEL_THREE: u32 = 0xFE03;
const RIGHT_ALT_KEY: u32 = 108;

const GRAVE: u32 = 0xFE50;
const ACUTE: u32 = 0xFE51;
const CIRCUMFLEX: u32 = 0xFE52;
const TILDE: u32 = 0xFE53;
const MACRON: u32 = 0xFE54;
const BREVE: u32 = 0xFE55;
const ABOVE_DOT: u32 = 0xFE56;
const DIAERESIS: u32 = 0xFE57;
const RING: u32 = 0xFE58;
const DOUBLE_ACUTE: u32 = 0xFE59;
const CARON: u32 = 0xFE5A;
const CEDILLA: u32 = 0xFE5B;
const OGONEK: u32 = 0xFE5C;

const COMPOSED: [(u32, &str, &str); 13] = [
    (GRAVE, "ÀÈÌÒÙàèìòù`", "AEIOUaeiou "),
    (ACUTE, "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹź´", "AEIOUYaeiouyCcLlNnRrSsZz "),
    (CIRCUMFLEX, "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷ^", "AEIOUaeiouCcGgHhJjSsWwYy "),
    (TILDE, "ÃÑÕãñõĨĩŨũ~", "ANOanoIiUu "),
    (MACRON, "ĀāĒēĪīŌōŪū", "AaEeIiOoUu"),
    (BREVE, "ĂăĔĕĞğĬĭŎŏŬŭ", "AaEeGgIiOoUu"),
    (ABOVE_DOT, "ĊċĖėĠġİŻż", "CcEeGgIZz"),
    (DIAERESIS, "ÄËÏÖÜäëïöüÿŸ¨", "AEIOUaeiouyY "),
    (RING, "ÅåŮů", "AaUu"),
    (DOUBLE_ACUTE, "ŐőŰű", "OoUu"),
    (CARON, "ČčĎďĚěĽľŇňŘřŠšŤťŽž", "CcDdEeLlNnRrSsTtZz"),
    (CEDILLA, "ÇçĢģĶķĻļŅņŖŗŞşŢţ", "CcGgKkLlNnRrSsTt"),
    (OGONEK, "ĄąĘęĮįŲų", "AaEeIiUu"),
];

#[repr(C)]
struct RuleNames {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

#[link(name = "xkbcommon")]
unsafe extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut c_void;
    fn xkb_context_unref(context: *mut c_void);
    fn xkb_keymap_new_from_names(context: *mut c_void, names: *const RuleNames, flags: c_int) -> *mut c_void;
    fn xkb_keymap_unref(keymap: *mut c_void);
    fn xkb_keymap_min_keycode(keymap: *mut c_void) -> u32;
    fn xkb_keymap_max_keycode(keymap: *mut c_void) -> u32;
    fn xkb_keymap_num_levels_for_key(keymap: *mut c_void, key: u32, layout: u32) -> u32;
    fn xkb_keymap_key_get_syms_by_level(keymap: *mut c_void, key: u32, layout: u32, level: u32, syms: *mut *const u32) -> c_int;
    fn xkb_keymap_key_get_mods_for_level(keymap: *mut c_void, key: u32, layout: u32, level: u32, masks: *mut u32, size: usize) -> usize;
    fn xkb_keymap_mod_get_index(keymap: *mut c_void, name: *const c_char) -> u32;
    fn xkb_utf32_to_keysym(ucs: u32) -> u32;
    fn xkb_keysym_from_name(name: *const c_char, flags: c_int) -> u32;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub name: String,
    pub variant: String,
}

impl Layout {
    pub fn new(name: &str, variant: &str) -> Self {
        Self { name: name.to_owned(), variant: variant.to_owned() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub code: u32,
    pub modifiers: [Option<u32>; 2],
}

impl Press {
    pub fn modifiers(&self) -> impl Iterator<Item = u32> + '_ {
        self.modifiers.iter().flatten().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Layout(usize),
    Key(Press),
}

#[derive(Debug, Default)]
pub struct Table {
    keys: HashMap<u32, Press>,
}

impl Table {
    pub fn compile(layout: &Layout, model: &str, options: &str) -> Option<Self> {
        let text = |value: &str| CString::new(value).ok();
        let (rules, model, name, variant, options) = (text("evdev")?, text(model)?, text(&layout.name)?, text(&layout.variant)?, text(options)?);
        let names = RuleNames { rules: rules.as_ptr(), model: model.as_ptr(), layout: name.as_ptr(), variant: variant.as_ptr(), options: options.as_ptr() };
        unsafe {
            let context = xkb_context_new(0);
            if context.is_null() {
                return None;
            }
            let keymap = xkb_keymap_new_from_names(context, &names, 0);
            let table = (!keymap.is_null()).then(|| Self::read(keymap));
            if !keymap.is_null() {
                xkb_keymap_unref(keymap);
            }
            xkb_context_unref(context);
            table.flatten()
        }
    }

    unsafe fn read(keymap: *mut c_void) -> Option<Self> {
        let index = |name: &str| CString::new(name).map(|name| unsafe { xkb_keymap_mod_get_index(keymap, name.as_ptr()) }).unwrap_or(u32::MAX);
        let bit = |index: u32| if index < 32 { 1u32 << index } else { 0 };
        let shift_mask = bit(index("Shift"));
        let level3_mask = bit(index("Mod5")) | bit(index("LevelThree"));
        let keys = unsafe { (xkb_keymap_min_keycode(keymap)..=xkb_keymap_max_keycode(keymap)).collect::<Vec<_>>() };
        let symbol = |key: u32, level: u32| -> Option<u32> {
            let mut syms: *const u32 = std::ptr::null();
            let count = unsafe { xkb_keymap_key_get_syms_by_level(keymap, key, 0, level, &mut syms) };
            (count == 1 && !syms.is_null()).then(|| unsafe { *syms })
        };
        let first_at_base = |wanted: u32| keys.iter().copied().filter(|key| *key >= EVDEV_OFFSET && symbol(*key, 0) == Some(wanted)).collect::<Vec<_>>();
        let shift = first_at_base(SHIFT_L).first().map(|key| key - EVDEV_OFFSET);
        let level3_keys = first_at_base(LEVEL_THREE);
        let level3 = level3_keys.iter().find(|key| **key == RIGHT_ALT_KEY).or(level3_keys.first()).map(|key| key - EVDEV_OFFSET);
        let mut table = Self::default();
        for key in keys.iter().copied().filter(|key| *key >= EVDEV_OFFSET) {
            let levels = unsafe { xkb_keymap_num_levels_for_key(keymap, key, 0) };
            for level in 0..levels {
                let Some(sym) = symbol(key, level) else {
                    continue;
                };
                let mut masks = [0u32; 8];
                let found = unsafe { xkb_keymap_key_get_mods_for_level(keymap, key, 0, level, masks.as_mut_ptr(), masks.len()) };
                let masks = &masks[..found.min(masks.len())];
                let usable = masks
                    .iter()
                    .copied()
                    .filter(|mask| mask & !(shift_mask | level3_mask) == 0)
                    .min_by_key(|mask| mask.count_ones());
                let Some(mask) = usable.or((level == 0 && masks.is_empty()).then_some(0)) else {
                    continue;
                };
                let needs_shift = mask & shift_mask != 0;
                let needs_level3 = mask & level3_mask != 0;
                let modifiers = match (needs_shift.then_some(shift), needs_level3.then_some(level3)) {
                    (Some(None), _) | (_, Some(None)) => continue,
                    (shift, level3) => [shift.flatten(), level3.flatten()],
                };
                let press = Press { code: key - EVDEV_OFFSET, modifiers };
                let better = table.keys.get(&sym).is_none_or(|known| press.modifiers().count() < known.modifiers().count());
                if better {
                    table.keys.insert(sym, press);
                }
            }
        }
        (!table.keys.is_empty()).then_some(table)
    }

    fn press(&self, symbol: u32) -> Option<Press> {
        self.keys.get(&symbol).copied()
    }

    pub fn plain_key(&self, name: &str) -> Option<u32> {
        let name = CString::new(name).ok()?;
        let symbol = unsafe { xkb_keysym_from_name(name.as_ptr(), 1) };
        self.press(symbol).filter(|press| press.modifiers().next().is_none()).map(|press| press.code)
    }
}

pub fn supported(character: char) -> bool {
    character == '\n' || character == '\t' || !character.is_control()
}

pub fn keysym(character: char) -> u32 {
    match character {
        '\n' => RETURN,
        '\t' => TAB,
        character => unsafe { xkb_utf32_to_keysym(character as u32) },
    }
}

fn composed(character: char) -> Option<(u32, u32)> {
    COMPOSED.iter().find_map(|(dead, composed, bases)| {
        let position = composed.chars().position(|known| known == character)?;
        let base = bases.chars().nth(position)?;
        Some((*dead, if base == ' ' { SPACE } else { keysym(base) }))
    })
}

pub fn plan(text: &str, tables: &[Option<Table>], current: usize) -> Result<Vec<Step>, char> {
    let mut steps = Vec::new();
    let mut active = current;
    for character in text.chars() {
        let mut order: Vec<usize> = std::iter::once(active).chain((0..tables.len()).filter(|index| *index != active)).collect();
        order.retain(|index| tables.get(*index).is_some_and(Option::is_some));
        let table = |index: usize| tables[index].as_ref().expect("only compiled layouts are tried");
        let symbol = keysym(character);
        let direct = order.iter().find_map(|index| table(*index).press(symbol).map(|press| (*index, vec![press])));
        let chosen = direct.or_else(|| {
            let (dead, base) = composed(character)?;
            order.iter().find_map(|index| Some((*index, vec![table(*index).press(dead)?, table(*index).press(base)?])))
        });
        let Some((layout, presses)) = chosen else {
            return Err(character);
        };
        if layout != active {
            steps.push(Step::Layout(layout));
            active = layout;
        }
        steps.extend(presses.into_iter().map(Step::Key));
    }
    if active != current {
        steps.push(Step::Layout(current));
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: u32 = 42;
    const ALT_GR: u32 = 100;

    fn tables(names: &[&str]) -> Vec<Option<Table>> {
        names.iter().map(|name| Table::compile(&Layout::new(name, ""), "pc105", "")).collect()
    }

    fn key(code: u32, modifiers: &[u32]) -> Step {
        Step::Key(Press { code, modifiers: [modifiers.first().copied(), modifiers.get(1).copied()] })
    }

    #[test]
    fn letters_digits_and_symbols_of_the_us_layout_use_shift_only_where_the_keyboard_does() {
        let us = tables(&["us"]);
        assert_eq!(plan("aA1!@", &us, 0), Ok(vec![key(30, &[]), key(30, &[SHIFT]), key(2, &[]), key(2, &[SHIFT]), key(3, &[SHIFT])]));
        assert_eq!(plan("\n\t ", &us, 0), Ok(vec![key(28, &[]), key(15, &[]), key(57, &[])]));
        for character in (0x20u8..=0x7E).map(char::from) {
            assert!(plan(&character.to_string(), &us, 0).is_ok(), "{character:?}");
        }
    }

    #[test]
    fn a_symbol_missing_from_the_active_layout_switches_to_one_that_has_it_and_back() {
        let layouts = tables(&["us", "ru", "de"]);
        assert_eq!(plan("@", &layouts, 1), Ok(vec![Step::Layout(0), key(3, &[SHIFT]), Step::Layout(1)]));
        assert_eq!(plan("\"П", &layouts, 1), Ok(vec![key(3, &[SHIFT]), key(34, &[SHIFT])]));
        assert_eq!(plan("ß", &layouts, 1), Ok(vec![Step::Layout(2), key(12, &[]), Step::Layout(1)]));
    }

    #[test]
    fn a_session_without_us_types_every_ascii_symbol_through_its_other_layouts() {
        let layouts = tables(&["ru", "de"]);
        let alt_gr = Step::Key(Press { code: 16, modifiers: [None, Some(ALT_GR)] });
        assert_eq!(plan("@", &layouts, 0), Ok(vec![Step::Layout(1), alt_gr, Step::Layout(0)]));
        for character in (0x20u8..=0x7E).map(char::from) {
            assert!(plan(&character.to_string(), &layouts, 0).is_ok(), "{character:?}");
        }
        let steps = plan("@\"#$%^&*(){}|~ Пароль-ß-é", &layouts, 0).unwrap();
        assert_eq!(steps.last(), Some(&Step::Layout(0)), "the user's layout comes back");
    }

    #[test]
    fn accented_letters_without_their_own_key_go_through_a_dead_key() {
        let layouts = tables(&["ru", "de"]);
        assert_eq!(plan("é", &layouts, 1), Ok(vec![key(13, &[]), key(18, &[])]));
        assert_eq!(plan("^", &layouts, 1), Ok(vec![key(41, &[]), key(57, &[])]));
    }

    #[test]
    fn a_character_no_layout_can_produce_is_reported_before_anything_is_typed() {
        assert_eq!(plan("ab中", &tables(&["us"]), 0), Err('中'));
        assert_eq!(plan("x", &[None], 0), Err('x'));
    }

    #[test]
    fn control_characters_are_refused_rather_than_typed_as_keys() {
        assert!(supported('\n') && supported('\t') && supported('a') && supported('я') && supported('€'));
        assert!(!supported('\u{0000}') && !supported('\u{0007}') && !supported('\u{007f}') && !supported('\u{0085}'));
    }

    #[test]
    fn a_shortcut_key_is_found_by_its_name_without_modifiers() {
        let us = Table::compile(&Layout::new("us", ""), "pc105", "").unwrap();
        assert_eq!(us.plain_key("space"), Some(57));
        assert_eq!(us.plain_key("p"), Some(25));
        assert_eq!(us.plain_key("exclam"), None, "a key that needs Shift is no plain key");
    }

    #[test]
    fn keysyms_use_the_names_keymaps_carry() {
        assert_eq!(keysym('П'), 0x6F0);
        assert_eq!(keysym('@'), 0x40);
        assert_eq!(keysym('ß'), 0xDF);
        assert_eq!(keysym('€'), 0x20AC);
        assert_eq!(keysym('\n'), RETURN);
    }
}
