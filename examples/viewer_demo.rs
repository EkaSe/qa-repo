//! Synthetic data only; run with `cargo run --locked --example viewer_demo`.
use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ResultStatus, ValidationMode,
    ValidationScope, parse_document, portable::Bundle,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "# Sign-in checks\n\nUse the **staging** environment and the demo account. Reset the account before starting.\n\n- [ ] Valid credentials open the dashboard <!-- test id=1 -->\n  - [ ] Open the sign-in page\n  - [ ] Enter the demo credentials\n\n- [ ] Invalid password shows a useful error <!-- test id=2 -->\n\n- [ ] Sign-out clears the session <!-- test id=3 -->\n\n- [ ] Locked accounts cannot sign in <!-- test id=4 -->\n\n- [ ] Password reset email arrives <!-- test id=5 -->\n\n## Cleanup\n\nRemove the demo data after execution.\n";
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "1".repeat(40),
        catalog: Catalog {
            documents: vec![CatalogDocument {
                path: "account/sign-in.md".into(),
                source: source.into(),
                parsed: parse_document(source),
            },CatalogDocument {
                path:"account/recovery.md".into(),
                source:"# Account recovery\n\nUse the staging mail inbox.\n\n- [ ] Reset link expires after use <!-- test id=6 -->\n\nKeep the reset email for troubleshooting.\n".into(),
                parsed:parse_document("# Account recovery\n\nUse the staging mail inbox.\n\n- [ ] Reset link expires after use <!-- test id=6 -->\n\nKeep the reset email for troubleshooting.\n"),
            }],
            diagnostics: Vec::new(),
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Publish,
        },
    })?;
    let mut run = Bundle::from_accepted(&accepted, "cases")?;
    for (id, status) in [
        ("1", ResultStatus::Passed),
        ("2", ResultStatus::Failed),
        ("3", ResultStatus::Skipped),
        ("4", ResultStatus::Blocked),
    ] {
        let details = if id == "2" {
            Some(serde_json::json!({"comment":"The error message is missing.","defect":"BUG-42"}))
        } else {
            None
        };
        run.write_result(id, status, details, None)?;
    }
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/viewer-demo.html".into());
    if out == "--serve" {
        let dir = std::path::PathBuf::from(format!("target/viewer-demo-{}", run.manifest.id));
        qar::directory::save(&dir, &run, qar::directory::ExpectedTarget::Absent)?;
        println!("Synthetic run directory: {}", dir.display());
        qar::viewer::live::run_directory(dir)?;
        return Ok(());
    }
    qar::viewer::write_snapshot(&run, std::path::Path::new(&out))?;
    println!("Synthetic demo saved to {out}. Open it in a browser.");
    Ok(())
}
