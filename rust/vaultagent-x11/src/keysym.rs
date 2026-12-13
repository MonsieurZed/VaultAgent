//! Calcul des keysyms de frappe et choix d'un keycode libre, logique pure sans serveur X.

/// Préfixe X11 des keysyms Unicode directs.
const UNICODE_FLAG: u32 = 0x0100_0000;

/// Keysym d'un caractère, comme `xdotool` : Latin-1 direct, sinon Unicode direct.
///
/// Paramètres : le caractère à taper.
/// Retour : le keysym (`0x20..=0x7e` et `0xa0..=0xff` tels quels, le reste `0x0100_0000 | point de code`).
#[must_use]
pub fn keysym_for(character: char) -> u32 {
    let code = u32::from(character);
    match code {
        0x20..=0x7e | 0xa0..=0xff => code,
        _ => UNICODE_FLAG | code,
    }
}

/// Cherche le dernier keycode dont aucune colonne du mapping ne porte de keysym.
///
/// Paramètres : le premier keycode du mapping, le nombre de keysyms par keycode, la table à plat
/// (`per_keycode` entrées par keycode, dans l'ordre des keycodes).
/// Retour : le keycode libre, ou `None` si le mapping est plein ou invalide.
#[must_use]
pub fn free_keycode(first: u8, per_keycode: usize, keysyms: &[u32]) -> Option<u8> {
    if per_keycode == 0 {
        return None;
    }
    keysyms
        .chunks(per_keycode)
        .enumerate()
        .rev()
        .find(|(_, row)| row.iter().all(|&keysym| keysym == 0))
        .and_then(|(index, _)| u8::try_from(index).ok()?.checked_add(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_and_latin1_are_direct() {
        assert_eq!(keysym_for('a'), 0x61);
        assert_eq!(keysym_for(' '), 0x20);
        assert_eq!(keysym_for('~'), 0x7e);
        assert_eq!(keysym_for('\u{a0}'), 0xa0);
        assert_eq!(keysym_for('é'), 0xe9);
        assert_eq!(keysym_for('ÿ'), 0xff);
    }

    #[test]
    fn bmp_and_astral_use_the_unicode_flag() {
        assert_eq!(keysym_for('€'), 0x0100_20ac);
        assert_eq!(keysym_for('Ā'), 0x0100_0100);
        assert_eq!(keysym_for('😀'), 0x0101_f600);
        assert_eq!(keysym_for('\n'), 0x0100_000a);
    }

    #[test]
    fn the_last_empty_row_is_chosen() {
        let table = [1, 2, 0, 0, 5, 0, 0, 0, 0, 7, 0, 0];
        assert_eq!(free_keycode(8, 3, &table), Some(8 + 2));
    }

    #[test]
    fn full_or_invalid_mappings_have_no_free_keycode() {
        assert_eq!(free_keycode(8, 2, &[1, 0, 0, 3]), None);
        assert_eq!(free_keycode(8, 0, &[0, 0]), None);
        assert_eq!(free_keycode(8, 2, &[]), None);
    }

    #[test]
    fn keycode_overflow_is_refused() {
        assert_eq!(free_keycode(250, 1, &[1, 1, 1, 1, 1, 0]), Some(255));
        assert_eq!(free_keycode(250, 1, &[1, 1, 1, 1, 1, 1, 0]), None);
    }
}
