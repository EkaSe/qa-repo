use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn index(root: &Path) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_qar"))
        .args(["catalog", "index", "--format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["command"], "catalog index");
    report["result"].clone()
}

#[test]
fn editor_index_uses_saved_files_and_locates_duplicate_ids_across_unopened_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir(root.join("suite")).unwrap();
    fs::write(
        root.join("qar.toml"),
        "version=1\nmanaged_directory='suite'\n",
    )
    .unwrap();
    let first = "\u{feff}# 🧪\r\n\r\n- [ ] Café 🧪 <!-- test id=10 -->\r\n  - [ ] Nested step\r\n- [ ] Missing\r\n";
    fs::write(root.join("suite/a.md"), first).unwrap();
    fs::write(
        root.join("suite/b.md"),
        "- [ ] Duplicate <!-- test id=10 -->\n- [ ] Unique <!-- test id=25 -->\n",
    )
    .unwrap();
    fs::write(
        root.join("outside.md"),
        "- [ ] Outside managed directory <!-- test id=25 -->",
    )
    .unwrap();

    let result = index(root);
    assert_eq!(result["managed_directory"], "suite");
    assert_eq!(result["absence_reliable"], true);
    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["path"], "a.md");
    assert_eq!(
        files[0]["cases"],
        json!([
            {"id":"10","identity":"duplicate","label":"Café 🧪","case_index":0,
             "comment_range":{"start":{"line":2,"character":14},"end":{"line":2,"character":33}},
             "range":{"start":{"line":2,"character":2},"end":{"line":2,"character":5}}},
            {"id":null,"identity":"missing","label":"Missing","case_index":1,"comment_range":null,
             "range":{"start":{"line":4,"character":2},"end":{"line":4,"character":5}}}
        ])
    );
    assert_eq!(files[0]["diagnostics"][0]["code"], "missing_id");
    assert_eq!(files[1]["cases"][0]["identity"], "duplicate");
    assert_eq!(files[1]["cases"][1]["identity"], "assigned");
    assert_eq!(files[1]["diagnostics"][0]["code"], "duplicate_id");
    assert!(!root.join(".qar").exists());
    assert_eq!(fs::read(root.join("suite/a.md")).unwrap(), first.as_bytes());

    let normalized = first.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    fs::write(root.join("suite/a.md"), normalized).unwrap();
    let result = index(root);
    assert_eq!(result["files"][0]["sha256"], files[0]["sha256"]);
}

#[test]
fn malformed_metadata_suppresses_absence_inference_and_keeps_utf16_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir(root.join("cases")).unwrap();
    fs::write(
        root.join("cases/café.md"),
        "- [ ] 🧪 <!-- test id=bad -->\r\n",
    )
    .unwrap();
    let result = index(root);
    assert_eq!(result["absence_reliable"], false);
    assert_eq!(result["files"][0]["cases"][0]["identity"], "invalid");
    let diagnostic = &result["files"][0]["diagnostics"][0];
    assert_eq!(diagnostic["code"], "malformed_metadata");
    assert_eq!(
        diagnostic["range"]["start"],
        json!({"line":0,"character":9})
    );
}
