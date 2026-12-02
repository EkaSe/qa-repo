use qar::{
    AcceptedCatalog, ResultStatus, local_runs, portable::Bundle, remote_git::RemoteCatalog,
    run_import,
};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn check(pool: &PgPool, project: Uuid, source: &AcceptedCatalog) {
    let acquired = || RemoteCatalog {
        catalog: source.clone(),
        managed_directory: "cases".into(),
        source_branch: Some("main".into()),
    };
    let mut archive = Bundle::from_accepted(source, "cases").unwrap();
    let id = source.cases()[0].id();
    archive
        .write_result(
            id,
            ResultStatus::Failed,
            Some(serde_json::json!({"comment":"Local failure"})),
            None,
        )
        .unwrap();
    let original = archive.manifest.id;
    let expected = || local_runs::project(pool, project);
    let first =
        run_import::import_acquired(pool, expected().await.unwrap(), archive.clone(), acquired())
            .await
            .unwrap();
    let second =
        run_import::import_acquired(pool, expected().await.unwrap(), archive.clone(), acquired())
            .await
            .unwrap();
    assert_ne!(first.id, original);
    assert_ne!(first.id, second.id);
    let saved = local_runs::read_run(pool, project, first.id).await.unwrap();
    assert_eq!(saved.results[0].status, ResultStatus::Failed);
    assert_eq!(saved.results[0].revision, 1);
    assert_eq!(
        saved.results[0].details,
        archive.manifest.results[0].details
    );
    archive.close().unwrap();
    let closed =
        run_import::import_acquired(pool, expected().await.unwrap(), archive.clone(), acquired())
            .await
            .unwrap();
    assert_eq!(
        local_runs::read_run(pool, project, closed.id)
            .await
            .unwrap()
            .state,
        qar::RunState::Closed
    );
    let mut stale = expected().await.unwrap();
    stale.published_branch = "changed".into();
    assert_eq!(
        run_import::import_acquired(pool, stale, archive.clone(), acquired())
            .await
            .unwrap_err()
            .code,
        "source_changed"
    );
    let mut wrong = archive.clone();
    wrong.manifest.managed_directory = "other".into();
    assert_eq!(
        run_import::import_acquired(pool, expected().await.unwrap(), wrong, acquired())
            .await
            .unwrap_err()
            .code,
        "source_mismatch"
    );
    let mut retargeted = archive.clone();
    retargeted.manifest.commit_id = "a".repeat(40);
    retargeted.manifest.format_version = 4;
    retargeted.manifest.source_branch = Some("local".into());
    let retargeted =
        run_import::import_acquired(pool, expected().await.unwrap(), retargeted, acquired())
            .await
            .unwrap();
    let saved = local_runs::read_run(pool, project, retargeted.id)
        .await
        .unwrap();
    assert_eq!(saved.origin_commit_id, Some("a".repeat(40)));
    assert!(saved.source_branch.is_none());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE project_id=$1")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("ALTER TABLE runs ADD CONSTRAINT reject_import_fixture CHECK(project_id <> '{project}'::uuid) NOT VALID"))).execute(pool).await.unwrap();
    assert_eq!(
        run_import::import_acquired(pool, expected().await.unwrap(), archive, acquired())
            .await
            .unwrap_err()
            .code,
        "storage_failed"
    );
    sqlx::query("ALTER TABLE runs DROP CONSTRAINT reject_import_fixture")
        .execute(pool)
        .await
        .unwrap();
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE project_id=$1")
        .bind(project)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, after);
}
