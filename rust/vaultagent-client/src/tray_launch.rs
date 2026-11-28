//! Démarrage commun de l'application de barre : dossier de données et lancement, partagés par la commande `tray` de
//! `vaultagent` et par le binaire sans console `vaultagent-tray`.

use std::path::PathBuf;

/// Dossier de données de l'application : `%LOCALAPPDATA%\VaultAgent` sous Windows, absent ailleurs.
///
/// Retour : le dossier, ou `None` hors de Windows ou si la variable est vide.
#[must_use]
pub fn local_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|base| cfg!(windows) && !base.is_empty())
        .map(|base| PathBuf::from(base).join("VaultAgent"))
}

/// Lance l'application de barre (Windows) et attend sa fermeture.
///
/// Paramètres : le fichier de configuration explicite, s'il y en a un.
/// Retour : le code de sortie ; une erreur de démarrage est écrite en JSON sur stderr (sans effet si le processus n'a
/// pas de console).
#[cfg(windows)]
pub fn launch_tray(config: Option<PathBuf>) -> std::process::ExitCode {
    use std::io::Write;

    let setup = crate::tray_worker::WorkerSetup {
        config,
        home: std::env::var_os("HOME"),
        local_data: local_data(),
        temp_dir: std::env::temp_dir(),
        machine_name: crate::machine_name::machine_name(None, |name| std::env::var(name).ok()),
        language: crate::translate::Language::English,
    };
    match crate::tray_run::run_tray(setup) {
        Ok(code) => std::process::ExitCode::from(code.code()),
        Err(error) => {
            writeln!(std::io::stderr(), "{}", error.error_line()).unwrap_or_default();
            std::process::ExitCode::from(error.exit_code().code())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_data_is_absent_off_windows_and_ends_with_the_app_folder_on_windows() {
        let path = local_data();
        assert_eq!(
            path.is_some(),
            cfg!(windows) && std::env::var_os("LOCALAPPDATA").is_some_and(|v| !v.is_empty())
        );
        assert!(path.is_none_or(|found| found.ends_with("VaultAgent")));
    }
}
