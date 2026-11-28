//! Commande `uninstall` : retrait du démarrage automatique, de l'entrée de désinstallation et des raccourcis, retour
//! facultatif au client .NET, puis suppression du dossier d'installation (par une copie temporaire si l'exécutable
//! courant est l'exécutable installé). `%LOCALAPPDATA%\VaultAgent` n'est jamais touché.

use std::path::Path;

use serde::Serialize;

use crate::error::ClientError;
use crate::exit_code::ExitCode;
use crate::install::locations;
use crate::setup_args::UninstallArgs;
use crate::setup_plan::{
    BACKUP_NAME, DOTNET_RUN_NAME, InstallOptions, InstallPlan, Locations, RUN_KEY, RUN_NAME, SETUP_KEY, UNINSTALL_KEY,
    plan_install, same_path, shortcut_paths,
};
use crate::setup_system::{RegistryValue, SetupSystem};
use crate::unlock::Outcome;

/// Version du format de la sortie JSON.
const OUTPUT_VERSION: u8 = 1;

/// Nombre d'essais de suppression du dossier par la copie temporaire.
const FINISH_ATTEMPTS: u32 = 10;

/// Attente entre deux essais, en millisecondes.
const FINISH_PAUSE_MS: u64 = 300;

/// Sous-dossier temporaire de la copie qui supprime le dossier d'installation.
const TEMP_FOLDER: &str = "vaultagent-uninstall";

/// Consigne finale : les données du client ne sont pas retirées.
const DATA_NOTICE: &str =
    "Settings and keys in %LOCALAPPDATA%\\VaultAgent are kept; revoke the client on the server to cut its access.";

/// Sort de la suppression des fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Removal {
    Absent,
    Direct,
    Scheduled,
}

impl Removal {
    /// Mot rendu dans la sortie JSON.
    fn word(self, finished: bool) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Direct => "removed",
            Self::Scheduled if finished => "removed",
            Self::Scheduled => "scheduled",
        }
    }
}

/// Sortie JSON de `uninstall`, sans aucun secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UninstallReport {
    version: u8,
    uninstalled: bool,
    files: &'static str,
    dotnet_restored: bool,
    data_kept: bool,
    notice: &'static str,
}

/// Enveloppe un rapport en ligne JSON de succès.
///
/// Paramètres : le rapport.
/// Retour : la sortie, ou `BadResponse` si l'encodage échoue.
fn outcome(report: &UninstallReport) -> Result<Outcome, ClientError> {
    let line =
        serde_json::to_string(report).map_err(|_| ClientError::BadResponse("Output not encodable.".to_owned()))?;
    Ok(Outcome {
        line,
        exit: ExitCode::Success,
    })
}

/// Refuse un dossier d'installation qui est un lien.
///
/// Paramètres : le système et le dossier.
/// Retour : `Ok`, ou `Setup`.
fn refuse_link(system: &dyn SetupSystem, dir: &Path) -> Result<(), ClientError> {
    if system.is_link(dir) {
        return Err(ClientError::Setup(
            "The install folder is a link (reparse point): refused.".to_owned(),
        ));
    }
    Ok(())
}

/// Retire le démarrage automatique, l'entrée de désinstallation et les raccourcis.
///
/// Paramètres : le système et les dossiers.
/// Retour : `Ok`, ou l'erreur du système.
fn remove_registration(system: &dyn SetupSystem, locations: &Locations) -> Result<(), ClientError> {
    system.registry_delete_value(RUN_KEY, RUN_NAME)?;
    system.registry_delete_key(UNINSTALL_KEY)?;
    for link in shortcut_paths(locations) {
        system.remove_file(&link)?;
    }
    Ok(())
}

/// Remet le démarrage automatique du client .NET sauvegardé, puis efface la sauvegarde.
///
/// Paramètres : le système.
/// Retour : `true` si une sauvegarde existait et a été remise.
fn restore_dotnet(system: &dyn SetupSystem) -> Result<bool, ClientError> {
    let Some(command) = system.registry_get(SETUP_KEY, BACKUP_NAME)? else {
        return Ok(false);
    };
    system.registry_set(RUN_KEY, DOTNET_RUN_NAME, &RegistryValue::Text(command))?;
    system.registry_delete_value(SETUP_KEY, BACKUP_NAME)?;
    Ok(true)
}

