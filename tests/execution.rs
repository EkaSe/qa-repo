use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

struct Checkout {
    dir: TempDir,
    identity: PathBuf,
}

impl Checkout {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Discovery uses the checkout marker. No Git process, branch or commit is needed.
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::create_dir_all(dir.path().join("cases/auth")).unwrap();
        let identity = dir.path().join("user.toml");
        fs::write(&identity, "version = 1\n[user]\nname = 'Test Writer'\nemail = 'writer@example.invalid'\nkind = 'agent'\n").unwrap();
        Self { dir, identity }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn source(&self, source: &str) {
        fs::write(self.root().join("cases/auth/sign-in.md"), source).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_qar"));
        command
            .current_dir(self.root().join("cases"))
            .env("QAR_CONFIG_FILE", &self.identity)
            .args(args)
            .args(["--format", "json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, args: &[&str]) -> Value {
        let output = self.command(args).output().unwrap();
        success(&output)
    }

    fn create(&self) -> String {
        self.run(&["run", "create", "--name", "Smoke"])["id"]
            .as_str()
            .unwrap()
            .into()
    }
}

fn success(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    report["result"].clone()
}

fn rejected(output: &Output, code: i32, expected: &str) -> Value {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty());
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["error"]["code"], expected, "{report}");
    report["error"].clone()
}

#[test]
fn membership_changes_preserve_results_until_closure_and_export_only_included_cases() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "agent",
    ]);
    lab.run(&[
        "result",
        "comment",
        &run,
        "1",
        "--expected-revision",
        "1",
        "--comment",
        "Keep evidence",
    ]);
    let original = lab.run(&["run", "cases", &run, "--id", "1"])["cases"][0]["result"].clone();
    let excluded = lab.run(&["run", "exclude", &run, "1"]);
    assert_eq!(excluded["case_count"], 1);
    assert_eq!(excluded["completed"], 0);
    let saved = lab.run(&["run", "cases", &run, "--id", "1"]);
    assert_eq!(saved["cases"][0]["included"], false);
    assert_eq!(saved["cases"][0]["result"], original);
    rejected(
        &lab.command(&[
            "result",
            "set-status",
            &run,
            "1",
            "--expected-revision",
            "2",
            "--status",
            "failed",
            "--execution-source",
            "manual",
        ])
        .output()
        .unwrap(),
        2,
        "unknown_case",
    );
    // Re-inclusion is source-independent and preserves the exact result revision.
    lab.source("");
    lab.run(&["run", "include", &run, "1"]);
    assert_eq!(
        lab.run(&["run", "cases", &run, "--id", "1"])["cases"][0]["result"],
        original
    );
    lab.run(&["run", "exclude", &run, "1"]);
    let closed = lab.run(&["run", "close", &run]);
    assert_eq!(closed["case_count"], 1);
    assert!(
        lab.run(&["run", "cases", &run, "--id", "1"])["cases"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let archive = lab.root().join("closed.json");
    lab.run(&["run", "export", &run, "--out", archive.to_str().unwrap()]);
    let exported: Value = serde_json::from_slice(&fs::read(archive).unwrap()).unwrap();
    assert_eq!(exported["cases"].as_array().unwrap().len(), 1);
    assert_eq!(exported["cases"][0]["id"], "2");
    for action in ["include", "exclude"] {
        rejected(
            &lab.command(&["run", action, &run, "2"]).output().unwrap(),
            2,
            "run_closed",
        );
    }
}

#[test]
fn including_a_new_case_ignores_unrelated_drafts_and_keeps_other_members_unchanged() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    lab.source(
        "- [ ] First edited <!-- test id=1 -->\n- [ ] New <!-- test id=2 -->\n- [ ] Draft\n",
    );
    lab.run(&["run", "include", &run, "2"]);
    assert_eq!(
        lab.run(&["run", "cases", &run])["cases"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    lab.source("- [ ] First edited <!-- test id=1 -->\n- [ ] New <!-- test id=2 -->\n");
    assert_eq!(lab.run(&["run", "include", &run, "2"])["case_count"], 2);
    assert_eq!(lab.run(&["run", "include", &run, "2"])["case_count"], 2);
    let cases = lab.run(&["run", "cases", &run]);
    assert_eq!(cases["cases"][0]["label"], "First");
    assert_eq!(cases["cases"][1]["label"], "New");
}

#[test]
fn inclusion_rejects_an_ambiguous_target_but_allows_other_duplicate_ids() {
    let lab = Checkout::new();
    lab.source("- [ ] Existing <!-- test id=1 -->\n");
    let run = lab.create();
    lab.source("- [ ] Existing <!-- test id=1 -->\n- [ ] New <!-- test id=2 -->\n- [ ] Other <!-- test id=3 -->\n- [ ] Other copy <!-- test id=3 -->\n");
    lab.run(&["run", "include", &run, "2"]);
    rejected(
        &lab.command(&["run", "include", &run, "3"])
            .output()
            .unwrap(),
        2,
        "ambiguous_case",
    );
    lab.source("- [ ] Existing <!-- test id=1 -->\n- [ ] Next <!-- test id=4 -->\n<!-- test id=broken -->\n");
    rejected(
        &lab.command(&["run", "include", &run, "4"])
            .output()
            .unwrap(),
        2,
        "ambiguous_catalog",
    );
}

#[test]
fn commit_binding_is_advisory_revision_checked_and_frozen_on_close() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(lab.root())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "--quiet"]);
    git(&["config", "user.name", "Binding fixture"]);
    git(&["config", "user.email", "fixture@example.invalid"]);
    fs::write(lab.root().join(".gitignore"), "user.toml\n.qar/\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "--quiet", "-m", "Initial cases"]);
    let first = git(&["rev-parse", "HEAD"]);
    let run = lab.create();
    let initial = lab.run(&["run", "inspect-git", &run]);
    assert_eq!(initial["run"]["commit_id"], first);
    assert_eq!(initial["dirty"], false);
    lab.source("- [ ] Updated <!-- test id=1 -->\n");
    assert_eq!(lab.run(&["run", "inspect-git", &run])["dirty"], true);
    rejected(
        &lab.command(&[
            "run",
            "bind-commit",
            &run,
            "--commit",
            &first,
            "--expected-binding-revision",
            "0",
        ])
        .output()
        .unwrap(),
        2,
        "uncommitted_changes",
    );
    git(&["add", "."]);
    git(&["commit", "--quiet", "-m", "Update cases"]);
    let second = git(&["rev-parse", "HEAD"]);
    let bound = lab.run(&[
        "run",
        "bind-commit",
        &run,
        "--commit",
        &second,
        "--expected-binding-revision",
        "0",
    ]);
    assert_eq!(bound["commit_id"], second);
    assert_eq!(bound["binding_revision"], "1");
    rejected(
        &lab.command(&[
            "run",
            "bind-commit",
            &run,
            "--commit",
            &second,
            "--expected-binding-revision",
            "0",
        ])
        .output()
        .unwrap(),
        2,
        "revision_conflict",
    );
    rejected(
        &lab.command(&["run", "close", &run, "--expected-binding-revision", "0"])
            .output()
            .unwrap(),
        2,
        "revision_conflict",
    );
    let closed = lab.run(&["run", "close", &run, "--expected-binding-revision", "1"]);
    assert_eq!(closed["commit_id"], second);
    rejected(
        &lab.command(&[
            "run",
            "bind-commit",
            &run,
            "--commit",
            &second,
            "--expected-binding-revision",
            "1",
        ])
        .output()
        .unwrap(),
        2,
        "run_closed",
    );
}

