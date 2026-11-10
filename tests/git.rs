use std::{fs, path::Path, process::Command};

use qar::{GitReadErrorKind, ValidationMode, read_git_catalog};
use serde_json::Value;
use tempfile::{TempDir, tempdir};

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .expect("Git must be installed for Git integration tests");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn repository() -> TempDir {
    let root = tempdir().unwrap();
    git(root.path(), &["init"]);
    git(root.path(), &["config", "user.name", "qar tests"]);
    git(
        root.path(),
        &["config", "user.email", "qar@example.invalid"],
    );
    git(root.path(), &["config", "core.autocrlf", "false"]);
    fs::create_dir(root.path().join("cases")).unwrap();
    root
}

fn commit(root: &Path) -> String {
    git(root, &["add", "."]);
    git(
        root,
        &["-c", "core.hooksPath=", "commit", "-m", "Test snapshot"],
    );
    git(root, &["rev-parse", "HEAD"])
}

#[test]
fn reads_exact_commit_bytes_and_preserves_dirty_index_worktree_and_refs() {
    let root = repository();
    let source = "# Café\r\n- [ ] Original <!-- test id=1 -->\r\n";
    fs::write(root.path().join("cases/a.md"), source).unwrap();
    fs::write(
        root.path().join("outside.md"),
        "- [ ] Invalid <!-- test id= -->",
    )
    .unwrap();
    fs::write(root.path().join("cases/ignored.MD"), "ignored").unwrap();
    let first = commit(root.path());
    fs::rename(
        root.path().join("cases/a.md"),
        root.path().join("cases/new.md"),
    )
    .unwrap();
    fs::write(
        root.path().join("cases/new.md"),
        "- [ ] New <!-- test id=2 -->\n",
    )
    .unwrap();
    let second = commit(root.path());
    fs::write(root.path().join("cases/new.md"), "staged").unwrap();
    git(root.path(), &["add", "cases/new.md"]);
    fs::write(root.path().join("cases/new.md"), "dirty").unwrap();
    fs::write(root.path().join("cases/untracked.md"), "untracked").unwrap();
    let before = git(root.path(), &["status", "--porcelain=v1"]);
    let index = git(root.path(), &["diff", "--cached"]);
    let old = read_git_catalog(root.path(), Path::new("cases"), &first).unwrap();
    assert_eq!(old.commit_id, first);
    assert_eq!(old.catalog.documents.len(), 1);
    assert_eq!(old.catalog.documents[0].source, source);
    assert_eq!(old.catalog.documents[0].path, Path::new("a.md"));
    let mut current = read_git_catalog(root.path(), Path::new("cases"), "HEAD").unwrap();
    assert_eq!(current.commit_id, second);
    assert_eq!(current.catalog.documents[0].path, Path::new("new.md"));
    assert!(current.catalog.documents[0].source.contains("id=2"));
    current.catalog.validate(ValidationMode::Publish);
    assert!(current.catalog.diagnostics.is_empty());
    assert_eq!(git(root.path(), &["status", "--porcelain=v1"]), before);
    assert_eq!(git(root.path(), &["diff", "--cached"]), index);
    assert_eq!(git(root.path(), &["rev-parse", "HEAD"]), second);
}

#[test]
fn supports_nested_paths_spaces_unicode_tags_and_bare_repositories() {
    let root = repository();
    fs::create_dir_all(root.path().join("cases/nested space")).unwrap();
    fs::write(
        root.path().join("cases/nested space/café.md"),
        "- [ ] Case\n",
    )
    .unwrap();
    let id = commit(root.path());
    git(root.path(), &["tag", "-a", "snapshot", "-m", "Snapshot"]);
    let bare_parent = tempdir().unwrap();
    let bare = bare_parent.path().join("bare.git");
    git(
        root.path(),
        &["clone", "--bare", ".", bare.to_str().unwrap()],
    );
    let loaded = read_git_catalog(&bare, Path::new("cases/nested space"), "snapshot").unwrap();
    assert_eq!(loaded.commit_id, id);
    assert_eq!(loaded.catalog.documents[0].path, Path::new("café.md"));
    let from_subdirectory =
        read_git_catalog(&root.path().join("cases"), Path::new("cases"), "HEAD").unwrap();
    assert_eq!(
        from_subdirectory.catalog.documents[0].path,
        Path::new("nested space/café.md")
    );
}

#[test]
fn rejects_promisor_repositories_before_object_reads() {
    let root = repository();
    fs::write(root.path().join("cases/a.md"), "- [ ] Case\n").unwrap();
    commit(root.path());
    git(root.path(), &["config", "remote.origin.promisor", "true"]);
    assert_eq!(
        read_git_catalog(root.path(), Path::new("cases"), "HEAD")
            .unwrap_err()
            .kind,
        GitReadErrorKind::PartialCloneUnsupported
    );
}

