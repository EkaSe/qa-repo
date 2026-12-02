use super::*;
use qar::service::allocation::{AllocateIds, allocate};

pub async fn check(pool: &PgPool, base: &str) {
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init"]);
    git(root.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(root.path(), &["config", "user.name", "Test"]);
    git(
        root.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    git(root.path(), &["config", "core.autocrlf", "false"]);
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Old <!-- test id=90 -->\n",
    )
    .unwrap();
    commit(root.path());
    let project = local_runs::register(
        pool,
        RegisterProject {
            repository_path: root.path().into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    // The current working file no longer contains 90: seed from the accepted commit.
    fs::write(root.path().join("cases/a.md"), "- [ ] New\n").unwrap();
    let request = || AllocateIds {
        repository_path: root.path().into(),
        minimum_exclusive: "0".into(),
        count: 2,
    };
    let (a, b) = tokio::join!(
        allocate(pool, project.id, request()),
        allocate(pool, project.id, request())
    );
    let mut firsts = vec![a.unwrap().first, b.unwrap().first];
    firsts.sort();
    assert_eq!(firsts, ["91", "93"]);
    let cli_base = base.to_owned();
    let path = root.path().to_str().unwrap().to_owned();
    let id = project.id.to_string();
    let fixed = tokio::task::spawn_blocking(move || {
        cli_json(&cli_base, &["fix", "--repo-root", &path, "--project", &id])
    })
    .await
    .unwrap();
    assert_eq!(fixed["result"]["allocation"]["first"], "95");
    assert_eq!(
        fs::read_to_string(root.path().join("cases/a.md")).unwrap(),
        "- [ ] New <!-- test id=95 -->\n"
    );
    // Existing fixtures do not need catalog materialization or acceptance to allocate.
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init"]);
    git(other.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(other.path(), &["config", "user.name", "Test"]);
    git(
        other.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    fs::create_dir(other.path().join("cases")).unwrap();
    fs::write(
        other.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n",
    )
    .unwrap();
    fs::write(other.path().join("cases/a.md"), "- [ ] New\n").unwrap();
    commit(other.path());
    let other_project = local_runs::register(
        pool,
        RegisterProject {
            repository_path: other.path().into(),
            published_branch: "main".into(),
        },
    )
    .await
    .unwrap();
    let own = allocate(
        pool,
        other_project.id,
        AllocateIds {
            repository_path: other.path().into(),
            minimum_exclusive: "0".into(),
            count: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(own.first, "1");
    let mismatch = allocate(
        pool,
        project.id,
        AllocateIds {
            repository_path: other.path().into(),
            minimum_exclusive: "999".into(),
            count: 1,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(mismatch.code, "repository_mismatch");
    let bad = allocate(
        pool,
        project.id,
        AllocateIds {
            repository_path: root.path().into(),
            minimum_exclusive: "01".into(),
            count: 1,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(bad.code, "invalid_allocation");
    let last: String = sqlx::query_scalar("SELECT allocation_counter FROM projects WHERE id=$1")
        .bind(project.id)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(last, "95");
    let huge = "99999999999999999999999999999999999999";
    let range = allocate(
        pool,
        project.id,
        AllocateIds {
            repository_path: root.path().into(),
            minimum_exclusive: huge.into(),
            count: 1,
        },
    )
    .await
    .unwrap();
    assert_eq!(range.first, "100000000000000000000000000000000000000");
}
