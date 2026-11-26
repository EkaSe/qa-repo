use qar::{ResultStatus, directory, local_workflow};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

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
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for args in [
        vec!["init"],
        vec!["symbolic-ref", "HEAD", "refs/heads/main"],
        vec!["config", "user.name", "Test"],
        vec!["config", "user.email", "test@example.invalid"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        git(root.path(), &args);
    }
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n[local]\ndefault_branch='main'\n",
    )
    .unwrap();
    fs::write(
        root.path().join("cases/a.md"),
        "# Instructions\r\n- [ ] Login <!-- test id=1 -->\r\n- [ ] Logout <!-- test id=2 -->\r\n",
    )
    .unwrap();
    fs::write(
        root.path().join(".gitignore"),
        b"# User entries\r\n/target/\r\n!keep",
    )
    .unwrap();
    git(root.path(), &["add", "."]);
    git(root.path(), &["commit", "-m", "Fixture"]);
    root
}
fn identity(root: &Path) -> std::path::PathBuf {
    let path = root.join("identity.toml");
    fs::write(
        &path,
        "version=1\n[user]\nname='Local tester'\nemail='tester@example.invalid'\n",
    )
    .unwrap();
    path
}

#[test]
fn source_precedence_strict_branches_and_committed_configuration() {
    let root = repo();
    let first = git(root.path(), &["rev-parse", "HEAD"]);
    git(root.path(), &["branch", "other"]);
    git(root.path(), &["tag", "main"]);
    // The tracked default can differ from this checkout; selection must not recurse.
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n[local]\ndefault_branch='missing'\n",
    )
    .unwrap();
    git(root.path(), &["add", "qar.toml"]);
    git(
        root.path(),
        &["commit", "-m", "Different committed default"],
    );
    let selected = git(root.path(), &["rev-parse", "refs/heads/main"]);
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='drafts'\n[local]\ndefault_branch='main'\n",
    )
    .unwrap();
    fs::create_dir(root.path().join("drafts")).unwrap();
    fs::write(root.path().join("drafts/ignored.md"), "- [ ] Draft\n").unwrap();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Invalid working draft\n",
    )
    .unwrap();
    let source = local_workflow::prepare_source(root.path(), None, None).unwrap();
    assert_eq!(source.manifest.commit_id, selected);
    assert_eq!(source.manifest.managed_directory, "cases");
    assert_eq!(source.manifest.source_branch.as_deref(), Some("main"));
    assert_eq!(source.manifest.cases.len(), 2);
    let other = local_workflow::prepare_source(root.path(), Some("other"), None).unwrap();
    assert_eq!(other.manifest.commit_id, first);
    assert_eq!(other.manifest.source_branch.as_deref(), Some("other"));
    assert!(local_workflow::prepare_source(root.path(), None, Some("main")).is_err());
    for branch in ["absent", "refs/heads/main", "main^", "../main", "-main"] {
        assert!(
            local_workflow::prepare_source(root.path(), Some(branch), None).is_err(),
            "{branch}"
        );
    }
    assert_eq!(
        local_workflow::prepare_source(root.path(), Some("other"), Some("HEAD"))
            .unwrap_err()
            .code,
        "conflicting_source"
    );
    let detached = local_workflow::prepare_source(root.path(), None, Some(&first)).unwrap();
    assert_eq!(detached.manifest.commit_id, first);
    assert!(detached.manifest.source_branch.is_none());
    // Moving the branch cannot mutate an already prepared snapshot.
    git(root.path(), &["update-ref", "refs/heads/main", &first]);
    assert_eq!(source.manifest.commit_id, selected);
    assert_eq!(
        local_workflow::prepare_source(root.path(), Some("main"), None)
            .unwrap()
            .manifest
            .commit_id,
        first
    );
}

#[test]
fn missing_default_never_uses_head_or_legacy_acceptance_and_invalid_heads_fail() {
    let root = repo();
    directory::accept(root.path(), "main").unwrap(); // Legacy counter seed only.
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    assert_eq!(
        local_workflow::create(root.path(), None, None)
            .unwrap_err()
            .code,
        "missing_default_branch"
    );
    assert!(!root.path().join(".qar/runs").exists());
    let pinned = local_workflow::prepare_source(root.path(), None, Some("HEAD")).unwrap();
    fs::write(root.path().join("cases/a.md"), "- [ ] Missing ID\n").unwrap();
    git(root.path(), &["add", "qar.toml", "cases/a.md"]);
    git(root.path(), &["commit", "-m", "Invalid newer catalog"]);
    assert_eq!(
        local_workflow::create_selected(root.path(), None, None, Some("main"), None)
            .unwrap_err()
            .code,
        "invalid_catalog"
    );
    assert!(!root.path().join(".qar/runs").exists());
    assert_eq!(
        local_workflow::prepare_source(root.path(), None, Some(&pinned.manifest.commit_id))
            .unwrap()
            .sources,
        pinned.sources
    );
}

