use qar::{CatalogDiagnosticKind, ValidationMode, read_catalog, read_selected_catalog};
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn repo(source: &str) -> TempDir {
    let repo = tempdir().unwrap();
    fs::create_dir(repo.path().join("cases")).unwrap();
    fs::write(repo.path().join("cases/test.md"), source).unwrap();
    repo
}

#[qar_test::qar_test(18)]
fn publish_requires_case_ids_but_not_step_ids_and_preserves_source() {
    let source = "- [ ] Assigned <!-- test id=104 -->\r\n  - [ ] Step\r\n- [ ] Placeholder <!-- test -->\r\n- [ ] Missing\r\n";
    let repo = repo(source);
    for (mode, exit) in [("draft", 0), ("publish", 1)] {
        let output = Command::new(env!("CARGO_BIN_EXE_qar"))
            .current_dir(repo.path())
            .args(["validate", "--mode", mode, "--format", "json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(exit));
        let json: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["summary"]["cases"], 3);
        assert_eq!(json["summary"]["unassigned_cases"], 2);
        let diagnostics = json["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), if mode == "draft" { 0 } else { 2 });
        assert!(diagnostics.iter().all(|d| d["code"] == "missing_id"));
    }
    let mut catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert_eq!(catalog.mode, ValidationMode::Draft);
    assert!(catalog.diagnostics.is_empty());
    catalog.validate(ValidationMode::Publish);
    assert_eq!(catalog.diagnostics.len(), 2);
    assert!(
        catalog
            .diagnostics
            .iter()
            .all(|diagnostic| matches!(diagnostic.kind, CatalogDiagnosticKind::MissingId))
    );
    assert_eq!(
        &catalog.documents[0].source[catalog.diagnostics[0].source_range.clone()],
        "<!-- test -->"
    );
    assert_eq!(
        &catalog.documents[0].source[catalog.diagnostics[1].source_range.clone()],
        "[ ]"
    );
    catalog.validate(ValidationMode::Publish);
    assert_eq!(
        catalog.diagnostics.len(),
        2,
        "Repeated policy application must not accumulate errors"
    );
    catalog.validate(ValidationMode::Draft);
    assert!(catalog.diagnostics.is_empty());
    assert_eq!(
        fs::read_to_string(repo.path().join("cases/test.md")).unwrap(),
        source
    );
}

#[test]
fn syntax_and_duplicates_fail_both_modes_without_becoming_missing_ids() {
    let repo = repo(
        "- [ ] Broken <!-- test id= -->\n- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=1 -->",
    );
    let mut catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    let diagnostics = format!("{:?}", catalog.diagnostics);
    catalog.validate(ValidationMode::Publish);
    assert_eq!(format!("{:?}", catalog.diagnostics), diagnostics);
    catalog.validate(ValidationMode::Draft);
    assert_eq!(format!("{:?}", catalog.diagnostics), diagnostics);
}

#[test]
fn selected_publish_checks_only_selected_id_completeness_with_full_duplicate_context() {
    let repo = repo("- [ ] Selected <!-- test id=1 -->");
    fs::write(
        repo.path().join("cases/context.md"),
        "- [ ] Unassigned context",
    )
    .unwrap();
    let mut catalog =
        read_selected_catalog(repo.path(), Path::new("cases"), &["test.md".into()]).unwrap();
    catalog.validate(ValidationMode::Publish);
    assert!(catalog.diagnostics.is_empty());
    fs::write(
        repo.path().join("cases/context.md"),
        "- [ ] Duplicate <!-- test id=1 -->",
    )
    .unwrap();
    let mut catalog =
        read_selected_catalog(repo.path(), Path::new("cases"), &["test.md".into()]).unwrap();
    catalog.validate(ValidationMode::Publish);
    assert_eq!(catalog.diagnostics.len(), 1);
    assert!(matches!(
        catalog.diagnostics[0].kind,
        CatalogDiagnosticKind::DuplicateId { .. }
    ));
}

#[test]
fn complete_and_empty_catalogs_pass_local_publish_checks() {
    for source in [
        "",
        "# Documentation",
        "- [ ] Case <!-- test id=1 -->\n  - [ ] Step",
    ] {
        let repo = repo(source);
        let mut catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
        catalog.validate(ValidationMode::Publish);
        assert!(catalog.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn html_attribute_text_cannot_satisfy_publish_identity_requirements() {
    let repo = repo("- [ ] Case <span title=\"<!-- test id=104 -->\">information</span>");
    let mut catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert!(catalog.diagnostics.is_empty());
    catalog.validate(ValidationMode::Publish);
    assert_eq!(catalog.diagnostics.len(), 1);
    assert!(matches!(
        catalog.diagnostics[0].kind,
        CatalogDiagnosticKind::MissingId
    ));
}

#[test]
fn cli_modes_agree_on_exit_codes_and_machine_report() {
    let repo = repo("- [ ] New <!-- test -->");
    for (mode, exit) in [("draft", 0), ("publish", 1)] {
        for format in ["json", "human"] {
            let output = Command::new(env!("CARGO_BIN_EXE_qar"))
                .args(["validate", "--repo-root"])
                .arg(repo.path())
                .args(["--mode", mode, "--format", format])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(exit));
            assert!(output.stderr.is_empty());
            if format == "json" {
                let report: Value = serde_json::from_slice(&output.stdout).unwrap();
                assert_eq!(report["mode"], mode);
                if mode == "publish" {
                    assert_eq!(report["diagnostics"][0]["code"], "missing_id");
                }
            } else if mode == "publish" {
                assert!(
                    String::from_utf8(output.stdout)
                        .unwrap()
                        .contains("[missing_id]")
                );
            }
        }
    }
}

#[test]
fn invalid_mode_and_missing_selection_are_structured_usage_or_load_errors() {
    let repo = repo("- [ ] Case");
    for (arguments, code, mode) in [
        (vec!["--mode", "invalid"], "usage_error", None),
        (
            vec!["--mode", "publish", "--file", "missing.md"],
            "invalid_selection",
            Some("publish"),
        ),
        (
            vec!["--mode", "publish", "--mode", "draft"],
            "usage_error",
            Some("publish"),
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(["validate", "--repo-root"])
            .arg(repo.path())
            .args(arguments)
            .args(["--format", "json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["errors"][0]["code"], code);
        assert_eq!(report["mode"].as_str(), mode);
    }
}
