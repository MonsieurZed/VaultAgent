//! Tests de `install` avec le faux système : installation, idempotence, garde-fous, sortie JSON.

#[cfg(test)]
mod cases {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use crate::error::ClientError;
    use crate::fake_setup::FakeSetup;
    use crate::install::run_install;
    use crate::setup_args::InstallArgs;
    use crate::setup_plan::{BACKUP_NAME, DOTNET_RUN_NAME, RUN_KEY, RUN_NAME, SETUP_KEY, UNINSTALL_KEY, install_dir};
    use crate::setup_system::LOCKED_MESSAGE;

    /// Arguments d'installation de test.
    fn args(startup: bool, desktop: bool, replace_dotnet: bool) -> InstallArgs {
        InstallArgs {
            startup,
            desktop,
            replace_dotnet,
        }
    }

    /// Dossier d'installation du faux système.
    fn target() -> PathBuf {
        install_dir(&PathBuf::from("local"))
    }

    /// Analyse la sortie JSON d'une installation réussie.
    fn json_of(system: &FakeSetup, install: &InstallArgs) -> serde_json::Value {
        let outcome = run_install(system, install).unwrap();
        serde_json::from_str(&outcome.line).unwrap()
    }

    #[test]
    fn simple_install_copies_both_executables_and_targets_the_tray_one_in_the_start_menu() {
        let system = FakeSetup::new();
        let report = json_of(&system, &args(false, false, false));
        let exe = target().join("vaultagent.exe");
        let state = system.state.borrow();
        let tray = target().join("vaultagent-tray.exe");
        assert_eq!(state.files.get(&exe).map(String::as_str), Some("binary"));
        assert_eq!(state.files.get(&tray).map(String::as_str), Some("tray-binary"));
        assert_eq!(state.shortcuts.len(), 1);
        assert_eq!(
            state.shortcuts.get(&PathBuf::from("menu").join("VaultAgent.lnk")),
            Some(&tray.display().to_string())
        );
        drop(state);
        assert_eq!(system.text(UNINSTALL_KEY, "DisplayName").as_deref(), Some("VaultAgent"));
        let expected = format!("\"{}\" uninstall", exe.display());
        assert_eq!(
            system.text(UNINSTALL_KEY, "UninstallString").as_deref(),
            Some(expected.as_str())
        );
        assert!(system.text(RUN_KEY, RUN_NAME).is_none());
        assert_eq!(report["startup"], false);
        assert!(report["installPath"].as_str().unwrap().ends_with("vaultagent.exe"));
    }

    #[test]
    fn startup_and_desktop_options_are_applied() {
        let system = FakeSetup::new();
        let report = json_of(&system, &args(true, true, false));
        let tray = target().join("vaultagent-tray.exe");
        assert_eq!(system.text(RUN_KEY, RUN_NAME), Some(format!("\"{}\"", tray.display())));
        let state = system.state.borrow();
        assert_eq!(state.shortcuts.len(), 2);
        assert!(state.shortcuts.values().all(|line| *line == tray.display().to_string()));
        drop(state);
        assert_eq!(report["startup"], true);
        assert_eq!(report["desktopShortcut"], true);
    }

    #[test]
    fn install_is_idempotent() {
        let system = FakeSetup::new();
        let first = json_of(&system, &args(true, true, false));
        let registry_after_first = system.state.borrow().registry.clone();
        let second = json_of(&system, &args(true, true, false));
        assert_eq!(first, second);
        assert_eq!(system.state.borrow().registry, registry_after_first);
        assert_eq!(system.state.borrow().shortcuts.len(), 2);
    }

    #[test]
    fn reinstalling_from_the_installed_binary_skips_the_copy() {
        let mut system = FakeSetup::new();
        let exe = target().join("vaultagent.exe");
        system.exe = exe.clone();
        system
            .state
            .borrow_mut()
            .files
            .insert(target().join("vaultagent-tray.exe"), "tray-binary".to_owned());
        system.state.borrow_mut().copy_locked = true;
        assert!(run_install(&system, &args(false, false, false)).is_ok());
    }

    #[test]
    fn a_missing_tray_binary_next_to_the_executable_is_refused_before_any_write() {
        let system = FakeSetup::new();
        system
            .state
            .borrow_mut()
            .files
            .remove(&PathBuf::from("src/vaultagent-tray.exe"));
        let error = run_install(&system, &args(true, true, false)).unwrap_err();
        assert!(matches!(error, ClientError::Setup(ref text) if text.contains("vaultagent-tray.exe")));
        let state = system.state.borrow();
        assert!(state.registry.is_empty() && state.shortcuts.is_empty());
        assert!(state.dirs.is_empty());
        assert!(!state.files.contains_key(&target().join("vaultagent.exe")));
    }

