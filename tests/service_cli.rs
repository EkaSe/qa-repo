#![cfg(feature = "shared-service")]

use std::process::Command;

fn serve(database: Option<&str>, listen: Option<&str>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_qar"));
    command
        .arg("serve")
        .env_remove("DATABASE_URL")
        .env_remove("QAR_LISTEN_ADDR");
    if let Some(value) = database {
        command.env("DATABASE_URL", value);
    }
    if let Some(value) = listen {
        command.env("QAR_LISTEN_ADDR", value);
    }
    command.output().unwrap()
}

#[test]
fn service_configuration_errors_are_clear_and_never_echo_credentials() {
    for (database, listen, code) in [
        (None, None, "missing_database_url"),
        (Some("this-is-secret"), None, "invalid_database_url"),
        (
            Some("postgres://user:secret@localhost/qar"),
            Some("0.0.0.0:8080"),
            "non_loopback_address",
        ),
        (
            Some("postgres://user:secret@localhost/qar"),
            Some("localhost:not-a-port"),
            "invalid_listen_address",
        ),
    ] {
        let output = serve(database, listen);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(code), "{error}");
        assert!(!error.contains("secret"));
    }
}

#[test]
fn service_help_does_not_require_database_and_rejects_command_line_credentials() {
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(["serve", "--help"])
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("qar serve")
    );
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(["serve", "--database-url", "secret"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8(output.stderr).unwrap().contains("secret"));
}
