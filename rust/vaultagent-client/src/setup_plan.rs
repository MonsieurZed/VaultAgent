//! Plan d'installation calculé sans aucun effet : chemins, valeurs de registre et raccourcis. Les noms de clés et de
//! valeurs du registre sont fixés ici, une seule fois.

use std::path::{Path, PathBuf};

use crate::setup_system::RegistryValue;

/// Sous-clé de l'entrée « Applications et fonctionnalités » de `VaultAgent`.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VaultAgent";

/// Sous-clé du démarrage automatique de l'utilisateur.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Valeur du démarrage automatique du client Rust.
pub const RUN_NAME: &str = "VaultAgent";

/// Valeur du démarrage automatique du client .NET.
pub const DOTNET_RUN_NAME: &str = "VaultAgentClient";

/// Sous-clé où l'installeur garde ses sauvegardes.
pub const SETUP_KEY: &str = r"Software\MonsieurZed\VaultAgent\Setup";

/// Valeur qui sauvegarde le démarrage automatique du client .NET.
pub const BACKUP_NAME: &str = "PreviousDotnetRun";

/// Nom du dossier d'installation, voisin de `VaultAgentClient` du client .NET.
const INSTALL_FOLDER: &str = "VaultAgent";

/// Nom de l'exécutable console installé (CLI, désinstallation).
pub const EXE_NAME: &str = "vaultagent.exe";

/// Nom de l'exécutable de l'application de barre, sans console : cible des raccourcis et du démarrage automatique.
pub const TRAY_EXE_NAME: &str = "vaultagent-tray.exe";

/// Nom des raccourcis.
const SHORTCUT_NAME: &str = "VaultAgent.lnk";

/// Dossiers du système utilisés pour calculer les chemins.
#[derive(Debug, Clone)]
pub struct Locations {
    /// `%LOCALAPPDATA%`.
    pub local_app_data: PathBuf,
    /// Dossier Programmes du menu Démarrer.
    pub start_menu: PathBuf,
    /// Bureau.
    pub desktop: PathBuf,
}

/// Choix de l'utilisateur pour `install`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallOptions {
    /// Démarrer l'application de barre à l'ouverture de session.
    pub startup: bool,
    /// Ajouter un raccourci sur le Bureau.
    pub desktop: bool,
    /// Remplacer le démarrage automatique du client .NET.
    pub replace_dotnet: bool,
}

/// Raccourci à écrire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutSpec {
    /// Chemin du `.lnk`.
    pub link: PathBuf,
    /// Arguments de la cible (vides pour l'exécutable de barre).
    pub arguments: &'static str,
}

/// Tout ce que `install` écrit, calculé d'avance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    /// Dossier d'installation.
    pub target_dir: PathBuf,
    /// Exécutable console installé.
    pub exe: PathBuf,
    /// Exécutable de barre installé.
    pub tray_exe: PathBuf,
    /// Valeurs de l'entrée de désinstallation.
    pub uninstall_values: Vec<(&'static str, RegistryValue)>,
    /// Commande du démarrage automatique (valeur `Run`) : l'exécutable de barre seul, écrite seulement avec `--startup`.
    pub run_command: String,
    /// Raccourcis à écrire.
    pub shortcuts: Vec<ShortcutSpec>,
}

/// Dossier d'installation attendu.
///
/// Paramètres : `%LOCALAPPDATA%`.
/// Retour : `%LOCALAPPDATA%\Programs\VaultAgent`.
#[must_use]
pub fn install_dir(local_app_data: &Path) -> PathBuf {
    local_app_data.join("Programs").join(INSTALL_FOLDER)
}

/// Chemins des raccourcis que `uninstall` retire : menu Démarrer et Bureau.
///
/// Paramètres : les dossiers du système.
/// Retour : les deux chemins de `VaultAgent.lnk`.
#[must_use]
pub fn shortcut_paths(locations: &Locations) -> Vec<PathBuf> {
    vec![
        locations.start_menu.join(SHORTCUT_NAME),
        locations.desktop.join(SHORTCUT_NAME),
    ]
}

