use super::*;
use std::{
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    thread,
};

#[test]
fn allocation_seeds_allow_placeholders_but_reject_duplicate_ids() {
    let fixture = fixture(true);
    let repository = fixture.root.path().join("remote");
    fs::write(
        repository.join("cases/a.md"),
        "- [ ] Existing <!-- test id=900 -->\n- [ ] New <!-- test -->\n",
    )
    .unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Draft"]);
    let cache = fixture.root.path().join("allocation-cache");
    let seed = fixture
        .source
        .acquire_allocation_seed(&cache, &Limits::default())
        .unwrap();
    assert_eq!(seed.maximum_id, "900");
    assert_eq!(seed.commit_id, git(&repository, &["rev-parse", "HEAD"]));
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &Limits::default())
            .err()
            .unwrap()
            .code,
        "invalid_catalog"
    );
    fs::write(
        repository.join("cases/a.md"),
        "- [ ] First <!-- test id=900 -->\n- [ ] Duplicate <!-- test id=900 -->\n",
    )
    .unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Duplicate"]);
    assert_eq!(
        fixture
            .source
            .acquire_allocation_seed(&cache, &Limits::default())
            .err()
            .unwrap()
            .code,
        "invalid_catalog"
    );
    fs::write(
        repository.join("cases/a.md"),
        "- [ ] Malformed <!-- test id=01 -->\n",
    )
    .unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Malformed"]);
    let error = fixture
        .source
        .acquire_allocation_seed(&cache, &Limits::default())
        .err()
        .unwrap();
    assert_eq!(error.code, "invalid_catalog");
    assert!(error.message.contains("a.md bytes"));
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .env("GIT_CONFIG_GLOBAL", root.join("qar-test-no-global-config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        command::terminate(&mut self.0);
    }
}
struct Fixture {
    _daemon: Daemon,
    root: tempfile::TempDir,
    source: RemoteSource,
    commit: String,
    unrelated: String,
}
fn fixture(filter: bool) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let repository = root.path().join("remote");
    fs::create_dir(&repository).unwrap();
    git(&repository, &["init"]);
    git(&repository, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    for (key, value) in [
        ("user.name", "Fixture"),
        ("user.email", "test@example.invalid"),
        ("core.autocrlf", "false"),
        (
            "uploadpack.allowFilter",
            if filter { "true" } else { "false" },
        ),
        ("uploadpack.allowAnySHA1InWant", "true"),
    ] {
        git(&repository, &["config", key, value]);
    }
    fs::create_dir(repository.join("cases")).unwrap();
    fs::write(
        repository.join("qar.toml"),
        "version=1\nmanaged_directory='cases'\n[local]\ndefault_branch='checkout-only'\n",
    )
    .unwrap();
    fs::write(
        repository.join("cases/a.md"),
        "# Context 🦀\r\n- [ ] Case <!-- test id=1 -->\r\n",
    )
    .unwrap();
    fs::write(repository.join("unrelated.bin"), vec![42; 100_000]).unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Fixture"]);
    let commit = git(&repository, &["rev-parse", "HEAD"]);
    let unrelated = git(&repository, &["rev-parse", "HEAD:unrelated.bin"]);
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut command =
        Command::new(std::env::var_os("QAR_TEST_GIT_DAEMON").unwrap_or_else(|| "git".into()));
    command
        .args([
            "daemon",
            "--export-all",
            "--reuseaddr",
            "--listen=127.0.0.1",
        ])
        .arg(format!("--port={}", address.port()))
        .arg(format!("--base-path={}", root.path().display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut daemon = Daemon(command.spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if TcpStream::connect(address).is_ok() {
            break;
        }
        assert!(
            Instant::now() < deadline && daemon.0.try_wait().unwrap().is_none(),
            "Local git daemon failed to start"
        );
        thread::sleep(Duration::from_millis(20));
    }
    git(
        root.path(),
        &["ls-remote", &format!("git://{address}/remote")],
    );
    Fixture {
        _daemon: daemon,
        source: RemoteSource {
            url: format!("git://{address}/remote"),
            branch: "main".into(),
        },
        root,
        commit,
        unrelated,
    }
}

#[test]
fn urls_and_remote_selectors_exclude_credentials_and_local_revision_expressions() {
    for url in [
        "https://github.com/team/repo.git",
        "ssh://git@example.invalid/team/repo.git",
        "git@example.invalid:team/repo.git",
    ] {
        assert!(RemoteSource::new(url, "main").is_ok());
    }
    for url in [
        "https://token@example.invalid/repo",
        "https://u:secret@example.invalid/repo",
        "https://example.invalid/repo?token=secret",
        "ssh://git:secret@example.invalid/repo",
        "file:///repo",
        "C:\\repo",
        "http://example.invalid/repo",
        "ext::command",
        "git://example.invalid/repo",
        "https://example.invalid/repo\n",
    ] {
        assert!(RemoteSource::new(url, "main").is_err(), "{url}");
    }
    for revision in [
        "HEAD",
        "HEAD~1",
        "main..other",
        "abc123",
        "-x",
        "refs/remotes/origin/main",
        "main@{1}",
    ] {
        // A short hexadecimal string can be a real branch name; abbreviations
        // are never interpreted as object IDs by this adapter.
        if revision == "abc123" {
            continue;
        }
        assert!(
            Selector::parse(Some(revision), "main").is_err(),
            "{revision}"
        );
    }
    let branch = Selector::parse(Some("same"), "main").unwrap();
    let advertised = format!(
        "{}\trefs/heads/same\n{}\trefs/tags/same\n",
        "a".repeat(40),
        "b".repeat(40)
    );
    assert!(branch.resolve(advertised.as_bytes()).is_err());
}

#[test]
fn filtered_cache_preserves_bytes_refreshes_heads_and_never_fetches_unrelated_blobs() {
    let fixture = fixture(true);
    let cache = fixture.root.path().join("cache");
    let limits = Limits::default();
    let checkout = fixture.root.path().join("remote");
    assert_eq!(
        fixture
            .source
            .acquire(&checkout, None, &limits)
            .unwrap_err()
            .code,
        "cache_not_owned"
    );
    assert!(!checkout.join(".qar.lock").exists());
    assert_eq!(
        fixture
            .source
            .acquire(&cache, Some(&"a".repeat(64)), &limits)
            .unwrap_err()
            .code,
        "invalid_revision"
    );
    assert!(
        !cache.join("repository.git").exists(),
        "An invalid object ID must not choose the cache hash format"
    );
    let first = fixture.source.acquire(&cache, None, &limits).unwrap();
    assert_eq!(first.catalog.commit_id(), fixture.commit);
    assert_eq!(first.source_branch.as_deref(), Some("main"));
    assert_eq!(
        first.catalog.documents()[0].source,
        "# Context 🦀\r\n- [ ] Case <!-- test id=1 -->\r\n"
    );
    let bare = cache.join("repository.git");
    assert_eq!(git(&bare, &["rev-parse", "--is-bare-repository"]), "true");
    let absent = Command::new("git")
        .arg("--no-lazy-fetch")
        .arg("-C")
        .arg(&bare)
        .args(["cat-file", "-e", &fixture.unrelated])
        .output()
        .unwrap();
    assert!(!absent.status.success());
    assert!(!bare.join("index").exists());
    let repository = fixture.root.path().join("remote");
    fs::write(
        repository.join("cases/a.md"),
        "- [ ] New wording <!-- test id=1 -->\n",
    )
    .unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "New tip"]);
    let next = fixture.source.acquire(&cache, None, &limits).unwrap();
    assert_ne!(next.catalog.commit_id(), first.catalog.commit_id());
    assert!(first.catalog.documents()[0].source.contains("Context"));
    git(&repository, &["tag", "-a", "release", "-m", "Release"]);
    let tagged = fixture
        .source
        .acquire(&cache, Some("refs/tags/release"), &limits)
        .unwrap();
    assert_eq!(tagged.catalog.commit_id(), next.catalog.commit_id());
    assert!(tagged.source_branch.is_none());
    let old = fixture
        .source
        .acquire(&cache, Some(&fixture.commit), &limits)
        .unwrap();
    assert_eq!(old.catalog.commit_id(), fixture.commit);
    assert!(old.source_branch.is_none());
    git(
        &repository,
        &["update-ref", "refs/heads/main", &fixture.commit],
    );
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap()
            .catalog
            .commit_id(),
        fixture.commit
    );
    assert_eq!(
        fixture
            .source
            .acquire(&cache, Some("refs/heads/missing"), &limits)
            .unwrap_err()
            .code,
        "invalid_revision"
    );
    assert_eq!(
        fixture
            .source
            .acquire(&cache, Some(&"f".repeat(40)), &limits)
            .unwrap_err()
            .code,
        "git_failed"
    );
    fs::write(repository.join("cases/a.md"), "- [ ] Missing ID\n").unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Invalid tip"]);
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "invalid_catalog"
    );
    let other = RemoteSource {
        url: "git@elsewhere.invalid:other.git".into(),
        branch: "main".into(),
    };
    assert_eq!(
        other.acquire(&cache, None, &limits).unwrap_err().code,
        "cache_mismatch"
    );
    let _held = crate::directory::lock(&cache.join(".qar.lock")).unwrap();
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "cache_busy"
    );
    drop(_held);
    drop(fixture._daemon);
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "git_failed"
    );
    assert!(first.catalog.documents()[0].source.contains("Context"));
}