#[test]
fn new_runs_pin_current_branch_preserve_names_and_append_targeted_ignore() {
    let root = repo();
    let accepted = directory::accept(root.path(), "main").unwrap();
    let before = fs::read(root.path().join(".gitignore")).unwrap();
    let (one, original) =
        local_workflow::create(root.path(), None, Some("Smoke 🦀".into())).unwrap();
    assert_eq!(original.manifest.name.as_deref(), Some("Smoke 🦀"));
    assert_eq!(original.manifest.format_version, 4);
    assert_eq!(original.manifest.source_branch.as_deref(), Some("main"));
    let ignore = fs::read(root.path().join(".gitignore")).unwrap();
    assert!(ignore.starts_with(&before));
    assert!(ignore.ends_with(b"\r\n/.qar/runs/\r\n"));
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(root.path())
            .args(["check-ignore", "--quiet"])
            .arg(format!(".qar/runs/{}", original.manifest.id))
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Changed <!-- test id=1 -->\n",
    )
    .unwrap();
    git(root.path(), &["add", "cases/a.md"]);
    git(root.path(), &["commit", "-m", "New published head"]);
    let (two, next) = local_workflow::create(root.path(), None, Some("Smoke 🦀".into())).unwrap();
    assert_ne!(one, two);
    assert_ne!(next.manifest.commit_id, accepted.commit_id);
    assert_ne!(next.sources, original.sources);
    assert_eq!(directory::read(&one).unwrap(), original);
    assert_eq!(fs::read(root.path().join(".gitignore")).unwrap(), ignore);
    let custom = root.path().join("custom-run");
    local_workflow::create(root.path(), Some(&custom), None).unwrap();
    assert!(local_workflow::create(root.path(), Some(&one), None).is_err());
    assert!(
        local_workflow::create(root.path(), Some(&root.path().join("cases/output")), None).is_err()
    );
    assert!(local_workflow::create(root.path(), None, Some("bad\nname".into())).is_err());
    assert_eq!(local_workflow::list(root.path()).unwrap().runs.len(), 2);
    let author = qar::local_identity::Attribution::new(qar::local_identity::UserIdentity {
        name: "Tester".into(),
        email: "test@example.invalid".into(),
        kind: qar::local_identity::ActorKind::Human,
    })
    .unwrap();
    directory::write_result_attributed(&one, "1", ResultStatus::Passed, None, None, Some(author))
        .unwrap();
    let named = directory::read(&one).unwrap();
    assert_eq!(named.manifest.format_version, 4);
    assert_eq!(named.manifest.name, original.manifest.name);
    let mut older = named.clone();
    older.manifest.format_version = 2;
    assert!(older.validate().is_err());
}

#[test]
fn listing_reads_only_manifests_reports_bad_runs_and_counts_reset_as_not_run() {
    let root = repo();
    directory::accept(root.path(), "main").unwrap();
    let (one, bundle) = local_workflow::create(root.path(), None, Some("First".into())).unwrap();
    directory::write_result(&one, "1", ResultStatus::Passed, None, None).unwrap();
    directory::close(&one).unwrap();
    let (two, _) = local_workflow::create(root.path(), None, None).unwrap();
    directory::write_result(&two, "1", ResultStatus::Failed, None, None).unwrap();
    directory::write_result(&two, "1", ResultStatus::NotRun, None, Some(1)).unwrap();
    for document in bundle.manifest.documents {
        fs::remove_file(one.join("documents").join(format!("{}.md", document.hash))).unwrap();
    }
    let damaged = root
        .path()
        .join(".qar/runs")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&damaged).unwrap();
    fs::write(damaged.join("run.json"), "bad").unwrap();
    let list = local_workflow::list(root.path()).unwrap();
    assert_eq!(list.runs.len(), 2);
    assert_eq!(list.warnings.len(), 1);
    assert_eq!(list.runs[0].path, two);
    assert_eq!(list.runs[0].completed, 0);
    assert_eq!(list.runs[0].counts[4], 2);
    assert_eq!(list.runs[1].name.as_deref(), Some("First"));
    assert_eq!(list.runs[1].completed, 1);
    assert_eq!(list.runs[1].state, qar::RunState::Closed);
}

