use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ResultStatus, ValidationMode,
    ValidationScope,
    directory::{self, ExpectedTarget},
    parse_document,
    portable::{Bundle, ExecutionVersion},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn bundle() -> Bundle {
    let source = "# Setup 🦀\r\n\r\nRead these\0instructions.\r\n\r\n- [ ] Login <!-- test id=1 -->\r\n  - [ ] Step\r\n- [ ] Logout <!-- test id=2 -->\r\n";
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "a".repeat(40),
        catalog: Catalog {
            documents: vec![CatalogDocument {
                path: "nested/café.md".into(),
                source: source.into(),
                parsed: parse_document(source),
            }],
            diagnostics: Vec::new(),
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Draft,
        },
    })
    .unwrap();
    Bundle::from_accepted(&accepted, "cases").unwrap()
}

#[test]
fn branch_provenance_survives_writes_closure_and_transfer_without_source_git() {
    let root = tempfile::tempdir().unwrap();
    let mut source = bundle();
    source.manifest.source_branch = Some("feature/checklists".into());
    assert!(source.validate().is_err()); // Older versions cannot claim provenance.
    source.manifest.format_version = 4;
    source.validate().unwrap();
    let fingerprint = source.fingerprint().unwrap();
    let mut alternate = source.clone();
    alternate.manifest.source_branch = Some("other".into());
    assert_ne!(fingerprint, alternate.fingerprint().unwrap());
    for branch in ["", "refs/heads/main", "main\n", "../main", "main.lock"] {
        alternate.manifest.source_branch = Some(branch.into());
        assert!(alternate.validate().is_err());
    }
    let path = root.path().join("run");
    directory::save(&path, &source, ExpectedTarget::Absent).unwrap();
    directory::write_result(&path, "1", ResultStatus::Passed, None, None).unwrap();
    directory::write_result(&path, "1", ResultStatus::NotRun, None, Some(1)).unwrap();
    let closed = directory::close(&path).unwrap();
    assert_eq!(closed.manifest.source_branch, source.manifest.source_branch);
    assert_eq!(closed.manifest.format_version, 4);
    let copied: Bundle = serde_json::from_slice(&serde_json::to_vec(&closed).unwrap()).unwrap();
    let export = root.path().join("export");
    directory::save(&export, &copied, ExpectedTarget::Absent).unwrap();
    assert_eq!(directory::read(&export).unwrap(), closed);
}

#[test]
fn reset_keeps_details_and_monotonic_revisions_across_directory_and_json_round_trips() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("run");
    directory::save(&out, &bundle(), ExpectedTarget::Absent).unwrap();
    let details = Some(json!({"comment":"Keep this", "defect":"BUG-1"}));
    directory::write_result(&out, "1", ResultStatus::Failed, details.clone(), None).unwrap();
    let reset =
        directory::write_result(&out, "1", ResultStatus::NotRun, details.clone(), Some(1)).unwrap();
    assert_eq!(reset.revision, 2);
    assert_eq!(reset.details, details);
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::Passed, None, Some(1))
            .unwrap_err()
            .code,
        "revision_conflict"
    );
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::Passed, None, None)
            .unwrap_err()
            .code,
        "result_exists"
    );
    let restored: Bundle =
        serde_json::from_str(&serde_json::to_string(&directory::read(&out).unwrap()).unwrap())
            .unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.manifest.results[0], reset);
    let next =
        directory::write_result(&out, "1", ResultStatus::Passed, details.clone(), Some(2)).unwrap();
    assert_eq!(next.revision, 3);
    directory::close(&out).unwrap();
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::NotRun, details, Some(3))
            .unwrap_err()
            .code,
        "run_closed"
    );
}

#[test]
fn portable_index_hash_membership_versions_and_claims_are_validated() {
    let valid = bundle();
    valid.validate().unwrap();
    let source = valid.sources.values().next().unwrap();
    assert!(source.contains("\r\n") && source.contains('\0'));
    let mut corrupt = valid.clone();
    corrupt.sources.values_mut().next().unwrap().push('!');
    assert_eq!(corrupt.validate().unwrap_err().code, "invalid_archive");
    let mut corrupt = valid.clone();
    corrupt.manifest.cases[0].source_end -= 1;
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt.manifest.documents[0].path = "../escape.md".into();
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt.manifest.format_version = 7;
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt
        .manifest
        .documents
        .push(corrupt.manifest.documents[0].clone());
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt
        .manifest
        .cases
        .push(corrupt.manifest.cases[0].clone());
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt.manifest.closed_at = Some("yesterday".into());
    assert!(corrupt.validate().is_err());
    let mut corrupt = valid.clone();
    corrupt.manifest.created_at = "2026-01-01T12:00:00+01:00".into();
    assert!(corrupt.validate().is_err());
    let json = serde_json::to_value(&valid).unwrap();
    assert!(json["manifest"].get("project_id").is_none());
    assert!(json["manifest"].get("starting_catalog_id").is_none());
    let mut wrong = json.clone();
    wrong["manifest"]["unexpected"] = json!(true);
    assert!(serde_json::from_value::<Bundle>(wrong).is_err());
    assert!(serde_json::from_str::<ExecutionVersion>("\"verified\"").is_err());
    assert_eq!(
        serde_json::from_value::<Bundle>(json)
            .unwrap()
            .fingerprint()
            .unwrap(),
        valid.fingerprint().unwrap()
    );
}