#[test]
fn schema_one_migrates_existing_members_and_preserves_saved_results() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ]);
    let before = lab.run(&["run", "cases", &run]);
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    db.execute_batch(
        "DROP TABLE case_attributes;
        ALTER TABLE members DROP COLUMN included;
        ALTER TABLE runs DROP COLUMN commit_id;
        ALTER TABLE runs DROP COLUMN binding_revision; PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(db);
    assert_eq!(lab.run(&["run", "cases", &run]), before);
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        5
    );
}

#[test]
fn schema_two_preserves_excluded_results_and_adds_unknown_commit_metadata() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "failed",
        "--execution-source",
        "automation",
    ]);
    lab.run(&["run", "exclude", &run, "1"]);
    let before = lab.run(&["run", "cases", &run]);
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    db.execute_batch(
        "DROP TABLE case_attributes;
        ALTER TABLE runs DROP COLUMN commit_id; ALTER TABLE runs DROP COLUMN binding_revision;
        PRAGMA user_version = 2;",
    )
    .unwrap();
    drop(db);
    assert_eq!(lab.run(&["run", "cases", &run]), before);
    let run = &lab.run(&["run", "list"])["runs"][0];
    assert_eq!(run["commit_id"], Value::Null);
    assert_eq!(run["binding_revision"], "0");
}

