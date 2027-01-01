use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use qar::RepositoryConfig;
use serde_json::Value;
use tempfile::{TempDir, tempdir};

#[test]
fn archive_directory_uses_separate_portable_repository_paths() {
    let parse = |directory| {
        qar::RepositoryConfig::parse(&format!(
            "version = 1\nmanaged_directory = 'docs/cases'\narchive_directory = '{directory}'\n"
        ))
    };
    assert_eq!(
        parse("docs/history").unwrap().archive_directory(),
        Some(std::path::Path::new("docs/history"))
    );
    for directory in [
        "docs",
        "Docs/CASES/older",
        "../history",
        "/history",
        ".qar/history",
        "CON",
        ".git/history",
    ] {
        assert_eq!(
            parse(directory).unwrap_err().code,
            "invalid_archive_directory"
        );
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("Git is required for initialization tests");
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
    root
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap()
}

fn report(cwd: &Path, args: &[&str], exit: i32) -> Value {
    let output = run(cwd, args);
    assert_eq!(
        output.status.code(),
        Some(exit),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn schema_requires_version_and_path_and_rejects_unknown_or_duplicate_fields() {
    let valid =
        RepositoryConfig::parse("# comment\nversion = 1\nmanaged_directory = 'qa/Café cases'\n")
            .unwrap();
    assert_eq!(valid.version(), 1);
    assert_eq!(valid.managed_directory(), Path::new("qa/Café cases"));
    for source in [
        "",
        "version = 1",
        "managed_directory = 'cases'",
        "version = '1'\nmanaged_directory = 'cases'",
        "version = 1\nmanaged_directory = 'cases'\nservice = 'secret'",
        "version = 1\nversion = 1\nmanaged_directory = 'cases'",
        "[",
    ] {
        assert_eq!(
            RepositoryConfig::parse(source).unwrap_err().code,
            "invalid_configuration"
        );
    }
    assert_eq!(
        RepositoryConfig::parse("version = 2\nmanaged_directory = 'cases'")
            .unwrap_err()
            .code,
        "unsupported_configuration_version"
    );
}

#[test]
fn tracked_managed_paths_reject_parent_absolute_windows_alias_and_git_metadata_components() {
    for path in [
        "",
        ".",
        "..",
        "../cases",
        "cases/../outside",
        "/cases",
        "C:/cases",
        "cases\\nested",
        ".git",
        ".GIT/refs",
        "cases//nested",
        "cases/.",
        "cases/",
        "cases/.. ",
        "cases/CON.txt",
        "cases/NUL",
        "cases/LPT1",
        "cases/bad?",
        "qar.toml/cases",
    ] {
        let source = format!("version = 1\nmanaged_directory = '{}'\n", path);
        assert_eq!(
            RepositoryConfig::parse(&source).unwrap_err().code,
            "invalid_managed_directory",
            "{path}"
        );
    }
}

#[test]
fn initializes_from_nested_directory_without_rewriting_checklists_or_git_state() {
    let root = repository();
    fs::create_dir_all(root.path().join("cases/nested")).unwrap();
    let source = "# Instructions\r\n- [ ] Café <!-- test -->\r\n";
    fs::write(root.path().join("cases/a.md"), source).unwrap();
    let result = report(
        &root.path().join("cases/nested"),
        &["init", "--format", "json"],
        0,
    );
    assert_eq!(result["command"], "init");
    assert_eq!(result["initialization"]["configured"], true);
    assert_eq!(result["initialization"]["created"], true);
    assert_eq!(result["summary"]["unassigned_cases"], 1);
    assert_eq!(
        fs::read_to_string(root.path().join("cases/a.md")).unwrap(),
        source
    );
    let config = fs::read_to_string(root.path().join("qar.toml")).unwrap();
    assert_eq!(
        RepositoryConfig::parse(&config)
            .unwrap()
            .managed_directory(),
        Path::new("cases")
    );
    assert!(!root.path().join("cases/nested/qar.toml").exists());
    assert!(git(root.path(), &["diff", "--cached"]).is_empty());
    assert!(!root.path().join(".git/refs/heads/master").exists());
    assert!(!root.path().join(".git/refs/heads/main").exists());
}

#[test]
fn creates_missing_directories_and_preserves_existing_configuration_byte_for_byte() {
    let root = repository();
    let result = report(
        root.path(),
        &["init", "--managed-dir", "qa/Café cases", "--format", "json"],
        0,
    );
    assert_eq!(
        result["initialization"]["managed_directory"],
        "qa/Café cases"
    );
    assert!(root.path().join("qa/Café cases").is_dir());
    let source = "# Custom layout\r\nmanaged_directory = 'qa/Café cases'\r\nversion=1\r\n";
    fs::write(root.path().join("qar.toml"), source).unwrap();
    #[cfg(windows)]
    let original_permissions = fs::metadata(root.path().join("qar.toml"))
        .unwrap()
        .permissions();
    #[cfg(windows)]
    {
        let path = root.path().join("qar.toml");
        let mut permissions = original_permissions.clone();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).unwrap();
    }
    let second = report(root.path(), &["init", "--format", "json"], 0);
    assert_eq!(second["initialization"]["created"], false);
    assert_eq!(
        fs::read_to_string(root.path().join("qar.toml")).unwrap(),
        source
    );
    #[cfg(windows)]
    {
        let path = root.path().join("qar.toml");
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
        fs::set_permissions(path, original_permissions).unwrap();
    }
    let conflict = report(
        root.path(),
        &["init", "--managed-dir", "other", "--format", "json"],
        2,
    );
    assert_eq!(conflict["errors"][0]["code"], "configuration_conflict");
    assert!(!root.path().join("other").exists());
    assert_eq!(
        fs::read_to_string(root.path().join("qar.toml")).unwrap(),
        source
    );
}

#[test]
fn invalid_configuration_never_falls_back_or_gets_overwritten_even_with_explicit_override() {
    let root = repository();
    for source in [
        "version=2\nmanaged_directory='cases'",
        "version=1\nmanaged_directory='../outside'",
        "[invalid",
    ] {
        fs::write(root.path().join("qar.toml"), source).unwrap();
        for command in ["init", "validate"] {
            report(
                root.path(),
                &[command, "--managed-dir", "cases", "--format", "json"],
                2,
            );
            assert_eq!(
                fs::read_to_string(root.path().join("qar.toml")).unwrap(),
                source
            );
            assert!(!root.path().join("cases").exists());
        }
    }
}

#[test]
fn working_validation_uses_config_and_overrides_and_keeps_file_selection_managed_relative() {
    let root = repository();
    fs::create_dir_all(root.path().join("qa/nested")).unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='qa'",
    )
    .unwrap();
    fs::write(root.path().join("qa/nested/qar.toml"), "[not a root config").unwrap();
    fs::write(root.path().join("qa/a.md"), "- [ ] Configured\n").unwrap();
    fs::write(
        root.path().join("cases/b.md"),
        "- [ ] Explicit\n- [ ] Another\n",
    )
    .unwrap();
    let result = report(
        &root.path().join("qa/nested"),
        &["validate", "--format", "json"],
        0,
    );
    assert_eq!(result["summary"]["cases"], 1);
    let result = report(
        root.path(),
        &["validate", "--managed-dir", "cases", "--format", "json"],
        0,
    );
    assert_eq!(result["summary"]["cases"], 2);
    let result = report(
        root.path(),
        &["validate", "--file", "a.md", "--format", "json"],
        0,
    );
    assert_eq!(result["selected_files"][0], "a.md");
    // Filesystem validation must still work without a Git executable on PATH.
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .current_dir(root.path().join("qa/nested"))
        .env("PATH", "")
        .args(["validate", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    fs::remove_file(root.path().join("qar.toml")).unwrap();
    assert_eq!(
        report(root.path(), &["validate", "--format", "json"], 0)["summary"]["cases"],
        2
    );
}

#[test]
fn catalog_diagnostics_leave_configuration_created_and_publication_unestablished() {
    let root = repository();
    fs::create_dir(root.path().join("cases")).unwrap();
    let source = "- [ ] Bad <!-- test id= -->\n";
    fs::write(root.path().join("cases/a.md"), source).unwrap();
    let result = report(root.path(), &["init", "--format", "json"], 1);
    assert_eq!(result["initialization"]["created"], true);
    assert_eq!(result["diagnostics"][0]["code"], "malformed_metadata");
    assert_eq!(
        fs::read_to_string(root.path().join("cases/a.md")).unwrap(),
        source
    );
    assert!(root.path().join("qar.toml").is_file());
}

#[test]
fn init_reports_operational_and_usage_errors_without_creating_config() {
    let root = tempdir().unwrap();
    assert_eq!(
        report(root.path(), &["init", "--format", "json"], 2)["errors"][0]["code"],
        "invalid_repository"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .current_dir(root.path())
        .env("PATH", "")
        .args(["init", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["errors"][0]["code"], "git_not_found");
    assert_eq!(result["command"], "init");
    assert_eq!(
        report(
            root.path(),
            &["init", "--mode", "publish", "--format", "json"],
            2
        )["errors"][0]["code"],
        "usage_error"
    );
    assert!(!root.path().join("qar.toml").exists());
}

#[test]
fn unsafe_managed_paths_and_file_components_fail_before_configuration_is_created() {
    let root = repository();
    for path in [
        "../escape",
        ".git/qar-cases",
        "/absolute",
        "cases/NUL",
        "cases/.. ",
    ] {
        assert_eq!(
            report(
                root.path(),
                &["init", "--managed-dir", path, "--format", "json"],
                2
            )["errors"][0]["code"],
            "invalid_managed_directory"
        );
        assert!(!root.path().join("qar.toml").exists());
    }
    fs::write(root.path().join("qa"), "Existing file").unwrap();
    assert_eq!(
        report(
            root.path(),
            &["init", "--managed-dir", "qa/cases", "--format", "json"],
            2
        )["errors"][0]["code"],
        "not_directory"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("qa")).unwrap(),
        "Existing file"
    );
}

#[test]
fn git_validation_reads_configuration_and_sources_from_the_same_resolved_commit() {
    let root = repository();
    fs::create_dir(root.path().join("qa")).unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(
        root.path().join("qar.toml"),
        "version=1\nmanaged_directory='qa'",
    )
    .unwrap();
    fs::write(
        root.path().join("qa/a.md"),
        "- [ ] Committed <!-- test id=1 -->\n",
    )
    .unwrap();
    fs::write(
        root.path().join("cases/b.md"),
        "- [ ] Other\n- [ ] Another\n",
    )
    .unwrap();
    git(root.path(), &["add", "."]);
    git(
        root.path(),
        &[
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-m",
            "Configured snapshot",
        ],
    );
    let id = git(root.path(), &["rev-parse", "HEAD"]);
    fs::write(root.path().join("qar.toml"), "[broken local config").unwrap();
    fs::write(root.path().join("qa/a.md"), "dirty").unwrap();
    let result = report(
        root.path(),
        &[
            "validate",
            "--revision",
            "HEAD",
            "--mode",
            "publish",
            "--format",
            "json",
        ],
        0,
    );
    assert_eq!(result["validation_context"]["commit_id"], id);
    assert_eq!(result["summary"]["cases"], 1);
    let result = report(
        root.path(),
        &[
            "validate",
            "--revision",
            "HEAD",
            "--managed-dir",
            "cases",
            "--format",
            "json",
        ],
        0,
    );
    assert_eq!(result["summary"]["cases"], 2);
    let bare = tempdir().unwrap();
    let target = bare.path().join("repo.git");
    git(
        root.path(),
        &["clone", "--bare", ".", target.to_str().unwrap()],
    );
    let result = report(
        bare.path(),
        &[
            "validate",
            "--repo-root",
            target.to_str().unwrap(),
            "--revision",
            &id,
            "--format",
            "json",
        ],
        0,
    );
    assert_eq!(result["summary"]["cases"], 1);
}

#[test]
fn committed_configuration_errors_and_links_are_not_ignored_by_overrides() {
    let root = repository();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(root.path().join("cases/a.md"), "- [ ] Case\n").unwrap();
    fs::write(
        root.path().join("qar.toml"),
        "version=99\nmanaged_directory='cases'",
    )
    .unwrap();
    git(root.path(), &["add", "."]);
    git(
        root.path(),
        &[
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-m",
            "Invalid configuration",
        ],
    );
    let result = report(
        root.path(),
        &[
            "validate",
            "--revision",
            "HEAD",
            "--managed-dir",
            "cases",
            "--format",
            "json",
        ],
        2,
    );
    assert_eq!(result["errors"][0]["code"], "invalid_configuration");
    let blob = git(root.path(), &["rev-parse", "HEAD:qar.toml"]);
    git(
        root.path(),
        &["update-index", "--cacheinfo", "120000", &blob, "qar.toml"],
    );
    git(
        root.path(),
        &[
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-m",
            "Link configuration",
        ],
    );
    assert_eq!(
        report(
            root.path(),
            &["validate", "--revision", "HEAD", "--format", "json"],
            2
        )["errors"][0]["code"],
        "invalid_configuration"
    );
}

#[test]
fn initialization_uses_the_linked_worktree_root_not_the_original_checkout() {
    let root = repository();
    fs::write(root.path().join("README.md"), "Project").unwrap();
    git(root.path(), &["add", "."]);
    git(
        root.path(),
        &[
            "-c",
            "core.hooksPath=",
            "-c",
            "commit.gpgSign=false",
            "commit",
            "-m",
            "Initial",
        ],
    );
    let parent = tempdir().unwrap();
    let worktree = parent.path().join("checkout");
    git(
        root.path(),
        &[
            "worktree",
            "add",
            "-b",
            "init-checkout",
            worktree.to_str().unwrap(),
            "HEAD",
        ],
    );
    fs::create_dir_all(worktree.join("src/nested")).unwrap();
    report(
        &worktree.join("src/nested"),
        &["init", "--format", "json"],
        0,
    );
    assert!(worktree.join("qar.toml").is_file());
    assert!(!root.path().join("qar.toml").exists());
    assert_eq!(
        report(&worktree.join("src"), &["validate", "--format", "json"], 0)["summary"]["cases"],
        0
    );
}

#[test]
fn unreadable_catalog_keeps_initial_configuration_and_reports_the_distinction() {
    let root = repository();
    fs::create_dir(root.path().join("cases")).unwrap();
    fs::write(root.path().join("cases/invalid.md"), [0xff]).unwrap();
    let result = report(root.path(), &["init", "--format", "json"], 2);
    assert_eq!(result["command"], "init");
    assert!(
        result["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("configured locally")
    );
    assert!(root.path().join("qar.toml").is_file());
}

#[cfg(unix)]
#[test]
fn links_in_config_or_creation_path_are_rejected_without_writes_outside_the_root() {
    use std::os::unix::fs::symlink;
    let root = repository();
    let outside = tempdir().unwrap();
    fs::write(
        outside.path().join("qar.toml"),
        "version=1\nmanaged_directory='cases'",
    )
    .unwrap();
    symlink(
        outside.path().join("qar.toml"),
        root.path().join("qar.toml"),
    )
    .unwrap();
    assert_eq!(
        report(root.path(), &["init", "--format", "json"], 2)["errors"][0]["code"],
        "link_or_reparse_point"
    );
    fs::remove_file(root.path().join("qar.toml")).unwrap();
    symlink(outside.path(), root.path().join("linked")).unwrap();
    assert_eq!(
        report(
            root.path(),
            &["init", "--managed-dir", "linked/cases", "--format", "json"],
            2
        )["errors"][0]["code"],
        "link_or_reparse_point"
    );
    assert!(!outside.path().join("cases").exists());
    assert!(!root.path().join("qar.toml").exists());
}

#[cfg(windows)]
#[test]
fn junction_in_creation_path_is_rejected_before_any_external_directory_write() {
    let root = repository();
    let outside = tempdir().unwrap();
    let link = root.path().join("linked");
    let output = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command",
        "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:QAR_TEST_LINK -Target $env:QAR_TEST_TARGET | Out-Null"])
        .env("QAR_TEST_LINK", &link).env("QAR_TEST_TARGET", outside.path()).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        report(
            root.path(),
            &["init", "--managed-dir", "linked/cases", "--format", "json"],
            2
        )["errors"][0]["code"],
        "link_or_reparse_point"
    );
    assert!(!outside.path().join("cases").exists());
    assert!(!root.path().join("qar.toml").exists());
}
#[test]
fn optional_local_defaults_preserve_version_one_and_strict_keys() {
    let base = "version=1\nmanaged_directory='cases'\n";
    assert!(
        qar::RepositoryConfig::parse(base)
            .unwrap()
            .default_branch()
            .is_none()
    );
    let config =
        qar::RepositoryConfig::parse(&format!("{base}[local]\ndefault_branch='feature/cases'\n"))
            .unwrap();
    assert_eq!(config.version(), 1);
    assert_eq!(config.default_branch(), Some("feature/cases"));
    for settings in [
        "default_branch=1",
        "defalt_branch='main'",
        "default_branch='refs/heads/main'",
        "default_branch='main^'",
        "default_branch=''",
        "default_branch='a.lock/b'",
    ] {
        assert!(
            qar::RepositoryConfig::parse(&format!("{base}[local]\n{settings}\n")).is_err(),
            "{settings}"
        );
    }
}
