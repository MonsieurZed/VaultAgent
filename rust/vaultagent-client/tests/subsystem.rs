//! Garde-fou contre la fenêtre de console : `vaultagent-tray` doit être du sous-système graphique, `vaultagent` du
//! sous-système console (sorties JSON).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(windows)]
const GUI: u16 = 2;
#[cfg(windows)]
const CONSOLE: u16 = 3;

#[cfg(windows)]
/// Lit le sous-système déclaré dans l'en-tête PE d'un exécutable.
///
/// Paramètres : le chemin de l'exécutable.
/// Retour : la valeur `Subsystem` de l'en-tête optionnel (2 graphique, 3 console).
fn pe_subsystem(path: &str) -> u16 {
    let bytes = std::fs::read(path).unwrap();
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let pe = usize::try_from(u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]])).unwrap();
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
    word(pe + 24 + 68)
}

#[cfg(windows)]
#[test]
fn the_tray_binary_has_no_console_and_the_cli_keeps_one() {
    assert_eq!(pe_subsystem(env!("CARGO_BIN_EXE_vaultagent-tray")), GUI);
    assert_eq!(pe_subsystem(env!("CARGO_BIN_EXE_vaultagent")), CONSOLE);
}

#[cfg(not(windows))]
#[test]
fn the_tray_binary_exits_with_the_usage_code_off_windows() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vaultagent-tray"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}
