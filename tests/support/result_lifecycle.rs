use qar::{
    ResultStatus as Status, RunState, local_runs,
    persistent_results::{self as results, OverwriteResult, RecordResult},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::process::Command;
use uuid::Uuid;

fn record(status: Status, details: Option<Value>) -> RecordResult {
    RecordResult { status, details }
}
fn overwrite(revision: i64, status: Status, details: Option<Value>) -> OverwriteResult {
    OverwriteResult {
        status,
        details,
        expected_revision: revision,
    }
}

async fn cli(base: &str, args: Vec<String>) -> std::process::Output {
    let base = base.to_owned();
    tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(args)
            .args(["--service", &base, "--format", "json"])
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}
fn response(output: std::process::Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).into()).collect()
}

pub async fn check(
    pool: &PgPool,
    base: &str,
    project: Uuid,
    run: Uuid,
    other_project: Uuid,
    other_run: Uuid,
) {
    let initial = local_runs::read_run(pool, project, run).await.unwrap();
    assert_eq!(initial.state, RunState::Open);
    assert!(initial.closed_at.is_none() && initial.results.is_empty());
    assert_eq!(
        results::overwrite(pool, project, run, "2", overwrite(1, Status::Passed, None))
            .await
            .unwrap_err()
            .code,
        "result_missing"
    );
    assert_eq!(
        results::record(pool, project, run, "999", record(Status::Passed, None))
            .await
            .unwrap_err()
            .code,
        "unknown_case"
    );
    assert_eq!(
        results::record(pool, project, run, "01", record(Status::Passed, None))
            .await
            .unwrap_err()
            .code,
        "invalid_result"
    );
    assert_eq!(
        results::record(pool, other_project, run, "1", record(Status::Passed, None))
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    assert_eq!(
        results::close(pool, other_project, run)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    assert_eq!(
        results::record(pool, project, other_run, "1", record(Status::Passed, None))
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    let details = json!({"comment":"Unicode 🦀 and \u{0} remain data", "defect":"BUG-7", "nested":[null,true,42]});
    let first = results::record(
        pool,
        project,
        run,
        "1",
        record(Status::Passed, Some(details.clone())),
    )
    .await
    .unwrap();
    assert_eq!(first.revision, 1);
    assert_eq!(first.execution_version, "unknown");
    let saved = local_runs::read_run(pool, project, run).await.unwrap();
    assert_eq!(saved.results[0], first);
    assert_eq!(saved.documents[0].source, initial.documents[0].source);
    assert_eq!(
        results::record(pool, project, run, "1", record(Status::Failed, None))
            .await
            .unwrap_err()
            .code,
        "result_exists"
    );
    assert_eq!(
        results::overwrite(pool, project, run, "1", overwrite(0, Status::Failed, None))
            .await
            .unwrap_err()
            .code,
        "invalid_result"
    );
    let second = results::overwrite(
        pool,
        project,
        run,
        "1",
        overwrite(1, Status::Failed, Some(json!({"comment":"replacement"}))),
    )
    .await
    .unwrap();
    assert_eq!(second.revision, 2);
    assert_eq!(second.details, Some(json!({"comment":"replacement"})));
    assert_eq!(
        results::overwrite(
            pool,
            project,
            run,
            "1",
            overwrite(1, Status::Passed, Some(details))
        )
        .await
        .unwrap_err()
        .code,
        "revision_conflict"
    );
    assert_eq!(
        local_runs::read_run(pool, project, run)
            .await
            .unwrap()
            .results[0],
        second
    );
    let third = results::overwrite(pool, project, run, "1", overwrite(2, Status::Skipped, None))
        .await
        .unwrap();
    assert!(third.details.is_none());
    results::overwrite(
        pool,
        project,
        run,
        "1",
        overwrite(3, Status::Blocked, Some(json!("waiting"))),
    )
    .await
    .unwrap();
    let (a, b) = tokio::join!(
        results::overwrite(
            pool,
            project,
            run,
            "1",
            overwrite(4, Status::Passed, Some(json!("client A")))
        ),
        results::overwrite(
            pool,
            project,
            run,
            "1",
            overwrite(4, Status::Failed, Some(json!("client B")))
        )
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let winner = match (a, b) {
        (Ok(winner), Err(error)) | (Err(error), Ok(winner)) => {
            assert_eq!(error.code, "revision_conflict");
            winner
        }
        _ => panic!("Concurrent overwrites did not conflict"),
    };
    assert_eq!(winner.revision, 5);
    assert_eq!(
        local_runs::read_run(pool, project, run)
            .await
            .unwrap()
            .results[0],
        winner
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM run_results WHERE run_id=$1")
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "Only the latest result is retained");
    let independent = results::record(pool, project, run, "2", record(Status::Skipped, None))
        .await
        .unwrap();
    assert_eq!(independent.revision, 1);
    assert!(
        local_runs::read_run(pool, other_project, other_run)
            .await
            .unwrap()
            .results
            .is_empty()
    );
    let bad_fk = sqlx::query("INSERT INTO run_results (run_id,catalog_id,case_id,status,revision) VALUES ($1,$2,'999','passed',1)")
        .bind(run).bind(initial.starting_catalog_id).execute(pool).await;
    assert!(
        bad_fk.is_err(),
        "The database rejects cases outside the run"
    );
    let other_catalog = local_runs::read_run(pool, other_project, other_run)
        .await
        .unwrap()
        .starting_catalog_id;
    let bad_fk = sqlx::query("INSERT INTO run_results (run_id,catalog_id,case_id,status,revision) VALUES ($1,$2,'1','passed',1)")
        .bind(run).bind(other_catalog).execute(pool).await;
    assert!(
        bad_fk.is_err(),
        "The database rejects results bound to a different catalog"
    );

    let closed = results::close(pool, project, run).await.unwrap();
    assert_eq!(closed.state, RunState::Closed);
    assert_eq!(closed.results.len(), 2);
    assert!(closed.closed_at.is_some());
    assert_eq!(
        results::close(pool, project, run).await.unwrap_err().code,
        "run_closed"
    );
    assert_eq!(
        results::overwrite(pool, project, run, "1", overwrite(5, Status::Blocked, None))
            .await
            .unwrap_err()
            .code,
        "run_closed"
    );
    assert_eq!(
        local_runs::read_run(pool, project, run)
            .await
            .unwrap()
            .closed_at,
        closed.closed_at
    );

    // Two simultaneous first writers cannot accidentally overwrite each other.
    let fresh = local_runs::create_run(pool, project).await.unwrap();
    let (a, b) = tokio::join!(
        results::record(pool, project, fresh.id, "1", record(Status::Passed, None)),
        results::record(pool, project, fresh.id, "1", record(Status::Failed, None))
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let error = a.err().or_else(|| b.err()).unwrap();
    assert_eq!(error.code, "result_exists");
    let overflow = local_runs::create_run(pool, project).await.unwrap();
    results::record(
        pool,
        project,
        overflow.id,
        "1",
        record(Status::Passed, None),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE run_results SET revision=9223372036854775807 WHERE run_id=$1")
        .bind(overflow.id)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        results::overwrite(
            pool,
            project,
            overflow.id,
            "1",
            overwrite(i64::MAX, Status::Failed, None)
        )
        .await
        .unwrap_err()
        .code,
        "revision_exhausted"
    );
    let saved = local_runs::read_run(pool, project, overflow.id)
        .await
        .unwrap();
    assert_eq!(saved.results[0].revision, i64::MAX);
    assert_eq!(saved.results[0].status, Status::Passed);

    // Both orders are valid: commit the write before closure, or reject it.
    for _ in 0..4 {
        let racing = local_runs::create_run(pool, project).await.unwrap();
        let (write, close) = tokio::join!(
            results::record(pool, project, racing.id, "1", record(Status::Passed, None)),
            results::close(pool, project, racing.id)
        );
        let closed = close.unwrap();
        assert_eq!(closed.state, RunState::Closed);
        match write {
            Ok(_) => assert_eq!(closed.results.len(), 1),
            Err(error) => {
                assert_eq!(error.code, "run_closed");
                assert!(closed.results.is_empty());
            }
        }
        assert_eq!(
            results::record(pool, project, racing.id, "2", record(Status::Failed, None))
                .await
                .unwrap_err()
                .code,
            "run_closed"
        );
    }
    let empty = local_runs::create_run(pool, project).await.unwrap();
    let (a, b) = tokio::join!(
        results::close(pool, project, empty.id),
        results::close(pool, project, empty.id)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(a.err().or_else(|| b.err()).unwrap().code, "run_closed");
    assert!(
        local_runs::read_run(pool, project, empty.id)
            .await
            .unwrap()
            .results
            .is_empty()
    );

    // Exercise actual CLI/HTTP record, PUT overwrite, read, and closure.
    let cli_run = local_runs::create_run(pool, project).await.unwrap();
    let project_id = project.to_string();
    let run_id = cli_run.id.to_string();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), r#"{"comment":"CLI failure","defect":"BUG-9"}"#).unwrap();
    let recorded = response(
        cli(
            base,
            args(&[
                "result",
                "record",
                &project_id,
                &run_id,
                "1",
                "--status",
                "failed",
                "--details-file",
                file.path().to_str().unwrap(),
            ]),
        )
        .await,
    );
    assert_eq!(recorded["revision"], 1);
    assert_eq!(recorded["details"]["defect"], "BUG-9");
    let replaced = response(
        cli(
            base,
            args(&[
                "result",
                "overwrite",
                &project_id,
                &run_id,
                "1",
                "--expected-revision",
                "1",
                "--status",
                "passed",
            ]),
        )
        .await,
    );
    assert_eq!(replaced["revision"], 2);
    assert!(replaced["details"].is_null());
    let archive_root = tempfile::tempdir().unwrap();
    let archive_path = archive_root.path().join("export");
    let exported = response(
        cli(
            base,
            args(&[
                "run",
                "export",
                &project_id,
                &run_id,
                "--out",
                archive_path.to_str().unwrap(),
            ]),
        )
        .await,
    );
    assert_eq!(exported["id"], run_id);
    let local = qar::directory::read(&archive_path).unwrap();
    assert_eq!(local.manifest.id, cli_run.id);
    assert_eq!(local.manifest.results[0].revision, 2);
    assert_eq!(local.state(), RunState::Open);
    // The exported run is independently executable without updating its source.
    qar::directory::write_result(&archive_path, "2", Status::Skipped, None, None).unwrap();
    assert_eq!(
        local_runs::read_run(pool, project, cli_run.id)
            .await
            .unwrap()
            .results
            .len(),
        1
    );
    let invalid = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get(format!(
            "{base}/api/projects/{other_project}/runs/{}/archive",
            cli_run.id
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 404);
    let stale = cli(
        base,
        args(&[
            "result",
            "overwrite",
            &project_id,
            &run_id,
            "1",
            "--expected-revision",
            "1",
            "--status",
            "failed",
        ]),
    )
    .await;
    assert_eq!(stale.status.code(), Some(2));
    assert!(
        String::from_utf8(stale.stderr)
            .unwrap()
            .contains("revision_conflict")
    );
    let closed = response(cli(base, args(&["run", "close", &project_id, &run_id])).await);
    assert_eq!(closed["state"], "closed");
    assert!(closed["closed_at"].is_string());
    let rejected = cli(
        base,
        args(&[
            "result",
            "record",
            &project_id,
            &run_id,
            "2",
            "--status",
            "skipped",
        ]),
    )
    .await;
    assert_eq!(rejected.status.code(), Some(2));
    assert!(
        String::from_utf8(rejected.stderr)
            .unwrap()
            .contains("run_closed")
    );

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for payload in [
        json!({"status":"pending"}),
        json!({"status":"passed","execution_version":"known"}),
        json!({"status":"passed","expected_revision":1}),
    ] {
        let response = client
            .post(format!(
                "{base}/api/projects/{project}/runs/{cli_run_id}/results/1",
                cli_run_id = cli_run.id
            ))
            .json(&payload)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
    }
    let response = client
        .put(format!(
            "{base}/api/projects/{project}/runs/{cli_run_id}/results/1",
            cli_run_id = cli_run.id
        ))
        .json(&json!({"status":"passed"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
}
