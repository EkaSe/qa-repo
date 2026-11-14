use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

fn run(root: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qar"))
        .arg("validate")
        .arg("--repo-root")
        .arg(root)
        .args(arguments)
        .output()
        .unwrap()
}

#[test]
fn valid_catalog_human_and_json_have_matching_counts_and_leave_files_unchanged() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    let source = "# Café\r\n- [ ] First <!-- test id=1 -->\r\n  - [ ] Step\r\n- [ ] Second\r\n";
    let path = root.path().join("cases/example.md");
    fs::write(&path, source).unwrap();
    let human = run(root.path(), &[]);
    assert_eq!(human.status.code(), Some(0));
    assert!(human.stderr.is_empty());
    assert_eq!(
        String::from_utf8(human.stdout).unwrap(),
        "Validation passed: 1 files, 2 cases, 1 unassigned, 0 errors.\n"
    );
    let json = run(root.path(), &["--format", "json"]);
    assert_eq!(json.status.code(), Some(0));
    assert!(json.stderr.is_empty());
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["schema_version"], 2);
    assert_eq!(report["status"], "valid");
    assert_eq!(report["scope"], "managed_directory");
    assert_eq!(
        report["summary"],
        serde_json::json!({"files":1,"cases":2,"unassigned_cases":1})
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn diagnostics_include_unicode_columns_crlf_byte_ranges_and_related_locations() {
    let root = tempdir().unwrap();
    fs::create_dir_all(root.path().join("cases/nested")).unwrap();
    fs::write(
        root.path().join("cases/a.md"),
        "- [ ] First <!-- test id=1 -->",
    )
    .unwrap();
    let source =
        "# Header\r\n- [ ] Café 🦀 <!-- test id=1 -->\r\n- [ ] Broken <!-- test id= -->\r\n";
    fs::write(root.path().join("cases/nested/b.md"), source).unwrap();
    let output = run(root.path(), &["--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["status"], "invalid");
    let duplicate = &report["diagnostics"][0];
    assert_eq!(duplicate["code"], "duplicate_id");
    assert_eq!(duplicate["location"]["path"], "nested/b.md");
    assert_eq!(duplicate["location"]["line"], 2);
    assert_eq!(
        duplicate["location"]["column"],
        "- [ ] Café 🦀 <!-- test id=".chars().count() + 1
    );
    let start = duplicate["location"]["byte_range"]["start"]
        .as_u64()
        .unwrap() as usize;
    let end = duplicate["location"]["byte_range"]["end"].as_u64().unwrap() as usize;
    assert_eq!(&source[start..end], "1");
    assert_eq!(duplicate["related_locations"][0]["path"], "a.md");
    assert_eq!(report["diagnostics"][1]["code"], "malformed_metadata");
    let human = run(root.path(), &[]);
    assert_eq!(human.status.code(), Some(1));
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(text.contains("nested/b.md:2:"));
    assert!(text.contains("Related occurrence: a.md:1:"));
    assert!(text.contains("[malformed_metadata]"));
}

#[test]
fn read_and_usage_errors_use_exit_two_and_valid_json_when_requested() {
    let root = tempdir().unwrap();
    for (arguments, code) in [
        (vec!["--format", "json"], "io_error"),
        (vec!["--unknown", "--format", "json"], "usage_error"),
        (vec!["--managed-dir", "--format", "json"], "usage_error"),
        (
            vec!["--managed-dir", "..", "--format", "json"],
            "invalid_managed_directory",
        ),
        (vec!["--format", "json", "--format", "json"], "usage_error"),
    ] {
        let output = run(root.path(), &arguments);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stderr.is_empty());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["status"], "error");
        assert!(report["summary"].is_null());
        assert_eq!(report["errors"][0]["code"], code);
    }
    let human = run(root.path(), &[]);
    assert_eq!(human.status.code(), Some(2));
    assert!(human.stdout.is_empty());
    assert!(
        String::from_utf8(human.stderr)
            .unwrap()
            .contains("io_error")
    );
}

#[test]
fn supports_custom_directory_help_and_rejects_unknown_format() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("test catalog")).unwrap();
    let output = run(
        root.path(),
        &["--managed-dir", "test catalog", "--format", "json"],
    );
    assert_eq!(output.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["files"], 0);
    let output = run(root.path(), &["--format", "xml"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.stderr.is_empty());
    let help = Command::new(env!("CARGO_BIN_EXE_qar"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.starts_with("qar repository setup and catalog validation\n"));
    assert!(help.contains("Usage: qar validate"));
}

#[test]
fn defaults_to_current_repository_and_escapes_json_error_messages() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .current_dir(root.path())
        .args(["validate", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["files"], 0);
    let output = run(root.path(), &["--unexpected\"option", "--format", "json"]);
    assert_eq!(output.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        report["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains('"')
    );
}