#[test]
fn distinguishes_repository_revision_and_managed_path_errors() {
    let empty = tempdir().unwrap();
    assert_eq!(
        read_git_catalog(empty.path(), Path::new("cases"), "HEAD")
            .unwrap_err()
            .kind,
        GitReadErrorKind::InvalidRepository
    );
    let root = repository();
    fs::write(root.path().join("cases/a.md"), "- [ ] Case\n").unwrap();
    commit(root.path());
    for revision in ["missing-branch", "--help", "", "HEAD:cases/a.md"] {
        assert_eq!(
            read_git_catalog(root.path(), Path::new("cases"), revision)
                .unwrap_err()
                .kind,
            GitReadErrorKind::InvalidRevision
        );
    }
    for managed in ["../cases", "missing", "cases/a.md"] {
        assert_eq!(
            read_git_catalog(root.path(), Path::new(managed), "HEAD")
                .unwrap_err()
                .kind,
            GitReadErrorKind::InvalidManagedDirectory
        );
    }
}

#[test]
fn rejects_committed_links_and_submodules_without_following_them() {
    for mode in ["120000", "160000"] {
        let root = repository();
        fs::write(root.path().join("cases/a.md"), "- [ ] Case\n").unwrap();
        let id = commit(root.path());
        let object = if mode == "120000" {
            git(root.path(), &["rev-parse", "HEAD:cases/a.md"])
        } else {
            id
        };
        git(
            root.path(),
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                mode,
                &object,
                "cases/link",
            ],
        );
        git(
            root.path(),
            &["-c", "core.hooksPath=", "commit", "-m", "Unsupported entry"],
        );
        assert_eq!(
            read_git_catalog(root.path(), Path::new("cases"), "HEAD")
                .unwrap_err()
                .kind,
            GitReadErrorKind::UnsupportedEntry
        );
        assert_eq!(
            read_git_catalog(root.path(), Path::new("cases/link"), "HEAD")
                .unwrap_err()
                .kind,
            GitReadErrorKind::InvalidManagedDirectory
        );
    }
}

#[test]
fn invalid_utf8_fails_loading_and_semantic_errors_remain_diagnostics() {
    let root = repository();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] A <!-- test id=1 -->\n",
    )
    .unwrap();
    fs::write(
        root.path().join("cases/b.md"),
        "- [ ] B <!-- test id=1 -->\n",
    )
    .unwrap();
    commit(root.path());
    assert!(
        !read_git_catalog(root.path(), Path::new("cases"), "HEAD")
            .unwrap()
            .catalog
            .diagnostics
            .is_empty()
    );
    fs::write(root.path().join("cases/invalid.md"), [0xff]).unwrap();
    commit(root.path());
    assert_eq!(
        read_git_catalog(root.path(), Path::new("cases"), "HEAD")
            .unwrap_err()
            .kind,
        GitReadErrorKind::InvalidUtf8
    );
}

#[test]
fn cli_reports_git_provenance_and_operational_errors() {
    let root = repository();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] Case <!-- test id=1 -->\n",
    )
    .unwrap();
    let id = commit(root.path());
    for (args, exit, code) in [
        (vec!["--revision", "HEAD", "--mode", "publish"], 0, None),
        (vec!["--revision", "missing"], 2, Some("invalid_revision")),
        (
            vec!["--revision", "HEAD", "--file", "a.md"],
            2,
            Some("usage_error"),
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(["validate", "--repo-root"])
            .arg(root.path())
            .args(["--format", "json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit));
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        if let Some(code) = code {
            assert_eq!(report["errors"][0]["code"], code);
        } else {
            assert_eq!(report["validation_context"]["source"], "git_commit");
            assert_eq!(report["validation_context"]["commit_id"], id);
        }
    }
}

#[test]
fn cli_without_git_keeps_working_file_validation_available() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    for (args, exit) in [(vec![], 0), (vec!["--revision", "HEAD"], 2)] {
        let output = Command::new(env!("CARGO_BIN_EXE_qar"))
            .env("PATH", "")
            .args(["validate", "--repo-root"])
            .arg(root.path())
            .args(["--format", "json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit));
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        if exit == 2 {
            assert_eq!(report["errors"][0]["code"], "git_not_found");
        }
    }
}

#[test]
fn a_trusted_published_git_snapshot_can_back_a_run_after_source_deletion() {
    let root = repository();
    fs::write(
        root.path().join("cases/a.md"),
        "Instructions\n\n- [ ] Case <!-- test id=1 -->\n",
    )
    .unwrap();
    let id = commit(root.path());
    let snapshot = read_git_catalog(root.path(), Path::new("cases"), &id).unwrap();
    // This test stands in for the accepted-state owner identifying this commit.
    let accepted = qar::AcceptedCatalog::from_published(snapshot).unwrap();
    root.close().unwrap();
    let mut run = qar::Run::new(&accepted);
    run.record_result("1", qar::ResultStatus::Passed, None)
        .unwrap();
    assert_eq!(run.catalog().commit_id(), id);
    assert!(run.catalog().documents()[0].source.contains("Instructions"));
    run.close().unwrap();
}
