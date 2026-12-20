#[cfg(feature = "shared-service")]
use qar::RepositoryConfig;
use qar::{AllocationMode, allocation::FixSession};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
fn repository() -> TempDir {
    let root = tempdir().unwrap();
    git(root.path(), &["init"]);
    git(root.path(), &["config", "user.name", "Test"]);
    git(
        root.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    git(root.path(), &["config", "core.autocrlf", "false"]);
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    root
}
fn fix(root: &Path) -> qar::allocation::FixReport {
    let session = FixSession::open(root).unwrap();
    let allocation = session.allocate_offline().unwrap();
    session.apply(AllocationMode::Offline, allocation).unwrap()
}
fn counter(root: &Path) -> String {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".git/qar-allocation.json")).unwrap()).unwrap();
    value["last_id"].as_str().unwrap().into()
}

#[cfg(feature = "shared-service")]
#[tokio::test]
async fn online_fix_checks_remote_and_sends_url_without_checkout_path() {
    use axum::{
        Json, Router,
        routing::{get, post},
    };
    use serde_json::{Value, json};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let repo = repository();
    fs::write(
        repo.path().join("cases/a.md"),
        "- [ ] New <!-- test -->\r\n",
    )
    .unwrap();
    let url = "https://example.invalid/team/repo.git";
    git(repo.path(), &["remote", "add", "upstream", url]);
    let id = uuid::Uuid::new_v4();
    let requests = Arc::new(AtomicUsize::new(0));
    let writes = requests.clone();
    let app = Router::new()
        .route(
            &format!("/api/projects/{id}"),
            get(|| async {
                Json(json!({"project":{"repository_url":"https://example.invalid/team/repo.git"}}))
            }),
        )
        .route(
            &format!("/api/projects/{id}/ids/allocate"),
            post(move |Json(body): Json<Value>| async move {
                assert_eq!(
                    body,
                    json!({"repository_url":url,"minimum_exclusive":"0","count":1})
                );
                writes.fetch_add(1, Ordering::SeqCst);
                Json(json!({"first":"101","last":"101","count":1}))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let invoke = |root: std::path::PathBuf, base: String| {
        tokio::task::spawn_blocking(move || {
            Command::new(env!("CARGO_BIN_EXE_qar"))
                .args([
                    "fix",
                    "--online",
                    "--project",
                    &id.to_string(),
                    "--service",
                    &base,
                    "--repo-root",
                ])
                .arg(root)
                .output()
                .unwrap()
        })
    };
    let output = invoke(repo.path().to_owned(), base.clone()).await.unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(repo.path().join("cases/a.md")).unwrap(),
        "- [ ] New <!-- test id=101 -->\r\n"
    );
    fs::write(repo.path().join("cases/a.md"), "- [ ] Another\n").unwrap();
    git(
        repo.path(),
        &[
            "remote",
            "set-url",
            "upstream",
            "https://example.invalid/fork.git",
        ],
    );
    let output = invoke(repo.path().to_owned(), base).await.unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("exactly matches"));
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert_eq!(
        fs::read_to_string(repo.path().join("cases/a.md")).unwrap(),
        "- [ ] Another\n"
    );
    server.abort();
}

#[test]
fn assigns_in_an_unborn_repository_preserving_bytes_steps_and_existing_ids() {
    let repo = repository();
    let root = repo.path();
    let before = "# Café\r\n\r\n- [ ] Existing <!-- test id=9 -->\r\n- [ ] New  \r\n  - [ ] Step\r\n- [ ] Other <!-- test   -->\r\n";
    fs::write(root.join("cases/a.md"), before).unwrap();
    fs::write(root.join("outside.md"), "- [ ] Ignore\n").unwrap();
    let report = fix(root);
    assert_eq!(report.assigned, 2);
    assert_eq!(
        fs::read_to_string(root.join("cases/a.md")).unwrap(),
        before
            .replace("New  ", "New <!-- test id=10 -->  ")
            .replace("<!-- test   -->", "<!-- test id=11   -->")
    );
    assert_eq!(
        fs::read_to_string(root.join("outside.md")).unwrap(),
        "- [ ] Ignore\n"
    );
    assert_eq!(counter(root), "11");
    assert_eq!(fix(root).assigned, 0);
    assert_eq!(counter(root), "11");
}

#[test]
fn source_changes_consume_numbers_without_overwriting_the_edit() {
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("cases/a.md"), "- [ ] Original\n").unwrap();
    let session = FixSession::open(root).unwrap();
    let allocation = session.allocate_offline().unwrap();
    fs::write(root.join("cases/a.md"), "- [ ] Edited\n").unwrap();
    assert_eq!(
        session
            .apply(AllocationMode::Offline, allocation)
            .unwrap_err()
            .code,
        "source_changed"
    );
    assert_eq!(counter(root), "1");
    assert_eq!(fix(root).allocation.unwrap().first, "2");
    assert_eq!(
        fs::read_to_string(root.join("cases/a.md")).unwrap(),
        "- [ ] Edited <!-- test id=2 -->\n"
    );
}

