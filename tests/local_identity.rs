use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ResultStatus, ValidationMode,
    ValidationScope,
    directory::{self, ExpectedTarget},
    local_identity::{ActorKind, Attribution, UserIdentity},
    parse_document,
    portable::Bundle,
};
use serde_json::{Value, json};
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
fn bundle() -> Bundle {
    let source = "- [ ] Login <!-- test id=1 -->\r\n";
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "a".repeat(40),
        catalog: Catalog {
            documents: vec![CatalogDocument {
                path: "a.md".into(),
                source: source.into(),
                parsed: parse_document(source),
            }],
            diagnostics: vec![],
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Publish,
        },
    })
    .unwrap();
    Bundle::from_accepted(&accepted, "cases").unwrap()
}
fn identity(name: &str) -> UserIdentity {
    UserIdentity {
        name: name.into(),
        email: "tester@example.invalid".into(),
        kind: ActorKind::Agent,
    }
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

#[test]
fn local_writes_snapshot_identity_require_configuration_and_preserve_conflicts_closure_and_exports()
{
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config.toml");
    let run = root.path().join("run");
    directory::save(&run, &bundle(), ExpectedTarget::Absent).unwrap();
    let run_path = run.to_str().unwrap();
    let before = directory::read(&run).unwrap();
    let missing = cli(
        &config,
        &[
            "local",
            "result",
            "record",
            run_path,
            "1",
            "--status",
            "passed",
            "--execution-source",
            "manual",
        ],
    );
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("identity_not_configured"));
    assert_eq!(directory::read(&run).unwrap(), before);
    ok(cli(
        &config,
        &[
            "config",
            "identity",
            "--name",
            "Alice",
            "--email",
            "alice@example.invalid",
            "--format",
            "json",
        ],
    ));
    for (flags, error) in [
        (&[][..], "Missing required --execution-source"),
        (
            &["--execution-source", "unknown"][..],
            "Execution source must be",
        ),
    ] {
        let mut args = vec![
            "local", "result", "record", run_path, "1", "--status", "passed",
        ];
        args.extend_from_slice(flags);
        let rejected = cli(&config, &args);
        assert_eq!(rejected.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&rejected.stderr).contains(error));
        assert_eq!(directory::read(&run).unwrap(), before);
    }
    let first = ok(cli(
        &config,
        &[
            "local",
            "result",
            "record",
            run_path,
            "1",
            "--status",
            "passed",
            "--execution-source",
            "manual",
        ],
    ));
    assert_eq!(first["attribution"]["writer"]["name"], "Alice");
    assert_eq!(first["attribution"]["source"], "self_declared");
    assert_eq!(first["execution_version"], "unknown");
    let saved = directory::read(&run).unwrap();
    assert_eq!(first["execution_source"], "manual");
    assert_eq!(saved.manifest.format_version, 6);
    ok(cli(
        &config,
        &[
            "config", "identity", "--name", "Agent B", "--kind", "agent", "--format", "json",
        ],
    ));
    assert_eq!(directory::read(&run).unwrap(), saved);
    let failed = cli(
        &config,
        &[
            "local",
            "result",
            "overwrite",
            run_path,
            "1",
            "--expected-revision",
            "7",
            "--status",
            "failed",
            "--execution-source",
            "agent",
        ],
    );
    assert_eq!(failed.status.code(), Some(2));
    assert_eq!(directory::read(&run).unwrap(), saved);
    let undeclared = cli(
        &config,
        &[
            "local",
            "result",
            "overwrite",
            run_path,
            "1",
            "--expected-revision",
            "1",
            "--status",
            "passed",
        ],
    );
    assert_eq!(undeclared.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&undeclared.stderr).contains("Missing required --execution-source")
    );
    assert_eq!(directory::read(&run).unwrap(), saved);
    let second = ok(cli(
        &config,
        &[
            "local",
            "result",
            "overwrite",
            run_path,
            "1",
            "--expected-revision",
            "1",
            "--status",
            "not_run",
        ],
    ));
    assert_eq!(second["attribution"]["writer"]["kind"], "agent");
    assert_eq!(second["revision"], 2);
    assert!(second.get("execution_source").is_none());
    let export = root.path().join("export");
    assert!(
        cli(
            &config,
            &[
                "local",
                "run",
                "export",
                run_path,
                "--out",
                export.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    assert_eq!(
        directory::read(&run).unwrap(),
        directory::read(&export).unwrap()
    );
    directory::close(&run).unwrap();
    let closed = directory::read(&run).unwrap();
    assert_eq!(
        cli(
            &config,
            &[
                "local",
                "result",
                "overwrite",
                run_path,
                "1",
                "--expected-revision",
                "2",
                "--status",
                "passed",
                "--execution-source",
                "agent"
            ]
        )
        .status
        .code(),
        Some(2)
    );
    assert_eq!(directory::read(&run).unwrap(), closed);
    fs::remove_file(&config).unwrap();
    assert!(
        cli(&config, &["local", "run", "show", run_path])
            .status
            .success()
    );
}

#[test]
fn legacy_versions_and_imported_identity_claims_remain_distinct_from_verified_identity() {
    let mut legacy = bundle();
    legacy
        .write_result("1", ResultStatus::Failed, None, None)
        .unwrap();
    assert!(legacy.manifest.results[0].attribution.is_none());
    assert_eq!(legacy.manifest.format_version, 1);
    let original = legacy.fingerprint().unwrap();
    legacy.manifest.format_version = 2;
    assert_eq!(legacy.fingerprint().unwrap(), original);
    let mut attributed = bundle();
    let attribution = Attribution::new(identity("<script>writer</script>")).unwrap();
    attributed
        .write_result_attributed(
            "1",
            ResultStatus::Failed,
            Some(json!({"comment":"Keep"})),
            None,
            Some(attribution.clone()),
        )
        .unwrap();
    let mut bad = attributed.clone();
    bad.manifest.format_version = 1;
    assert!(bad.validate().is_err());
    let mut value = serde_json::to_value(&attributed).unwrap();
    value["manifest"]["results"][0]["attribution"]["source"] = json!("authenticated");
    assert!(serde_json::from_value::<Bundle>(value).is_err());
    let mut bad = attributed.clone();
    bad.manifest.results[0]
        .attribution
        .as_mut()
        .unwrap()
        .updated_at = "yesterday".into();
    assert!(bad.validate().is_err());
    assert!(
        attributed
            .write_result_attributed(
                "1",
                ResultStatus::Passed,
                None,
                Some(9),
                Some(Attribution::new(identity("Other")).unwrap())
            )
            .is_err()
    );
    assert_eq!(
        attributed.manifest.results[0].attribution,
        Some(attribution)
    );
    let root = tempfile::tempdir().unwrap();
    let html = root.path().join("viewer.html");
    let pages = qar::viewer::write_snapshot(&attributed, &html).unwrap();
    let page = fs::read_to_string(pages.join("document-0.html")).unwrap();
    assert!(page.contains("&lt;script&gt;writer&lt;/script&gt;"));
    assert!(page.contains("Last updated by"));
}