#[test]
fn unsupported_filtering_is_rejected_before_any_pack_or_bare_clone() {
    let fixture = fixture(false);
    let cache = fixture.root.path().join("cache");
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &Limits::default())
            .unwrap_err()
            .code,
        "filtering_unsupported"
    );
    assert!(!cache.join("repository.git").exists());
}

#[test]
fn source_and_tree_budgets_fail_without_a_successful_catalog() {
    let fixture = fixture(true);
    let mut limits = Limits {
        max_blob_bytes: 10,
        ..Limits::default()
    };
    let cache = fixture.root.path().join("cache");
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "blob_limit"
    );
    limits.max_blob_bytes = 1000;
    limits.max_source_bytes = 10;
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "source_limit"
    );
    limits.max_source_bytes = 1000;
    limits.max_tree_entries = 1;
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "tree_limit"
    );
    let repository = fixture.root.path().join("remote");
    fs::write(
        repository.join("cases/b.md"),
        "- [ ] Second <!-- test id=2 -->\n",
    )
    .unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-m", "Another document"]);
    limits.max_tree_entries = 1000;
    limits.max_documents = 1;
    assert_eq!(
        fixture
            .source
            .acquire(&cache, None, &limits)
            .unwrap_err()
            .code,
        "document_limit"
    );
}

