//! Tests de `uninstall` avec le faux système : retrait, retour au .NET, copie temporaire, validation de `--finish`.

#[cfg(test)]
mod cases {
    use std::path::PathBuf;

    use crate::error::ClientError;
    use crate::fake_setup::FakeSetup;
    use crate::install::run_install;
    use crate::setup_args::{InstallArgs, UninstallArgs};
    use crate::setup_plan::{BACKUP_NAME, DOTNET_RUN_NAME, RUN_KEY, RUN_NAME, SETUP_KEY, UNINSTALL_KEY, install_dir};
    use crate::setup_system::LOCKED_MESSAGE;
    use crate::uninstall::run_uninstall;

    /// Dossier d'installation du faux système.
    fn target() -> PathBuf {
        install_dir(&PathBuf::from("local"))
    }

    /// Installe avec démarrage, Bureau et remplacement du .NET, depuis un exécutable hors du dossier d'installation.
    fn installed_system() -> FakeSetup {
        let system = FakeSetup::new();
        system.put_text(RUN_KEY, DOTNET_RUN_NAME, "\"dotnet.exe\" tray");
        let install = InstallArgs {
            startup: true,
            desktop: true,
            replace_dotnet: true,
        };
        run_install(&system, &install).unwrap();
        system
    }

    /// Arguments de désinstallation de test.
    fn args(restore_dotnet: bool, finish: Option<PathBuf>) -> UninstallArgs {
        UninstallArgs { restore_dotnet, finish }
    }

    /// Analyse la sortie JSON d'une désinstallation réussie.
    fn json_of(system: &FakeSetup, uninstall: &UninstallArgs) -> serde_json::Value {
        serde_json::from_str(&run_uninstall(system, uninstall).unwrap().line).unwrap()
    }

    #[test]
    fn uninstall_removes_registration_shortcuts_and_files() {
        let system = installed_system();
        let report = json_of(&system, &args(false, None));
        assert!(system.text(RUN_KEY, RUN_NAME).is_none());
        assert!(system.text(UNINSTALL_KEY, "DisplayName").is_none());
        let state = system.state.borrow();
        assert!(state.shortcuts.is_empty());
        assert!(!state.dirs.contains(&target()));
        assert!(!state.files.contains_key(&target().join("vaultagent.exe")));
        drop(state);
        assert_eq!(report["files"], "removed");
        assert_eq!(report["dataKept"], true);
        assert!(report["notice"].as_str().unwrap().contains("kept"));
    }

    #[test]
    fn without_restore_the_dotnet_run_value_stays_absent_and_the_backup_stays() {
        let system = installed_system();
        let report = json_of(&system, &args(false, None));
        assert!(system.text(RUN_KEY, DOTNET_RUN_NAME).is_none());
        assert!(system.text(SETUP_KEY, BACKUP_NAME).is_some());
        assert_eq!(report["dotnetRestored"], false);
    }

    #[test]
    fn restore_dotnet_puts_the_run_value_back_and_clears_the_backup() {
        let system = installed_system();
        let report = json_of(&system, &args(true, None));
        assert_eq!(
            system.text(RUN_KEY, DOTNET_RUN_NAME).as_deref(),
            Some("\"dotnet.exe\" tray")
        );
        assert!(system.text(SETUP_KEY, BACKUP_NAME).is_none());
        assert_eq!(report["dotnetRestored"], true);
    }

    #[test]
    fn restore_dotnet_without_backup_restores_nothing() {
        let system = FakeSetup::new();
        let report = json_of(&system, &args(true, None));
        assert_eq!(report["dotnetRestored"], false);
        assert_eq!(report["files"], "absent");
        assert!(system.text(RUN_KEY, DOTNET_RUN_NAME).is_none());
    }

