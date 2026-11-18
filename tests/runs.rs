use std::{
    fs,
    path::{Path, PathBuf},
};

use qar::{
    AcceptedCatalog, AcceptedCatalogError, Catalog, GitCatalog, ResultStatus, Run, RunError,
    RunState, ValidationScope, read_catalog,
};
use serde_json::json;
use tempfile::tempdir;

const COMMIT: &str = "1234567890abcdef1234567890abcdef12345678";

// Domain fixtures stand in for the future trusted accepted-catalog store.
// Git acquisition itself is exercised independently in tests/git.rs.
fn catalog(files: &[(&str, &str)]) -> Catalog {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("cases")).unwrap();
    for (path, source) in files {
        let path = root.path().join("cases").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
    read_catalog(root.path(), Path::new("cases")).unwrap()
}

fn accepted(catalog: Catalog) -> AcceptedCatalog {
    AcceptedCatalog::from_published(GitCatalog {
        commit_id: COMMIT.into(),
        catalog,
    })
    .unwrap()
}

fn two_cases() -> AcceptedCatalog {
    accepted(catalog(&[(
        "a.md",
        "- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=2 -->\n",
    )]))
}

#[test]
fn snapshots_retain_full_documents_context_steps_and_exact_ranges_without_source_files() {
    let source = "# Café\r\n\r\nRead these instructions first.\r\n\r\n- [ ] Case <!-- test id=104 -->\r\n  - [ ] Step\r\n    - [ ] Nested step\r\n\r\nFollowing explanation.\r\n";
    let accepted = accepted(catalog(&[
        ("nested/a.md", source),
        ("instructions.md", "Additional context"),
    ]));
    let run = Run::new(&accepted);
    assert_eq!(run.catalog().commit_id(), COMMIT);
    assert_eq!(run.catalog().cases().len(), 1);
    assert_eq!(run.catalog().documents().len(), 2);
    let case = &run.catalog().cases()[0];
    let document = &run.catalog().documents()[case.document_index()];
    assert_eq!(case.id(), "104");
    assert_eq!(document.path, Path::new("nested/a.md"));
    assert_eq!(document.source, source);
    assert_eq!(
        &document.source[case.source_range()],
        &source[document.parsed.items[0].source_range.clone()]
    );
    assert_eq!(document.parsed.items[1].parent, Some(0));
    assert_eq!(document.parsed.items[2].parent, Some(1));
    assert!(run.results().is_empty());
    assert_eq!(run.state(), RunState::Open);
}

#[test]
fn runs_share_immutable_snapshot_but_have_independent_results_and_survive_source_drop() {
    let accepted = two_cases();
    let mut first = Run::new(&accepted);
    let second = Run::new(&accepted);
    assert!(std::ptr::eq(
        first.catalog().documents().as_ptr(),
        second.catalog().documents().as_ptr()
    ));
    drop(accepted);
    first
        .record_result("1", ResultStatus::Passed, None)
        .unwrap();
    assert_eq!(first.results().len(), 1);
    assert!(second.results().is_empty());
    assert_eq!(second.catalog().commit_id(), COMMIT);
    let newer = accepted_catalog_with_changed_case();
    assert!(newer.documents()[0].source.contains("Changed"));
    assert!(!first.catalog().documents()[0].source.contains("Changed"));
}

fn accepted_catalog_with_changed_case() -> AcceptedCatalog {
    accepted(catalog(&[(
        "moved.md",
        "- [ ] Changed <!-- test id=1 -->\n",
    )]))
}

#[test]
fn acceptance_reparses_mutable_input_and_rejects_missing_malformed_and_duplicate_ids() {
    for source in [
        "- [ ] New\n",
        "- [ ] Bad <!-- test id= -->\n",
        "- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=1 -->\n",
    ] {
        let mut input = catalog(&[("a.md", source)]);
        input.diagnostics.clear();
        input.documents[0].parsed.cases.clear();
        assert!(matches!(
            AcceptedCatalog::from_published(GitCatalog {
                commit_id: COMMIT.into(),
                catalog: input
            }),
            Err(AcceptedCatalogError::InvalidCatalog(_))
        ));
    }
    let mut input = catalog(&[
        ("a.md", "- [ ] A <!-- test id=1 -->\n"),
        ("b.md", "- [ ] B <!-- test id=2 -->\n"),
    ]);
    input.documents[1].source = "- [ ] Duplicate <!-- test id=1 -->\n".into();
    assert!(matches!(
        AcceptedCatalog::from_published(GitCatalog {
            commit_id: COMMIT.into(),
            catalog: input
        }),
        Err(AcceptedCatalogError::InvalidCatalog(_))
    ));
}