#[test]
fn directory_round_trip_preserves_bytes_and_enforces_results_closure_and_confirmed_replacement() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("run");
    let original = bundle();
    directory::save(&out, &original, ExpectedTarget::Absent).unwrap();
    assert_eq!(directory::read(&out).unwrap(), original);
    let blob = out
        .join("documents")
        .join(format!("{}.md", original.manifest.documents[0].hash));
    let bytes = fs::read(&blob).unwrap();
    let first = directory::write_result(
        &out,
        "1",
        ResultStatus::Passed,
        Some(json!({"comment":"test\u{0} 🦀"})),
        None,
    )
    .unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::Failed, None, None)
            .unwrap_err()
            .code,
        "result_exists"
    );
    assert_eq!(
        directory::write_result(&out, "999", ResultStatus::Passed, None, None)
            .unwrap_err()
            .code,
        "unknown_case"
    );
    let previous = directory::read(&out).unwrap();
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::Failed, None, Some(9))
            .unwrap_err()
            .code,
        "revision_conflict"
    );
    assert_eq!(directory::read(&out).unwrap(), previous);
    let second = directory::write_result(&out, "1", ResultStatus::Failed, None, Some(1)).unwrap();
    assert_eq!(second.revision, 2);
    assert!(second.details.is_none());
    assert_eq!(fs::read(&blob).unwrap(), bytes);
    let reviewed = directory::read(&out).unwrap().fingerprint().unwrap();
    directory::write_result(&out, "2", ResultStatus::Skipped, None, None).unwrap();
    assert_eq!(
        directory::save(&out, &original, ExpectedTarget::Fingerprint(reviewed))
            .unwrap_err()
            .code,
        "destination_changed"
    );
    let before = directory::read(&out).unwrap();
    assert_eq!(
        directory::save(&out, &original, ExpectedTarget::Absent)
            .unwrap_err()
            .code,
        "destination_changed"
    );
    assert_eq!(directory::read(&out).unwrap(), before);
    // An explicit artifact replacement resets the complete run, not individual fields.
    directory::save(
        &out,
        &original,
        ExpectedTarget::Fingerprint(before.fingerprint().unwrap()),
    )
    .unwrap();
    assert!(directory::read(&out).unwrap().manifest.results.is_empty());
    let closed = directory::close(&out).unwrap();
    assert!(closed.manifest.closed_at.is_some());
    assert_eq!(directory::close(&out).unwrap_err().code, "run_closed");
    assert_eq!(
        directory::write_result(&out, "1", ResultStatus::Passed, None, None)
            .unwrap_err()
            .code,
        "run_closed"
    );
    assert_eq!(directory::read(&out).unwrap(), closed);
}