    #[test]
    fn installed_binary_hands_the_removal_to_a_temporary_copy() {
        let mut system = installed_system();
        let exe = target().join("vaultagent.exe");
        system.exe = exe;
        let report = json_of(&system, &args(false, None));
        assert_eq!(report["files"], "scheduled");
        let state = system.state.borrow();
        assert!(state.dirs.contains(&target()));
        let (program, arguments) = state.spawned.first().unwrap();
        assert!(program.starts_with("temp"));
        assert_eq!(
            arguments,
            &[
                "uninstall".to_owned(),
                "--finish".to_owned(),
                target().display().to_string()
            ]
        );
        drop(state);
        assert!(system.text(UNINSTALL_KEY, "DisplayName").is_none());
    }

    #[test]
    fn the_installed_tray_binary_also_hands_the_removal_to_a_temporary_copy() {
        let mut system = installed_system();
        system.exe = target().join("vaultagent-tray.exe");
        let report = json_of(&system, &args(false, None));
        assert_eq!(report["files"], "scheduled");
        let state = system.state.borrow();
        assert!(state.dirs.contains(&target()));
        assert_eq!(state.spawned.len(), 1);
    }

    #[test]
    fn uninstall_removes_both_installed_executables() {
        let system = installed_system();
        assert!(
            system
                .state
                .borrow()
                .files
                .contains_key(&target().join("vaultagent-tray.exe"))
        );
        json_of(&system, &args(false, None));
        assert!(
            !system
                .state
                .borrow()
                .files
                .contains_key(&target().join("vaultagent-tray.exe"))
        );
    }

    #[test]
    fn finish_removes_exactly_the_install_folder_after_retries() {
        let system = installed_system();
        system.state.borrow_mut().locked_removals = 3;
        let report = json_of(&system, &args(false, Some(target())));
        assert_eq!(report["files"], "removed");
        assert_eq!(system.state.borrow().pauses.len(), 3);
        assert!(!system.state.borrow().dirs.contains(&target()));
    }

    #[test]
    fn finish_gives_up_after_the_last_attempt() {
        let system = installed_system();
        system.state.borrow_mut().locked_removals = 50;
        let error = run_uninstall(&system, &args(false, Some(target()))).unwrap_err();
        assert_eq!(error, ClientError::Setup(LOCKED_MESSAGE.to_owned()));
        assert_eq!(system.state.borrow().pauses.len(), 9);
    }

    #[test]
    fn finish_refuses_any_other_path_and_removes_nothing() {
        let system = installed_system();
        for other in [
            "local",
            "local/Programs",
            "local/Programs/VaultAgentClient",
            "local/Programs/VaultAgent/..",
        ] {
            let error = run_uninstall(&system, &args(false, Some(PathBuf::from(other)))).unwrap_err();
            assert!(
                matches!(error, ClientError::Usage(ref text) if text.contains("Refused")),
                "{other}"
            );
        }
        assert!(system.state.borrow().dirs.contains(&target()));
        assert!(system.text(UNINSTALL_KEY, "DisplayName").is_some());
    }

    #[test]
    fn finish_refuses_an_install_folder_that_is_a_link() {
        let system = installed_system();
        system.state.borrow_mut().links.insert(target());
        let error = run_uninstall(&system, &args(false, Some(target()))).unwrap_err();
        assert!(matches!(error, ClientError::Setup(ref text) if text.contains("link")));
        assert!(system.state.borrow().dirs.contains(&target()));
    }

    #[test]
    fn uninstall_refuses_a_link_before_touching_the_registry() {
        let system = installed_system();
        system.state.borrow_mut().links.insert(target());
        assert!(run_uninstall(&system, &args(false, None)).is_err());
        assert!(system.text(UNINSTALL_KEY, "DisplayName").is_some());
    }

    #[test]
    fn a_locked_folder_keeps_the_registration_so_the_command_can_be_run_again() {
        let system = installed_system();
        system.state.borrow_mut().locked_removals = 1;
        assert!(run_uninstall(&system, &args(false, None)).is_err());
        assert!(system.text(UNINSTALL_KEY, "DisplayName").is_some());
        assert!(run_uninstall(&system, &args(false, None)).is_ok());
    }
}