    #[test]
    fn reinstalling_replaces_an_old_shortcut_that_ran_the_console_binary() {
        let system = FakeSetup::new();
        let old = target().join("vaultagent.exe");
        let link = PathBuf::from("menu").join("VaultAgent.lnk");
        system
            .state
            .borrow_mut()
            .shortcuts
            .insert(link.clone(), format!("{} tray", old.display()));
        run_install(&system, &args(false, false, false)).unwrap();
        let tray = target().join("vaultagent-tray.exe");
        assert_eq!(
            system.state.borrow().shortcuts.get(&link),
            Some(&tray.display().to_string())
        );
    }

    #[test]
    fn startup_is_refused_when_the_dotnet_client_starts_with_windows() {
        let system = FakeSetup::new();
        system.put_text(RUN_KEY, DOTNET_RUN_NAME, "\"dotnet.exe\" tray");
        let error = run_install(&system, &args(true, false, false)).unwrap_err();
        assert!(matches!(error, ClientError::Usage(ref text) if text.contains("--replace-dotnet")));
        assert!(
            !system
                .state
                .borrow()
                .files
                .contains_key(&target().join("vaultagent.exe"))
        );
        assert!(system.text(RUN_KEY, RUN_NAME).is_none());
        assert!(system.text(RUN_KEY, DOTNET_RUN_NAME).is_some());
    }

    #[test]
    fn replace_dotnet_saves_then_removes_its_run_value() {
        let system = FakeSetup::new();
        system.put_text(RUN_KEY, DOTNET_RUN_NAME, "\"dotnet.exe\" tray");
        let report = json_of(&system, &args(true, false, true));
        assert_eq!(
            system.text(SETUP_KEY, BACKUP_NAME).as_deref(),
            Some("\"dotnet.exe\" tray")
        );
        assert!(system.text(RUN_KEY, DOTNET_RUN_NAME).is_none());
        assert!(system.text(RUN_KEY, RUN_NAME).is_some());
        assert_eq!(report["dotnetReplaced"], true);
        assert!(report["notice"].as_str().unwrap().contains("by hand"));
        assert_eq!(system.state.borrow().spawned.len(), 0);
    }

    #[test]
    fn replace_dotnet_again_keeps_the_first_backup() {
        let system = FakeSetup::new();
        system.put_text(RUN_KEY, DOTNET_RUN_NAME, "first");
        json_of(&system, &args(false, false, true));
        json_of(&system, &args(false, false, true));
        assert_eq!(system.text(SETUP_KEY, BACKUP_NAME).as_deref(), Some("first"));
    }

    #[test]
    fn a_link_as_install_folder_is_refused_before_any_write() {
        let system = FakeSetup::new();
        system.state.borrow_mut().links.insert(target());
        let error = run_install(&system, &args(true, true, false)).unwrap_err();
        assert!(matches!(error, ClientError::Setup(ref text) if text.contains("link")));
        let state = system.state.borrow();
        assert!(state.registry.is_empty() && state.shortcuts.is_empty());
        assert!(state.dirs.is_empty());
    }

    #[test]
    fn a_running_instance_gives_the_quit_instruction_and_changes_nothing() {
        let system = FakeSetup::new();
        system.state.borrow_mut().copy_locked = true;
        let error = run_install(&system, &args(true, false, false)).unwrap_err();
        assert_eq!(error, ClientError::Setup(LOCKED_MESSAGE.to_owned()));
        assert!(system.state.borrow().registry.is_empty());
    }

    #[test]
    fn output_has_only_the_planned_fields() {
        let plain = FakeSetup::new();
        let fields =
            |value: &serde_json::Value| -> BTreeSet<String> { value.as_object().unwrap().keys().cloned().collect() };
        let expected: BTreeSet<String> = ["version", "installPath", "startup", "desktopShortcut", "dotnetReplaced"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        assert_eq!(fields(&json_of(&plain, &args(false, false, false))), expected);
        let replaced = FakeSetup::new();
        let mut with_notice = expected;
        with_notice.insert("notice".to_owned());
        assert_eq!(fields(&json_of(&replaced, &args(false, false, true))), with_notice);
    }
}