#[test]
fn acceptance_rejects_partial_catalogs_invalid_hashes_paths_and_repeated_documents() {
    let valid = || catalog(&[("a.md", "- [ ] A <!-- test id=1 -->\n")]);
    let mut partial = valid();
    partial.scope = ValidationScope::SelectedFiles(vec![PathBuf::from("a.md")]);
    assert!(matches!(
        AcceptedCatalog::from_published(GitCatalog {
            commit_id: COMMIT.into(),
            catalog: partial
        }),
        Err(AcceptedCatalogError::PartialCatalog)
    ));
    assert!(matches!(
        AcceptedCatalog::from_published(GitCatalog {
            commit_id: "main".into(),
            catalog: valid()
        }),
        Err(AcceptedCatalogError::InvalidCommitId)
    ));
    for path in ["../a.md", "a.txt", ""] {
        let mut input = valid();
        input.documents[0].path = path.into();
        assert!(matches!(
            AcceptedCatalog::from_published(GitCatalog {
                commit_id: COMMIT.into(),
                catalog: input
            }),
            Err(AcceptedCatalogError::InvalidDocumentPath(_))
        ));
    }
    let mut input = valid();
    input.documents.extend(valid().documents);
    assert!(matches!(
        AcceptedCatalog::from_published(GitCatalog {
            commit_id: COMMIT.into(),
            catalog: input
        }),
        Err(AcceptedCatalogError::DuplicateDocumentPath(_))
    ));
}

#[test]
fn first_result_requires_absence_and_each_explicit_replacement_increments_revision() {
    let mut run = Run::new(&two_cases());
    assert!(run.result("1").is_none());
    let result = run
        .record_result(
            "1",
            ResultStatus::Passed,
            Some(json!({"comment":"Checked", "defects":[]})),
        )
        .unwrap();
    assert_eq!(result.revision(), 1);
    assert_eq!(result.status(), ResultStatus::Passed);
    assert_eq!(
        run.record_result("1", ResultStatus::Failed, None),
        Err(RunError::ResultExists { revision: 1 })
    );
    assert_eq!(
        run.result("1").unwrap().details().unwrap()["comment"],
        "Checked"
    );
    for (revision, status) in [
        (2, ResultStatus::Failed),
        (3, ResultStatus::Skipped),
        (4, ResultStatus::Blocked),
        (5, ResultStatus::NotRun),
        (6, ResultStatus::Passed),
    ] {
        let result = run
            .overwrite_result("1", revision - 1, status, None)
            .unwrap();
        assert_eq!(result.revision(), revision);
        assert_eq!(result.status(), status);
        assert!(result.details().is_none());
    }
    assert_eq!(run.results().len(), 1);
}

#[test]
fn stale_writers_are_rejected_without_mutation_and_other_case_revisions_are_independent() {
    let mut run = Run::new(&two_cases());
    run.record_result("1", ResultStatus::Passed, None).unwrap();
    let alice = run.result("1").unwrap().revision();
    let bob = alice;
    run.overwrite_result(
        "1",
        alice,
        ResultStatus::Failed,
        Some(json!(["defect", 123])),
    )
    .unwrap();
    assert_eq!(
        run.overwrite_result("1", bob, ResultStatus::Passed, None),
        Err(RunError::RevisionConflict {
            expected: 1,
            actual: 2
        })
    );
    assert_eq!(run.result("1").unwrap().status(), ResultStatus::Failed);
    assert_eq!(
        run.result("1").unwrap().details(),
        Some(&json!(["defect", 123]))
    );
    run.record_result("2", ResultStatus::Blocked, None).unwrap();
    assert_eq!(run.result("2").unwrap().revision(), 1);
    assert_eq!(run.result("1").unwrap().revision(), 2);
}

#[test]
fn unknown_cases_and_overwrites_without_results_do_not_create_records() {
    let mut run = Run::new(&two_cases());
    assert_eq!(
        run.record_result("999", ResultStatus::Passed, None),
        Err(RunError::UnknownCase("999".into()))
    );
    assert_eq!(
        run.overwrite_result("999", 1, ResultStatus::Failed, None),
        Err(RunError::UnknownCase("999".into()))
    );
    assert_eq!(
        run.overwrite_result("1", 1, ResultStatus::Passed, None),
        Err(RunError::ResultMissing)
    );
    assert!(run.results().is_empty());
}

#[test]
fn closure_allows_unexecuted_cases_but_prevents_every_subsequent_mutation() {
    let mut run = Run::new(&two_cases());
    run.record_result("1", ResultStatus::Failed, Some(json!("Keep")))
        .unwrap();
    run.close().unwrap();
    assert_eq!(run.state(), RunState::Closed);
    assert_eq!(
        run.record_result("2", ResultStatus::Passed, None),
        Err(RunError::Closed)
    );
    assert_eq!(
        run.overwrite_result("1", 1, ResultStatus::Passed, None),
        Err(RunError::Closed)
    );
    assert_eq!(run.close(), Err(RunError::Closed));
    assert_eq!(run.result("1").unwrap().details(), Some(&json!("Keep")));
    assert_eq!(run.result("1").unwrap().revision(), 1);
    assert!(run.result("2").is_none());
    let mut empty = Run::new(&accepted(catalog(&[])));
    empty.close().unwrap();
}
