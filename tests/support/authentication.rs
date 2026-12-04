use qar::{
    local_identity::{ActorKind, AttributionSource, UserIdentity},
    local_runs::{self, RegisterProject},
    service::{LocalService, ServiceConfig, ServiceError, auth},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{fs, process::Command};
use tokio::sync::oneshot;

pub async fn check(pool: &PgPool, url: &str) {
    let root = tempfile::tempdir().unwrap();
    super::git(root.path(), &["init"]);
    super::git(root.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    super::git(root.path(), &["config", "user.name", "Test"]);
    super::git(
        root.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Case <!-- test id=1 -->\n",
    )
    .unwrap();
    super::commit(root.path());
    let project = local_runs::register(
        pool,
        RegisterProject {
            repository_path: root.path().into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    let run = local_runs::create_run(pool, project.id).await.unwrap();
    let a = auth::create_actor(
        pool,
        UserIdentity {
            name: "Agent".into(),
            email: "agent@example.invalid".into(),
            kind: ActorKind::Agent,
        },
    )
    .await
    .unwrap();
    let b = auth::create_actor(
        pool,
        UserIdentity {
            name: "Human".into(),
            email: "human@example.invalid".into(),
            kind: ActorKind::Human,
        },
    )
    .await
    .unwrap();
    let (token, secret) = auth::issue(pool, a.id, project.id).await.unwrap();
    let (_other, second) = auth::issue(pool, b.id, project.id).await.unwrap();
    assert!(auth::valid_token(&secret));
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM access_tokens WHERE id=$1")
        .bind(token)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_ne!(stored, secret.as_bytes());
    assert_eq!(stored.len(), 32);
    let service = LocalService::start(
        ServiceConfig::from_values(Some(url), Some("127.0.0.1:0"))
            .unwrap()
            .with_token_auth(),
    )
    .await
    .unwrap();
    let base = format!("http://{}", service.local_address().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(
        service.serve(async { stopped.await.map_err(|_| ServiceError::SignalFailed) }),
    );
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let result_url = format!(
        "{base}/api/projects/{}/runs/{}/results/1",
        project.id, run.id
    );
    let info = format!("{base}/api/projects/{}", project.id);
    let response = client.get(&info).send().await.unwrap();
    assert_eq!(response.status(), 401);
    assert!(response.headers().contains_key("www-authenticate"));
    let response = client
        .get(&info)
        .bearer_auth("secret-invalid")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    assert!(!response.text().await.unwrap().contains("secret-invalid"));
    assert_eq!(
        client
            .get(format!("{base}/api/projects/{}", uuid::Uuid::new_v4()))
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .post(format!("{base}/api/projects"))
            .bearer_auth(&secret)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .get(format!("{base}/ui/{}/{}", project.id, run.id))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let response = client
        .post(&result_url)
        .bearer_auth(&secret)
        .json(&json!({"status":"passed","attribution":{"writer":"spoof"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let value: Value = client
        .post(&result_url)
        .bearer_auth(&secret)
        .json(&json!({"status":"passed"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(value["attribution"]["actor_id"], a.id.to_string());
    assert_eq!(value["attribution"]["source"], "service_authenticated");
    assert_eq!(value["attribution"]["writer"]["kind"], "agent");
    assert_eq!(
        client
            .put(&result_url)
            .bearer_auth(&second)
            .json(&json!({"status":"failed","expected_revision":9}))
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    let value: Value = client
        .put(&result_url)
        .bearer_auth(&second)
        .json(&json!({"status":"failed","expected_revision":1,"details":{"comment":"Latest"}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(value["attribution"]["actor_id"], b.id.to_string());
    let exported = qar::portable::Bundle::try_from(
        &local_runs::read_run(pool, project.id, run.id)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(exported.manifest.format_version, 5);
    let imported: Value = client
        .post(format!("{base}/api/projects/{}/runs/import", project.id))
        .bearer_auth(&secret)
        .json(&json!({"archive":exported}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let copy: uuid::Uuid = imported["id"]
        .as_str()
        .expect("import response")
        .parse()
        .unwrap();
    let copied = local_runs::read_run(pool, project.id, copy).await.unwrap();
    assert_eq!(copied.imported_by.unwrap().actor_id, Some(a.id));
    let original_author = copied.results[0].attribution.as_ref().unwrap();
    assert_eq!(original_author.actor_id, Some(b.id));
    assert_eq!(original_author.source, AttributionSource::Imported);
    let private = tempfile::tempdir().unwrap();
    let token_file = private.path().join("token");
    qar::credentials::write_secret(&token_file, secret.as_bytes(), false).unwrap();
    let config = private.path().join("config.toml");
    let command_base = base.clone();
    let project_id = project.id.to_string();
    let path = token_file.clone();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .env_remove("QAR_TOKEN")
            .env("QAR_CONFIG_FILE", config)
            .args([
                "config",
                "credential",
                "--service",
                &command_base,
                "--project",
                &project_id,
                "--from-file",
            ])
            .arg(path)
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
    assert!(!String::from_utf8_lossy(&output.stdout).contains(&secret));
    let config = private.path().join("config.toml");
    let command_base = base.clone();
    let id = project.id.to_string();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .env_remove("QAR_TOKEN")
            .env("QAR_CONFIG_FILE", config)
            .args([
                "project",
                "show",
                &id,
                "--service",
                &command_base,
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
    let database = url.to_owned();
    let directory = private.path().to_owned();
    let project_id = project.id.to_string();
    let actor_id = a.id.to_string();
    let (issued, delivered) = tokio::task::spawn_blocking(move || {
        let file = directory.join("admin-token");
        let output = Command::new(env!("CARGO_BIN_EXE_qar"))
            .env("DATABASE_URL", &database)
            .args([
                "admin",
                "token",
                "issue",
                "--actor",
                &actor_id,
                "--project",
                &project_id,
                "--out",
            ])
            .arg(&file)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let secret = fs::read_to_string(&file).unwrap();
        assert!(!String::from_utf8_lossy(&output.stdout).contains(&secret));
        let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
        let token_id = metadata["id"].as_str().unwrap().to_owned();
        let revoked = Command::new(env!("CARGO_BIN_EXE_qar"))
            .env("DATABASE_URL", &database)
            .args(["admin", "token", "revoke", "--id", &token_id])
            .output()
            .unwrap();
        assert!(revoked.status.success());
        (token_id, secret)
    })
    .await
    .unwrap();
    assert!(issued.parse::<uuid::Uuid>().is_ok());
    assert_eq!(
        auth::authenticate(pool, project.id, &delivered)
            .await
            .unwrap_err()
            .code,
        "unauthorized"
    );
    auth::revoke(pool, token).await.unwrap();
    let config_override = private.path().join("config.toml");
    let command_base = base.clone();
    let project_id = project.id.to_string();
    let env_secret = second.clone();
    let overridden = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .env("QAR_TOKEN", env_secret)
            .env("QAR_CONFIG_FILE", config_override)
            .args([
                "project",
                "show",
                &project_id,
                "--service",
                &command_base,
                "--format",
                "json",
            ])
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        overridden.status.success(),
        "{}",
        String::from_utf8_lossy(&overridden.stderr)
    );
    let config = private.path().join("config.toml");
    let command_base = base.clone();
    let id = project.id.to_string();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .env_remove("QAR_TOKEN")
            .env("QAR_CONFIG_FILE", config)
            .args([
                "config",
                "credential",
                "--project",
                &id,
                "--service",
                &command_base,
                "--remove",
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
    auth::revoke(pool, token).await.unwrap();
    auth::revoke(pool, token).await.unwrap();
    assert_eq!(
        client
            .get(&info)
            .bearer_auth(&secret)
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        client
            .post(format!(
                "{base}/api/projects/{}/runs/{}/close",
                project.id, run.id
            ))
            .bearer_auth(&second)
            .json(&json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        client
            .put(&result_url)
            .bearer_auth(&second)
            .json(&json!({"status":"passed","expected_revision":2}))
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}
