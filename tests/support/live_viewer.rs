use futures_util::StreamExt;
use qar::{local_runs, persistent_results};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
#[path = "live_socket.rs"]
mod live_socket;

pub async fn check(pool: &PgPool, base: &str, project: Uuid, other: Uuid) {
    let run = local_runs::create_run(pool, project).await.unwrap();
    let url = format!("{base}/ui/{project}/{}", run.id);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let html = client.get(&url).send().await.unwrap().text().await.unwrap();
    let token = html
        .split("data-ui-token=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let mut viewer_a = live_socket::connect(&url, base, token).await;
    let mut viewer_b = live_socket::connect(&url, base, token).await;
    assert_eq!(live_socket::rejected(&url, base, "wrong-token").await, 403);
    assert_eq!(
        live_socket::rejected(&format!("{base}/ui/{other}/{}", run.id), base, token).await,
        404
    );
    let header: Value = client
        .get(format!("{url}/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(header["counts"][4], run.cases.len());
    let index = header["files"]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p.as_str() == Some(run.cases[0].document_path.as_str()))
        .unwrap();
    let page = client
        .get(format!("{url}/document/{index}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains("result-editor"));
    let endpoint = format!("{url}/case/{}", run.cases[0].id);
    let send = |payload: Value| {
        client
            .post(&endpoint)
            .header("Origin", base)
            .header("X-Qar-Token", token)
            .json(&payload)
            .send()
    };
    assert_eq!(
        client
            .post(&endpoint)
            .json(&json!({"status":"passed"}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .get(format!("{base}/ui/{other}/{}", run.id))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let first = send(json!({"status":"passed","details":{"comment":"UI\u{0}","defect":"X"}}))
        .await
        .unwrap();
    assert_eq!(first.status(), 200);
    live_socket::hint(&mut viewer_a).await;
    live_socket::hint(&mut viewer_b).await;
    let metadata: Value = client
        .get(format!("{url}/updates?document={index}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["results"].as_array().unwrap().len(), 1);
    assert_eq!(metadata["results"][0]["case_id"], run.cases[0].id);
    assert!(metadata.get("documents").is_none());
    assert_eq!(metadata["counts"][0], 1);
    let context = header["files"]
        .as_array()
        .unwrap()
        .iter()
        .position(|path| path.as_str() != Some(run.cases[0].document_path.as_str()))
        .unwrap();
    let metadata: Value = client
        .get(format!("{url}/updates?document={context}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["results"], json!([]));
    assert_eq!(metadata["counts"][0], 1);
    live_socket::drain(&mut viewer_a).await;
    live_socket::drain(&mut viewer_b).await;
    assert_eq!(
        send(json!({"status":"failed"})).await.unwrap().status(),
        409
    );
    assert_eq!(
        send(json!({"status":"failed","expected_revision":5}))
            .await
            .unwrap()
            .status(),
        409
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(200), viewer_a.next())
            .await
            .is_err()
    );
    let next=send(json!({"status":"failed","expected_revision":1,"details":{"comment":"Updated","defect":"X"}})).await.unwrap();
    assert_eq!(next.status(), 200);
    let state: Value = client
        .get(format!("{url}/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["counts"][1], 1);
    let saved = local_runs::read_run(pool, project, run.id).await.unwrap();
    assert_eq!(saved.results[0].revision, 2);
    assert_eq!(saved.documents[0].source, run.documents[0].source);
    let reset = send(json!({"status":"not_run","expected_revision":2,"details":{"comment":"Updated","defect":"X"}})).await.unwrap();
    assert_eq!(reset.status(), 200);
    let reset: Value = reset.json().await.unwrap();
    assert_eq!(reset["revision"], 3);
    assert_eq!(reset["status"], "not_run");
    assert_eq!(reset["details"]["comment"], "Updated");
    assert_eq!(
        send(json!({"status":"passed","expected_revision":2}))
            .await
            .unwrap()
            .status(),
        409
    );
    let state: Value = client
        .get(format!("{url}/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["counts"][1], 0);
    assert_eq!(state["counts"][4], run.cases.len());
    let list = local_runs::list_runs(pool, project, local_runs::RunListOptions::default())
        .await
        .unwrap();
    let summary = list.runs.iter().find(|entry| entry.id == run.id).unwrap();
    assert_eq!(summary.results.not_run, run.cases.len() as i64);
    live_socket::drain(&mut viewer_a).await;
    live_socket::drain(&mut viewer_b).await;
    let cli_base = base.to_owned();
    let project_id = project.to_string();
    let run_id = run.id.to_string();
    let case_id = run.cases[0].id.clone();
    let updated = tokio::task::spawn_blocking(move || {
        super::cli_json(
            &cli_base,
            &[
                "result",
                "overwrite",
                &project_id,
                &run_id,
                &case_id,
                "--expected-revision",
                "3",
                "--status",
                "passed",
            ],
        )
    })
    .await
    .unwrap();
    assert_eq!(updated["revision"], 4);
    live_socket::hint(&mut viewer_a).await;
    live_socket::hint(&mut viewer_b).await;
    live_socket::drain(&mut viewer_a).await;
    live_socket::drain(&mut viewer_b).await;
    persistent_results::close(pool, project, run.id)
        .await
        .unwrap();
    live_socket::hint(&mut viewer_a).await;
    live_socket::hint(&mut viewer_b).await;
    let metadata: Value = client
        .get(format!("{url}/updates?document={index}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["closed"], true);
    assert_eq!(
        send(json!({"status":"not_run","expected_revision":3,"details":{"comment":"Updated"}}))
            .await
            .unwrap()
            .status(),
        409
    );
    let page = client
        .get(format!("{url}/document/{index}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!page.contains("class=\"annotation-row result-editor\""));
}
