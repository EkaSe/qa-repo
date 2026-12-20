use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ValidationMode, ValidationScope,
    directory::{self, ExpectedTarget},
    parse_document,
    portable::Bundle,
    viewer::live::LocalViewer,
};
use serde_json::{Value, json};
#[path = "support/live_socket.rs"]
mod live_socket;

fn fixture() -> Bundle {
    let documents = [
        (
            "one.md",
            "# First document\n\n- [ ] Case one <!-- test id=1 -->\n",
        ),
        (
            "nested/two.md",
            "# Second document\n\n- [ ] Case two <!-- test id=2 -->\n",
        ),
    ]
    .into_iter()
    .map(|(path, source)| CatalogDocument {
        path: path.into(),
        source: source.into(),
        parsed: parse_document(source),
    })
    .collect();
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "a".repeat(40),
        catalog: Catalog {
            documents,
            diagnostics: vec![],
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Publish,
        },
    })
    .unwrap();
    Bundle::from_accepted(&accepted, "cases").unwrap()
}
fn token(html: &str) -> String {
    html.split("data-ui-token=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_cli_updates_two_viewers_without_loading_other_documents() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("run");
    let bundle = fixture();
    directory::save(&path, &bundle, ExpectedTarget::Absent).unwrap();
    let identity = root.path().join("identity.toml");
    std::fs::write(
        &identity,
        "version=1\n[user]\nname='Agent'\nemail='agent@example.invalid'\nkind='agent'\n",
    )
    .unwrap();
    let server = LocalViewer::start(path.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let url = server.url();
    let origin = reqwest::Url::parse(&url)
        .unwrap()
        .origin()
        .ascii_serialization();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(server.serve(async {
        let _ = stopped.await;
    }));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let html = client.get(&url).send().await.unwrap().text().await.unwrap();
    let secret = token(&html);
    let mut a = live_socket::connect(&url, &origin, &secret).await;
    let mut b = live_socket::connect(&url, &origin, &secret).await;
    assert_eq!(
        live_socket::rejected(&url, &origin, "wrong-token").await,
        403
    );
    assert_eq!(
        live_socket::rejected(&url, "http://attacker.invalid", &secret).await,
        403
    );
    let run_path = path.clone();
    let output = tokio::task::spawn_blocking(move || {
        std::process::Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(["local", "result", "record"])
            .arg(run_path)
            .args([
                "2",
                "--status",
                "failed",
                "--execution-source",
                "automation",
            ])
            .env("QAR_CONFIG_FILE", identity)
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
    live_socket::hint(&mut a).await;
    live_socket::hint(&mut b).await;
    // No Markdown source is needed for live metadata, even for the active file.
    for doc in &bundle.manifest.documents {
        std::fs::remove_file(path.join("documents").join(format!("{}.md", doc.hash))).unwrap();
    }
    let active = bundle
        .manifest
        .documents
        .iter()
        .position(|d| d.path == "one.md")
        .unwrap();
    let metadata: Value = client
        .get(format!("{url}/updates?document={active}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["counts"], json!([0, 1, 0, 0, 1]));
    assert_eq!(metadata["results"], json!([]));
    assert!(metadata.get("documents").is_none());
    let other = bundle
        .manifest
        .documents
        .iter()
        .position(|d| d.path == "nested/two.md")
        .unwrap();
    let metadata: Value = client
        .get(format!("{url}/updates?document={other}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["results"].as_array().unwrap().len(), 1);
    assert_eq!(metadata["results"][0]["case_id"], "2");
    assert_eq!(metadata["results"][0]["execution_source"], "automation");
    assert_eq!(
        metadata["results"][0]["attribution"]["writer"]["kind"],
        "agent"
    );
    a.close(None).await.unwrap();
    let mut reconnected = live_socket::connect(&url, &origin, &secret).await;
    // Closing validates full archives; restore sources before the normal CLI operation.
    for doc in &bundle.manifest.documents {
        std::fs::write(
            path.join("documents").join(format!("{}.md", doc.hash)),
            &bundle.sources[&doc.hash],
        )
        .unwrap();
    }
    let run_path = path.clone();
    tokio::task::spawn_blocking(move || directory::close(&run_path).unwrap())
        .await
        .unwrap();
    live_socket::hint(&mut reconnected).await;
    let metadata: Value = client
        .get(format!("{url}/updates"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(metadata["closed"], true);
    assert_eq!(metadata["results"], json!([]));
    stop.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_viewer_loads_selected_sources_and_preserves_revision_closure_and_identity_rules() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("run");
    let original = fixture();
    let identity_file = root.path().join("identity.toml");
    directory::save(&dir, &original, ExpectedTarget::Absent).unwrap();
    let server = LocalViewer::start(dir.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap()
        .with_identity_file(identity_file.clone());
    let url = server.url();
    let origin = reqwest::Url::parse(&url)
        .unwrap()
        .origin()
        .ascii_serialization();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(server.serve(async {
        let _ = stopped.await;
    }));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let html = client.get(&url).send().await.unwrap().text().await.unwrap();
    let token = token(&html);
    assert!(html.contains("Interactive · localhost") && !html.contains("First document"));
    let state: Value = client
        .get(format!("{url}/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["counts"], json!([0, 0, 0, 0, 2]));
    // Neither the initial state nor another document needs this blob.
    let active = original
        .manifest
        .documents
        .iter()
        .position(|d| d.path == "one.md")
        .unwrap();
    let inactive = original
        .manifest
        .documents
        .iter()
        .position(|d| d.path == "nested/two.md")
        .unwrap();
    let missing = dir
        .join("documents")
        .join(format!("{}.md", original.manifest.documents[inactive].hash));
    let bytes = std::fs::read(&missing).unwrap();
    std::fs::remove_file(&missing).unwrap();
    assert_eq!(
        client
            .get(format!("{url}/state"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let selected = client
        .get(format!("{url}/document/{active}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(selected.contains("First document") && !selected.contains("Second document"));
    assert!(selected.contains("result-editor") && selected.contains("fail-result"));
    assert_eq!(
        client
            .get(format!("{url}/document/{inactive}"))
            .send()
            .await
            .unwrap()
            .status(),
        422
    );
    std::fs::write(&missing, &bytes).unwrap();
    assert_eq!(
        client
            .get(&url)
            .header("Host", "attacker.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .get(&url)
            .header("Origin", "https://attacker.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let endpoint = format!("{url}/case/1");
    let payload = json!({"status":"passed","details":{"comment":"Works\u{0}","defect":"BUG-5"},"expected_revision":null});
    assert_eq!(
        client
            .post(&endpoint)
            .json(&payload)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(&endpoint)
            .header("Origin", &origin)
            .json(&payload)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(&endpoint)
            .header("Origin", "null")
            .header("X-Qar-Token", &token)
            .json(&payload)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let send = |payload: Value| {
        client
            .post(&endpoint)
            .header("Origin", &origin)
            .header("X-Qar-Token", &token)
            .json(&payload)
            .send()
    };
    let missing_identity = send(payload.clone()).await.unwrap();
    assert_eq!(missing_identity.status(), 400);
    let missing_identity: Value = missing_identity.json().await.unwrap();
    assert_eq!(missing_identity["code"], "identity_not_configured");
    std::fs::write(
        &identity_file,
        "version=1\n[user]\nname='Local tester'\nemail='tester@example.invalid'\nkind='human'\n",
    )
    .unwrap();
    let first = send(payload.clone()).await.unwrap();
    assert_eq!(first.status(), 200);
    let first: Value = first.json().await.unwrap();
    assert_eq!(first["revision"], 1);
    assert_eq!(first["execution_version"], "unknown");
    assert_eq!(first["execution_source"], "manual");
    assert_eq!(first["attribution"]["writer"]["name"], "Local tester");
    assert_eq!(first["attribution"]["source"], "self_declared");
    assert_eq!(send(payload.clone()).await.unwrap().status(), 409);
    assert_eq!(
        send(json!({"status":"failed","expected_revision":0}))
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        client
            .post(format!("{url}/case/999"))
            .header("Origin", &origin)
            .header("X-Qar-Token", &token)
            .json(&payload)
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        send(json!({"status":"failed","expected_revision":4}))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        send(json!({"status":"failed","expected_revision":1,"tested_commit":"bad"}))
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        send(json!({"status":"failed","expected_revision":1,"details":{"comment":"Observed"}}))
            .await
            .unwrap()
            .status(),
        200
    );
    let current: Value = client
        .get(&endpoint)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(current["result"]["revision"], 2);
    let reset =
        send(json!({"status":"not_run","expected_revision":2,"details":{"comment":"Observed"}}))
            .await
            .unwrap();
    assert_eq!(reset.status(), 200);
    let reset: Value = reset.json().await.unwrap();
    assert_eq!(reset["status"], "not_run");
    assert_eq!(reset["revision"], 3);
    assert_eq!(reset["details"]["comment"], "Observed");
    assert!(reset.get("execution_source").is_none());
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
    assert_eq!(state["counts"][4], 2);
    let saved = directory::read(&dir).unwrap();
    assert_eq!(saved.manifest.results[0].revision, 3);
    assert_eq!(saved.manifest.results[0].status, qar::ResultStatus::NotRun);
    assert_eq!(std::fs::read(&missing).unwrap(), bytes);
    directory::write_result_with_source(
        &dir,
        "1",
        qar::ResultStatus::Failed,
        None,
        Some(3),
        None,
        Some(qar::portable::ExecutionSource::Automation),
    )
    .unwrap();
    let comment: Value =
        send(json!({"status":"failed","expected_revision":4,"details":{"comment":"Reviewed"}}))
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(comment["execution_source"], "automation");
    assert_eq!(comment["attribution"]["writer"]["name"], "Local tester");
    let changed: Value = send(json!({"status":"passed","expected_revision":5}))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(changed["execution_source"], "manual");
    let closed = directory::close(&dir).unwrap();
    assert_eq!(
        send(json!({"status":"not_run","expected_revision":6,"details":{"comment":"Observed"}}))
            .await
            .unwrap()
            .status(),
        409
    );
    let selected = client
        .get(format!("{url}/document/{active}"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!selected.contains("class=\"annotation-row result-editor\""));
    let mut replacement = original.clone();
    replacement.manifest.id = uuid::Uuid::new_v4();
    directory::save(
        &dir,
        &replacement,
        ExpectedTarget::Fingerprint(closed.fingerprint().unwrap()),
    )
    .unwrap();
    assert_eq!(send(payload).await.unwrap().status(), 404);
    assert!(directory::read(&dir).unwrap().manifest.results.is_empty());
    stop.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn local_viewer_rejects_public_binding() {
    assert!(
        LocalViewer::start("unused".into(), "0.0.0.0:0".parse().unwrap())
            .await
            .err()
            .unwrap()
            .contains("loopback")
    );
}