#[test]
fn schema_three_keeps_the_latest_run_commit_and_preserves_results() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ]);
    lab.run(&["run", "close", &run]);
    let before = lab.run(&["run", "cases", &run]);
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    db.execute_batch(
        "DROP TABLE case_attributes;
        ALTER TABLE runs RENAME COLUMN commit_id TO bound_commit;
        ALTER TABLE runs ADD COLUMN starting_commit TEXT;
        UPDATE runs SET starting_commit = 'earlier', bound_commit = 'latest', binding_revision = 7;
        PRAGMA user_version = 3;",
    )
    .unwrap();
    drop(db);
    let after = lab.run(&["run", "cases", &run]);
    assert_eq!(after["cases"], before["cases"]);
    assert_eq!(after["run"]["closed_at"], before["run"]["closed_at"]);
    assert_eq!(after["run"]["commit_id"], "latest");
    assert_eq!(after["run"]["binding_revision"], "7");
    assert!(after["run"].get("starting_commit").is_none());
    assert!(after["run"].get("bound_commit").is_none());
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    let columns = db
        .prepare("SELECT name FROM pragma_table_info('runs')")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(
        !columns
            .iter()
            .any(|name| name == "starting_commit" || name == "bound_commit")
    );
}

#[test]
fn schema_four_backfills_case_attributes_from_retained_results() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "agent",
    ]);
    lab.run(&["run", "close", &run]);
    let saved = lab.run(&["run", "cases", &run]);
    let db = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    db.execute_batch("DROP TABLE case_attributes; PRAGMA user_version = 4;")
        .unwrap();
    drop(db);
    assert_eq!(
        lab.run(&["case", "attributes"])["cases"],
        json!({
            "1": {"automated": false, "agent_executed": true}
        })
    );
    assert_eq!(lab.run(&["run", "cases", &run]), saved);
}

#[test]
fn case_attributes_follow_successful_results_and_keep_manual_overrides() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let attributes = || lab.run(&["case", "attributes"])["cases"].clone();
    assert_eq!(attributes(), json!({}));
    assert!(!lab.root().join(".qar/runs.db").exists());
    let first = lab.create();
    let report = lab.root().join("report.xml");
    let entry = |id| {
        format!(
            r#"<testcase><properties><property name="qar.case_id" value="{id}"/></properties></testcase>"#
        )
    };
    fs::write(
        &report,
        format!("<testsuite>{}{}</testsuite>", entry(1), entry(2)),
    )
    .unwrap();
    let report = report.to_str().unwrap();
    rejected(
        &lab.command(&["result", "import-junit", &first, "--report", report])
            .output()
            .unwrap(),
        2,
        "unknown_case",
    );
    assert_eq!(attributes(), json!({}));
    fs::write(report, format!("<testsuite>{}</testsuite>", entry(1))).unwrap();
    lab.run(&[
        "result",
        "import-junit",
        &first,
        "--report",
        report,
        "--dry-run",
    ]);
    assert_eq!(attributes(), json!({}));
    lab.run(&["result", "import-junit", &first, "--report", report]);
    assert_eq!(
        attributes()["1"],
        json!({"automated": true, "agent_executed": false})
    );
    lab.run(&[
        "result",
        "set-status",
        &first,
        "1",
        "--expected-revision",
        "1",
        "--status",
        "passed",
        "--execution-source",
        "agent",
    ]);
    lab.run(&["result", "reset", &first, "1", "--expected-revision", "2"]);
    lab.run(&["run", "exclude", &first, "1"]);
    lab.run(&["run", "close", &first]);
    assert_eq!(
        attributes()["1"],
        json!({"automated": true, "agent_executed": true})
    );

    lab.run(&["case", "set-attribute", "1", "automation", "off"]);
    let second = lab.create();
    lab.run(&["result", "import-junit", &second, "--report", report]);
    assert_eq!(
        attributes()["1"],
        json!({"automated": false, "agent_executed": true})
    );
    assert_eq!(
        lab.run(&["run", "cases", &second])["cases"][0]["result"]["execution_source"],
        "automation"
    );
    lab.run(&["case", "set-attribute", "1", "automation", "on"]);
    assert_eq!(
        attributes()["1"],
        json!({"automated": true, "agent_executed": true})
    );
}

