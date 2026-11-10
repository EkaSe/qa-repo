//! Run with `cargo run --locked --example run_model`.
//! Synthetic accepted-source fixture, not a published-branch selection workflow.

use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ResultStatus, Run, RunError,
    ValidationMode, ValidationScope, parse_document,
};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "In-memory demo: synthetic catalog/commit; no files, Git refs, or stored runs are changed."
    );
    let source = "# Sign-in\n\nUse the demo account.\n\n- [ ] Valid credentials work <!-- test id=1 -->\n  - [ ] Open sign-in\n  - [ ] Enter valid credentials\n- [ ] Invalid password shows an error <!-- test id=2 -->\n";
    // A real service must supply its stored accepted published commit/content.
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "1111111111111111111111111111111111111111".into(),
        catalog: Catalog {
            documents: vec![CatalogDocument {
                path: "sign-in.md".into(),
                source: source.into(),
                parsed: parse_document(source),
            }],
            diagnostics: Vec::new(),
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Draft,
        },
    })?;
    let mut run = Run::new(&accepted);
    println!(
        "Created {:?} run with {} cases.",
        run.state(),
        run.catalog().cases().len()
    );
    for case in run.catalog().cases() {
        let document = &run.catalog().documents()[case.document_index()];
        println!(
            "Case {} from {}:\n{}",
            case.id(),
            document.path.display(),
            &document.source[case.source_range()]
        );
    }

    let first = run.record_result(
        "1",
        ResultStatus::Passed,
        Some(json!({"comment": "Checked manually"})),
    )?;
    let expected_revision = first.revision();
    println!(
        "Recorded case 1: {:?}, revision {}.",
        first.status(),
        expected_revision
    );
    let replacement = run.overwrite_result(
        "1",
        expected_revision,
        ResultStatus::Failed,
        Some(json!({"comment": "Found a problem on recheck", "defect": "DEMO-1"})),
    )?;
    println!(
        "Replaced case 1: {:?}, revision {}, details {}.",
        replacement.status(),
        replacement.revision(),
        replacement.details().unwrap()
    );

    let conflict = run
        .overwrite_result("1", expected_revision, ResultStatus::Passed, None)
        .unwrap_err();
    assert!(matches!(
        conflict,
        RunError::RevisionConflict {
            expected: 1,
            actual: 2
        }
    ));
    println!("Rejected stale overwrite: {conflict}.");
    run.close()?;
    println!(
        "Closed run with case 2 still unexecuted; case 1 remains {:?}.",
        run.result("1").unwrap().status()
    );
    let closed = run
        .record_result("2", ResultStatus::Passed, None)
        .unwrap_err();
    assert_eq!(closed, RunError::Closed);
    println!("Rejected write after closure: {closed}.");
    println!("Demo finished. Results existed only in memory and are now discarded.");
    Ok(())
}
