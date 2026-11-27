//! Arguments des commandes `install` et `uninstall`.

use std::path::PathBuf;

use clap::Args;

/// Arguments de `install`.
#[derive(Debug, Clone, Args)]
pub struct InstallArgs {
    /// Démarre l'application de barre à l'ouverture de session.
    #[arg(long, help = "Start the tray app at sign-in (Run key).")]
    pub startup: bool,
    /// Ajoute un raccourci sur le Bureau.
    #[arg(long, help = "Also create a Desktop shortcut.")]
    pub desktop: bool,
    /// Remplace le démarrage automatique du client .NET.
    #[arg(
        long,
        help = "Replace the .NET client's startup entry (saved so uninstall can restore it)."
    )]
    pub replace_dotnet: bool,
}

/// Arguments de `uninstall`.
#[derive(Debug, Clone, Args)]
pub struct UninstallArgs {
    /// Remet le démarrage automatique du client .NET sauvegardé par `install --replace-dotnet`.
    #[arg(long, help = "Put back the .NET client's startup entry saved by install.")]
    pub restore_dotnet: bool,
    /// Suppression des fichiers par la copie temporaire ; réservé à `uninstall`.
    #[arg(long, hide = true, value_name = "DIR")]
    pub finish: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::cli::{Cli, Command};

    /// Analyse une ligne de commande de test.
    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("vaultagent").chain(args.iter().copied()))
    }

    #[test]
    fn install_flags_default_to_false() {
        let cli = parse(&["install"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Install(ref args) if !args.startup && !args.desktop && !args.replace_dotnet
        ));
    }

    #[test]
    fn install_flags_are_read() {
        let cli = parse(&["install", "--startup", "--desktop", "--replace-dotnet"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Install(ref args) if args.startup && args.desktop && args.replace_dotnet
        ));
        assert!(cli.command.read().is_none() && cli.command.write().is_none());
    }

    #[test]
    fn uninstall_flags_and_hidden_finish() {
        let plain = parse(&["uninstall"]).unwrap();
        assert!(matches!(
            plain.command,
            Command::Uninstall(ref args) if !args.restore_dotnet && args.finish.is_none()
        ));
        let full = parse(&["uninstall", "--restore-dotnet", "--finish", "somewhere"]).unwrap();
        assert!(matches!(
            full.command,
            Command::Uninstall(ref args)
                if args.restore_dotnet && args.finish.as_deref() == Some(std::path::Path::new("somewhere"))
        ));
    }

    #[test]
    fn unknown_install_option_is_refused() {
        assert!(parse(&["install", "--everywhere"]).is_err());
        assert!(parse(&["uninstall", "--finish"]).is_err());
    }
}
