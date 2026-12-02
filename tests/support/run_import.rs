use qar::{
    AcceptedCatalog, ResultStatus, RunState,
    directory::{self, ExpectedTarget},
    local_runs::{self, RegisterProject},
    persistent_results,
    portable::Bundle,
    run_import::{self, ImportRequest},
};
use serde_json::json;
use sqlx::PgPool;
use std::fs;
use uuid::Uuid;

fn request(archive: &Bundle, revision: Option<&str>) -> ImportRequest {
    ImportRequest {
        archive: archive.clone(),
        revision: revision.map(str::to_owned),
    }
}
async fn fingerprint(pool: &PgPool, project: Uuid, run: Uuid) -> String {
    Bundle::try_from(&local_runs::read_run(pool, project, run).await.unwrap())
        .unwrap()
        .fingerprint()
        .unwrap()
}

pub async fn check(pool: &PgPool, base: &str) {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    super::git(root, &["init"]);
    super::git(root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    super::git(root, &["config", "user.name", "qar tests"]);
    super::git(root, &["config", "user.email", "qar@example.invalid"]);
    super::git(root, &["config", "core.autocrlf", "false"]);
    fs::create_dir(root.join("cases")).unwrap();
    fs::write(
        root.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::write(
        root.join("cases/a.md"),
        "Context 🦀\0\r\n- [ ] Login <!-- test id=1 -->\r\n- [ ] Logout <!-- test id=2 -->\r\n",
    )
    .unwrap();
    let a = super::commit(root);
    let original =
        AcceptedCatalog::from_published(qar::read_configured_git_catalog(root, None, &a).unwrap())
            .unwrap();
    let mut archive = Bundle::from_accepted(&original, "cases").unwrap();
    archive.manifest.name = Some("Imported local smoke".into());
    archive.manifest.format_version = 4;
    archive.manifest.source_branch = Some("main".into());
    archive
        .write_result_attributed(
            "1",
            ResultStatus::NotRun,
            Some(json!({"comment":"Executed\0locally"})),
            None,
            Some(
                qar::local_identity::Attribution::new(qar::local_identity::UserIdentity {
                    name: "Imported agent".into(),
                    email: "agent@example.invalid".into(),
                    kind: qar::local_identity::ActorKind::Agent,
                })
                .unwrap(),
            ),
        )
        .unwrap();
    let project = local_runs::register(
        pool,
        RegisterProject {
            repository_path: root.into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    assert!(project.accepted_commit.is_none());
    let first = run_import::import(pool, project.id, None, request(&archive, None))
        .await
        .unwrap();
    assert_ne!(first.id, archive.manifest.id);
    assert_eq!(first.source_run_id, archive.manifest.id);
    let saved = local_runs::read_run(pool, project.id, first.id)
        .await
        .unwrap();
    assert_eq!(saved.state, RunState::Open);
    assert_eq!(saved.name, archive.manifest.name);
    assert_eq!(saved.source_branch.as_deref(), Some("main"));
    assert_eq!(
        local_runs::list_runs(pool, project.id, Default::default())
            .await
            .unwrap()
            .runs[0]
            .source_branch
            .as_deref(),
        Some("main")
    );
    assert_eq!(saved.results[0].status, ResultStatus::NotRun);
    assert_eq!(saved.results[0].revision, 1);
    assert_eq!(
        saved.results[0].details,
        archive.manifest.results[0].details
    );
    assert_eq!(
        saved.results[0].attribution,
        archive.manifest.results[0].attribution
    );
    let mut expected = archive.clone();
    expected.manifest.id = first.id;
    let original_fingerprint = expected.fingerprint().unwrap();
    assert_eq!(
        fingerprint(pool, project.id, first.id).await,
        original_fingerprint
    );
    assert_eq!(first.fingerprint, original_fingerprint);
    let again = run_import::import(pool, project.id, None, request(&archive, None))
        .await
        .unwrap();
    assert_ne!(again.id, first.id);
    assert_ne!(again.id, archive.manifest.id);

    // Even an archive carrying an existing database ID creates an independent run.
    archive.manifest.id = first.id;
    archive
        .write_result("2", ResultStatus::Skipped, None, None)
        .unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("archive");
    directory::save(&path, &archive, ExpectedTarget::Absent).unwrap();
    let cli_base = base.to_owned();
    let id = project.id.to_string();
    let dir = path.to_str().unwrap().to_owned();
    let uploaded = tokio::task::spawn_blocking(move || {
        super::cli_json(&cli_base, &["run", "import", &id, &dir])
    })
    .await
    .unwrap();
    let uploaded_id: Uuid = uploaded["id"].as_str().unwrap().parse().unwrap();
    assert_ne!(uploaded_id, first.id);
    assert_eq!(uploaded["source_run_id"], first.id.to_string());
    assert_eq!(
        local_runs::read_run(pool, project.id, uploaded_id)
            .await
            .unwrap()
            .results
            .len(),
        2
    );
    assert_eq!(
        fingerprint(pool, project.id, first.id).await,
        original_fingerprint
    );
    assert_eq!(directory::read(&path).unwrap().manifest.id, first.id);
    // Legacy replacement requests are rejected, never silently reinterpreted.
    let response = reqwest::Client::new()
        .post(format!("{base}/api/projects/{}/runs/import", project.id))
        .json(&json!({"archive":archive,"expected_destination":original_fingerprint}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);

    // Verification may use a later valid commit, without changing local bytes or acceptance.
    super::git(root, &["checkout", "-b", "edits"]);
    fs::write(root.join("cases/context.md"), "New context\n").unwrap();
    let b = super::commit(root);
    let source =
        AcceptedCatalog::from_published(qar::read_configured_git_catalog(root, None, &b).unwrap())
            .unwrap();
    let mut advanced = Bundle::from_accepted(&source, "cases").unwrap();
    advanced.manifest.id = first.id;
    advanced.manifest.commit_id = a.clone();
    advanced.manifest.results = archive.manifest.results.clone();
    advanced.manifest.name = archive.manifest.name.clone();
    advanced.manifest.format_version = 4;
    advanced.manifest.source_branch = Some("main".into());
    assert_eq!(
        run_import::import(pool, project.id, None, request(&advanced, None))
            .await
            .unwrap_err()
            .code,
        "source_mismatch"
    );
    let preview = run_import::preview(pool, project.id, None, request(&advanced, Some("edits")))
        .await
        .unwrap();
    assert_eq!(preview.commit_id, b);
    assert_eq!(preview.source_run_id, first.id);
    let created = run_import::import(
        pool,
        project.id,
        None,
        request(&advanced, Some(&preview.commit_id)),
    )
    .await
    .unwrap();
    let saved = local_runs::read_run(pool, project.id, created.id)
        .await
        .unwrap();
    assert!(saved.source_branch.is_none());
    assert_eq!(saved.commit_id, b);
    assert_eq!(saved.origin_commit_id.as_deref(), Some(a.as_str()));
    assert_eq!(advanced.manifest.commit_id, a);
    assert_eq!(
        fingerprint(pool, project.id, first.id).await,
        original_fingerprint
    );
    assert!(
        local_runs::project(pool, project.id)
            .await
            .unwrap()
            .accepted_commit
            .is_none()
    );

    // A failed result insertion rolls back the new run, leaving old runs intact.
    let mut incoming = Bundle::try_from(&saved).unwrap();
    incoming.manifest.results.clear();
    incoming
        .write_result("2", ResultStatus::Blocked, None, None)
        .unwrap();
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE project_id=$1")
        .bind(project.id)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE run_results ADD CONSTRAINT reject_import_fixture CHECK (status <> 'blocked') NOT VALID").execute(pool).await.unwrap();
    let rejected = run_import::import(pool, project.id, None, request(&incoming, None))
        .await
        .unwrap_err();
    sqlx::query("ALTER TABLE run_results DROP CONSTRAINT reject_import_fixture")
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(rejected.code, "storage_failed");
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE project_id=$1")
        .bind(project.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(before, after);
    assert_eq!(
        fingerprint(pool, project.id, first.id).await,
        original_fingerprint
    );

    // Closure and uploads do not operate on the same run, even with the same source ID.
    let (closing, copying) = tokio::join!(
        persistent_results::close(pool, project.id, first.id),
        run_import::import(pool, project.id, None, request(&archive, None))
    );
    let closed = closing.unwrap();
    let copied = copying.unwrap();
    assert_ne!(closed.id, copied.id);
    assert_eq!(
        local_runs::read_run(pool, project.id, copied.id)
            .await
            .unwrap()
            .state,
        RunState::Open
    );
    let closed_archive = Bundle::try_from(&closed).unwrap();
    let closed_fingerprint = closed_archive.fingerprint().unwrap();
    let closed_copy = run_import::import(pool, project.id, None, request(&closed_archive, None))
        .await
        .unwrap();
    assert_ne!(closed_copy.id, closed.id);
    assert_eq!(
        local_runs::read_run(pool, project.id, closed_copy.id)
            .await
            .unwrap()
            .state,
        RunState::Closed
    );
    assert_eq!(
        fingerprint(pool, project.id, closed.id).await,
        closed_fingerprint
    );

    // Concurrent uploads never become replacement attempts.
    let (one, two) = tokio::join!(
        run_import::import(pool, project.id, None, request(&archive, None)),
        run_import::import(pool, project.id, None, request(&archive, None))
    );
    assert_ne!(one.unwrap().id, two.unwrap().id);
    fs::write(root.join("cases/context.md"), "- [ ] Missing ID\n").unwrap();
    let invalid = super::commit(root);
    assert_eq!(
        run_import::import(pool, project.id, None, request(&archive, Some(&invalid)))
            .await
            .unwrap_err()
            .code,
        "invalid_catalog"
    );
    let mut unknown = archive.clone();
    unknown.manifest.results[0].case_id = "999".into();
    assert_eq!(
        run_import::import(pool, project.id, None, request(&unknown, None))
            .await
            .unwrap_err()
            .code,
        "invalid_archive"
    );
    let missing = Uuid::new_v4();
    assert_eq!(
        run_import::import(pool, missing, None, request(&archive, None))
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
}
