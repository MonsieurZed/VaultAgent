//! Binaire `vaultagent-tray` : l'application de barre sans fenêtre de console, lancée par les raccourcis et par le
//! démarrage automatique. La CLI `vaultagent` reste un binaire console pour ses sorties JSON.

#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

/// Point d'entrée Windows : lance directement l'application de barre, sans argument.
#[cfg(windows)]
fn main() -> std::process::ExitCode {
    vaultagent_client::tray_launch::launch_tray(None)
}

/// Point d'entrée des autres systèmes : l'application de barre n'y existe pas, code d'usage.
#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    use std::io::Write;

    let usage = vaultagent_client::error::ClientError::Usage("The tray app is available on Windows only.".to_owned());
    writeln!(std::io::stderr(), "{}", usage.error_line()).unwrap_or_default();
    std::process::ExitCode::from(usage.exit_code().code())
}