/// Choisit comment supprimer le dossier d'installation.
///
/// Paramètres : le système et le plan.
/// Retour : absent, direct, ou différé par copie temporaire ; `Setup` si le dossier est un lien.
fn removal_for(system: &dyn SetupSystem, plan: &InstallPlan) -> Result<Removal, ClientError> {
    if !system.dir_exists(&plan.target_dir) {
        return Ok(Removal::Absent);
    }
    refuse_link(system, &plan.target_dir)?;
    let current = system.current_exe()?;
    if same_path(&current, &plan.exe) || same_path(&current, &plan.tray_exe) {
        Ok(Removal::Scheduled)
    } else {
        Ok(Removal::Direct)
    }
}

/// Copie l'exécutable console installé dans le dossier temporaire et lui confie la suppression du dossier d'installation.
///
/// Paramètres : le système et le plan.
/// Retour : `Ok` une fois la copie lancée, ou l'erreur du système.
fn schedule_removal(system: &dyn SetupSystem, plan: &InstallPlan) -> Result<(), ClientError> {
    let folder = system.temp_dir().join(TEMP_FOLDER);
    system.create_dir_all(&folder)?;
    let copy = folder.join("vaultagent.exe");
    system.copy_file(&plan.exe, &copy)?;
    let arguments = vec![
        "uninstall".to_owned(),
        "--finish".to_owned(),
        plan.target_dir.display().to_string(),
    ];
    system.spawn_detached(&copy, &arguments)
}

/// Supprime le dossier d'installation en réessayant tant que l'ancien processus le tient.
///
/// Paramètres : le système et le dossier.
/// Retour : `Ok`, ou la dernière erreur après les essais.
fn remove_with_retries(system: &dyn SetupSystem, dir: &Path) -> Result<(), ClientError> {
    let mut attempt = 1;
    loop {
        match system.remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(error) if attempt >= FINISH_ATTEMPTS => return Err(error),
            Err(_) => {
                attempt += 1;
                system.pause(FINISH_PAUSE_MS);
            }
        }
    }
}

/// Fin de la désinstallation, lancée dans la copie temporaire : valide le dossier puis le supprime.
///
/// Paramètres : le système, le plan et le dossier reçu en argument.
/// Retour : la sortie JSON, `Usage` si le dossier n'est pas exactement le dossier d'installation.
fn finish(system: &dyn SetupSystem, plan: &InstallPlan, dir: &Path) -> Result<Outcome, ClientError> {
    if !same_path(dir, &plan.target_dir) {
        return Err(ClientError::Usage(
            "Refused: --finish only accepts the install folder of this user.".to_owned(),
        ));
    }
    refuse_link(system, dir)?;
    remove_with_retries(system, dir)?;
    outcome(&UninstallReport {
        version: OUTPUT_VERSION,
        uninstalled: true,
        files: Removal::Scheduled.word(true),
        dotnet_restored: false,
        data_kept: true,
        notice: DATA_NOTICE,
    })
}

/// Exécute `uninstall`.
///
/// Paramètres : le système et les arguments.
/// Retour : la sortie JSON versionnée.
///
/// # Errors
///
/// `Usage` pour un `--finish` hors du dossier d'installation, `Setup` pour un dossier lien, un fichier verrouillé
/// ou un échec du système.
pub fn run_uninstall(system: &dyn SetupSystem, args: &UninstallArgs) -> Result<Outcome, ClientError> {
    let locations = locations(system)?;
    let options = InstallOptions {
        startup: false,
        desktop: false,
        replace_dotnet: false,
    };
    let plan = plan_install(&locations, options, env!("CARGO_PKG_VERSION"));
    if let Some(dir) = &args.finish {
        return finish(system, &plan, dir);
    }
    let removal = removal_for(system, &plan)?;
    if removal == Removal::Direct {
        system.remove_dir_all(&plan.target_dir)?;
    }
    remove_registration(system, &locations)?;
    let restored = args.restore_dotnet && restore_dotnet(system)?;
    if removal == Removal::Scheduled {
        schedule_removal(system, &plan)?;
    }
    outcome(&UninstallReport {
        version: OUTPUT_VERSION,
        uninstalled: true,
        files: removal.word(false),
        dotnet_restored: restored,
        data_kept: true,
        notice: DATA_NOTICE,
    })
}
