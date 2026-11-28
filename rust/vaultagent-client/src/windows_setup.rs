//! Système d'installation Windows : fichiers par `std`, registre, dossiers connus et raccourcis par `vaultagent-win32`.

use std::io;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use vaultagent_win32::{KnownFolder, Win32Error};

use crate::error::ClientError;
use crate::setup_system::{Folder, LOCKED_MESSAGE, RegistryValue, SetupSystem};

const ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const SHARING_VIOLATION: i32 = 32;
const ACCESS_DENIED: i32 = 5;

/// Installation sur le poste Windows courant.
pub struct WindowsSetup;

/// Traduit une erreur Win32 en erreur d'installation.
///
/// Paramètres : l'erreur de `vaultagent-win32`.
/// Retour : `Setup` avec sa phrase.
fn win32(error: &Win32Error) -> ClientError {
    ClientError::Setup(error.to_string())
}

/// Traduit une erreur de fichier en erreur d'installation ; un fichier en cours d'usage donne la consigne de quitter.
///
/// Paramètres : l'action décrite et l'erreur d'entrée-sortie.
/// Retour : `Setup`.
fn file_error(action: &str, error: &io::Error) -> ClientError {
    if matches!(error.raw_os_error(), Some(SHARING_VIOLATION | ACCESS_DENIED)) {
        return ClientError::Setup(LOCKED_MESSAGE.to_owned());
    }
    ClientError::Setup(format!("{action} failed: {error}."))
}

impl SetupSystem for WindowsSetup {
    /// Chemin de l'exécutable courant.
    fn current_exe(&self) -> Result<PathBuf, ClientError> {
        std::env::current_exe().map_err(|error| file_error("Reading the current executable", &error))
    }

    /// `%LOCALAPPDATA%` par l'environnement, les autres dossiers par le shell.
    fn folder(&self, folder: Folder) -> Result<PathBuf, ClientError> {
        let known = match folder {
            Folder::LocalAppData => {
                return std::env::var_os("LOCALAPPDATA")
                    .filter(|value| !value.is_empty())
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .ok_or_else(|| ClientError::Setup("LOCALAPPDATA is not an absolute path.".to_owned()));
            }
            Folder::StartMenu => KnownFolder::StartMenuPrograms,
            Folder::Desktop => KnownFolder::Desktop,
        };
        vaultagent_win32::known_folder_path(known).map_err(|error| win32(&error))
    }

    /// Dossier temporaire de l'utilisateur.
    fn temp_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }

    /// Lit l'attribut de point de réanalyse sans suivre le lien.
    fn is_link(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & ATTRIBUTE_REPARSE_POINT != 0)
    }

    /// Un fichier existe si ce chemin en est un.
    fn file_exists(&self, path: &Path) -> bool {
        path.is_file()
    }

    /// Un dossier existe si ce chemin en est un.
    fn dir_exists(&self, path: &Path) -> bool {
        path.is_dir()
    }

    /// Crée le dossier et ses parents.
    fn create_dir_all(&self, path: &Path) -> Result<(), ClientError> {
        std::fs::create_dir_all(path).map_err(|error| file_error("Creating a folder", &error))
    }

    /// Copie en remplaçant la destination.
    fn copy_file(&self, from: &Path, to: &Path) -> Result<(), ClientError> {
        std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|error| file_error("Copying the executable", &error))
    }

    /// Supprime le dossier ; absent, c'est un succès.
    fn remove_dir_all(&self, path: &Path) -> Result<(), ClientError> {
        match std::fs::remove_dir_all(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(file_error("Removing the install folder", &error))
            }
            _ => Ok(()),
        }
    }

    /// Supprime le fichier ; absent, c'est un succès.
    fn remove_file(&self, path: &Path) -> Result<(), ClientError> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(file_error("Removing a file", &error)),
            _ => Ok(()),
        }
    }

    /// Lit une valeur texte de HKCU.
    fn registry_get(&self, key: &str, name: &str) -> Result<Option<String>, ClientError> {
        vaultagent_win32::registry_get_text(key, name).map_err(|error| win32(&error))
    }

    /// Écrit une valeur de HKCU.
    fn registry_set(&self, key: &str, name: &str, value: &RegistryValue) -> Result<(), ClientError> {
        match value {
            RegistryValue::Text(text) => vaultagent_win32::registry_set_text(key, name, text),
            RegistryValue::Number(number) => vaultagent_win32::registry_set_number(key, name, *number),
        }
        .map_err(|error| win32(&error))
    }

    /// Supprime une valeur de HKCU.
    fn registry_delete_value(&self, key: &str, name: &str) -> Result<(), ClientError> {
        vaultagent_win32::registry_delete_value(key, name).map_err(|error| win32(&error))
    }

    /// Supprime une clé de HKCU.
    fn registry_delete_key(&self, key: &str) -> Result<(), ClientError> {
        vaultagent_win32::registry_delete_tree(key).map_err(|error| win32(&error))
    }

    /// Écrit le raccourci par COM.
    fn write_shortcut(&self, link: &Path, target: &Path, arguments: &str, directory: &Path) -> Result<(), ClientError> {
        vaultagent_win32::create_shortcut(link, target, arguments, directory).map_err(|error| win32(&error))
    }

    /// Lance le programme sans fenêtre, détaché, sans entrée ni sortie.
    fn spawn_detached(&self, program: &Path, arguments: &[String]) -> Result<(), ClientError> {
        Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .spawn()
            .map(|_| ())
            .map_err(|error| file_error("Starting the removal helper", &error))
    }

    /// Attend la durée demandée.
    fn pause(&self, milliseconds: u64) {
        std::thread::sleep(Duration::from_millis(milliseconds));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn plain_folder_is_not_a_link_and_files_round_trip() {
        let dir = TestDir::new();
        let setup = WindowsSetup;
        assert!(!setup.is_link(dir.path()));
        let (from, to) = (dir.path().join("a.bin"), dir.path().join("sub").join("b.bin"));
        std::fs::write(&from, b"x").unwrap();
        setup.create_dir_all(to.parent().unwrap()).unwrap();
        setup.copy_file(&from, &to).unwrap();
        assert!(setup.file_exists(&to) && !setup.file_exists(to.parent().unwrap()));
        assert!(setup.dir_exists(to.parent().unwrap()));
        setup.remove_file(&from).unwrap();
        setup.remove_file(&from).unwrap();
        setup.remove_dir_all(to.parent().unwrap()).unwrap();
        setup.remove_dir_all(to.parent().unwrap()).unwrap();
        assert!(!to.exists());
    }

    #[test]
    fn locked_file_errors_give_the_quit_instruction() {
        let error = file_error("Copying", &io::Error::from_raw_os_error(SHARING_VIOLATION));
        assert_eq!(error, ClientError::Setup(LOCKED_MESSAGE.to_owned()));
        let other = file_error("Copying", &io::Error::from_raw_os_error(3));
        assert!(matches!(other, ClientError::Setup(ref text) if text.starts_with("Copying failed")));
    }

    #[test]
    fn local_app_data_comes_from_the_environment() {
        let path = WindowsSetup.folder(Folder::LocalAppData).unwrap();
        assert!(path.is_absolute());
    }
}
