use qar::{
    ResultStatus, RunState,
    local_runs::{self, RunListOptions},
    persistent_results::{self, OverwriteResult, RecordResult},
};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn check(
    pool: &PgPool,
    base: &str,
    foreign_project: Uuid,
    project: Uuid,
    existing: Uuid,
) {
    let a = local_runs::create_run(pool, project).await.unwrap();
    let b = local_runs::create_run(pool, project).await.unwrap();
    for (run, case, status) in [
        (a.id, "1", ResultStatus::Passed),
        (a.id, "2", ResultStatus::Blocked),
        (b.id, "1", ResultStatus::Failed),
        (b.id, "2", ResultStatus::Skipped),
    ] {
        persistent_results::record(
            pool,
            project,
            run,
            case,
            RecordResult {
                status,
                details: None,
            },
        )
        .await
        .unwrap();
    }
    persistent_results::close(pool, project, existing)
        .await
        .unwrap();
    persistent_results::close(pool, project, a.id)
        .await
        .unwrap();
    // Exact timestamp ties must still paginate without duplicates or omissions.
    sqlx::query("UPDATE runs SET created_at='2026-01-01 12:34:56.123456+00' WHERE project_id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let mut expected = vec![existing, a.id, b.id];
    expected.sort_by(|a, b| b.cmp(a));
    let page = local_runs::list_runs(
        pool,
        project,
        RunListOptions {
            limit: 1,
            before: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(page.runs.len(), 1);
    assert_eq!(page.runs[0].id, expected[0]);
    assert_eq!(page.next_before, Some(expected[0]));
    // A newer insertion between requests must not shift the older pages.
    let newer = local_runs::create_run(pool, project).await.unwrap();
    sqlx::query("UPDATE runs SET created_at='2026-01-02 00:00:00+00' WHERE id=$1")
        .bind(newer.id)
        .execute(pool)
        .await
        .unwrap();
    let mut found = vec![page.runs[0].id];
    let mut before = page.next_before;
    while before.is_some() {
        let page = local_runs::list_runs(pool, project, RunListOptions { limit: 1, before })
            .await
            .unwrap();
        found.extend(page.runs.iter().map(|run| run.id));
        before = page.next_before;
    }
    assert_eq!(found, expected);
    let all = local_runs::list_runs(pool, project, RunListOptions::default())
        .await
        .unwrap();
    assert_eq!(all.runs.len(), 4);
    assert_eq!(all.runs[0].id, newer.id);
    assert!(all.next_before.is_none());
    let passed = all.runs.iter().find(|run| run.id == a.id).unwrap();
    assert_eq!(passed.state, RunState::Closed);
    assert_eq!(passed.case_count, 2);
    assert_eq!(passed.results.passed, 1);
    assert_eq!(passed.results.blocked, 1);
    assert_eq!(passed.results.not_run, 0);
    let failed = all.runs.iter().find(|run| run.id == b.id).unwrap();
    assert_eq!(failed.state, RunState::Open);
    assert_eq!(failed.results.failed, 1);
    assert_eq!(failed.results.skipped, 1);
    let unexecuted = all.runs.iter().find(|run| run.id == existing).unwrap();
    assert_eq!(unexecuted.state, RunState::Closed);
    assert_eq!(unexecuted.results.not_run, 2);
    assert_eq!(
        unexecuted.results.passed
            + unexecuted.results.failed
            + unexecuted.results.skipped
            + unexecuted.results.blocked,
        0
    );
    persistent_results::overwrite(
        pool,
        project,
        b.id,
        "1",
        OverwriteResult {
            status: ResultStatus::Passed,
            details: None,
            expected_revision: 1,
        },
    )
    .await
    .unwrap();
    let changed = local_runs::list_runs(pool, project, RunListOptions::default())
        .await
        .unwrap();
    let summary = changed.runs.iter().find(|run| run.id == b.id).unwrap();
    assert_eq!(summary.results.passed, 1);
    assert_eq!(summary.results.failed, 0);
    assert_eq!(summary.results.skipped, 1);
    let foreign = local_runs::list_runs(pool, foreign_project, RunListOptions::default())
        .await
        .unwrap();
    assert!(
        foreign
            .runs
            .iter()
            .all(|run| !all.runs.iter().any(|other| other.id == run.id))
    );
    let foreign_cursor = foreign.runs[0].id;
    for cursor in [foreign_cursor, Uuid::new_v4()] {
        assert_eq!(
            local_runs::list_runs(
                pool,
                project,
                RunListOptions {
                    limit: 20,
                    before: Some(cursor)
                }
            )
            .await
            .unwrap_err()
            .code,
            "invalid_cursor"
        );
    }
    assert_eq!(
        local_runs::list_runs(pool, Uuid::new_v4(), RunListOptions::default())
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    let empty = Uuid::new_v4();
    sqlx::query("INSERT INTO projects (id,repository_key,repository_path,published_branch) VALUES ($1,$2,'unused','main')")
        .bind(empty).bind(empty.to_string()).execute(pool).await.unwrap();
    let empty_page = local_runs::list_runs(pool, empty, RunListOptions::default())
        .await
        .unwrap();
    assert!(empty_page.runs.is_empty() && empty_page.next_before.is_none());
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for query in [
        "limit=0",
        "limit=101",
        "limit=-1",
        "limit=abc",
        "before=abc",
        "state=open",
    ] {
        let response = client
            .get(format!("{base}/api/projects/{project}/runs?{query}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400, "{query}");
    }
    let response: Value = client
        .get(format!("{base}/api/projects/{project}/runs?limit=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(response["runs"].as_array().unwrap().len(), 1);
    assert_eq!(response["runs"][0]["id"], newer.id.to_string());
    assert!(response["runs"][0].get("documents").is_none());
    assert!(response["runs"][0].get("source").is_none());
    assert!(response["next_before"].is_string());
    let base = base.to_owned();
    let human_base = base.clone();
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_qar"))
            .args([
                "run",
                "list",
                &project.to_string(),
                "--limit",
                "1",
                "--service",
                &base,
                "--format",
                "json",
            ])
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["runs"][0]["id"], newer.id.to_string());
    assert_eq!(output["next_before"], newer.id.to_string());
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_qar"))
            .args([
                "run",
                "list",
                &project.to_string(),
                "--limit",
                "1",
                "--service",
                &human_base,
            ])
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains(&newer.id.to_string()));
    assert!(output.contains("not run 2"));
    assert!(output.contains("Next page: use --before"));
}
