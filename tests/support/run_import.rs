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

fn request(archive: &Bundle, revision: Option<&str>, expected: Option<&str>) -> ImportRequest {
    ImportRequest {
        archive: archive.clone(),
        revision: revision.map(str::to_owned),
        expected_destination: expected.map(str::to_owned),
    }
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
    archive.manifest.format_version = 3;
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
    // Any valid commit is eligible without publication/acceptance.
    let first = run_import::import(pool, project.id, request(&archive, None, None))
        .await
        .unwrap();
    assert!(first.changed);
    let saved = local_runs::read_run(pool, project.id, archive.manifest.id)
        .await
        .unwrap();
    assert_eq!(saved.state, RunState::Open);
    assert_eq!(saved.name, archive.manifest.name);
    assert_eq!(saved.results[0].status, ResultStatus::NotRun);
    assert_eq!(saved.results[0].revision, 1);
    assert_eq!(
        saved.results[0].attribution,
        archive.manifest.results[0].attribution
    );
    assert_eq!(
        saved.results[0].details,
        archive.manifest.results[0].details
    );
    assert_eq!(
        Bundle::try_from(&saved).unwrap().fingerprint().unwrap(),
        archive.fingerprint().unwrap()
    );
    assert!(
        !run_import::import(pool, project.id, request(&archive, None, None))
            .await
            .unwrap()
            .changed
    );
    assert!(
        local_runs::project(pool, project.id)
            .await
            .unwrap()
            .accepted_commit
            .is_none()
    );

    // CLI preview/confirmation: refusal changes nothing, exact confirmation
    // replaces all results instead of merging them.
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("archive");
    archive
        .write_result("2", ResultStatus::Skipped, None, None)
        .unwrap();
    directory::save(&path, &archive, ExpectedTarget::Absent).unwrap();
    let cli_base = base.to_owned();
    let id = project.id.to_string();
    let dir = path.to_str().unwrap().to_owned();
    let rejected =
        tokio::task::spawn_blocking(move || super::cli(&cli_base, &["run", "import", &id, &dir]))
            .await
            .unwrap();
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("confirmation_required"));
    assert_eq!(
        local_runs::read_run(pool, project.id, archive.manifest.id)
            .await
            .unwrap()
            .results
            .len(),
        1
    );
    let preview = run_import::preview(pool, project.id, request(&archive, None, None))
        .await
        .unwrap();
    let fingerprint = preview.destination_fingerprint.unwrap();
    let cli_base = base.to_owned();
    let id = project.id.to_string();
    let dir = path.to_str().unwrap().to_owned();
    let accepted = tokio::task::spawn_blocking(move || {
        super::cli_json(
            &cli_base,
            &[
                "run",
                "import",
                &id,
                &dir,
                "--confirm-replace",
                &fingerprint,
            ],
        )
    })
    .await
    .unwrap();
    assert_eq!(accepted["changed"], true);

    // Advancing source verification to B does not rewrite the local artifact.
    super::git(root, &["checkout", "-b", "edits"]);
    fs::write(root.join("cases/context.md"), "New context\n").unwrap();
    let b = super::commit(root);
    let source =
        AcceptedCatalog::from_published(qar::read_configured_git_catalog(root, None, &b).unwrap())
            .unwrap();
    let mut advanced = Bundle::from_accepted(&source, "cases").unwrap();
    advanced.manifest.id = archive.manifest.id;
    advanced.manifest.created_at = archive.manifest.created_at.clone();
    advanced.manifest.commit_id = a.clone();
    advanced.manifest.results = archive.manifest.results.clone();
    advanced.manifest.name = archive.manifest.name.clone();
    advanced.manifest.format_version = archive.manifest.format_version;
    // A cannot explain these bytes; the rejected import stores nothing.
    assert_eq!(
        run_import::import(pool, project.id, request(&advanced, None, None))
            .await
            .unwrap_err()
            .code,
        "source_mismatch"
    );
    let preview = run_import::preview(pool, project.id, request(&advanced, Some("edits"), None))
        .await
        .unwrap();
    assert_eq!(preview.commit_id, b);
    let expected = preview.destination_fingerprint.unwrap();
    // An intervening result update invalidates the reviewed fingerprint.
    persistent_results::overwrite(
        pool,
        project.id,
        archive.manifest.id,
        "1",
        qar::persistent_results::OverwriteResult {
            status: ResultStatus::Failed,
            details: None,
            expected_revision: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        run_import::import(
            pool,
            project.id,
            request(&advanced, Some(&b), Some(&expected))
        )
        .await
        .unwrap_err()
        .code,
        "destination_changed"
    );
    let preview = run_import::preview(pool, project.id, request(&advanced, Some(&b), None))
        .await
        .unwrap();
    let expected = preview.destination_fingerprint.unwrap();
    run_import::import(
        pool,
        project.id,
        request(&advanced, Some(&b), Some(&expected)),
    )
    .await
    .unwrap();
    let saved = local_runs::read_run(pool, project.id, archive.manifest.id)
        .await
        .unwrap();
    assert_eq!(saved.commit_id, b);
    assert_eq!(saved.origin_commit_id.as_deref(), Some(a.as_str()));
    assert_eq!(advanced.manifest.commit_id, a);
    assert!(
        local_runs::project(pool, project.id)
            .await
            .unwrap()
            .accepted_commit
            .is_none()
    );
    let exported = Bundle::try_from(&saved).unwrap();
    assert!(
        !run_import::import(pool, project.id, request(&exported, None, None))
            .await
            .unwrap()
            .changed
    );

    // Failed replacement rolls back even after deleting old results/updating source.
    let mut incoming = exported.clone();
    incoming.manifest.results.clear();
    incoming
        .write_result("2", ResultStatus::Blocked, None, None)
        .unwrap();
    sqlx::query("ALTER TABLE run_results ADD CONSTRAINT reject_import_fixture CHECK (status <> 'blocked') NOT VALID").execute(pool).await.unwrap();
    assert_eq!(
        run_import::import(
            pool,
            project.id,
            request(&incoming, None, Some(&exported.fingerprint().unwrap()))
        )
        .await
        .unwrap_err()
        .code,
        "storage_failed"
    );
    assert_eq!(
        Bundle::try_from(
            &local_runs::read_run(pool, project.id, archive.manifest.id)
                .await
                .unwrap()
        )
        .unwrap()
        .fingerprint()
        .unwrap(),
        exported.fingerprint().unwrap()
    );
    sqlx::query("ALTER TABLE run_results DROP CONSTRAINT reject_import_fixture")
        .execute(pool)
        .await
        .unwrap();

    // Invalid committed catalog, uncommitted differences, unknown result IDs,
    // and IDs owned by another project cannot be imported.
    fs::write(root.join("cases/context.md"), "- [ ] Missing ID\n").unwrap();
    let invalid = super::commit(root);
    assert_eq!(
        run_import::import(pool, project.id, request(&exported, Some(&invalid), None))
            .await
            .unwrap_err()
            .code,
        "invalid_catalog"
    );
    let mut unknown = exported.clone();
    unknown.manifest.results[0].case_id = "999".into();
    assert_eq!(
        run_import::import(pool, project.id, request(&unknown, None, None))
            .await
            .unwrap_err()
            .code,
        "invalid_archive"
    );
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO projects (id,repository_key,repository_path,published_branch) SELECT $1,$2,repository_path,published_branch FROM projects WHERE id=$3")
        .bind(other).bind(format!("import-isolation-{other}")).bind(project.id).execute(pool).await.unwrap();
    assert_eq!(
        run_import::import(pool, other, request(&exported, None, None))
            .await
            .unwrap_err()
            .code,
        "run_project_conflict"
    );

    // Closure and replacement share the same lock. Neither path can reopen a
    // closed run, including a confirmed import of an older open archive.
    let expected = exported.fingerprint().unwrap();
    let (closing, replacing) = tokio::join!(
        persistent_results::close(pool, project.id, archive.manifest.id),
        run_import::import(pool, project.id, request(&incoming, None, Some(&expected)))
    );
    closing.unwrap();
    if let Err(error) = replacing {
        assert_eq!(error.code, "run_closed");
    }
    let closed = local_runs::read_run(pool, project.id, archive.manifest.id)
        .await
        .unwrap();
    let closed_archive = Bundle::try_from(&closed).unwrap();
    assert_eq!(
        run_import::import(
            pool,
            project.id,
            request(
                &exported,
                None,
                Some(&closed_archive.fingerprint().unwrap())
            )
        )
        .await
        .unwrap_err()
        .code,
        "run_closed"
    );
    assert!(
        !run_import::import(pool, project.id, request(&closed_archive, None, None))
            .await
            .unwrap()
            .changed
    );
    // Closed archives may create new runs; immutability protects destinations.
    let mut new_closed = closed_archive.clone();
    new_closed.manifest.id = Uuid::new_v4();
    run_import::import(pool, project.id, request(&new_closed, None, None))
        .await
        .unwrap();
    assert_eq!(
        local_runs::read_run(pool, project.id, new_closed.manifest.id)
            .await
            .unwrap()
            .state,
        RunState::Closed
    );
}