#[test]
fn concurrent_writers_never_lose_results_and_unrelated_directories_are_preserved() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("run");
    let original = bundle();
    directory::save(&out, &original, ExpectedTarget::Absent).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let mut threads = Vec::new();
    for _ in 0..2 {
        let out = out.clone();
        let barrier = barrier.clone();
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            directory::write_result(&out, "1", ResultStatus::Passed, None, None)
        }));
    }
    barrier.wait();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(matches!(
        results.into_iter().find_map(Result::err).unwrap().code,
        "local_busy" | "result_exists"
    ));
    assert_eq!(
        directory::read(&out).unwrap().manifest.results[0].revision,
        1
    );
    let unrelated = root.path().join("user");
    fs::create_dir(&unrelated).unwrap();
    fs::write(unrelated.join("notes.txt"), "keep").unwrap();
    assert_eq!(
        directory::save(&unrelated, &original, ExpectedTarget::Absent)
            .unwrap_err()
            .code,
        "not_run_directory"
    );
    assert_eq!(
        fs::read_to_string(unrelated.join("notes.txt")).unwrap(),
        "keep"
    );
    assert!(!unrelated.join(".qar.lock").exists());
    let malformed = root.path().join("unrelated-blobs");
    fs::create_dir_all(malformed.join("documents")).unwrap();
    fs::write(malformed.join("documents/notes.md"), "keep").unwrap();
    assert_eq!(
        directory::save(&malformed, &original, ExpectedTarget::Absent)
            .unwrap_err()
            .code,
        "not_run_directory"
    );
    assert_eq!(
        fs::read_to_string(malformed.join("documents/notes.md")).unwrap(),
        "keep"
    );
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn cli(args: &[&str]) -> Output {
    let identity_root = tempfile::tempdir().unwrap();
    let identity_file = identity_root.path().join("config.toml");
    fs::write(
        &identity_file,
        "version=1\n[user]\nname='CLI test'\nemail='cli@example.invalid'\nkind='human'\n",
    )
    .unwrap();
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(args)
        .env("QAR_CONFIG_FILE", identity_file)
        .env_remove("DATABASE_URL")
        .env("QAR_SERVICE_URL", "http://127.0.0.1:1")
        .output()
        .unwrap()
}
fn success(args: &[&str]) -> Value {
    let out = cli(args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn standalone_cli_validates_selected_git_state_and_exports_with_exact_destination_confirmation() {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init"]);
    git(&repo, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(&repo, &["config", "user.name", "qar tests"]);
    git(&repo, &["config", "user.email", "qar@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::create_dir(repo.join("cases")).unwrap();
    fs::write(
        repo.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    let source = "# Setup\r\n\r\n- [ ] Case <!-- test id=1 -->\r\n";
    fs::write(repo.join("cases/a.md"), source).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "Catalog"]);
    let accepted = git(&repo, &["rev-parse", "HEAD"]);
    let run = root.path().join("run");
    let export = root.path().join("export");
    let repo = repo.to_str().unwrap();
    let run = run.to_str().unwrap();
    let export = export.to_str().unwrap();
    let failed = cli(&["local", "run", "create", "--repo-root", repo, "--out", run]);
    assert_eq!(failed.status.code(), Some(2));
    fs::write(
        Path::new(repo).join("cases/a.md"),
        "- [ ] Uncommitted draft\n",
    )
    .unwrap();
    git(Path::new(repo), &["add", "."]);
    git(Path::new(repo), &["commit", "-m", "Invalid newer draft"]);
    assert_eq!(
        cli(&[
            "local",
            "run",
            "create",
            "--repo-root",
            repo,
            "--out",
            run,
            "--branch",
            "main"
        ])
        .status
        .code(),
        Some(2)
    );
    assert!(!Path::new(run).exists());
    let created = success(&[
        "local",
        "run",
        "create",
        "--repo-root",
        repo,
        "--out",
        run,
        "--revision",
        &accepted,
        "--format",
        "json",
    ]);
    assert_eq!(created["manifest"]["commit_id"], accepted);
    assert_eq!(
        created["sources"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap(),
        source
    );
    success(&[
        "local",
        "result",
        "record",
        run,
        "1",
        "--status",
        "failed",
        "--execution-source",
        "agent",
    ]);
    success(&[
        "local", "run", "export", run, "--out", export, "--format", "json",
    ]);
    success(&[
        "local",
        "result",
        "overwrite",
        run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "automation",
        "--expected-revision",
        "1",
    ]);
    let previous = directory::read(Path::new(export)).unwrap();
    let failed = cli(&["local", "run", "export", run, "--out", export]);
    assert_eq!(failed.status.code(), Some(2));
    assert!(
        String::from_utf8(failed.stderr)
            .unwrap()
            .contains("confirmation_required")
    );
    assert_eq!(directory::read(Path::new(export)).unwrap(), previous);
    let fingerprint = previous.fingerprint().unwrap();
    success(&[
        "local",
        "run",
        "export",
        run,
        "--out",
        export,
        "--confirm-replace",
        &fingerprint,
        "--format",
        "json",
    ]);
    let exported = directory::read(Path::new(export)).unwrap();
    assert_eq!(exported.manifest.results[0].revision, 2);
    assert_eq!(
        exported.manifest.results[0].execution_source,
        Some(qar::portable::ExecutionSource::Automation)
    );
    let mut invalid = exported.clone();
    invalid.manifest.format_version = 5;
    assert!(invalid.validate().is_err());
    let mut different = exported.clone();
    different.manifest.results[0].execution_source = Some(qar::portable::ExecutionSource::Agent);
    assert_ne!(
        exported.fingerprint().unwrap(),
        different.fingerprint().unwrap()
    );
    let failed = cli(&[
        "local",
        "run",
        "export",
        run,
        "--out",
        export,
        "--confirm-replace",
        &fingerprint,
    ]);
    assert_eq!(failed.status.code(), Some(0), "Identical export is a no-op");
    success(&["local", "run", "close", run, "--format", "json"]);
    let rejected = cli(&[
        "local",
        "result",
        "record",
        run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ]);
    assert_eq!(rejected.status.code(), Some(2));
    let state = Path::new(repo).join(".git/qar-local.json");
    fs::write(state, r#"{"version":1,"branch":"main","commit_id":"HEAD"}"#).unwrap();
    let invalid = cli(&[
        "local",
        "run",
        "create",
        "--repo-root",
        repo,
        "--out",
        root.path().join("invalid-output").to_str().unwrap(),
    ]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("missing_default_branch")
    );
    // Legacy metadata, even corrupt, cannot select or block an explicit source.
    let created = success(&[
        "local",
        "run",
        "create",
        "--repo-root",
        repo,
        "--out",
        root.path().join("explicit-output").to_str().unwrap(),
        "--revision",
        &accepted,
        "--format",
        "json",
    ]);
    assert_eq!(created["manifest"]["commit_id"], accepted);
    // Reading/executing a saved directory does not require the original repo.
    fs::rename(Path::new(repo), root.path().join("moved-repo")).unwrap();
    let saved = success(&["local", "run", "show", run, "--format", "json"]);
    assert!(saved["manifest"]["closed_at"].is_string());
}
