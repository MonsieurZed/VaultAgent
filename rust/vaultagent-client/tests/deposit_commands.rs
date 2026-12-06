//! Commande `deposit` contre un faux serveur qui scelle une sentinelle par champ : fichier écrit, refus, sorties.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use clap::Parser;
use common::{TempDir, execute};
use serde_json::Value;
use vaultagent_client::cli::{Cli, Command};
use vaultagent_client::config::ClientConfig;
use vaultagent_client::deposit::deposit_with_key;
use vaultagent_client::deposit_args::{DepositArgs, parse_line};
use vaultagent_client::error::ClientError;
use vaultagent_client::exit_code::ExitCode;
use vaultagent_client::fake_transport::FakeTransport;
use vaultagent_client::server_address::ServerAddress;
use vaultagent_client::token::Token;
use vaultagent_client::transport::{Response, Transport, TransportError};
use vaultagent_core::{RsaPrivateKey, SystemEntropy, generate_rsa, seal};

const USER: &str = "SENTINEL-user-not-a-secret-4242";
const PASS: &str = "SENTINEL-pass-not-a-secret-4242";
const ITEM: &str = "0000000a-0000-4000-8000-00000000000c";
const ORIGIN: &str = "https://example.test";

/// Clé privée de test, générée une seule fois pour tout le fichier.
fn shared_key() -> &'static RsaPrivateKey {
    static KEY: OnceLock<RsaPrivateKey> = OnceLock::new();
    KEY.get_or_init(|| generate_rsa(2048, &mut SystemEntropy).unwrap())
}

/// Faux serveur : scelle la valeur prévue pour le champ demandé, ou échoue à partir d'une requête donnée.
struct Sealing {
    values: Vec<(&'static str, String)>,
    fail_from: usize,
    fields: Rc<RefCell<Vec<String>>>,
}

impl Sealing {
    /// Serveur qui rend `USER` pour `username` et `PASS` pour `password`.
    fn new() -> Self {
        Self::with(vec![("username", USER.to_owned()), ("password", PASS.to_owned())])
    }

