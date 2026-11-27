//! Création d'un raccourci `.lnk` par COM (`IShellLinkW` et `IPersistFile`), appels de vtable écrits à la main :
//! `windows-sys` ne fournit pas les interfaces COM, et aucune crate n'est ajoutée pour cela.

use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::ShellLink;
use windows_sys::core::{GUID, HRESULT, PCWSTR};

use crate::error::Win32Error;
use crate::ui_text::wide;

const IID_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

/// Méthode `QueryInterface` d'`IUnknown`.
///
/// Sûreté : appelée avec le pointeur d'interface dont la table est issue, un identifiant valide et une sortie
/// locale valide pendant l'appel.
type QueryInterface = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;

/// Méthodes `AddRef` et `Release` d'`IUnknown`.
///
/// Sûreté : appelée avec le pointeur d'interface dont la table est issue, tant qu'il n'est pas relâché.
type Counter = unsafe extern "system" fn(*mut c_void) -> u32;

/// Méthode COM qui reçoit un texte large.
///
/// Sûreté : le texte passé est terminé par un zéro et reste valide pendant l'appel.
type Setter = unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT;

/// Méthode COM qui reçoit un texte large et un entier (`SetIconLocation`, `Save`).
///
/// Sûreté : le texte passé est terminé par un zéro et reste valide pendant l'appel.
type SetterWithNumber = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;

#[repr(C)]
struct UnknownVtable {
    query_interface: QueryInterface,
    add_ref: Counter,
    release: Counter,
}

#[repr(C)]
struct ShellLinkVtable {
    base: UnknownVtable,
    get_path: *const c_void,
    get_id_list: *const c_void,
    set_id_list: *const c_void,
    get_description: *const c_void,
    set_description: Setter,
    get_working_directory: *const c_void,
    set_working_directory: Setter,
    get_arguments: *const c_void,
    set_arguments: Setter,
    get_hotkey: *const c_void,
    set_hotkey: *const c_void,
    get_show_cmd: *const c_void,
    set_show_cmd: *const c_void,
    get_icon_location: *const c_void,
    set_icon_location: SetterWithNumber,
    set_relative_path: *const c_void,
    resolve: *const c_void,
    set_path: Setter,
}

#[repr(C)]
struct PersistFileVtable {
    base: UnknownVtable,
    get_class_id: *const c_void,
    is_dirty: *const c_void,
    load: *const c_void,
    save: SetterWithNumber,
    save_completed: *const c_void,
    get_cur_file: *const c_void,
}

/// Objet COM tenu, libéré à la destruction.
struct ComObject(*mut c_void);

impl ComObject {
    /// Table de fonctions de l'objet, vue comme un type donné.
    ///
    /// Sûreté : le premier champ de tout objet COM est le pointeur de sa table ; `T` est la table de l'interface
    /// demandée à la création de l'objet, donc valide tant que l'objet vit.
    fn table<T>(&self) -> &T {
        unsafe { &**self.0.cast::<*const T>() }
    }

    /// Demande une autre interface du même objet.
    ///
    /// Paramètres : l'identifiant de l'interface.
    /// Retour : l'objet de cette interface, ou l'erreur `Api` avec `QueryInterface`.
    ///
    /// Sûreté : le pointeur de sortie est local et n'est gardé que si l'appel réussit.
    fn query(&self, iid: &GUID) -> Result<Self, Win32Error> {
        let mut out: *mut c_void = null_mut();
        let status = unsafe { (self.table::<UnknownVtable>().query_interface)(self.0, iid, &raw mut out) };
        hresult("QueryInterface", status)?;
        Ok(Self(out))
    }
}

impl Drop for ComObject {
    /// Relâche la référence prise à la création.
    ///
    /// Sûreté : le pointeur est un objet COM valide dont cette valeur possède une référence.
    fn drop(&mut self) {
        unsafe { (self.table::<UnknownVtable>().release)(self.0) };
    }
}

/// Convertit un `HRESULT` en résultat.
///
/// Paramètres : le nom de l'appel et le code.
/// Retour : `Ok` pour un succès, sinon l'erreur `Api` portant le code.
fn hresult(call: &'static str, status: HRESULT) -> Result<(), Win32Error> {
    if status >= 0 {
        Ok(())
    } else {
        Err(Win32Error::Api {
            call,
            code: u32::from_ne_bytes(status.to_ne_bytes()),
        })
    }
}

