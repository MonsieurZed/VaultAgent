//! Arguments `clap` de `deposit` : fiche, origine, fichier cible et gabarits `nom=champ` des lignes à écrire.

use std::path::PathBuf;

use clap::Args;

use crate::error::ClientError;

/// Nombre maximal de lignes d'un dépôt.
const MAX_LINES: usize = 16;

/// Longueur maximale d'un nom de ligne.
const MAX_NAME: usize = 64;

/// Une ligne du fichier : son nom et le champ de la fiche qui en donne la valeur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepositLine {
    /// Nom écrit avant le `=` (lettres, chiffres, `_`, `.`, `-`).
    pub name: String,
    /// Champ de la fiche : `username`, `password` ou `totp`.
    pub field: String,
}

/// Arguments de `deposit`.
#[derive(Debug, Clone, Args)]
pub struct DepositArgs {
    /// Identifiant (UUID) de la fiche.
    #[arg(help = "Item id (UUID).")]
    pub item_id: String,
    /// Origine HTTPS exacte de la fiche.
    #[arg(help = "Exact HTTPS origin of the item, without path.")]
    pub origin: String,
    /// Fichier local qui reçoit les lignes.
    #[arg(
        long,
        value_name = "PATH",
        help = "File to write (replaced atomically, mode 0600, folder created 0700)."
    )]
    pub file: PathBuf,
    /// Gabarits `nom=champ`, dans l'ordre du fichier.
    #[arg(
        long = "line",
        value_name = "NAME=FIELD",
        required = true,
        value_parser = parse_line,
        help = "One line of the file: NAME=FIELD writes NAME=<value of FIELD> (username, password or totp); repeatable."
    )]
    pub lines: Vec<DepositLine>,
}

/// Indique si un caractère est admis dans un nom de ligne.
fn allowed(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-')
}

/// Lit un gabarit `nom=champ` de la ligne de commande.
///
/// Paramètres : le texte de l'option `--line`.
/// Retour : la ligne, ou un message d'usage si le nom est vide, trop long ou contient un caractère interdit.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
pub fn parse_line(text: &str) -> Result<DepositLine, String> {
    let (name, field) = text.split_once('=').ok_or_else(|| "expected NAME=FIELD".to_owned())?;
    if name.is_empty() || name.len() > MAX_NAME || !name.chars().all(allowed) {
        return Err(format!(
            "NAME must be 1 to {MAX_NAME} characters among letters, digits, '_', '.' and '-'"
        ));
    }
    Ok(DepositLine {
        name: name.to_owned(),
        field: field.to_owned(),
    })
}

/// Vérifie l'ensemble des lignes : au moins une, au plus `MAX_LINES`, noms distincts.
///
/// Paramètres : les lignes demandées.
/// Retour : rien si l'ensemble convient, sinon `Usage`.
///
/// # Errors
///
/// Les erreurs possibles sont celles décrites dans Retour.
pub fn check_lines(lines: &[DepositLine]) -> Result<(), ClientError> {
    if lines.is_empty() || lines.len() > MAX_LINES {
        return Err(ClientError::Usage(format!("Give 1 to {MAX_LINES} --line options.")));
    }
    let duplicate = lines
        .iter()
        .enumerate()
        .any(|(index, line)| lines[..index].iter().any(|earlier| earlier.name == line.name));
    if duplicate {
        return Err(ClientError::Usage("Each --line NAME must be unique.".to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ligne attendue.
    fn line(name: &str, field: &str) -> DepositLine {
        DepositLine {
            name: name.to_owned(),
            field: field.to_owned(),
        }
    }

    #[test]
    fn a_template_splits_at_the_first_equal_sign() {
        assert_eq!(parse_line("key=username").unwrap(), line("key", "username"));
        assert_eq!(
            parse_line("api.secret-2=password").unwrap(),
            line("api.secret-2", "password")
        );
        assert_eq!(parse_line("a=b=c").unwrap(), line("a", "b=c"));
    }

    #[test]
    fn bad_names_are_refused() {
        for text in ["username", "=password", "a b=password", "a\n=password", "é=totp"] {
            assert!(parse_line(text).is_err(), "{text:?}");
        }
        assert!(parse_line(&format!("{}=totp", "a".repeat(MAX_NAME + 1))).is_err());
    }

    #[test]
    fn line_sets_need_unique_names_and_a_bounded_count() {
        check_lines(&[line("key", "username"), line("secret", "password")]).unwrap();
        check_lines(&[line("a", "password"), line("b", "password")]).unwrap();
        assert_eq!(check_lines(&[]).unwrap_err().code(), "usage");
        let twice = [line("key", "username"), line("key", "password")];
        assert_eq!(check_lines(&twice).unwrap_err().code(), "usage");
        let many: Vec<_> = (0..=MAX_LINES)
            .map(|index| line(&format!("n{index}"), "totp"))
            .collect();
        assert!(check_lines(&many).is_err());
    }
}
