use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn cli(config: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(args)
        .env("QAR_CONFIG_FILE", config)
        .output()
        .unwrap()
}
fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
#[test]
fn user_configuration_is_explicit_validated_and_git_copy_preserves_existing_fields() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("settings/config.toml");
    assert_eq!(cli(&config, &["config", "identity"]).status.code(), Some(2));
    let first = ok(cli(
        &config,
        &[
            "config",
            "identity",
            "--name",
            "Explicit",
            "--email",
            "explicit@example.invalid",
            "--kind",
            "agent",
            "--format",
            "json",
        ],
    ));
    assert_eq!(first["kind"], "agent");
    // All fields already exist, so copying Git must neither need Git nor replace them.
    let copied = ok(Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(["config", "identity", "--from-git", "--format", "json"])
        .env("QAR_CONFIG_FILE", &config)
        .current_dir(root.path())
        .output()
        .unwrap());
    assert_eq!(first, copied);
    let changed = ok(cli(
        &config,
        &[
            "config", "identity", "--name", "Renamed", "--format", "json",
        ],
    ));
    assert_eq!(changed["email"], first["email"]);
    let bytes = fs::read(&config).unwrap();
    for args in [
        vec!["config", "identity", "--kind", "unknown"],
        vec!["config", "identity", "--name", ""],
        vec!["config", "identity", "--email", "bad\nvalue"],
    ] {
        assert_eq!(cli(&config, &args).status.code(), Some(2));
        assert_eq!(fs::read(&config).unwrap(), bytes);
    }
    fs::write(
        &config,
        "version=999\n[user]\nname='Keep'\nemail='keep@example.invalid'\n",
    )
    .unwrap();
    let corrupt = fs::read(&config).unwrap();
    assert_eq!(
        cli(&config, &["config", "identity", "--name", "Overwrite"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(fs::read(&config).unwrap(), corrupt);
}

#[test]
fn git_identity_is_copied_once_without_becoming_automatic_authentication() {
    let root = tempfile::tempdir().unwrap();
    for args in [
        vec!["init"],
        vec!["config", "user.name", "Git tester"],
        vec!["config", "user.email", "git@example.invalid"],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(root.path())
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let config = root.path().join("personal.toml");
    let user = ok(Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(["config", "identity", "--from-git", "--format", "json"])
        .env("QAR_CONFIG_FILE", &config)
        .current_dir(root.path())
        .output()
        .unwrap());
    assert_eq!(user["name"], "Git tester");
    assert_eq!(user["kind"], "human");
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(root.path())
            .args(["config", "user.name", "Changed in Git"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        ok(cli(&config, &["config", "identity", "--format", "json"])),
        user
    );
}