#[test]
fn validation_failures_do_not_consume_numbers() {
    let repo = repository();
    let root = repo.path();
    for invalid in [
        "- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=1 -->\n",
        "- [ ] A <!-- test id=bad -->\n",
    ] {
        fs::write(root.join("cases/a.md"), invalid).unwrap();
        assert!(matches!(FixSession::open(root), Err(e) if e.code == "invalid_catalog"));
        assert!(!root.join(".git/qar-allocation.json").exists());
        assert_eq!(
            fs::read_to_string(root.join("cases/a.md")).unwrap(),
            invalid
        );
    }
    let uneditable = "- [ ] Case <!-- note without ending";
    fs::write(root.join("cases/a.md"), uneditable).unwrap();
    assert!(matches!(FixSession::open(root), Err(e) if e.code == "edit_failed"));
    assert!(!root.join(".git/qar-allocation.json").exists());
    assert_eq!(
        fs::read_to_string(root.join("cases/a.md")).unwrap(),
        uneditable
    );
}

#[test]
fn accepted_catalog_and_counter_seed_above_deleted_or_manual_ids() {
    let repo = repository();
    let root = repo.path();
    fs::write(
        root.join("cases/a.md"),
        "- [ ] Published <!-- test id=90 -->\n",
    )
    .unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "Fixture"]);
    let branch = git(root, &["symbolic-ref", "--short", "HEAD"]);
    let commit = git(root, &["rev-parse", "HEAD"]);
    fs::write(
        root.join(".git/qar-local.json"),
        serde_json::to_vec(&serde_json::json!({"version":1,"branch":branch,"commit_id":commit}))
            .unwrap(),
    )
    .unwrap();
    fs::write(root.join("cases/a.md"), "- [ ] New\n").unwrap();
    assert_eq!(fix(root).allocation.unwrap().first, "91");
    // Once reconciled, an unavailable legacy object must not be reread.
    fs::write(
        root.join(".git/qar-local.json"),
        serde_json::to_vec(
            &serde_json::json!({"version":1,"branch":branch,"commit_id":"a".repeat(40)}),
        )
        .unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("cases/a.md"),
        "- [ ] Manual <!-- test id=100 -->\n- [ ] New\n",
    )
    .unwrap();
    assert_eq!(fix(root).allocation.unwrap().first, "101");
    fs::write(root.join("cases/a.md"), "- [ ] Again\n").unwrap();
    assert_eq!(fix(root).allocation.unwrap().first, "102");
}

#[test]
fn partial_file_failure_keeps_successful_edits_and_consumes_the_range() {
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("cases/a.md"), "- [ ] A\n").unwrap();
    let blocked = root.join("cases/b.md");
    fs::write(&blocked, "- [ ] B\n").unwrap();
    let permissions = fs::metadata(&blocked).unwrap().permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&blocked, readonly).unwrap();
    let session = FixSession::open(root).unwrap();
    let allocation = session.allocate_offline().unwrap();
    let result = session.apply(AllocationMode::Offline, allocation);
    fs::set_permissions(&blocked, permissions).unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.code, "readonly_source");
    assert!(error.message.contains("a.md"));
    assert!(error.message.contains("b.md"));
    assert_eq!(
        fs::read_to_string(root.join("cases/a.md")).unwrap(),
        "- [ ] A <!-- test id=1 -->\n"
    );
    assert_eq!(fs::read_to_string(&blocked).unwrap(), "- [ ] B\n");
    assert_eq!(counter(root), "2");
    assert_eq!(fix(root).allocation.unwrap().first, "3");
}

