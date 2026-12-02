use qar::{
    local_runs::{self, RegisterProject},
    service::{LocalService, ServiceConfig, ServiceError},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tokio::{
    sync::oneshot,
    time::{Duration, timeout},
};
use uuid::Uuid;
mod allocation;
mod live_viewer;
mod project_sources;
mod result_lifecycle;
mod run_import;
mod run_listing;

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("Git required");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
fn commit(root: &Path) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "Pilot fixture"]);
    git(root, &["rev-parse", "HEAD"])
}
fn cli(base: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(args)
        .args(["--service", base, "--format", "json"])
        .output()
        .unwrap()
}
fn cli_json(base: &str, args: &[&str]) -> Value {
    let output = cli(base, args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

pub async fn check(url: &str) {
    let identity_root = tempfile::tempdir().unwrap();
    let identity_file = identity_root.path().join("config.toml");
    fs::write(&identity_file, "version=1\n[user]\nname='Service test'\nemail='service@example.invalid'\nkind='automation'\n").unwrap();
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init"]);
    git(root.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(root.path(), &["config", "user.name", "qar tests"]);
    git(
        root.path(),
        &["config", "user.email", "qar@example.invalid"],
    );
    git(root.path(), &["config", "core.autocrlf", "false"]);
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(root.path().join("cases/a.md"), "- [ ] New case\n").unwrap();
    commit(root.path());
    let service = LocalService::start(
        ServiceConfig::from_values(Some(url), Some("127.0.0.1:0"))
            .unwrap()
            .with_git_cache_dir(root.path().join("remote-cache-root"))
            .unwrap(),
    )
    .await
    .unwrap()
    .with_identity_file(identity_file.clone());
    let address = service.local_address().unwrap();
    let base = format!("http://{address}");
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(
        service.serve(async { stopped.await.map_err(|_| ServiceError::SignalFailed) }),
    );
    let pool = PgPool::connect(url).await.unwrap();
    allocation::check(&pool, &base).await;
    // CLI uses a subprocess, so HTTP continues on the async runtime worker.
    let cli_base = base.clone();
    let path = root.path().to_str().unwrap().to_owned();
    let registered = tokio::task::spawn_blocking(move || {
        cli_json(
            &cli_base,
            &[
                "project",
                "register",
                "--repo-root",
                &path,
                "--branch",
                "main",
            ],
        )
    })
    .await
    .unwrap();
    let project: Uuid = registered["id"].as_str().unwrap().parse().unwrap();
    let again = local_runs::register(
        &pool,
        RegisterProject {
            repository_path: root.path().into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(again.id, project);
    assert_eq!(
        local_runs::register(
            &pool,
            RegisterProject {
                repository_path: root.path().into(),
                published_branch: "other".into()
            }
        )
        .await
        .unwrap_err()
        .code,
        "settings_conflict"
    );
    assert_eq!(
        local_runs::create_run(&pool, project)
            .await
            .unwrap_err()
            .code,
        "no_accepted_catalog"
    );
    assert_eq!(
        local_runs::accept(&pool, project).await.unwrap_err().code,
        "invalid_catalog"
    );
    assert!(
        local_runs::project(&pool, project)
            .await
            .unwrap()
            .accepted_commit
            .is_none()
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalogs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    let source = "# Café\r\n\r\nSetup\0instructions\r\n\r\n- [ ] Login <!-- test id=1 -->\r\n  - [ ] Nested step\r\n- [ ] Logout <!-- test id=2 -->\r\n";
    fs::write(root.path().join("cases/a.md"), source).unwrap();
    fs::write(
        root.path().join("cases/context.md"),
        "# Context\n\nRead setup before execution.\n",
    )
    .unwrap();
    let accepted = commit(root.path());
    let accepted_project = local_runs::accept(&pool, project).await.unwrap();
    assert_eq!(
        accepted_project.accepted_commit.as_deref(),
        Some(accepted.as_str())
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM document_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0, "Acceptance must not materialize snapshots");
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Unsaved working draft\n",
    )
    .unwrap();
    // Concurrent first runs share exactly one complete catalog and its index.
    let (one, two) = tokio::join!(
        local_runs::create_run(&pool, project),
        local_runs::create_run(&pool, project)
    );
    let one = one.unwrap();
    let two = two.unwrap();
    assert_ne!(one.id, two.id);
    assert_eq!(one.starting_catalog_id, two.starting_catalog_id);
    assert_eq!(one.documents[0].source.as_bytes(), source.as_bytes());
    assert_eq!(one.documents.len(), 2);
    let case = &one.cases[0];
    assert_eq!(case.id, "1");
    assert!(
        one.documents[0].source[case.source_start as usize..case.source_end as usize]
            .contains("Nested step")
    );
    assert_eq!(
        local_runs::read_run(&pool, Uuid::new_v4(), one.id)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog_cases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 2);

    // A failed materialization rolls back every inserted catalog/document row.
    // The generated fixture constraint deliberately rejects the final run insert.
    sqlx::query("ALTER TABLE runs ADD CONSTRAINT reject_pilot_run CHECK (false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    fs::write(root.path().join("cases/a.md"), source).unwrap();
    fs::write(
        root.path().join("cases/context.md"),
        "# Temporary rollback fixture\n",
    )
    .unwrap();
    fs::rename(
        root.path().join("cases/a.md"),
        root.path().join("cases/renamed.md"),
    )
    .unwrap();
    commit(root.path());
    local_runs::accept(&pool, project).await.unwrap();
    assert_eq!(
        local_runs::create_run(&pool, project)
            .await
            .unwrap_err()
            .code,
        "storage_failed"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalogs")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM document_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        count, 2,
        "Failed creation must roll back newly inserted document bytes"
    );
    sqlx::query("ALTER TABLE runs DROP CONSTRAINT reject_pilot_run")
        .execute(&pool)
        .await
        .unwrap();
    fs::write(
        root.path().join("cases/context.md"),
        "# Context\n\nRead setup before execution.\n",
    )
    .unwrap();
    let renamed = commit(root.path());
    local_runs::accept(&pool, project).await.unwrap();
    let three = local_runs::create_run(&pool, project).await.unwrap();
    assert_eq!(three.commit_id, renamed);
    assert_ne!(three.starting_catalog_id, one.starting_catalog_id);
    let old_version = one
        .documents
        .iter()
        .find(|doc| doc.path == "a.md")
        .unwrap()
        .document_version_id;
    assert_eq!(
        three
            .documents
            .iter()
            .find(|doc| doc.path == "renamed.md")
            .unwrap()
            .document_version_id,
        old_version
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM document_versions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        count, 2,
        "A rename reuses exact bytes, including context-only documents"
    );
    // Rejecting a newer invalid branch keeps the old accepted catalog eligible.
    fs::write(
        root.path().join("cases/renamed.md"),
        "- [ ] Invalid new draft\n",
    )
    .unwrap();
    commit(root.path());
    assert_eq!(
        local_runs::accept(&pool, project).await.unwrap_err().code,
        "invalid_catalog"
    );
    assert_eq!(
        local_runs::project(&pool, project)
            .await
            .unwrap()
            .accepted_commit
            .as_deref(),
        Some(renamed.as_str())
    );

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let state: Value = client
        .get(format!("{base}/api/projects/{project}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["published_state"], "differs");
    let response = client
        .post(format!("{base}/api/projects/{project}/runs"))
        .header("Origin", "http://example.invalid")
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let response = client
        .post(format!("{base}/api/projects/{project}/runs"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let response = client
        .post(format!("{base}/api/projects/{project}/runs"))
        .json(&json!({"revision":"HEAD"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let cli_base = base.clone();
    let id = project.to_string();
    let created = tokio::task::spawn_blocking(move || cli_json(&cli_base, &["run", "create", &id]))
        .await
        .unwrap();
    assert_eq!(created["commit_id"], renamed);
    // Distinct repositories can reuse case IDs and identical bytes without
    // sharing project identity, versions, or access to each other's runs.
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init"]);
    git(other.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(other.path(), &["config", "user.name", "qar tests"]);
    git(
        other.path(),
        &["config", "user.email", "qar@example.invalid"],
    );
    git(other.path(), &["config", "core.autocrlf", "false"]);
    fs::create_dir(other.path().join("cases")).unwrap();
    fs::write(other.path().join("cases/a.md"), source).unwrap();
    commit(other.path());
    let other_project = local_runs::register(
        &pool,
        RegisterProject {
            repository_path: other.path().into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    local_runs::accept(&pool, other_project.id).await.unwrap();
    let other_run = local_runs::create_run(&pool, other_project.id)
        .await
        .unwrap();
    assert_ne!(other_run.documents[0].document_version_id, old_version);
    assert_eq!(other_run.cases[0].id, "1");
    assert_eq!(
        local_runs::read_run(&pool, other_project.id, one.id)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    let violation =
        sqlx::query("INSERT INTO runs (id,project_id,starting_catalog_id) VALUES ($1,$2,$3)")
            .bind(Uuid::new_v4())
            .bind(other_project.id)
            .bind(one.starting_catalog_id)
            .execute(&pool)
            .await;
    assert!(
        violation.is_err(),
        "Database must reject cross-project catalog references"
    );
    let worktree = other.path().join("linked");
    git(
        root.path(),
        &["worktree", "add", "--detach", worktree.to_str().unwrap()],
    );
    let linked = local_runs::register(
        &pool,
        RegisterProject {
            repository_path: worktree,
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(linked.id, project);
    result_lifecycle::check(
        &pool,
        &base,
        project,
        one.id,
        other_project.id,
        other_run.id,
    )
    .await;
    run_listing::check(&pool, &base, project, other_project.id, other_run.id).await;
    run_import::check(&pool, &base).await;
    live_viewer::check(&pool, &base, project, other_project.id).await;
    project_sources::check(&pool, &base, root.path()).await;
    drop(other);
    stop.send(()).unwrap();
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    // Restart plus source removal: historical reads and cached creation need no Git.
    drop(root);
    let service =
        LocalService::start(ServiceConfig::from_values(Some(url), Some("127.0.0.1:0")).unwrap())
            .await
            .unwrap()
            .with_identity_file(identity_file.clone());
    let base = format!("http://{}", service.local_address().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(
        service.serve(async { stopped.await.map_err(|_| ServiceError::SignalFailed) }),
    );
    let id = project.to_string();
    let run = one.id.to_string();
    let saved = tokio::task::spawn_blocking(move || cli_json(&base, &["run", "show", &id, &run]))
        .await
        .unwrap();
    assert_eq!(saved["documents"][0]["source"], source);
    assert_eq!(saved["commit_id"], accepted);
    assert_eq!(saved["state"], "closed");
    assert!(saved["closed_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(saved["results"].as_array().unwrap().len(), 2);
    assert_eq!(saved["results"][0]["revision"], 5);
    assert_eq!(saved["results"][0]["execution_version"], "unknown");
    let cached = local_runs::create_run(&pool, project).await.unwrap();
    assert_eq!(cached.starting_catalog_id, three.starting_catalog_id);
    stop.send(()).unwrap();
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    pool.close().await;
}