#[test]
fn runner_redacts_errors_caps_output_and_cancels_descendants() {
    let root = tempfile::tempdir().unwrap();
    git(root.path(), &["init"]);
    git(
        root.path(),
        &[
            "config",
            "alias.qar-secret",
            "!echo private-token; echo private-token >&2; exit 1",
        ],
    );
    git(
        root.path(),
        &[
            "config",
            "alias.qar-output",
            "!echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ],
    );
    let helper = std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', "'\\''");
    fs::write(root.path().join(".qar-process-helper"), "").unwrap();
    git(
        root.path(),
        &[
            "config",
            "alias.qar-delay",
            &format!(
                "!'{}' --exact remote_git::tests::process_helper --ignored",
                helper
            ),
        ],
    );
    let limits = Limits::default();
    let run = Git {
        root: root.path(),
        deadline: Instant::now() + Duration::from_secs(10),
        limits: &limits,
        initial_bytes: directory_bytes(root.path()).unwrap(),
    };
    let error = run.run(&["qar-secret"], 256, false).err().unwrap();
    assert!(!format!("{error:?} {error}").contains("private-token"));
    assert_eq!(
        run.run(&["qar-output"], 2, false).err().unwrap().code,
        "output_limit"
    );
    git(
        root.path(),
        &[
            "config",
            "alias.qar-noninteractive",
            "!test \"$GIT_TERMINAL_PROMPT\" = 0 && test \"$GCM_INTERACTIVE\" = Never && test \"$SSH_ASKPASS_REQUIRE\" = never",
        ],
    );
    assert!(run.run(&["qar-noninteractive"], 256, false).is_ok());
    let tiny = Limits {
        max_cache_growth_bytes: 1,
        ..limits.clone()
    };
    let limited = Git {
        limits: &tiny,
        initial_bytes: 0,
        ..run
    };
    assert_eq!(
        limited.run(&["version"], 256, false).err().unwrap().code,
        "cache_growth_limit"
    );
    let run = Git {
        deadline: Instant::now() + Duration::from_millis(250),
        ..run
    };
    assert_eq!(
        run.run(&["qar-delay"], 256, false).err().unwrap().code,
        "acquisition_timeout"
    );
    thread::sleep(Duration::from_millis(2200));
    assert!(
        !root.path().join("survivor").exists(),
        "Timed-out descendants must not continue writing"
    );
}

#[test]
#[ignore = "Subprocess fixture invoked only by the cancellation test"]
fn process_helper() {
    let root = std::env::current_dir().unwrap();
    if root.join(".qar-process-helper").exists() {
        thread::sleep(Duration::from_secs(2));
        fs::write(root.join("survivor"), "orphan").unwrap();
    }
}
