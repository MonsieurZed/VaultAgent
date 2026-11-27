//! Dossiers connus du shell (Bureau, menu Démarrer) : chemin réel de l'utilisateur, redirections comprises.

use std::path::PathBuf;
use std::ptr::null_mut;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, SHGetKnownFolderPath};
use windows_sys::core::PWSTR;

use crate::error::Win32Error;

/// Dossier connu que l'installeur sait demander.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    /// Le Bureau de l'utilisateur.
    Desktop,
    /// Le dossier Programmes du menu Démarrer de l'utilisateur.
    StartMenuPrograms,
}

/// Longueur d'un texte UTF-16 terminé par un zéro.
///
/// Paramètres : le pointeur du premier caractère.
/// Retour : le nombre d'unités avant le zéro.
///
/// Sûreté : le pointeur désigne un texte terminé par un zéro, rendu par le shell et encore alloué.
fn wide_length(text: PWSTR) -> usize {
    let mut length = 0;
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    length
}

/// Chemin d'un dossier connu de l'utilisateur courant.
///
/// Paramètres : le dossier demandé.
/// Retour : son chemin, ou l'erreur `Api` avec `SHGetKnownFolderPath`.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
///
/// Sûreté : le texte rendu par le shell est copié puis libéré une seule fois par `CoTaskMemFree`, même en cas d'échec
/// (le pointeur est alors nul ou libérable).
pub fn known_folder_path(folder: KnownFolder) -> Result<PathBuf, Win32Error> {
    let id = match folder {
        KnownFolder::Desktop => FOLDERID_Desktop,
        KnownFolder::StartMenuPrograms => FOLDERID_Programs,
    };
    let mut raw: PWSTR = null_mut();
    let status = unsafe { SHGetKnownFolderPath(&raw const id, 0, null_mut(), &raw mut raw) };
    if status < 0 || raw.is_null() {
        unsafe { CoTaskMemFree(raw.cast()) };
        return Err(Win32Error::Api {
            call: "SHGetKnownFolderPath",
            code: u32::from_ne_bytes(status.to_ne_bytes()),
        });
    }
    let units = unsafe { std::slice::from_raw_parts(raw, wide_length(raw)) }.to_vec();
    unsafe { CoTaskMemFree(raw.cast()) };
    Ok(PathBuf::from(
        <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&units),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_folders_resolve_to_absolute_paths() {
        for folder in [KnownFolder::Desktop, KnownFolder::StartMenuPrograms] {
            assert!(known_folder_path(folder).unwrap().is_absolute());
        }
    }
}
