//! Lecture, écriture et suppression de valeurs et de clés de `HKEY_CURRENT_USER`, pour l'installeur du client.

use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

use crate::error::Win32Error;
use crate::ui_text::{from_wide, wide};

const NOT_FOUND: u32 = 2;
const PATH_NOT_FOUND: u32 = 3;

/// Convertit un code de retour du registre en résultat.
///
/// Paramètres : le nom de l'appel et le code rendu.
/// Retour : `Ok` pour 0, sinon l'erreur `Api`.
fn check(call: &'static str, code: u32) -> Result<(), Win32Error> {
    if code == 0 {
        Ok(())
    } else {
        Err(Win32Error::Api { call, code })
    }
}

/// Indique si un code signifie « clé ou valeur absente ».
///
/// Paramètres : le code rendu par le registre.
/// Retour : `true` pour les codes 2 et 3.
fn is_absent(code: u32) -> bool {
    code == NOT_FOUND || code == PATH_NOT_FOUND
}

/// Lit une valeur texte de `HKEY_CURRENT_USER`, de toute taille.
///
/// Paramètres : la sous-clé et le nom de la valeur.
/// Retour : le texte, `None` si la clé ou la valeur n'existe pas.
///
/// # Errors
///
/// `Api` avec `RegGetValueW` pour tout autre refus.
///
/// Sûreté : le premier appel ne reçoit que la taille ; le second reçoit un tampon local de cette taille en octets.
pub fn registry_get_text(subkey: &str, name: &str) -> Result<Option<String>, Win32Error> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut size = 0_u32;
    let probe = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &raw mut size,
        )
    };
    if is_absent(probe) {
        return Ok(None);
    }
    check("RegGetValueW", probe)?;
    let mut buffer = vec![0_u16; (size as usize).div_ceil(2) + 1];
    let mut capacity = u32::try_from(buffer.len() * 2).unwrap_or(0);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut capacity,
        )
    };
    if is_absent(read) {
        return Ok(None);
    }
    check("RegGetValueW", read)?;
    Ok(Some(from_wide(&buffer)))
}

/// Écrit une valeur dans une clé de `HKEY_CURRENT_USER`, créée si besoin.
///
/// Paramètres : la sous-clé, le nom, le type Registre et les octets de la valeur.
/// Retour : `Ok`, ou l'erreur `Api`.
///
/// Sûreté : la clé ouverte est fermée une seule fois ; les octets vivent pendant l'appel.
fn set_value(subkey: &str, name: &str, kind: u32, bytes: &[u8]) -> Result<(), Win32Error> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut key: HKEY = null_mut();
    let created = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &raw mut key,
            null_mut(),
        )
    };
    check("RegCreateKeyExW", created)?;
    let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let written = unsafe { RegSetValueExW(key, name.as_ptr(), 0, kind, bytes.as_ptr(), size) };
    unsafe { RegCloseKey(key) };
    check("RegSetValueExW", written)
}

/// Écrit une valeur texte (`REG_SZ`).
///
/// Paramètres : la sous-clé, le nom et le texte.
/// Retour : `Ok`, ou l'erreur `Api`.
///
/// # Errors
///
/// `Api` avec `RegCreateKeyExW` ou `RegSetValueExW`.
pub fn registry_set_text(subkey: &str, name: &str, value: &str) -> Result<(), Win32Error> {
    let bytes: Vec<u8> = wide(value).iter().flat_map(|unit| unit.to_le_bytes()).collect();
    set_value(subkey, name, REG_SZ, &bytes)
}

/// Écrit une valeur numérique 32 bits (`REG_DWORD`).
///
/// Paramètres : la sous-clé, le nom et le nombre.
/// Retour : `Ok`, ou l'erreur `Api`.
///
/// # Errors
///
/// `Api` avec `RegCreateKeyExW` ou `RegSetValueExW`.
pub fn registry_set_number(subkey: &str, name: &str, value: u32) -> Result<(), Win32Error> {
    set_value(subkey, name, REG_DWORD, &value.to_le_bytes())
}

/// Supprime une valeur ; une clé ou une valeur absente n'est pas une erreur.
///
/// Paramètres : la sous-clé et le nom de la valeur.
/// Retour : `Ok`, ou l'erreur `Api`.
///
/// # Errors
///
/// `Api` avec `RegOpenKeyExW` ou `RegDeleteValueW` pour tout refus autre que l'absence.
///
/// Sûreté : la clé ouverte est fermée une seule fois, après la suppression.
pub fn registry_delete_value(subkey: &str, name: &str) -> Result<(), Win32Error> {
    let (subkey, name) = (wide(subkey), wide(name));
    let mut key: HKEY = null_mut();
    let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &raw mut key) };
    if is_absent(opened) {
        return Ok(());
    }
    check("RegOpenKeyExW", opened)?;
    let deleted = unsafe { RegDeleteValueW(key, name.as_ptr()) };
    unsafe { RegCloseKey(key) };
    if is_absent(deleted) {
        return Ok(());
    }
    check("RegDeleteValueW", deleted)
}

/// Supprime une clé et tout ce qu'elle contient ; une clé absente n'est pas une erreur.
///
/// Paramètres : la sous-clé, jamais vide (une sous-clé vide viderait toute la ruche de l'utilisateur).
/// Retour : `Ok`, ou `InvalidArgument` si la sous-clé est vide, ou l'erreur `Api`.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
///
/// Sûreté : la sous-clé UTF-16 vit pendant l'appel.
pub fn registry_delete_tree(subkey: &str) -> Result<(), Win32Error> {
    if subkey.trim().is_empty() {
        return Err(Win32Error::InvalidArgument);
    }
    let subkey = wide(subkey);
    let code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, subkey.as_ptr()) };
    if is_absent(code) {
        return Ok(());
    }
    check("RegDeleteTreeW", code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_subkey_is_refused_before_any_call() {
        assert_eq!(registry_delete_tree(""), Err(Win32Error::InvalidArgument));
        assert_eq!(registry_delete_tree("  "), Err(Win32Error::InvalidArgument));
    }

    #[test]
    fn absent_codes_are_recognised() {
        assert!(is_absent(2) && is_absent(3));
        assert!(!is_absent(0) && !is_absent(5));
    }
}