#[test]
fn accepting_after_review_rejects_a_moved_branch_and_preserves_previous_acceptance() {
    let root = repo();
    let reviewed = local_workflow::review_branch(root.path(), "main").unwrap();
    let initial = directory::accept_expected(root.path(), "main", reviewed.commit_id()).unwrap();
    fs::write(root.path().join("cases/context.md"), "Context changed\n").unwrap();
    git(root.path(), &["add", "."]);
    git(root.path(), &["commit", "-m", "New commit"]);
    assert_eq!(
        directory::accept_expected(root.path(), "main", reviewed.commit_id())
            .unwrap_err()
            .code,
        "destination_changed"
    );
    assert_eq!(
        directory::acceptance(root.path())
            .unwrap()
            .unwrap()
            .commit_id,
        initial.commit_id
    );
    assert!(local_workflow::review_branch(root.path(), "main^").is_err());
    directory::accept(root.path(), "main").unwrap();
    assert_eq!(
        directory::accept_initial(root.path(), "main", reviewed.commit_id())
            .unwrap_err()
            .code,
        "destination_changed"
    );
    assert!(!root.path().join(".qar/runs").exists());
}

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start(config: &Path, cwd: &Path, args: &[&str]) -> (Running, Value) {
    let mut child = Running(
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(args)
            .current_dir(cwd)
            .env("QAR_CONFIG_FILE", config)
            .env("QAR_LOCAL_LISTEN_ADDR", "127.0.0.1:0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let _ = tx.send(line);
    });
    let line = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("No startup record; viewer must not wait for interactive input");
    let record =
        serde_json::from_str(&line).unwrap_or_else(|_| panic!("Invalid startup JSON: {line:?}"));
    (child, record)
}
fn cli(config: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(args)
        .current_dir(cwd)
        .env("QAR_CONFIG_FILE", config)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[tokio::test]
async fn one_command_start_always_creates_and_explicit_open_resumes_without_git() {
    let root = repo();
    let personal = tempfile::tempdir().unwrap();
    let config = identity(personal.path());
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    let rejected = cli(
        &config,
        root.path(),
        &["local", "start", "--no-browser", "--format", "json"],
    );
    assert_eq!(rejected.status.code(), Some(2));
    assert!(directory::acceptance(root.path()).unwrap().is_none());
    let args = [
        "local",
        "start",
        "--branch",
        "main",
        "--name",
        "Smoke",
        "--no-browser",
        "--format",
        "json",
    ];
    let (server, first) = start(&config, root.path(), &args);
    let path = std::path::PathBuf::from(first["path"].as_str().unwrap());
    assert_eq!(first["name"], "Smoke");
    let url = first["url"].as_str().unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let header: Value = client
        .get(format!("{url}/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(header["name"], "Smoke");
    let page = client.get(url).send().await.unwrap().text().await.unwrap();
    assert!(page.contains("Run Smoke"));
    let token = page
        .split("data-ui-token=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let origin = reqwest::Url::parse(url)
        .unwrap()
        .origin()
        .ascii_serialization();
    let written = client
        .post(format!("{url}/case/1"))
        .header("Origin", origin)
        .header("X-Qar-Token", token)
        .json(&serde_json::json!({"status":"passed","details":{"comment":"Saved before stopping"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(written.status(), 200);
    drop(server);
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n[local]\ndefault_branch='main'\n",
    )
    .unwrap();
    let (other, second) = start(&config, root.path(), &args);
    assert_ne!(first["id"], second["id"]);
    drop(other);
    let listing = cli(&config, root.path(), &["local", "list", "--format", "json"]);
    assert!(listing.status.success());
    let listing: Value = serde_json::from_slice(&listing.stdout).unwrap();
    assert_eq!(listing["runs"].as_array().unwrap().len(), 2);
    let archive = personal.path().join("archive");
    let bundle = directory::read(&path).unwrap();
    directory::save(&archive, &bundle, directory::ExpectedTarget::Absent).unwrap();
    fs::remove_file(&config).unwrap(); // Opening/reading requires neither identity nor Git/repository access.
    fs::remove_dir_all(root.path()).unwrap();
    let before = directory::read(&archive).unwrap();
    let (resumed, info) = start(
        &config,
        personal.path(),
        &[
            "local",
            "open",
            archive.to_str().unwrap(),
            "--no-browser",
            "--format",
            "json",
        ],
    );
    assert_eq!(info["id"], first["id"]);
    let header: Value = client
        .get(format!("{}/state", info["url"].as_str().unwrap()))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(header["name"], "Smoke");
    assert_eq!(header["counts"][0], 1);
    drop(resumed);
    assert_eq!(directory::read(&archive).unwrap(), before);
}
