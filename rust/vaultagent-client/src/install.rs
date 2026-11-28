//! Commande `install` : copie de l'exécutable, entrée de désinstallation, raccourcis, démarrage automatique et
//! remplacement facultatif du client .NET, appliqués à travers `SetupSystem`.

use std::path::Path;

use serde::Serialize;

use crate::error::ClientError;
use crate::exit_code::ExitCode;
use crate::setup_args::InstallArgs;
use crate::setup_plan::{
    BACKUP_NAME, DOTNET_RUN_NAME, InstallOptions, InstallPlan, Locations, RUN_KEY, RUN_NAME, SETUP_KEY, TRAY_EXE_NAME,
    UNINSTALL_KEY, plan_install, same_path,
};
use crate::setup_system::{Folder, RegistryValue, SetupSystem};
use crate::unlock::Outcome;

/// Version du format de la sortie JSON.
const OUTPUT_VERSION: u8 = 1;

/// Consigne rendue quand le client .NET est remplacé : l'installeur ne touche ni à son processus ni à ses fichiers.
const DOTNET_NOTICE: &str = "Quit the .NET VaultAgent client by hand if it is running; its files were not touched. `uninstall --restore-dotnet` puts its startup entry back.";

/// Sortie JSON de `install`, sans aucun secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallReport {
    version: u8,
    install_path: String,
    startup: bool,
    desktop_shortcut: bool,
    dotnet_replaced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<&'static str>,
}

/// Lit les dossiers du système utiles à l'installeur.
///
/// Paramètres : le système.
/// Retour : les dossiers, ou l'erreur du système.
///
/// # Errors
///
/// `Setup` si un dossier est illisible.
pub fn locations(system: &dyn SetupSystem) -> Result<Locations, ClientError> {
    Ok(Locations {
        local_app_data: system.folder(Folder::LocalAppData)?,
        start_menu: system.folder(Folder::StartMenu)?,
        desktop: system.folder(Folder::Desktop)?,
    })
}

/// Refuse `--startup` quand le client .NET démarre déjà seul et n'est pas remplacé.
///
/// Paramètres : le système et les choix.
/// Retour : `Ok`, ou `Usage` expliquant le conflit.
fn guard_startup(system: &dyn SetupSystem, options: InstallOptions) -> Result<(), ClientError> {
    if options.startup && !options.replace_dotnet && system.registry_get(RUN_KEY, DOTNET_RUN_NAME)?.is_some() {
        return Err(ClientError::Usage(
            "The .NET client already starts with Windows: two tray apps must not run together. Add --replace-dotnet to switch its startup entry to this app (it is saved and can be restored).".to_owned(),
        ));
    }
    Ok(())
}

/// Copie les deux exécutables (console et barre) dans le dossier d'installation, sauf ceux qui y sont déjà.
///
/// Paramètres : le système et le plan.
/// Retour : `Ok`, ou `Setup` (lien refusé, exécutable de barre absent, instance en cours, copie impossible).
fn deploy(system: &dyn SetupSystem, plan: &InstallPlan) -> Result<(), ClientError> {
    if system.is_link(&plan.target_dir) {
        return Err(ClientError::Setup(
            "The install folder is a link (reparse point): refused.".to_owned(),
        ));
    }
    let current = system.current_exe()?;
    let tray = current.with_file_name(TRAY_EXE_NAME);
    if !system.file_exists(&tray) {
        return Err(ClientError::Setup(format!(
            "{TRAY_EXE_NAME} must sit next to {}: it was not found, nothing was installed.",
            current.display()
        )));
    }
    system.create_dir_all(&plan.target_dir)?;
    copy_unless_installed(system, &tray, &plan.tray_exe)?;
    copy_unless_installed(system, &current, &plan.exe)
}

/// Copie un exécutable vers sa destination, sauf s'il y est déjà.
///
/// Paramètres : le système, la source et la destination.
/// Retour : `Ok`, ou l'erreur de copie.
fn copy_unless_installed(system: &dyn SetupSystem, from: &Path, to: &Path) -> Result<(), ClientError> {
    if same_path(from, to) {
        return Ok(());
    }
    system.copy_file(from, to)
}

/// Écrit l'entrée de désinstallation et les raccourcis du plan.
///
/// Paramètres : le système et le plan.
/// Retour : `Ok`, ou l'erreur du système.
fn register(system: &dyn SetupSystem, plan: &InstallPlan) -> Result<(), ClientError> {
    for (name, value) in &plan.uninstall_values {
        system.registry_set(UNINSTALL_KEY, name, value)?;
    }
    for shortcut in &plan.shortcuts {
        if let Some(folder) = shortcut.link.parent() {
            system.create_dir_all(folder)?;
        }
        system.write_shortcut(&shortcut.link, &plan.tray_exe, shortcut.arguments, &plan.target_dir)?;
    }
    Ok(())
}

/// Sauvegarde puis retire le démarrage automatique du client .NET, sans toucher à ses fichiers ni à son processus.
///
/// Paramètres : le système.
/// Retour : `Ok`, ou l'erreur du registre.
fn replace_dotnet(system: &dyn SetupSystem) -> Result<(), ClientError> {
    if let Some(command) = system.registry_get(RUN_KEY, DOTNET_RUN_NAME)? {
        system.registry_set(SETUP_KEY, BACKUP_NAME, &RegistryValue::Text(command))?;
        system.registry_delete_value(RUN_KEY, DOTNET_RUN_NAME)?;
    }
    Ok(())
}

/// Exécute `install` ; relancée, elle met à jour sans erreur.
///
/// Paramètres : le système et les arguments.
/// Retour : la sortie JSON versionnée.
///
/// # Errors
///
/// `Usage` pour `--startup` refusé, `Setup` pour un dossier lien, une instance en cours ou un échec du système.
pub fn run_install(system: &dyn SetupSystem, args: &InstallArgs) -> Result<Outcome, ClientError> {
    let options = InstallOptions {
        startup: args.startup,
        desktop: args.desktop,
        replace_dotnet: args.replace_dotnet,
    };
    let plan = plan_install(&locations(system)?, options, env!("CARGO_PKG_VERSION"));
    guard_startup(system, options)?;
    deploy(system, &plan)?;
    register(system, &plan)?;
    if options.replace_dotnet {
        replace_dotnet(system)?;
    }
    if options.startup {
        system.registry_set(RUN_KEY, RUN_NAME, &RegistryValue::Text(plan.run_command.clone()))?;
    }
    let report = InstallReport {
        version: OUTPUT_VERSION,
        install_path: plan.exe.display().to_string(),
        startup: system.registry_get(RUN_KEY, RUN_NAME)?.is_some(),
        desktop_shortcut: options.desktop,
        dotnet_replaced: options.replace_dotnet,
        notice: options.replace_dotnet.then_some(DOTNET_NOTICE),
    };
    let line =
        serde_json::to_string(&report).map_err(|_| ClientError::BadResponse("Output not encodable.".to_owned()))?;
    Ok(Outcome {
        line,
        exit: ExitCode::Success,
    })
}
