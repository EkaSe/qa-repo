use qar::{CatalogDiagnosticKind, CatalogReadErrorKind, read_selected_catalog};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::{TempDir, tempdir};

fn repo() -> TempDir {
    let repo = tempdir().unwrap();
    fs::create_dir(repo.path().join("cases")).unwrap();
    repo
}

fn write(repo: &TempDir, file: &str, text: &str) {
    let path = repo.path().join("cases").join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[qar_test::qar_test(8)]
fn detects_conflicts_with_context_in_both_path_orders_and_keeps_selected_location() {
    for selected in ["a.md", "z.md"] {
        let repo = repo();
        write(&repo, "a.md", "- [ ] A <!-- test id=1 -->");
        write(&repo, "z.md", "- [ ] Z <!-- test id=1 -->");
        write(&repo, "valid.md", "- [ ] Valid <!-- test id=2 -->");
        let catalog =
            read_selected_catalog(repo.path(), Path::new("cases"), &[selected.into()]).unwrap();
        assert_eq!(catalog.diagnostics.len(), 1);
        assert_eq!(catalog.diagnostics[0].path, Path::new(selected));
        let CatalogDiagnosticKind::DuplicateId { first_path, .. } = &catalog.diagnostics[0].kind
        else {
            panic!("Expected a duplicate ID");
        };
        assert_eq!(
            first_path,
            Path::new(if selected == "a.md" { "z.md" } else { "a.md" })
        );
        let unrelated =
            read_selected_catalog(repo.path(), Path::new("cases"), &["valid.md".into()]).unwrap();
        assert!(unrelated.diagnostics.is_empty());
        let full = qar::read_catalog(repo.path(), Path::new("cases")).unwrap();
        assert_eq!(full.diagnostics.len(), 1);
    }
}

#[test]
fn reports_bad_context_but_ignores_unrelated_duplicates() {
    let repo = repo();
    write(&repo, "selected.md", "- [ ] Selected <!-- test id=1 -->");
    write(
        &repo,
        "context.md",
        "- [ ] A <!-- test id=2 -->\n- [ ] B <!-- test id=2 -->",
    );
    write(&repo, "other.md", "- [ ] C <!-- test id=2 -->");
    let load =
        || read_selected_catalog(repo.path(), Path::new("cases"), &["selected.md".into()]).unwrap();
    assert!(load().diagnostics.is_empty());
    write(&repo, "context.md", "- [ ] Broken <!-- test id= -->");
    let catalog = load();
    assert_eq!(catalog.diagnostics.len(), 1);
    assert!(!catalog.is_selected(&catalog.diagnostics[0].path));
}

#[test]
fn rejects_invalid_missing_duplicate_and_non_markdown_selections() {
    let repo = repo();
    write(&repo, "valid.md", "- [ ] Valid");
    write(&repo, "notes.txt", "notes");
    for paths in [
        vec![],
        vec!["../outside.md".into()],
        vec!["missing.md".into()],
        vec!["notes.txt".into()],
        vec!["valid.md".into(), "valid.md".into()],
        vec![repo.path().join("cases/valid.md")],
        vec![PathBuf::new()],
        vec![".".into()],
    ] {
        assert!(matches!(
            read_selected_catalog(repo.path(), Path::new("cases"), &paths)
                .unwrap_err()
                .kind,
            CatalogReadErrorKind::InvalidSelection
        ));
    }
}

#[test]
fn cli_reports_selected_counts_scope_and_context_errors() {
    let repo = repo();
    write(&repo, "a.md", "- [ ] A\n  - [ ] Step");
    write(&repo, "nested/b.md", "- [ ] B");
    write(&repo, "context.md", "- [ ] Context");
    let output = || {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .arg("validate")
            .arg("--repo-root")
            .arg(repo.path())
            .args([
                "--file",
                "nested/b.md",
                "--file",
                "a.md",
                "--format",
                "json",
            ])
            .output()
            .unwrap()
    };
    let result = output();
    assert_eq!(result.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["scope"], "selected_files");
    assert_eq!(
        report["selected_files"],
        serde_json::json!(["a.md", "nested/b.md"])
    );
    assert_eq!(report["summary"]["files"], 2);
    assert_eq!(report["summary"]["cases"], 2);
    assert_eq!(report["validation_context"]["files"], 1);
    write(&repo, "context.md", "- [ ] Context <!-- test id= -->");
    let result = output();
    assert_eq!(result.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["context"], true);
    assert_eq!(report["diagnostics"][0]["location"]["path"], "context.md");
}

#[test]
fn unreadable_context_fails_instead_of_claiming_uniqueness() {
    let repo = repo();
    write(&repo, "a.md", "- [ ] A");
    fs::write(repo.path().join("cases/context.md"), [0xff]).unwrap();
    assert!(matches!(
        read_selected_catalog(repo.path(), Path::new("cases"), &["a.md".into()])
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::Io(_)
    ));
}
