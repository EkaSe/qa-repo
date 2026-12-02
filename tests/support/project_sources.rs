#[path = "remote_import.rs"]
mod remote_import;
use qar::{
    ResultStatus,
    local_runs::{self, RegisterProject},
    service::{
        allocation::{self, AllocateIds},
        project_sources::{self, RegisterRemoteProject},
    },
};
use sqlx::PgPool;
use std::fs;
use uuid::Uuid;

fn request(url: &str, id: Option<Uuid>) -> RegisterRemoteProject {
    RegisterRemoteProject {
        repository_url: url.into(),
        published_branch: "main".into(),
        project_id: id,
    }
}

pub async fn check(pool: &PgPool, base: &str, root: &std::path::Path) {
    let cache = root.join("remote-cache-root");
    let url = "https://example.invalid/team/repo.git";
    let (a, b) = tokio::join!(
        project_sources::register(pool, Some(&cache), request(url, None)),
        project_sources::register(pool, Some(&cache), request(url, None))
    );
    let a = a.unwrap();
    let b = b.unwrap();
    assert_eq!(a.id, b.id);
    assert!(a.repository_path.is_none() && a.repository_key.is_none());
    assert_eq!(a.repository_url.as_deref(), Some(url));
    assert!(
        !cache.exists(),
        "Configuration must neither fetch nor create a cache repository"
    );
    let case_variant = project_sources::register(
        pool,
        Some(&cache),
        request("https://example.invalid/Team/repo.git", None),
    )
    .await
    .unwrap();
    let ssh_variant = project_sources::register(
        pool,
        Some(&cache),
        request("git@example.invalid:team/repo.git", None),
    )
    .await
    .unwrap();
    assert_ne!(a.id, case_variant.id);
    assert_ne!(a.id, ssh_variant.id);
    let allocation_request = || allocation::AllocateRemoteIds {
        repository_url: url.into(),
        minimum_exclusive: "1000".into(),
        count: 2,
    };
    let seed = || qar::remote_git::AllocationSeed {
        commit_id: "a".repeat(40),
        maximum_id: "2000".into(),
    };
    let (left, right) = tokio::join!(
        allocation::reserve_remote(pool, &a, allocation_request(), seed()),
        allocation::reserve_remote(pool, &a, allocation_request(), seed())
    );
    let left = left.unwrap();
    let right = right.unwrap();
    assert_ne!(left.first, right.first);
    assert!([left.first.as_str(), right.first.as_str()].contains(&"2001"));
    assert!([left.last.as_str(), right.last.as_str()].contains(&"2004"));
    let mut mismatch = allocation_request();
    mismatch.repository_url = "https://example.invalid/other.git".into();
    assert_eq!(
        allocation::reserve_remote(pool, &a, mismatch, seed())
            .await
            .unwrap_err()
            .code,
        "source_changed"
    );
    let mut stale = local_runs::project(pool, a.id).await.unwrap();
    stale.source_revision += 1;
    assert_eq!(
        allocation::reserve_remote(pool, &stale, allocation_request(), seed())
            .await
            .unwrap_err()
            .code,
        "source_changed"
    );
    let counter: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(a.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(counter, "2004");
    let mut different = request(url, None);
    different.published_branch = "other".into();
    assert_eq!(
        project_sources::register(pool, Some(&cache), different)
            .await
            .unwrap_err()
            .code,
        "settings_conflict"
    );
    assert_eq!(
        local_runs::create_run(pool, a.id).await.unwrap_err().code,
        "remote_source_pending"
    );
    assert_eq!(
        allocation::allocate(
            pool,
            a.id,
            AllocateIds {
                repository_path: root.into(),
                minimum_exclusive: "0".into(),
                count: 1
            }
        )
        .await
        .unwrap_err()
        .code,
        "remote_source_pending"
    );
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let shown: serde_json::Value = client
        .get(format!("{base}/api/projects/{}", a.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(shown.get("published_state").is_none());
    assert!(shown["project"].get("accepted_commit").is_none());
    assert!(shown["published_commit"].is_null());
    let invalid = client.post(format!("{base}/api/projects/remote")).json(&serde_json::json!({"repository_url":"https://secret@example.invalid/repo","published_branch":"main"})).send().await.unwrap();
    assert_eq!(invalid.status(), 400);
    assert!(!invalid.text().await.unwrap().contains("secret@"));
    let cli_base = base.to_owned();
    let registered = tokio::task::spawn_blocking(move || {
        super::cli_json(
            &cli_base,
            &[
                "project",
                "register",
                "--remote",
                "https://example.invalid/cli/repo.git",
                "--branch",
                "main",
            ],
        )
    })
    .await
    .unwrap();
    assert_eq!(
        registered["repository_url"],
        "https://example.invalid/cli/repo.git"
    );

    let repository = root.join("legacy-source");
    fs::create_dir(&repository).unwrap();
    super::git(&repository, &["init"]);
    super::git(&repository, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    super::git(&repository, &["config", "user.name", "Fixture"]);
    super::git(
        &repository,
        &["config", "user.email", "fixture@example.invalid"],
    );
    fs::create_dir(repository.join("cases")).unwrap();
    fs::write(
        repository.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::write(
        repository.join("cases/a.md"),
        "- [ ] Case <!-- test id=42 -->\n",
    )
    .unwrap();
    super::commit(&repository);
    let legacy = local_runs::register(
        pool,
        RegisterProject {
            repository_path: repository.clone(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    let saved = local_runs::create_run(pool, legacy.id).await.unwrap();
    let archive = qar::portable::Bundle::try_from(&saved).unwrap();
    // The newer accepted commit has never been materialized; it must seed from Git.
    let huge = "99999999999999999999999999999999999999";
    fs::write(
        repository.join("cases/b.md"),
        format!("- [ ] Unmaterialized <!-- test id={huge} -->\n"),
    )
    .unwrap();
    super::commit(&repository);
    let seed_commit = qar::read_configured_git_catalog(&repository, None, "HEAD")
        .unwrap()
        .commit_id;
    sqlx::query("UPDATE projects SET allocation_seed_commit=$1 WHERE id=$2")
        .bind(seed_commit)
        .bind(legacy.id)
        .execute(pool)
        .await
        .unwrap();
    let accepted = local_runs::project(pool, legacy.id).await.unwrap();
    fs::rename(repository.join(".git"), repository.join("git-hidden")).unwrap();
    assert_eq!(
        project_sources::register(
            pool,
            Some(&cache),
            request("https://example.invalid/legacy/repo.git", Some(legacy.id))
        )
        .await
        .unwrap_err()
        .code,
        "git_read_failed"
    );
    assert!(
        local_runs::project(pool, legacy.id)
            .await
            .unwrap()
            .repository_url
            .is_none()
    );
    fs::rename(repository.join("git-hidden"), repository.join(".git")).unwrap();
    let bound = project_sources::register(
        pool,
        Some(&cache),
        request("https://example.invalid/legacy/repo.git", Some(legacy.id)),
    )
    .await
    .unwrap();
    assert_eq!(bound.id, legacy.id);
    assert_eq!(bound.repository_key, legacy.repository_key);
    assert_eq!(bound.repository_path, legacy.repository_path);
    let pending: Option<String> =
        sqlx::query_scalar("SELECT allocation_seed_commit FROM projects WHERE id=$1")
            .bind(legacy.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(pending.is_none());
    assert_eq!(bound.source_revision, accepted.source_revision + 1);
    let counter: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(legacy.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(counter, huge);
    assert_eq!(
        project_sources::register(
            pool,
            Some(&cache),
            request("https://example.invalid/legacy/repo.git", Some(legacy.id))
        )
        .await
        .unwrap()
        .id,
        legacy.id
    );
    assert_eq!(
        project_sources::register(pool, Some(&cache), request(url, Some(legacy.id)))
            .await
            .unwrap_err()
            .code,
        "settings_conflict"
    );
    assert_eq!(
        local_runs::read_run(pool, legacy.id, saved.id)
            .await
            .unwrap()
            .starting_catalog_id,
        saved.starting_catalog_id
    );
    qar::persistent_results::record(
        pool,
        legacy.id,
        saved.id,
        "42",
        qar::persistent_results::RecordResult {
            status: ResultStatus::Passed,
            details: None,
        },
    )
    .await
    .unwrap();
    qar::persistent_results::close(pool, legacy.id, saved.id)
        .await
        .unwrap();
    assert!(
        qar::portable::Bundle::try_from(
            &local_runs::read_run(pool, legacy.id, saved.id)
                .await
                .unwrap()
        )
        .unwrap()
        .manifest
        .closed_at
        .is_some()
    );
    assert_eq!(
        qar::run_import::preview(
            pool,
            legacy.id,
            None,
            qar::run_import::ImportRequest {
                archive,
                revision: None
            }
        )
        .await
        .unwrap_err()
        .code,
        "cache_not_configured"
    );
    assert_eq!(
        local_runs::create_run(pool, legacy.id)
            .await
            .unwrap_err()
            .code,
        "remote_source_pending"
    );

    // Cached identities and a higher persisted counter survive association without Git.
    let cached_repo = root.join("cached-source");
    super::git(
        root,
        &[
            "clone",
            "--no-hardlinks",
            repository.to_str().unwrap(),
            cached_repo.to_str().unwrap(),
        ],
    );
    let cached_project = local_runs::register(
        pool,
        RegisterProject {
            repository_path: cached_repo.clone(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    let cached_run = local_runs::create_run(pool, cached_project.id)
        .await
        .unwrap();
    let higher = format!("{huge}0");
    sqlx::query("UPDATE projects SET allocation_counter=$1 WHERE id=$2")
        .bind(&higher)
        .bind(cached_project.id)
        .execute(pool)
        .await
        .unwrap();
    fs::rename(cached_repo.join(".git"), cached_repo.join("git-hidden")).unwrap();
    assert_eq!(
        project_sources::register(pool, Some(&cache), request(url, Some(cached_project.id)))
            .await
            .unwrap_err()
            .code,
        "remote_already_registered"
    );
    assert!(
        local_runs::project(pool, cached_project.id)
            .await
            .unwrap()
            .repository_url
            .is_none()
    );
    project_sources::register(
        pool,
        Some(&cache),
        request(
            "https://example.invalid/cached/repo.git",
            Some(cached_project.id),
        ),
    )
    .await
    .unwrap();
    let persisted: String =
        sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
            .bind(cached_project.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(persisted, higher);
    assert_eq!(
        local_runs::read_run(pool, cached_project.id, cached_run.id)
            .await
            .unwrap()
            .starting_catalog_id,
        cached_run.starting_catalog_id
    );
    let source = qar::AcceptedCatalog::from_published(
        qar::read_configured_git_catalog(&repository, None, "HEAD").unwrap(),
    )
    .unwrap();
    let acquired = || qar::remote_git::RemoteCatalog {
        catalog: source.clone(),
        managed_directory: "cases".into(),
        source_branch: Some("main".into()),
    };
    let (one, two) = tokio::join!(
        qar::service::remote_runs::materialize(pool, &a, acquired()),
        qar::service::remote_runs::materialize(pool, &a, acquired())
    );
    remote_import::check(pool, a.id, &source).await;
    let one = one.unwrap();
    let two = two.unwrap();
    assert_ne!(one.id, two.id);
    assert_eq!(one.starting_catalog_id, two.starting_catalog_id);
    assert_eq!(one.source_branch.as_deref(), Some("main"));
    let floor: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(a.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(floor, huge);
    let mut stale = local_runs::project(pool, a.id).await.unwrap();
    stale.published_branch = "changed".into();
    assert_eq!(
        qar::service::remote_runs::materialize(pool, &stale, acquired())
            .await
            .unwrap_err()
            .code,
        "source_changed"
    );
    // Force final insertion failure to protect atomic catalog/counter/run writes.
    let failed = project_sources::register(
        pool,
        Some(&cache),
        request("https://127.0.0.1:1/unreachable.git", None),
    )
    .await
    .unwrap();
    let constraint = format!(
        "ALTER TABLE runs ADD CONSTRAINT reject_remote_fixture CHECK (project_id <> '{}'::uuid) NOT VALID",
        failed.id
    );
    sqlx::query(sqlx::AssertSqlSafe(constraint))
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        qar::service::remote_runs::materialize(pool, &failed, acquired())
            .await
            .unwrap_err()
            .code,
        "storage_failed"
    );
    sqlx::query("ALTER TABLE runs DROP CONSTRAINT reject_remote_fixture")
        .execute(pool)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM catalogs WHERE project_id=$1")
        .bind(failed.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let counter: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(failed.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(counter, "0");
    let response = client.post(format!("{base}/api/projects/{}/ids/allocate",failed.id))
        .json(&serde_json::json!({"repository_url":"https://127.0.0.1:1/unreachable.git","minimum_exclusive":"0","count":1}))
        .send().await.unwrap();
    assert_eq!(response.status(), 422);
    let counter: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(failed.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(counter, "0", "Failed acquisition must not reserve numbers");
    let archive = qar::portable::Bundle::from_accepted(&source, "cases").unwrap();
    let response = client
        .post(format!(
            "{base}/api/projects/{}/runs/import/preview",
            failed.id
        ))
        .json(&serde_json::json!({"archive":archive}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    qar::service::remote_runs::materialize(pool, &failed, acquired())
        .await
        .unwrap();
    let response = client
        .post(format!("{base}/api/projects/{}/runs", failed.id))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE project_id=$1")
        .bind(failed.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "Fetch failure must not use a cached catalog");
    assert_eq!(
        local_runs::read_run(pool, a.id, one.id)
            .await
            .unwrap()
            .commit_id,
        one.commit_id
    );
}
