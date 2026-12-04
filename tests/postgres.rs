//! Explicit opt-in suite: QAR_TEST_DATABASE_URL=... cargo test --features postgres-tests --test postgres
//! Uses an isolated schema; never resets the supplied database or another schema.

use std::{
    net::SocketAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use qar::service::{LocalService, ServiceConfig, ServiceError};
use sqlx::{AssertSqlSafe, PgPool, postgres::PgConnectOptions};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::oneshot,
    time::timeout,
};
#[path = "support/local_pilot.rs"]
mod local_pilot;

async fn http(address: SocketAddr, path: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        String::from_utf8(bytes).unwrap()
    })
    .await
    .expect("HTTP request did not finish")
}

async fn check_http_and_shutdown(url: &str) {
    let config = ServiceConfig::from_values(Some(url), Some("127.0.0.1:0")).unwrap();
    let service = LocalService::start(config).await.unwrap();
    let address = service.local_address().unwrap();
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(
        service.serve(async { stopped.await.map_err(|_| ServiceError::SignalFailed) }),
    );
    let live = http(address, "/health/live").await;
    assert!(live.starts_with("HTTP/1.1 200"), "{live}");
    assert!(live.contains("\"status\":\"alive\""));
    let ready = http(address, "/health/ready").await;
    assert!(ready.starts_with("HTTP/1.1 200"), "{ready}");
    assert!(ready.contains("\"status\":\"ready\""));
    stop.send(()).unwrap();
    timeout(Duration::from_secs(5), task)
        .await
        .expect("Shutdown stalled")
        .unwrap()
        .unwrap();
    assert!(TcpStream::connect(address).await.is_err());
}

#[tokio::test]
async fn postgres_migrations_restart_readiness_and_shutdown_use_an_isolated_schema() {
    let url = std::env::var("QAR_TEST_DATABASE_URL")
        .expect("Set QAR_TEST_DATABASE_URL to a dedicated PostgreSQL test database; this opt-in suite must not silently skip");
    let options: PgConnectOptions = url
        .parse()
        .unwrap_or_else(|_| panic!("Invalid QAR_TEST_DATABASE_URL"));
    let admin = PgPool::connect_with(options)
        .await
        .unwrap_or_else(|_| panic!("Cannot connect to QAR_TEST_DATABASE_URL"));
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let schema = format!("qar_test_{}_{nonce}", std::process::id());
    // Identifier is generated from a fixed ASCII prefix and decimal integers,
    // never from user input. PostgreSQL cannot bind schema identifiers as values.
    sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped = format!("{url}{separator}options=-csearch_path%3D{schema}");
    // Always attempt cleanup, including if an invariant assertion panics.
    let checks_url = scoped.clone();
    let checks_schema = schema.clone();
    let checks = tokio::spawn(async move {
        let probe = PgPool::connect(&checks_url).await.unwrap();
        // Upgrade an existing version-11 database containing real runs and counters.
        // Keep applied migration checksums identical to the older executable.
        let current = qar::service::migrator();
        let prior = sqlx::migrate::Migrator::with_migrations(current.iter().take(11).cloned().collect());
        prior.run(&probe).await.unwrap();
        let project = uuid::Uuid::new_v4();
        let catalog = uuid::Uuid::new_v4();
        let run = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO projects (id,repository_key,repository_path,published_branch) VALUES ($1,'upgrade-fixture','unused','main')").bind(project).execute(&probe).await.unwrap();
        sqlx::query("INSERT INTO catalogs (id,project_id,commit_id,managed_directory,index_version) VALUES ($1,$2,'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','cases',1)").bind(catalog).bind(project).execute(&probe).await.unwrap();
        sqlx::query("INSERT INTO runs (id,project_id,starting_catalog_id) VALUES ($1,$2,$3)").bind(run).bind(project).bind(catalog).execute(&probe).await.unwrap();
        sqlx::query("UPDATE projects SET allocation_counter='999999999999999999999999999999999999999' WHERE id=$1").bind(project).execute(&probe).await.unwrap();
        sqlx::query("UPDATE projects SET accepted_commit=$1 WHERE id=$2").bind("b".repeat(40)).bind(project).execute(&probe).await.unwrap();
        check_http_and_shutdown(&checks_url).await;
        let seed:Option<String>=sqlx::query_scalar("SELECT allocation_seed_commit FROM projects WHERE id=$1").bind(project).fetch_one(&probe).await.unwrap();
        assert_eq!(seed,Some("b".repeat(40)));
        let upgraded = qar::local_runs::read_run(&probe,project,run).await.unwrap();
        let counter: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1").bind(project).fetch_one(&probe).await.unwrap();
        assert_eq!(counter, "999999999999999999999999999999999999999");
        assert_eq!(upgraded.state,qar::RunState::Open);
        assert!(upgraded.source_branch.is_none());
        assert!(upgraded.closed_at.is_none() && upgraded.results.is_empty());
        assert_eq!(upgraded.starting_catalog_id,catalog);
        assert_eq!(qar::persistent_results::close(&probe,project,run).await.unwrap().state,qar::RunState::Closed);
        // Remove only this generated upgrade fixture before catalog-count tests.
        sqlx::query("DELETE FROM runs WHERE id=$1").bind(run).execute(&probe).await.unwrap();
        sqlx::query("DELETE FROM catalogs WHERE id=$1").bind(catalog).execute(&probe).await.unwrap();
        sqlx::query("DELETE FROM projects WHERE id=$1").bind(project).execute(&probe).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE version = 1 AND success = true").fetch_one(&probe).await.unwrap();
        assert_eq!(count, 1);
        let tables: Vec<String> = sqlx::query_scalar("SELECT table_name FROM information_schema.tables WHERE table_schema = $1 AND table_type = 'BASE TABLE'")
            .bind(&checks_schema).fetch_all(&probe).await.unwrap();
        let mut tables = tables;
        tables.sort();
        assert_eq!(tables, vec!["_sqlx_migrations", "access_tokens", "actors", "catalog_cases", "catalog_documents", "catalogs", "document_versions", "projects", "run_results", "runs"]);
        // Starting again verifies the ledger instead of reapplying the baseline.
        check_http_and_shutdown(&checks_url).await;
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations").fetch_one(&probe).await.unwrap();
        assert_eq!(count, 13);
        local_pilot::check(&checks_url).await;
        sqlx::query("UPDATE _sqlx_migrations SET checksum = $1 WHERE version = 1")
            .bind(vec![0_u8]).execute(&probe).await.unwrap();
        let config = ServiceConfig::from_values(Some(&checks_url), Some("127.0.0.1:0")).unwrap();
        let error = match LocalService::start(config).await { Ok(_) => panic!("Modified migration was accepted"), Err(error) => error };
        assert_eq!(error, ServiceError::MigrationFailed);
        probe.close().await;
    }).await;
    // A failed task drops its pools; allow their async connection cleanup to run
    // before removing only this test's generated schema.
    sqlx::query(AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    checks.expect("PostgreSQL foundation checks failed");
}