#[test]
fn shared_history_merges_identical_copies_and_reports_conflicts() {
    let author = Checkout::new();
    author.source("- [ ] First <!-- test id=1 -->\n");
    let run = author.create();
    author.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ]);
    author.run(&["run", "close", &run]);
    let config = "version = 1\nmanaged_directory = 'cases'\narchive_directory = 'history'\n";
    fs::write(author.root().join("qar.toml"), config).unwrap();
    let directory = author.root().join("history");
    fs::create_dir(&directory).unwrap();
    let export = directory.join("first.json");
    author.run(&["run", "export", &run, "--out", export.to_str().unwrap()]);
    fs::copy(&export, directory.join("duplicate.json")).unwrap();
    let result = author.run(&["case", "history", "1"]);
    assert_eq!(result["entries"].as_array().unwrap().len(), 1);
    assert_eq!(result["entries"][0]["run"]["id"], run);
    assert_eq!(result["entries"][0]["member"]["result"]["status"], "passed");
    assert_eq!(result["warnings"], json!([]));
    assert_eq!(
        author.run(&["case", "history", "1", "--exclude-run", &run])["entries"],
        json!([])
    );

    let reader = Checkout::new();
    fs::write(reader.root().join("qar.toml"), config).unwrap();
    assert_eq!(reader.run(&["case", "history", "1"])["entries"], json!([]));
    let shared = reader.root().join("history");
    fs::create_dir(&shared).unwrap();
    fs::copy(&export, shared.join("first.json")).unwrap();
    fs::write(shared.join("old.json"), r#"{"format_version":2}"#).unwrap();
    fs::write(shared.join("broken.json"), "{").unwrap();
    let result = reader.run(&["case", "history", "1"]);
    assert_eq!(result["entries"].as_array().unwrap().len(), 1);
    assert_eq!(result["warnings"].as_array().unwrap().len(), 2);
    assert!(!reader.root().join(".qar/runs.db").exists());
    let mut conflicting: Value = serde_json::from_slice(&fs::read(&export).unwrap()).unwrap();
    conflicting["cases"][0]["result"]["status"] = json!("failed");
    fs::write(shared.join("conflict.json"), conflicting.to_string()).unwrap();
    let result = reader.run(&["case", "history", "1"]);
    assert_eq!(result["entries"], json!([]));
    assert!(
        result["warnings"]
            .to_string()
            .contains("Conflicting archives")
    );

    fs::write(&export, conflicting.to_string()).unwrap();
    fs::remove_file(directory.join("duplicate.json")).unwrap();
    let result = author.run(&["case", "history", "1"]);
    assert_eq!(result["entries"], json!([]));
    assert!(result["warnings"].to_string().contains("in local storage"));
}

#[test]
fn case_history_limits_recent_runs_before_matching_the_case() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let oldest = lab.create();
    lab.run(&["run", "close", &oldest]);
    lab.source("- [ ] Other <!-- test id=2 -->\n");
    let mut latest = String::new();
    for _ in 0..10 {
        latest = lab.create();
        lab.run(&["run", "close", &latest]);
    }
    assert_eq!(lab.run(&["case", "history", "1"])["entries"], json!([]));
    let earlier = lab.run(&["case", "history", "1", "--exclude-run", &latest]);
    assert_eq!(earlier["entries"][0]["run"]["id"], oldest);
    assert_eq!(earlier["entries"][0]["member"]["result"], Value::Null);
}

#[test]
fn namespaced_junit_outcomes_reject_the_report_without_recording_false_passes() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n");
    let run = lab.create();
    let report = lab.root().join("namespaced.xml");
    for outcome in ["failure", "error", "skipped"] {
        for element in [
            format!("<{outcome} xmlns='urn:unsupported'/>"),
            format!("<x:{outcome} xmlns:x='urn:unsupported'/>"),
        ] {
            fs::write(&report, format!("<testsuite><testcase><properties><property name='qar.case_id' value='1'/></properties></testcase><testcase><properties><property name='qar.case_id' value='2'/></properties>{element}</testcase></testsuite>")).unwrap();
            for preview in [false, true] {
                let mut args = vec![
                    "result",
                    "import-junit",
                    &run,
                    "--report",
                    report.to_str().unwrap(),
                ];
                if preview {
                    args.push("--dry-run");
                }
                rejected(
                    &lab.command(&args).output().unwrap(),
                    2,
                    "invalid_junit_report",
                );
                assert!(
                    lab.run(&["run", "cases", &run])["cases"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|case| case["result"].is_null())
                );
            }
        }
    }
}

#[test]
fn explicit_null_and_absent_details_allow_the_same_comment_operations() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n");
    let run = lab.create();
    let details = lab.root().join("details.json");
    fs::write(&details, "null").unwrap();
    for id in ["1", "2"] {
        let mut args = vec![
            "result",
            "record",
            &run,
            id,
            "--status",
            "passed",
            "--execution-source",
            "automation",
        ];
        if id == "2" {
            args.extend(["--details-file", details.to_str().unwrap()]);
        }
        lab.run(&args);
        let cleared = lab.run(&[
            "result",
            "comment",
            &run,
            id,
            "--expected-revision",
            "1",
            "--clear",
        ]);
        assert!(cleared["result"]["details"].is_null());
        let edited = lab.run(&[
            "result",
            "comment",
            &run,
            id,
            "--expected-revision",
            "2",
            "--comment",
            "Evidence",
        ]);
        assert_eq!(edited["result"]["details"], json!({"comment":"Evidence"}));
        assert_eq!(edited["result"]["execution_source"], "automation");
        assert_eq!(edited["result"]["status"], "passed");
    }
}

