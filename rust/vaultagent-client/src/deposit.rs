//! Commande `deposit` : écrit des champs d'une fiche dans un fichier local privé, sans jamais afficher de valeur.

use std::fs;
use std::path::Path;

use serde::Serialize;
use vaultagent_core::{RsaPrivateKey, SystemEntropy, generate_rsa};
use zeroize::Zeroizing;

use crate::config::ClientConfig;
use crate::deposit_args::{DepositArgs, check_lines};
use crate::error::ClientError;
use crate::fill::fill_with_key;
use crate::private_file::{is_private, write_private_atomic};
use crate::seal::check_target;
use crate::transport::Transport;

/// Taille du module de la clé éphémère, en bits.
const KEY_BITS: usize = 2048;

/// Compte rendu d'un dépôt ; il ne porte jamais de valeur.
#[derive(Serialize)]
struct DepositReport<'a> {
    deposited: bool,
    file: &'a str,
    lines: usize,
}

/// Refuse une cible existante qui n'est pas un fichier ordinaire privé de l'utilisateur courant.
///
/// Paramètres : le chemin du fichier à écrire.
/// Retour : `Ok` si la cible est absente ou privée ; `Usage` pour un lien, un dossier, un fichier lisible par
/// d'autres ou appartenant à un autre utilisateur (contrôle de permissions sous Unix seulement).
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
fn check_destination(path: &Path) -> Result<(), ClientError> {
    let Ok(details) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !details.file_type().is_file() {
        return Err(ClientError::Usage(
            "The --file target exists and is not a regular file; nothing was written.".to_owned(),
        ));
    }
    if is_private(&details) {
        Ok(())
    } else {
        Err(ClientError::Usage(
            "The --file target exists but is not private (mode 0600, owned by you); nothing was written.".to_owned(),
        ))
    }
}

/// Ajoute `nom=valeur` au contenu, après avoir refusé une valeur vide ou porteuse d'un caractère de contrôle.
///
/// Paramètres : le contenu en cours, le nom de ligne, le champ (pour le message) et la valeur en clair.
/// Retour : `Ok`, ou `Usage` qui nomme le champ sans jamais citer la valeur.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
fn append_line(content: &mut Zeroizing<String>, name: &str, field: &str, value: &str) -> Result<(), ClientError> {
    if value.is_empty() {
        return Err(ClientError::Usage(format!(
            "Field {field} is empty in the item; nothing was written."
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(ClientError::Usage(format!(
            "Field {field} holds a line break or control character; nothing was written."
        )));
    }
    content.push_str(name);
    content.push('=');
    content.push_str(value);
    content.push('\n');
    Ok(())
}

/// Valide tout le dépôt sans réseau : lignes, cible de chaque champ, fichier de destination.
///
/// Paramètres : le coffre choisi et les arguments.
/// Retour : rien si tout convient, sinon `Usage`.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
fn validate(vault: Option<&str>, args: &DepositArgs) -> Result<(), ClientError> {
    check_lines(&args.lines)?;
    for line in &args.lines {
        check_target(vault, &args.item_id, &line.field, &args.origin)?;
    }
    check_destination(&args.file)
}

/// Exécute `deposit` avec une clé privée fournie : valide tout, demande chaque champ, puis écrit le fichier une fois.
///
/// Paramètres : le transport, la configuration, le coffre choisi, les arguments, la clé RSA éphémère.
/// Retour : `{"deposited":true,"file":…,"lines":N}` ; rien n'est écrit si une étape échoue.
///
/// # Errors
///
/// `Usage` pour un argument, une cible ou une valeur refusés ; l'erreur classée du serveur ; `BadResponse` si une
/// enveloppe est illisible ; `Config` si l'écriture du fichier échoue.
pub fn deposit_with_key(
    transport: &dyn Transport,
    config: &ClientConfig,
    vault: Option<&str>,
    args: &DepositArgs,
    key: &RsaPrivateKey,
) -> Result<String, ClientError> {
    validate(vault, args)?;
    let mut content = Zeroizing::new(String::new());
    for line in &args.lines {
        let target = (args.item_id.as_str(), line.field.as_str(), args.origin.as_str());
        fill_with_key(transport, config, vault, target, key, |value| {
            append_line(&mut content, &line.name, &line.field, value)
        })?;
    }
    write_private_atomic(&args.file, content.as_bytes())?;
    let file = args.file.to_string_lossy();
    let report = DepositReport {
        deposited: true,
        file: &file,
        lines: args.lines.len(),
    };
    serde_json::to_string(&report).map_err(|_| ClientError::BadResponse("Output not encodable.".to_owned()))
}

/// Exécute `deposit` : génère une clé RSA 2048 éphémère puis délègue à `deposit_with_key`.
///
/// Paramètres : le transport, la configuration, le coffre choisi et les arguments.
/// Retour : la ligne de compte rendu, sans valeur.
///
/// # Errors
///
/// Les erreurs possibles sont celles de `deposit_with_key`.
pub fn run_deposit(
    transport: &dyn Transport,
    config: &ClientConfig,
    vault: Option<&str>,
    args: &DepositArgs,
) -> Result<String, ClientError> {
    validate(vault, args)?;
    let key = generate_rsa(KEY_BITS, &mut SystemEntropy)
        .map_err(|_| ClientError::BadResponse("Envelope key could not be generated.".to_owned()))?;
    deposit_with_key(transport, config, vault, args, &key)
}