#[test]
fn worktrees_share_a_lock_and_offline_counter() {
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("cases/a.md"), "- [ ] A\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "Fixture"]);
    let other = tempdir().unwrap();
    let checkout = other.path().join("checkout");
    git(
        root,
        &["worktree", "add", "-b", "other", checkout.to_str().unwrap()],
    );
    let held = FixSession::open(root).unwrap();
    assert!(matches!(FixSession::open(&checkout), Err(e) if e.code == "local_busy"));
    drop(held);
    assert_eq!(fix(root).allocation.unwrap().first, "1");
    assert_eq!(fix(&checkout).allocation.unwrap().first, "2");
}

#[test]
fn corrupt_counter_is_rejected_without_source_edits() {
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("cases/a.md"), "- [ ] A\n").unwrap();
    fs::write(
        root.join(".git/qar-allocation.json"),
        r#"{"version":1,"last_id":"01"}"#,
    )
    .unwrap();
    assert_eq!(
        FixSession::open(root)
            .unwrap()
            .allocate_offline()
            .unwrap_err()
            .code,
        "invalid_counter"
    );
    assert_eq!(
        fs::read_to_string(root.join("cases/a.md")).unwrap(),
        "- [ ] A\n"
    );
}

#[cfg(feature = "shared-service")]
#[test]
fn repository_mode_defaults_online_and_cli_overrides_offline_configuration() {
    assert_eq!(
        RepositoryConfig::parse("version=1\nmanaged_directory='cases'")
            .unwrap()
            .allocation_mode(),
        AllocationMode::Online
    );
    for invalid in ["'automatic'", "true", "3"] {
        assert!(
            RepositoryConfig::parse(&format!(
                "version=1\nmanaged_directory='cases'\nallocation_mode={invalid}"
            ))
            .is_err()
        );
    }
    let repo = repository();
    let root = repo.path();
    fs::write(root.join("cases/a.md"), "- [ ] A\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .current_dir(root)
            .arg("fix")
            .args(args)
            .output()
            .unwrap()
    };
    let online = run(&[]);
    assert!(!online.status.success());
    assert!(String::from_utf8_lossy(&online.stderr).contains("requires --project"));
    assert!(run(&["--offline"]).status.success());
    fs::write(
        root.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\nallocation_mode='offline'\n",
    )
    .unwrap();
    fs::write(root.join("cases/a.md"), "- [ ] B\n").unwrap();
    assert!(!run(&["--online"]).status.success());
    assert!(!run(&["--offline", "--online"]).status.success());
    let offline = run(&["--format", "json"]);
    assert!(
        offline.status.success(),
        "{}",
        String::from_utf8_lossy(&offline.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&offline.stdout).unwrap();
    assert_eq!(report["result"]["mode"], "offline");
    assert_eq!(report["result"]["allocation"]["first"], "2");
}

#[cfg(unix)]
#[test]
fn replacements_preserve_unix_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let repo = repository();
    let path = repo.path().join("cases/a.md");
    fs::write(&path, "- [ ] A\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    fix(repo.path());
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[cfg(not(feature = "shared-service"))]
#[test]
fn standalone_fix_defaults_offline_and_can_override_a_configured_online_mode() {
    let repo = repository();
    let root = repo.path();
    let source = root.join("cases/a.md");
    fs::write(&source, "- [ ] First\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .current_dir(root)
            .arg("fix")
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&[]).status.success());
    assert_eq!(counter(root), "1");

    fs::write(
        root.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\nallocation_mode='online'\n",
    )
    .unwrap();
    let draft = "- [ ] Next\n";
    fs::write(&source, draft).unwrap();
    let rejected = run(&[]);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("--offline"));
    assert_eq!(fs::read_to_string(&source).unwrap(), draft);
    assert_eq!(counter(root), "1");
    assert!(run(&["--offline"]).status.success());
    assert_eq!(counter(root), "2");
}