#[test]
fn exclusion_serializes_with_external_result_writes() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n");
    let run = lab.create();
    let exclusion = lab.command(&["run", "exclude", &run, "1"]).spawn().unwrap();
    let writer = lab
        .command(&[
            "result",
            "record",
            &run,
            "1",
            "--status",
            "passed",
            "--execution-source",
            "agent",
        ])
        .spawn()
        .unwrap();
    success(&exclusion.wait_with_output().unwrap());
    let written = writer.wait_with_output().unwrap();
    if !written.status.success() {
        rejected(&written, 2, "unknown_case");
    }
    let row = lab.run(&["run", "cases", &run, "--id", "1"])["cases"][0].clone();
    assert_eq!(row["included"], false);
    assert_eq!(!row["result"].is_null(), written.status.success());
    lab.run(&["run", "include", &run, "1"]);
    assert_eq!(
        lab.run(&["run", "cases", &run, "--id", "1"])["cases"][0]["result"],
        row["result"]
    );
}

#[test]
fn editor_counts_current_execution_sources_across_unrequested_cases() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n- [ ] Third <!-- test id=3 -->\n");
    let run = lab.create();
    for (id, source) in [("1", "manual"), ("2", "agent"), ("3", "automation")] {
        lab.run(&[
            "result",
            "record",
            &run,
            id,
            "--status",
            "passed",
            "--execution-source",
            source,
        ]);
    }
    let view = || {
        let mut child = lab
            .command(&["run", "view", &run])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"[]").unwrap();
        success(&child.wait_with_output().unwrap())
    };
    let before = view();
    assert_eq!(
        before["execution_sources"],
        json!({"manual":1,"agent":1,"automation":1})
    );
    assert_eq!(
        before["cases"][2]["result"],
        json!({"status":"passed","revision":"1","execution_source":"automation"})
    );
    lab.run(&[
        "result",
        "comment",
        &run,
        "2",
        "--expected-revision",
        "1",
        "--comment",
        "Human edit",
    ]);
    assert_eq!(view()["execution_sources"], before["execution_sources"]);
    lab.run(&["run", "exclude", &run, "2"]);
    assert_eq!(
        view()["execution_sources"],
        json!({"manual":1,"agent":0,"automation":1})
    );
    assert_eq!(view()["run"]["case_count"], 2);
    lab.run(&["run", "include", &run, "2"]);
    assert_eq!(view()["execution_sources"], before["execution_sources"]);
    lab.run(&["result", "reset", &run, "3", "--expected-revision", "1"]);
    assert_eq!(
        view()["execution_sources"],
        json!({"manual":1,"agent":1,"automation":0})
    );
    lab.run(&[
        "result",
        "set-status",
        &run,
        "2",
        "--expected-revision",
        "2",
        "--status",
        "failed",
        "--execution-source",
        "manual",
    ]);
    assert_eq!(
        view()["execution_sources"],
        json!({"manual":2,"agent":0,"automation":0})
    );
}

#[test]
fn imports_only_explicit_junit_case_ids_and_previews_without_identity() {
    let lab = Checkout::new();
    lab.source(
        "- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n- [ ] Third <!-- test id=3 -->\n- [ ] Fourth <!-- test id=4 -->\n",
    );
    let run = lab.create();
    let xml = lab.root().join("report.xml");
    fs::write(&xml, include_str!("fixtures/automation/junit.xml")).unwrap();
    let args = [
        "result",
        "import-junit",
        &run,
        "--report",
        xml.to_str().unwrap(),
    ];
    let preview = success(
        &lab.command(&args)
            .arg("--dry-run")
            .env("QAR_CONFIG_FILE", lab.root().join("missing.toml"))
            .output()
            .unwrap(),
    );
    assert_eq!(preview["dry_run"], true);
    assert_eq!(preview["recorded"], 0);
    assert_eq!(preview["ignored_unmapped"], 2);
    assert_eq!(
        preview["outcomes"],
        json!({"1":"passed","2":"failed","3":"skipped","4":"failed"})
    );
    assert_eq!(lab.run(&["run", "cases", &run])["run"]["completed"], 0);

    let result = lab.run(&args);
    assert_eq!(result["recorded"], 4);
    assert_eq!(result["outcomes"], preview["outcomes"]);
    for row in lab.run(&["run", "cases", &run])["cases"]
        .as_array()
        .unwrap()
    {
        assert_eq!(
            row["result"]["status"],
            result["outcomes"][row["id"].as_str().unwrap()]
        );
        assert_eq!(row["result"]["execution_source"], "automation");
        assert_eq!(row["result"]["attribution"]["writer"]["kind"], "agent");
        assert_eq!(row["result"]["revision"], "1");
        assert!(row["result"]["details"].is_null());
    }

    lab.run(&["run", "close", &run]);
    rejected(&lab.command(&args).output().unwrap(), 2, "run_closed");
}

