use qar::allocation::FixSession;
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
    let reservation = session.allocate_offline().unwrap();
    reservation.apply().unwrap()
}
fn counter(root: &Path) -> String {
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(".git/qar-allocation.json")).unwrap()).unwrap();
    value["last_id"].as_str().unwrap().into()
}

#[test]
fn dropping_a_reservation_consumes_its_range_without_editing_source() {
    let repo = repository();
    let path = repo.path().join("cases/a.md");
    fs::write(&path, "- [ ] Original\n").unwrap();
    let reservation = FixSession::open(repo.path())
        .unwrap()
        .allocate_offline()
        .unwrap();
    assert_eq!(reservation.allocation().unwrap().first, "1");
    drop(reservation);
    assert_eq!(counter(repo.path()), "1");
    assert_eq!(fs::read_to_string(&path).unwrap(), "- [ ] Original\n");
    let next = FixSession::open(repo.path())
        .unwrap()
        .allocate_offline()
        .unwrap();
    assert_eq!(next.allocation().unwrap().first, "2");
    next.apply().unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "- [ ] Original <!-- test id=2 -->\n"
    );
}

#[test]
fn copied_case_gets_one_fresh_id_without_changing_original_or_other_duplicates() {
    let root = repository();
    let source = "# Copies\r\n\r\n- [ ] Original <!-- test id=900 -->  \r\n- [x] Copy <!-- test\tid=900 -->\r\n- [ ] Draft\r\n";
    let path = root.path().join("cases/copies.md");
    let other = "- [ ] Other <!-- test id=700 -->\n- [ ] Its copy <!-- test id=700 -->\n";
    fs::write(&path, source).unwrap();
    fs::write(root.path().join("cases/other.md"), other).unwrap();
    let session = FixSession::copied_case(
        root.path(),
        Path::new("copies.md"),
        1,
        &qar::source_fingerprint(source),
    )
    .unwrap();
    let reservation = session.allocate_offline().unwrap();
    let report = reservation.apply().unwrap();
    assert_eq!(report.assigned, 1);
    assert_eq!(counter(root.path()), "901");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("test\tid=900", "test\tid=901")
    );
    assert_eq!(
        fs::read_to_string(root.path().join("cases/other.md")).unwrap(),
        other
    );
    assert!(
        FixSession::copied_case(
            root.path(),
            Path::new("copies.md"),
            1,
            &qar::source_fingerprint(source)
        )
        .is_err()
    );
    let current = fs::read_to_string(path).unwrap();
    assert!(
        FixSession::copied_case(
            root.path(),
            Path::new("copies.md"),
            1,
            &qar::source_fingerprint(&current)
        )
        .is_err()
    );
    assert_eq!(counter(root.path()), "901");
}

#[test]
fn selected_fix_preserves_other_placeholders_and_rejects_stale_source_without_allocating() {
    let root = repository();
    let source = "\u{feff}# Cases\r\n\r\n- [ ] Existing <!-- test id=7 -->\r\n- [ ] Selected <!-- test -->\r\n- [ ] Leave this draft\r\n";
    let target = root.path().join("cases/selected.md");
    let other = root.path().join("cases/other.md");
    fs::write(&target, source).unwrap();
    fs::write(&other, "- [ ] Another draft\n").unwrap();
    let hash = qar::source_fingerprint(source);
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .args([
                "fix",
                "--repo-root",
                root.path().to_str().unwrap(),
                "--file",
                "selected.md",
                "--case-index",
                "1",
                "--expected-hash",
                &hash,
                "--format",
                "json",
            ])
            .output()
            .unwrap()
    };
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["result"]["assigned"], 1);
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        source.replace("<!-- test -->", "<!-- test id=8 -->")
    );
    assert_eq!(fs::read_to_string(&other).unwrap(), "- [ ] Another draft\n");
    assert_eq!(counter(root.path()), "8");
    let stale = run();
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("source_changed"));
    assert_eq!(counter(root.path()), "8");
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
    let reservation = session.allocate_offline().unwrap();
    fs::write(root.join("cases/a.md"), "- [ ] Edited\n").unwrap();
    assert_eq!(reservation.apply().unwrap_err().code, "source_changed");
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
    let reservation = session.allocate_offline().unwrap();
    let result = reservation.apply();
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
