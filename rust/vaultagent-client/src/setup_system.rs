//! Opérations système de l'installeur (fichiers, registre HKCU, raccourcis, processus), derrière un trait que les tests
//! remplacent par un faux système en mémoire : aucun test ne touche le vrai registre ni le vrai disque.

use std::path::{Path, PathBuf};

use crate::error::ClientError;

/// Message rendu quand l'exécutable installé est verrouillé par une instance en cours.
pub const LOCKED_MESSAGE: &str = "An installed VaultAgent executable is in use: quit the VaultAgent tray app (Quit in its menu), then run the command again.";

/// Dossier du système que l'installeur demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// `%LOCALAPPDATA%`.
    LocalAppData,
    /// Dossier Programmes du menu Démarrer de l'utilisateur.
    StartMenu,
    /// Bureau de l'utilisateur.
    Desktop,
}

/// Valeur de registre que l'installeur écrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValue {
    /// Texte (`REG_SZ`).
    Text(String),
    /// Nombre 32 bits (`REG_DWORD`).
    Number(u32),
}

/// Opérations dont `install` et `uninstall` ont besoin.
pub trait SetupSystem {
    /// Chemin de l'exécutable courant.
    ///
    /// Retour : son chemin, ou l'erreur `Setup` si le système ne le donne pas.
    ///
    /// # Errors
    ///
    /// Les erreurs possibles sont celles décrites dans Retour.
    fn current_exe(&self) -> Result<PathBuf, ClientError>;

    /// Chemin d'un dossier du système.
    ///
    /// Paramètres : le dossier demandé.
    /// Retour : son chemin, ou l'erreur `Setup`.
    ///
    /// # Errors
    ///
    /// Les erreurs possibles sont celles décrites dans Retour.
    fn folder(&self, folder: Folder) -> Result<PathBuf, ClientError>;

    /// Dossier temporaire de l'utilisateur.
    ///
    /// Retour : son chemin.
    fn temp_dir(&self) -> PathBuf;

    /// Indique si un chemin est un point de réanalyse (lien symbolique ou jonction), sans le suivre.
    ///
    /// Paramètres : le chemin.
    /// Retour : `true` si c'est un lien.
    fn is_link(&self, path: &Path) -> bool;

    /// Indique si un fichier existe.
    ///
    /// Paramètres : le chemin.
    /// Retour : `true` si le fichier existe.
    fn file_exists(&self, path: &Path) -> bool;

    /// Indique si un dossier existe.
    ///
    /// Paramètres : le chemin.
    /// Retour : `true` si le dossier existe.
    fn dir_exists(&self, path: &Path) -> bool;

    /// Crée un dossier et ses parents.
    ///
    /// Paramètres : le chemin.
    ///
    /// # Errors
    ///
    /// `Setup` si le système refuse.
    fn create_dir_all(&self, path: &Path) -> Result<(), ClientError>;

    /// Copie un fichier en remplaçant la destination.
    ///
    /// Paramètres : la source et la destination.
    ///
    /// # Errors
    ///
    /// `Setup` avec `LOCKED_MESSAGE` si la destination est verrouillée, sinon `Setup`.
    fn copy_file(&self, from: &Path, to: &Path) -> Result<(), ClientError>;

    /// Supprime un dossier et son contenu ; un dossier absent n'est pas une erreur.
    ///
    /// Paramètres : le chemin.
    ///
    /// # Errors
    ///
    /// `Setup` avec `LOCKED_MESSAGE` si un fichier est verrouillé, sinon `Setup`.
    fn remove_dir_all(&self, path: &Path) -> Result<(), ClientError>;

    /// Supprime un fichier ; un fichier absent n'est pas une erreur.
    ///
    /// Paramètres : le chemin.
    ///
    /// # Errors
    ///
    /// `Setup` si le système refuse.
    fn remove_file(&self, path: &Path) -> Result<(), ClientError>;

    /// Lit une valeur texte de HKCU.
    ///
    /// Paramètres : la sous-clé et le nom de la valeur.
    /// Retour : le texte, `None` s'il est absent.
    ///
    /// # Errors
    ///
    /// `Setup` si le registre refuse la lecture.
    fn registry_get(&self, key: &str, name: &str) -> Result<Option<String>, ClientError>;

    /// Écrit une valeur de HKCU, la clé étant créée si besoin.
    ///
    /// Paramètres : la sous-clé, le nom et la valeur.
    ///
    /// # Errors
    ///
    /// `Setup` si le registre refuse.
    fn registry_set(&self, key: &str, name: &str, value: &RegistryValue) -> Result<(), ClientError>;

    /// Supprime une valeur de HKCU ; une valeur absente n'est pas une erreur.
    ///
    /// Paramètres : la sous-clé et le nom.
    ///
    /// # Errors
    ///
    /// `Setup` si le registre refuse.
    fn registry_delete_value(&self, key: &str, name: &str) -> Result<(), ClientError>;

    /// Supprime une clé de HKCU et son contenu ; une clé absente n'est pas une erreur.
    ///
    /// Paramètres : la sous-clé, jamais vide.
    ///
    /// # Errors
    ///
    /// `Setup` si le registre refuse.
    fn registry_delete_key(&self, key: &str) -> Result<(), ClientError>;

    /// Écrit un raccourci `.lnk`.
    ///
    /// Paramètres : le chemin du `.lnk`, la cible, les arguments et le dossier de travail.
    ///
    /// # Errors
    ///
    /// `Setup` si le shell refuse.
    fn write_shortcut(&self, link: &Path, target: &Path, arguments: &str, directory: &Path) -> Result<(), ClientError>;

    /// Lance un programme détaché, sans fenêtre, sans attendre sa fin.
    ///
    /// Paramètres : l'exécutable et ses arguments.
    ///
    /// # Errors
    ///
    /// `Setup` si le lancement échoue.
    fn spawn_detached(&self, program: &Path, arguments: &[String]) -> Result<(), ClientError>;

    /// Attend un court délai entre deux essais de suppression.
    ///
    /// Paramètres : la durée en millisecondes.
    fn pause(&self, milliseconds: u64);
}

/// Système réel de la plateforme.
///
/// Retour : le système Windows.
///
/// # Errors
///
/// `Usage` hors de Windows : l'installeur n'y existe pas.
#[cfg(windows)]
pub fn system() -> Result<Box<dyn SetupSystem>, ClientError> {
    Ok(Box::new(crate::windows_setup::WindowsSetup))
}

/// Système réel de la plateforme.
///
/// Retour : jamais de système.
///
/// # Errors
///
/// `Usage` hors de Windows : l'installeur n'y existe pas.
#[cfg(not(windows))]
pub fn system() -> Result<Box<dyn SetupSystem>, ClientError> {
    Err(ClientError::Usage(
        "The install and uninstall commands are available on Windows only.".to_owned(),
    ))
}