#[test]
fn junit_import_rolls_back_on_invalid_mappings_and_existing_results() {
    let lab = Checkout::new();
    lab.source("- [ ] First <!-- test id=1 -->\n- [ ] Second <!-- test id=2 -->\n");
    let run = lab.create();
    let xml = lab.root().join("report.xml");
    let args = [
        "result",
        "import-junit",
        &run,
        "--report",
        xml.to_str().unwrap(),
    ];
    let testcase = |id: &str| {
        format!(
            r#"<testcase><properties><property name="qar.case_id" value="{id}"/></properties></testcase>"#
        )
    };
    let unrecorded = || {
        let results = lab.run(&["run", "cases", &run, "--id", "1"]);
        assert!(results["cases"][0]["result"].is_null());
    };
    for (second, error) in [
        ("99", "unknown_case"),
        ("01", "invalid_junit_report"),
        ("1", "invalid_junit_report"),
    ] {
        fs::write(
            &xml,
            format!(
                "<testsuite>{}{}</testsuite>",
                testcase("1"),
                testcase(second)
            ),
        )
        .unwrap();
        rejected(&lab.command(&args).output().unwrap(), 2, error);
        unrecorded();
    }
    for malformed in [
        "<testsuite>",
        "<!DOCTYPE testsuite [<!ENTITY x SYSTEM 'file:///never-read'>]><testsuite>&x;</testsuite>",
        "<execution/>",
    ] {
        fs::write(&xml, malformed).unwrap();
        rejected(
            &lab.command(&args).output().unwrap(),
            2,
            "invalid_junit_report",
        );
    }
    let original = lab.run(&[
        "result",
        "record",
        &run,
        "2",
        "--status",
        "skipped",
        "--execution-source",
        "manual",
    ]);
    fs::write(
        &xml,
        format!("<testsuite>{}{}</testsuite>", testcase("1"), testcase("2")),
    )
    .unwrap();
    rejected(&lab.command(&args).output().unwrap(), 2, "result_exists");
    unrecorded();
    assert_eq!(
        lab.run(&["run", "cases", &run, "--id", "2"])["cases"][0]["result"],
        original["result"]
    );
}