/// Initialise COM pour le fil et le referme à la destruction si l'initialisation a réussi.
struct ComScope(bool);

impl ComScope {
    /// Entre dans COM en mode appartement.
    ///
    /// Retour : la portée ; un mode déjà fixé par le fil (`RPC_E_CHANGED_MODE`) reste utilisable sans fermeture.
    ///
    /// Sûreté : la réserve est nulle comme l'exige l'API.
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
    }
}

impl Drop for ComScope {
    /// Referme COM seulement si cette portée l'a ouvert.
    ///
    /// Sûreté : appel apparié à l'`CoInitializeEx` réussi de `enter`.
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Renseigne les propriétés du raccourci.
///
/// Paramètres : l'objet `IShellLinkW`, la cible, les arguments et le dossier de travail.
/// Retour : `Ok`, ou l'erreur `Api` du premier réglage refusé.
///
/// Sûreté : chaque texte UTF-16 vit pendant son appel ; `link` est un objet `IShellLinkW` valide.
fn configure(link: &ComObject, target: &Path, arguments: &str, directory: &Path) -> Result<(), Win32Error> {
    let table = link.table::<ShellLinkVtable>();
    let (path, args, dir) = (
        wide(&target.to_string_lossy()),
        wide(arguments),
        wide(&directory.to_string_lossy()),
    );
    hresult("IShellLinkW::SetPath", unsafe {
        (table.set_path)(link.0, path.as_ptr())
    })?;
    hresult("IShellLinkW::SetArguments", unsafe {
        (table.set_arguments)(link.0, args.as_ptr())
    })?;
    hresult("IShellLinkW::SetWorkingDirectory", unsafe {
        (table.set_working_directory)(link.0, dir.as_ptr())
    })?;
    hresult("IShellLinkW::SetIconLocation", unsafe {
        (table.set_icon_location)(link.0, path.as_ptr(), 0)
    })
}

/// Écrit un raccourci `.lnk`, en remplaçant le fichier s'il existe.
///
/// Paramètres : le chemin du `.lnk`, la cible, les arguments de la ligne de commande (peut être vide) et le dossier
/// de travail ; l'icône est celle de la cible.
/// Retour : `Ok`, ou l'erreur `Api` avec l'appel COM refusé.
///
/// # Errors
///
/// `Api` avec `CoCreateInstance`, `QueryInterface`, un réglage `IShellLinkW` ou `IPersistFile::Save`.
///
/// Sûreté : COM est ouvert pour la durée de l'appel ; les objets sont libérés avant la fermeture de COM ; le chemin
/// UTF-16 vit pendant `Save`.
pub fn create_shortcut(link: &Path, target: &Path, arguments: &str, directory: &Path) -> Result<(), Win32Error> {
    let _scope = ComScope::enter();
    let mut raw: *mut c_void = null_mut();
    let created = unsafe {
        CoCreateInstance(
            &ShellLink,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_SHELL_LINK_W,
            &raw mut raw,
        )
    };
    hresult("CoCreateInstance", created)?;
    let shell_link = ComObject(raw);
    configure(&shell_link, target, arguments, directory)?;
    let persist = shell_link.query(&IID_PERSIST_FILE)?;
    let path = wide(&link.to_string_lossy());
    hresult("IPersistFile::Save", unsafe {
        (persist.table::<PersistFileVtable>().save)(persist.0, path.as_ptr(), 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hresult_failures_keep_their_code() {
        assert_eq!(hresult("x", 0), Ok(()));
        assert_eq!(hresult("x", 1), Ok(()));
        assert_eq!(
            hresult("x", -2_147_467_259),
            Err(Win32Error::Api {
                call: "x",
                code: 0x8000_4005
            })
        );
    }

    #[test]
    fn shortcut_is_written_in_a_temporary_directory() {
        let dir = std::env::temp_dir().join(format!("vaultagent-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("test.lnk");
        let target = std::env::current_exe().unwrap();
        create_shortcut(&link, &target, "tray", &dir).unwrap();
        assert!(std::fs::metadata(&link).unwrap().len() > 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