    /// Serveur aux valeurs données.
    fn with(values: Vec<(&'static str, String)>) -> Self {
        Self {
            values,
            fail_from: usize::MAX,
            fields: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Nombre de requêtes reçues.
    fn requests(&self) -> usize {
        self.fields.borrow().len()
    }
}

impl Transport for Sealing {
    /// Note le champ, puis scelle sa valeur pour la clé reçue ou rend un refus `locked`.
    fn post(&self, _: &str, _: Option<&str>, body: &[u8], _: Duration) -> Result<Response, TransportError> {
        let request: Value = serde_json::from_slice(body).unwrap();
        let field = request["field"].as_str().unwrap().to_owned();
        self.fields.borrow_mut().push(field.clone());
        if self.requests() > self.fail_from {
            return Ok(Response {
                status: 423,
                body: b"{\"error\":\"locked\"}".to_vec(),
            });
        }
        let value = &self.values.iter().find(|(name, _)| *name == field).unwrap().1;
        let envelope = seal(
            value.as_bytes(),
            request["publicKey"].as_str().unwrap(),
            &mut SystemEntropy,
        )
        .unwrap();
        Ok(Response {
            status: 200,
            body: serde_json::to_vec(&envelope).unwrap(),
        })
    }
}

/// Configuration factice complète.
fn config() -> ClientConfig {
    ClientConfig {
        server: ServerAddress::parse("https://vault.example.test").unwrap(),
        token: Token::parse(&common::token()).unwrap(),
    }
}

/// Arguments de `deposit` vers un fichier, avec les gabarits donnés.
fn args(file: &Path, lines: &[&str]) -> DepositArgs {
    DepositArgs {
        item_id: ITEM.to_owned(),
        origin: ORIGIN.to_owned(),
        file: file.to_path_buf(),
        lines: lines.iter().map(|text| parse_line(text).unwrap()).collect(),
    }
}

/// Exécute le dépôt avec la clé partagée.
fn deposit(transport: &Sealing, args: &DepositArgs) -> Result<String, ClientError> {
    deposit_with_key(transport, &config(), None, args, shared_key())
}

/// Vérifie qu'une erreur ne cite aucune sentinelle, ni dans son message ni dans sa ligne stderr.
fn assert_silent(error: &ClientError) {
    let line = error.error_line();
    assert!(!line.contains(USER) && !line.contains(PASS), "{line}");
}

/// Fichier cible dans un sous-dossier encore absent.
fn target(dir: &TempDir) -> PathBuf {
    dir.path().join("secrets").join("opnsense-api.txt")
}

#[test]
fn two_fields_are_written_in_order_and_never_printed() {
    let dir = TempDir::new();
    let file = target(&dir);
    let server = Sealing::new();
    let line = deposit(&server, &args(&file, &["key=username", "secret=password"])).unwrap();
    assert!(!line.contains(USER) && !line.contains(PASS));
    let report: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(report["deposited"], true);
    assert_eq!(report["lines"], 2);
    assert_eq!(report["file"], file.to_string_lossy().as_ref());
    assert_eq!(report.as_object().unwrap().len(), 3);
    assert_eq!(*server.fields.borrow(), ["username", "password"]);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("key={USER}\nsecret={PASS}\n")
    );
    assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn an_existing_private_file_is_replaced() {
    let dir = TempDir::new();
    let file = target(&dir);
    vaultagent_client::private_file::write_private_atomic(&file, b"old=1\n").unwrap();
    deposit(&Sealing::new(), &args(&file, &["password=password"])).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("password={PASS}\n"));
}

#[test]
fn a_directory_target_is_refused_before_any_request() {
    let dir = TempDir::new();
    let server = Sealing::new();
    let error = deposit(&server, &args(dir.path(), &["key=username"])).unwrap_err();
    assert_eq!(error.code(), "usage");
    assert_eq!(server.requests(), 0);
}

#[test]
fn invalid_arguments_are_refused_before_any_request() {
    let dir = TempDir::new();
    let file = target(&dir);
    let server = Sealing::new();
    for lines in [vec!["key=notes"], vec!["key=username", "key=password"]] {
        let error = deposit(&server, &args(&file, &lines)).unwrap_err();
        assert_eq!(error.code(), "usage", "{lines:?}");
    }
    let mut bad_origin = args(&file, &["key=username"]);
    bad_origin.origin = "https://example.test/login".to_owned();
    assert_eq!(deposit(&server, &bad_origin).unwrap_err().code(), "usage");
    assert_eq!(server.requests(), 0);
    assert!(!file.exists());
}

#[test]
fn a_value_with_a_line_break_or_an_empty_value_writes_nothing() {
    let dir = TempDir::new();
    let file = target(&dir);
    for value in [format!("{PASS}\nextra=1"), format!("{PASS}\r"), String::new()] {
        let server = Sealing::with(vec![("username", USER.to_owned()), ("password", value)]);
        let error = deposit(&server, &args(&file, &["key=username", "secret=password"])).unwrap_err();
        assert_eq!(error.code(), "usage");
        assert!(error.error_line().contains("password"));
        assert_silent(&error);
        assert!(!file.exists());
    }
}

#[test]
fn a_server_refusal_on_a_later_field_writes_nothing() {
    let dir = TempDir::new();
    let file = target(&dir);
    let mut server = Sealing::new();
    server.fail_from = 1;
    let error = deposit(&server, &args(&file, &["key=username", "secret=password"])).unwrap_err();
    assert_eq!(error.code(), "locked");
    assert_silent(&error);
    assert_eq!(server.requests(), 2);
    assert!(!file.exists());
}

#[test]
fn the_command_line_needs_at_least_one_valid_line() {
    let parse = |extra: &[&str]| {
        let base = ["vaultagent", "deposit", ITEM, ORIGIN, "--file", "out.txt"];
        Cli::try_parse_from(base.iter().chain(extra))
    };
    assert!(parse(&[]).is_err());
    assert!(parse(&["--line", "username"]).is_err());
    let cli = parse(&["--line", "key=username", "--line", "secret=password"]).unwrap();
    assert!(matches!(cli.command, Command::Deposit(ref args) if args.lines.len() == 2));
    assert!(cli.command.read().is_none() && cli.command.write().is_none());
}

#[test]
fn an_unreadable_envelope_through_run_writes_nothing_and_prints_no_value() {
    let dir = TempDir::new();
    let config = dir.write_config();
    let file = target(&dir);
    let fake = Rc::new(FakeTransport::new().reply(200, &format!("{{\"data\":\"{PASS}\"}}")));
    let config_text = config.to_string_lossy().into_owned();
    let file_text = file.to_string_lossy().into_owned();
    let outcome = execute(
        &fake,
        &[
            "--config",
            &config_text,
            "deposit",
            ITEM,
            ORIGIN,
            "--file",
            &file_text,
            "--line",
            "secret=password",
        ],
    );
    assert_eq!(outcome.exit, ExitCode::Refused);
    assert_eq!(outcome.out, "");
    assert!(outcome.err.contains("bad-response") && !outcome.err.contains(PASS));
    assert_eq!(fake.calls().len(), 1);
    assert!(!file.exists());
}

#[cfg(unix)]
#[test]
fn the_written_file_is_0600_in_a_0700_folder() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let file = target(&dir);
    deposit(&Sealing::new(), &args(&file, &["key=username"])).unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(file.parent().unwrap()), 0o700);
}

#[cfg(unix)]
#[test]
fn an_existing_file_readable_by_others_or_a_symlink_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let file = dir.path().join("shared.txt");
    std::fs::write(&file, b"old=1\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.path().join("link.txt");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let server = Sealing::new();
    for path in [&file, &link] {
        let error = deposit(&server, &args(path, &["key=username"])).unwrap_err();
        assert_eq!(error.code(), "usage");
    }
    assert_eq!(server.requests(), 0);
    assert_eq!(std::fs::read(&file).unwrap(), b"old=1\n");
}