#[test]
fn catalog_validation_leaves_no_database_and_membership_uses_saved_files() {
    let lab = Checkout::new();
    assert_eq!(lab.run(&["run", "list"])["runs"], json!([]));
    assert!(!lab.root().join(".qar").exists());
    lab.source("- [ ] Missing identity\n- [ ] First <!-- test id=4 -->\n");
    fs::write(
        lab.root().join("cases/duplicate.md"),
        "- [ ] Second <!-- test id=4 -->\n",
    )
    .unwrap();
    let errors = rejected(
        &lab.command(&["run", "create"]).output().unwrap(),
        1,
        "invalid_catalog",
    );
    let codes: Vec<_> = errors["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"missing_id"));
    assert!(codes.contains(&"duplicate_id"));
    assert!(!lab.root().join(".qar").exists());
    fs::remove_file(lab.root().join("cases/duplicate.md")).unwrap();

    lab.source("# Instructions\r\n\r\n- [x] Sign in 🧪 <!-- test id=4 -->\r\n  - [ ] Nested step\r\n- [ ] <!-- test id=5 -->\r\n");
    let run = lab.create();
    lab.source("- [ ] New <!-- test id=6 -->\n");
    let first = lab.run(&[
        "run",
        "cases",
        &run,
        "--file",
        "auth/sign-in.md",
        "--status",
        "not_run",
    ]);
    assert_eq!(first["run"]["case_count"], 2);
    assert_eq!(first["run"]["counts"]["not_run"], 2);
    assert_eq!(
        first["cases"],
        json!([
            {"id":"4","label":"Sign in 🧪","original_path":"auth/sign-in.md","result":null,"included":true},
            {"id":"5","label":"","original_path":"auth/sign-in.md","result":null,"included":true}
        ])
    );
    assert_eq!(
        lab.run(&["run", "cases", &lab.create()])["cases"][0]["id"],
        "6"
    );
    assert!(lab.root().join(".qar/runs.db").is_file());
    assert!(!lab.root().join(".qar/runs").exists());
}

#[test]
fn results_work_without_source_and_preserve_an_independent_execution_source() {
    let lab = Checkout::new();
    lab.source("- [ ] Run suite <!-- test id=9 -->\n");
    let run = lab.create();
    fs::remove_file(lab.root().join("cases/auth/sign-in.md")).unwrap();
    let details = lab.root().join("details.json");
    fs::write(&details, r#"{"evidence":[1],"comment":"original"}"#).unwrap();
    let details = details.to_str().unwrap();
    let first = lab.run(&[
        "result",
        "record",
        &run,
        "9",
        "--status",
        "passed",
        "--execution-source",
        "automation",
        "--details-file",
        details,
    ]);
    assert_eq!(first["result"]["revision"], "1");
    assert_eq!(first["result"]["attribution"]["writer"]["kind"], "agent");
    assert_eq!(first["result"]["execution_source"], "automation");

    fs::write(&lab.identity, "version = 1\n[user]\nname = 'Reviewer'\nemail = 'reviewer@example.invalid'\nkind = 'human'\n").unwrap();
    let comment = lab.run(&[
        "result",
        "comment",
        &run,
        "9",
        "--comment",
        "reviewed",
        "--expected-revision",
        "1",
    ]);
    assert_eq!(
        comment["result"]["details"],
        json!({"evidence":[1],"comment":"reviewed"})
    );
    assert_eq!(comment["result"]["execution_source"], "automation");
    assert_eq!(
        comment["result"]["attribution"]["writer"]["name"],
        "Reviewer"
    );

    let stale = lab
        .command(&["result", "reset", &run, "9", "--expected-revision", "1"])
        .output()
        .unwrap();
    rejected(&stale, 2, "revision_conflict");
    let reset = lab.run(&["result", "reset", &run, "9", "--expected-revision", "2"]);
    assert_eq!(reset["result"]["details"], comment["result"]["details"]);
    assert_eq!(reset["result"]["execution_source"], Value::Null);
    let outstanding = lab.run(&["run", "cases", &run, "--status", "not_run"]);
    assert_eq!(outstanding["cases"][0]["result"]["revision"], "3");
    assert_eq!(outstanding["run"]["completed"], 0);
    rejected(
        &lab.command(&[
            "result",
            "record",
            &run,
            "9",
            "--status",
            "passed",
            "--execution-source",
            "manual",
        ])
        .output()
        .unwrap(),
        2,
        "result_exists",
    );

    let closed = lab.run(&["run", "close", &run]);
    rejected(
        &lab.command(&["run", "close", &run]).output().unwrap(),
        2,
        "run_closed",
    );
    rejected(
        &lab.command(&[
            "result",
            "comment",
            &run,
            "9",
            "--clear",
            "--expected-revision",
            "3",
        ])
        .output()
        .unwrap(),
        2,
        "run_closed",
    );
    let saved = lab.run(&["run", "list", "--state", "closed"]);
    assert_eq!(saved["runs"][0]["closed_at"], closed["closed_at"]);
    assert_eq!(
        lab.run(&["run", "cases", &run])["cases"][0]["result"],
        reset["result"]
    );
}

#[qar_test::qar_test(62)]
fn separate_processes_cannot_both_record_the_same_case() {
    let lab = Checkout::new();
    lab.source("- [ ] Case <!-- test id=1 -->\n- [ ] Other <!-- test id=2 -->\n");
    let run = lab.create();
    let args = [
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ];
    let left = lab.command(&args).spawn().unwrap();
    let right = lab.command(&args).spawn().unwrap();
    let mut outputs = [
        left.wait_with_output().unwrap(),
        right.wait_with_output().unwrap(),
    ];
    outputs.sort_by_key(|output| !output.status.success());
    assert_eq!(success(&outputs[0])["result"]["revision"], "1");
    rejected(&outputs[1], 2, "result_exists");
    let saved = lab.run(&["run", "cases", &run, "--id", "1"]);
    assert_eq!(saved["cases"][0]["result"], success(&outputs[0])["result"]);
}

#[test]
fn separate_processes_cannot_both_record_or_write_after_closure() {
    let lab = Checkout::new();
    lab.source("- [ ] Case <!-- test id=1 -->\n- [ ] Other <!-- test id=2 -->\n");
    let run = lab.create();
    lab.run(&[
        "result",
        "record",
        &run,
        "1",
        "--status",
        "passed",
        "--execution-source",
        "manual",
    ]);
    let block = rusqlite::Connection::open(lab.root().join(".qar/runs.db")).unwrap();
    block.execute_batch("BEGIN IMMEDIATE").unwrap();
    let contender = lab
        .command(&["result", "reset", &run, "1", "--expected-revision", "1"])
        .output()
        .unwrap();
    rejected(&contender, 2, "storage_busy");
    block.execute_batch("ROLLBACK").unwrap();

    let writer = lab
        .command(&[
            "result",
            "record",
            &run,
            "2",
            "--status",
            "failed",
            "--execution-source",
            "agent",
        ])
        .spawn()
        .unwrap();
    let closer = lab.command(&["run", "close", &run]).spawn().unwrap();
    let write = writer.wait_with_output().unwrap();
    let close = success(&closer.wait_with_output().unwrap());
    if write.status.success() {
        assert_eq!(close["completed"], 2);
    } else {
        rejected(&write, 2, "run_closed");
        assert_eq!(close["completed"], 1);
    }
    assert_eq!(lab.run(&["run", "cases", &run])["run"], close);
}

#[qar_test::qar_test(97)]
fn closed_archive_is_deterministic_complete_and_never_replaces_a_file() {
    let lab = Checkout::new();
    lab.source(
        "# Context kept in Markdown\n\n- [ ] Passed <!-- test id=10 -->\n- [ ] Untouched <!-- test id=3 -->\n- [ ] Reset <!-- test id=8 -->\n",
    );
    let run = lab.create();
    let first = lab.root().join("archive.json");
    let second = lab.root().join("again.json");
    let first_arg = first.to_str().unwrap();
    let second_arg = second.to_str().unwrap();
    rejected(
        &lab.command(&["run", "export", &run, "--out", first_arg])
            .output()
            .unwrap(),
        2,
        "run_open",
    );
    assert!(!first.exists());

    let details = lab.root().join("details.json");
    fs::write(
        &details,
        r#"{"evidence":"redacted.log","comment":"Sign-in passed 🧪"}"#,
    )
    .unwrap();
    lab.run(&[
        "result",
        "record",
        &run,
        "10",
        "--status",
        "passed",
        "--execution-source",
        "automation",
        "--details-file",
        details.to_str().unwrap(),
    ]);
    lab.run(&[
        "result",
        "record",
        &run,
        "8",
        "--status",
        "blocked",
        "--execution-source",
        "agent",
    ]);
    lab.run(&["result", "reset", &run, "8", "--expected-revision", "1"]);
    fs::remove_file(lab.root().join("cases/auth/sign-in.md")).unwrap();
    fs::remove_file(&lab.identity).unwrap();

    let closed = lab.run(&["run", "close", &run]);
    let expected_cases = lab.run(&["run", "cases", &run])["cases"].clone();
    assert_eq!(
        lab.run(&["run", "export", &run, "--out", first_arg])["id"],
        run
    );
    lab.run(&["run", "export", &run, "--out", second_arg]);
    let saved = fs::read(&first).unwrap();
    assert_eq!(saved, fs::read(&second).unwrap());
    assert_eq!(
        serde_json::from_slice::<Value>(&saved).unwrap(),
        json!({"format_version":3,"run":closed,"cases":expected_cases}),
    );
    assert_eq!(expected_cases[0]["id"], "3");
    assert_eq!(expected_cases[0]["result"], Value::Null);
    assert_eq!(expected_cases[1]["result"]["revision"], "2");
    assert_eq!(
        expected_cases[2]["result"]["execution_source"],
        "automation"
    );
    assert!(!String::from_utf8_lossy(&saved).contains("Context kept in Markdown"));

    let race = lab.root().join("concurrent.json");
    let args = ["run", "export", &run, "--out", race.to_str().unwrap()];
    let left = lab.command(&args).spawn().unwrap();
    let right = lab.command(&args).spawn().unwrap();
    let mut outputs = [
        left.wait_with_output().unwrap(),
        right.wait_with_output().unwrap(),
    ];
    outputs.sort_by_key(|output| !output.status.success());
    assert_eq!(success(&outputs[0])["id"], run);
    rejected(&outputs[1], 2, "destination_exists");
    assert_eq!(fs::read(&race).unwrap(), saved);

    fs::write(&second, b"unrelated data").unwrap();
    rejected(
        &lab.command(&["run", "export", &run, "--out", second_arg])
            .output()
            .unwrap(),
        2,
        "destination_exists",
    );
    assert_eq!(fs::read(&second).unwrap(), b"unrelated data");
}