/// Compare deux chemins composant par composant, sans tenir compte de la casse (Windows).
///
/// Paramètres : les deux chemins.
/// Retour : `true` s'ils désignent exactement le même chemin écrit ; `..` n'est jamais résolu.
#[must_use]
pub fn same_path(left: &Path, right: &Path) -> bool {
    let lower = |path: &Path| -> Vec<String> {
        path.components()
            .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    lower(left) == lower(right)
}

/// Commande entre guillemets : l'exécutable et un argument.
///
/// Paramètres : l'exécutable et l'argument (`uninstall`).
/// Retour : `"<exe>" <argument>`.
fn quoted_command(exe: &Path, argument: &str) -> String {
    format!("\"{}\" {argument}", exe.display())
}

/// Calcule le plan d'installation.
///
/// Paramètres : les dossiers du système, les choix de l'utilisateur et la version affichée.
/// Retour : le plan, sans effet.
#[must_use]
pub fn plan_install(locations: &Locations, options: InstallOptions, version: &str) -> InstallPlan {
    let target_dir = install_dir(&locations.local_app_data);
    let exe = target_dir.join(EXE_NAME);
    let tray_exe = target_dir.join(TRAY_EXE_NAME);
    let text = |value: &str| RegistryValue::Text(value.to_owned());
    let uninstall_values = vec![
        ("DisplayName", text("VaultAgent")),
        ("DisplayVersion", text(version)),
        ("Publisher", text("MonsieurZed")),
        ("InstallLocation", text(&target_dir.display().to_string())),
        ("DisplayIcon", text(&exe.display().to_string())),
        ("UninstallString", text(&quoted_command(&exe, "uninstall"))),
        ("NoModify", RegistryValue::Number(1)),
        ("NoRepair", RegistryValue::Number(1)),
    ];
    let mut shortcuts = vec![ShortcutSpec {
        link: locations.start_menu.join(SHORTCUT_NAME),
        arguments: "",
    }];
    if options.desktop {
        shortcuts.push(ShortcutSpec {
            link: locations.desktop.join(SHORTCUT_NAME),
            arguments: "",
        });
    }
    InstallPlan {
        run_command: format!("\"{}\"", tray_exe.display()),
        target_dir,
        exe,
        tray_exe,
        uninstall_values,
        shortcuts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dossiers factices.
    fn locations() -> Locations {
        Locations {
            local_app_data: PathBuf::from("L"),
            start_menu: PathBuf::from("S"),
            desktop: PathBuf::from("D"),
        }
    }

    /// Choix sans démarrage ni remplacement du .NET.
    fn options(desktop: bool) -> InstallOptions {
        InstallOptions {
            startup: false,
            desktop,
            replace_dotnet: false,
        }
    }

    #[test]
    fn install_dir_sits_next_to_the_dotnet_one() {
        assert_eq!(
            install_dir(Path::new("L")),
            Path::new("L").join("Programs").join("VaultAgent")
        );
    }

    #[test]
    fn plan_carries_the_uninstall_entry_and_commands() {
        let plan = plan_install(&locations(), options(false), "9.9.9");
        let value = |name: &str| {
            plan.uninstall_values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(value("DisplayVersion"), Some(RegistryValue::Text("9.9.9".to_owned())));
        assert_eq!(value("Publisher"), Some(RegistryValue::Text("MonsieurZed".to_owned())));
        assert_eq!(value("NoModify"), Some(RegistryValue::Number(1)));
        assert_eq!(value("NoRepair"), Some(RegistryValue::Number(1)));
        let exe = plan.exe.display().to_string();
        let tray = plan.tray_exe.display().to_string();
        assert_eq!(plan.run_command, format!("\"{tray}\""));
        assert_eq!(
            value("UninstallString"),
            Some(RegistryValue::Text(format!("\"{exe}\" uninstall")))
        );
        assert!(plan.exe.ends_with("vaultagent.exe"));
        assert!(plan.tray_exe.ends_with("vaultagent-tray.exe"));
    }

    #[test]
    fn same_path_ignores_case_but_not_parents() {
        assert!(same_path(Path::new("A/b/C"), Path::new("a/B/c")));
        assert!(!same_path(Path::new("a/b"), Path::new("a/b/..")));
        assert!(!same_path(Path::new("a/b"), Path::new("a/c")));
    }

    #[test]
    fn desktop_shortcut_only_when_requested() {
        assert_eq!(plan_install(&locations(), options(false), "1").shortcuts.len(), 1);
        let plan = plan_install(&locations(), options(true), "1");
        assert_eq!(plan.shortcuts.len(), 2);
        assert!(plan.shortcuts.iter().all(|shortcut| shortcut.arguments.is_empty()));
        assert_eq!(shortcut_paths(&locations()).len(), 2);
    }
}
