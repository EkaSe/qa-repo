use qar::{
    AcceptedCatalog, Catalog, CatalogDocument, GitCatalog, ResultStatus, ValidationMode,
    ValidationScope, parse_document, portable::Bundle, viewer,
};
use serde_json::json;
use std::{fs, process::Command};

fn render(run: &Bundle) -> (String, Vec<String>) {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("index.html");
    let assets = viewer::write_snapshot(run, &out).unwrap();
    let pages = (0..run.manifest.documents.len())
        .map(|i| fs::read_to_string(assets.join(format!("document-{i}.html"))).unwrap())
        .collect();
    (fs::read_to_string(out).unwrap(), pages)
}

fn loaded_page(root: &std::path::Path) -> String {
    let assets = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("qar-view-")
        })
        .unwrap();
    fs::read_to_string(assets.join("document-0.html")).unwrap()
}

fn bundle(source: &str) -> Bundle {
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "a".repeat(40),
        catalog: Catalog {
            documents: vec![CatalogDocument {
                path: "account/sign-in.md".into(),
                source: source.into(),
                parsed: parse_document(source),
            }],
            diagnostics: Vec::new(),
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Publish,
        },
    })
    .unwrap();
    Bundle::from_accepted(&accepted, "cases").unwrap()
}

#[test]
fn annotations_follow_case_ranges_without_losing_context_or_nested_steps() {
    let mut run = bundle(
        "# Login 🦀\r\n\r\nUse **staging**.\r\n\r\n- [x] First <!-- test id=1 -->\r\n  - [ ] Nested step\r\n\r\n  More instructions.\r\n\r\n- [ ] Second <!-- test id=2 -->\r\n\r\nAfterword.\r\n",
    );
    run.write_result(
        "2",
        ResultStatus::Failed,
        Some(serde_json::json!({"comment":"Expected <dialog>","defect":"BUG-12"})),
        None,
    )
    .unwrap();
    let before = run.clone();
    let (entry, pages) = render(&run);
    let html = &pages[0];
    assert_eq!(run, before);
    assert!(html.contains("<h1>Login 🦀</h1>") && html.contains("<strong>staging</strong>"));
    assert!(
        html.contains("Nested step")
            && html.contains("More instructions.")
            && html.contains("Afterword.")
    );
    assert_eq!(html.matches("class=\"case\"").count(), 2);
    assert!(html.contains("class=\"badge not-run\">Not run"));
    assert!(html.contains("class=\"badge failed\">Failed"));
    assert!(html.contains("Expected &lt;dialog&gt;") && html.contains("BUG-12"));
    assert!(!html.contains("test id="));
    assert!(html.find("id=\"case-1\"").unwrap() < html.find("id=\"case-2\"").unwrap());
    assert_eq!(html.matches("<article ").count(), 1);
    assert!(html.find("</article>").unwrap() < html.find("class=\"annotation-row\"").unwrap());
    assert!(!html.contains("class=\"case-text\""));
    assert!(entry.contains("account") && entry.contains("sign-in.md"));
    assert!(entry.contains("Read-only") && entry.contains("Execution version unknown"));
    assert!(!entry.contains("Login 🦀"));
    assert!(entry.contains("class=\"result-bar\"") && entry.contains("Failed 1"));
    assert!(html.contains("id=\"show-ids\"") && html.contains("data-column=\"comment\""));
    run.close().unwrap();
    assert!(render(&run).0.contains("class=\"state\">Closed"));
}

#[test]
fn summary_bar_groups_all_statuses_without_dividing_by_zero() {
    let mut run = bundle(
        "- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=2 -->\n- [ ] C <!-- test id=3 -->\n- [ ] D <!-- test id=4 -->\n- [ ] E <!-- test id=5 -->\n",
    );
    for (id, status) in [
        ("1", ResultStatus::Passed),
        ("2", ResultStatus::Failed),
        ("3", ResultStatus::Skipped),
        ("4", ResultStatus::Blocked),
    ] {
        run.write_result(id, status, None, None).unwrap();
    }
    let (entry, _) = render(&run);
    assert!(entry.contains("Passed 1 · Failed 1 · Skipped 1 · Blocked 1 · Not run 1"));
    assert!(entry.contains("class=\"bar-passed\" style=\"flex-grow:1\""));
    assert!(entry.contains("class=\"bar-failed\" style=\"flex-grow:1\""));
    assert!(entry.contains("class=\"bar-other\" style=\"flex-grow:3\""));
    run.write_result(
        "2",
        ResultStatus::NotRun,
        Some(json!({"comment":"Keep"})),
        Some(1),
    )
    .unwrap();
    let (entry, pages) = render(&run);
    assert!(entry.contains("Passed 1 · Failed 0 · Skipped 1 · Blocked 1 · Not run 2"));
    assert!(pages[0].contains("class=\"badge not-run\">Not run"));
    assert!(pages[0].contains("Keep"));
    let (entry, _) = render(&bundle("Context only.\n"));
    assert!(entry.contains("aria-label=\"No cases\""));
    assert!(!entry.contains("NaN") && !entry.contains("Infinity"));
}

#[test]
fn entry_and_document_pages_do_not_embed_inactive_document_sources() {
    let sources = [
        ("one.md", "FIRST_DOCUMENT_ONLY".repeat(3000)),
        ("nested/two.md", "SECOND_DOCUMENT_ONLY".repeat(3000)),
    ];
    let accepted = AcceptedCatalog::from_published(GitCatalog {
        commit_id: "b".repeat(40),
        catalog: Catalog {
            documents: sources
                .iter()
                .map(|(path, source)| CatalogDocument {
                    path: path.into(),
                    source: source.clone(),
                    parsed: parse_document(source),
                })
                .collect(),
            diagnostics: Vec::new(),
            scope: ValidationScope::ManagedDirectory,
            mode: ValidationMode::Publish,
        },
    })
    .unwrap();
    let run = Bundle::from_accepted(&accepted, "cases").unwrap();
    let (entry, pages) = render(&run);
    assert_eq!(entry.matches("<iframe ").count(), 1);
    assert!(entry.contains("one.md") && entry.contains("two.md"));
    assert!(!entry.contains("FIRST_DOCUMENT_ONLY") && !entry.contains("SECOND_DOCUMENT_ONLY"));
    assert!(
        entry.len() < 20000,
        "Entry should contain file metadata, not source data"
    );
    for (index, document) in run.manifest.documents.iter().enumerate() {
        let marker = if document.path == "one.md" {
            "FIRST_DOCUMENT_ONLY"
        } else {
            "SECOND_DOCUMENT_ONLY"
        };
        let other = if marker == "FIRST_DOCUMENT_ONLY" {
            "SECOND_DOCUMENT_ONLY"
        } else {
            "FIRST_DOCUMENT_ONLY"
        };
        assert!(pages[index].contains(marker));
        assert!(!pages[index].contains(other));
        assert!(!pages[index].contains("<iframe"));
    }
}

#[test]
fn markdown_and_details_cannot_inject_active_content_or_remote_assets() {
    let mut run = bundle(
        "<script>alert('x')</script>\n\n- [ ] **Safe** <!-- test id=1 -->\n\n[bad](javascript:alert%281%29)\n\n![diagram](https://example.invalid/tracker.png)\n\n[good](https://example.invalid/help)\n\n<iframe src=\"https://example.invalid\"></iframe>\n",
    );
    run.write_result(
        "1",
        ResultStatus::Passed,
        Some(serde_json::json!("</pre><img src=x onerror=alert(1)>")),
        None,
    )
    .unwrap();
    let (_, pages) = render(&run);
    let html = &pages[0];
    for forbidden in ["<script>", "<iframe", "<img", "href=\"javascript:"] {
        assert!(!html.contains(forbidden), "{forbidden}");
    }
    assert!(html.contains("&lt;script&gt;") && html.contains("&lt;img"));
    assert!(html.contains("[Image: diagram]"));
    assert!(html.contains("href=\"https://example.invalid/help\""));
    assert!(html.contains("default-src 'none'"));
    let mut corrupt = run.clone();
    corrupt.manifest.cases[0].source_end -= 1;
    let root = tempfile::tempdir().unwrap();
    assert!(viewer::write_snapshot(&corrupt, &root.path().join("invalid.html")).is_err());
}

#[test]
fn local_cli_produces_a_separate_snapshot_without_overwriting_or_changing_a_run() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("run");
    let run = bundle("- [ ] Ready <!-- test id=1 -->\n");
    qar::directory::save(&dir, &run, qar::directory::ExpectedTarget::Absent).unwrap();
    let manifest = fs::read(dir.join("run.json")).unwrap();
    let html = root.path().join("run.html");
    let invoke = |out: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_qar"))
            .args(["local", "run", "view"])
            .arg(&dir)
            .arg("--out")
            .arg(out)
            .output()
            .unwrap()
    };
    let result = invoke(&html);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!fs::read_to_string(&html).unwrap().contains("Ready"));
    assert!(loaded_page(root.path()).contains("Ready"));
    assert_eq!(fs::read(dir.join("run.json")).unwrap(), manifest);
    assert_eq!(qar::directory::read(&dir).unwrap(), run);
    fs::write(&html, "Keep this file").unwrap();
    assert!(!invoke(&html).status.success());
    assert_eq!(fs::read_to_string(&html).unwrap(), "Keep this file");
    assert!(!invoke(&dir.join("view.html")).status.success());
    assert!(!dir.join("view.html").exists());
}

#[cfg(feature = "shared-service")]
#[test]
fn service_cli_uses_a_read_only_archive_request_and_the_same_renderer() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::{Duration, Instant},
    };
    let run = bundle("- [ ] From service <!-- test id=1 -->\n");
    let payload = serde_json::to_vec(&run).unwrap();
    let project = uuid::Uuid::new_v4();
    let path = format!("/api/projects/{project}/runs/{}/archive", run.manifest.id);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let serving = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(cause)
                    if cause.kind() == std::io::ErrorKind::WouldBlock
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(cause) => panic!("No viewer request: {cause}"),
            }
        };
        // Windows can inherit the listener's nonblocking mode on accept.
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        assert!(
            String::from_utf8(request)
                .unwrap()
                .starts_with(&format!("GET {path} HTTP/1.1\r\n"))
        );
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",payload.len()).unwrap();
        stream.write_all(&payload).unwrap();
    });
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("service.html");
    let result = Command::new(env!("CARGO_BIN_EXE_qar"))
        .args([
            "run",
            "view",
            &project.to_string(),
            &run.manifest.id.to_string(),
            "--service",
            &base,
            "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let served = serving.join();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    served.unwrap();
    let html = loaded_page(root.path());
    assert!(html.contains("From service") && html.contains("class=\"badge not-run\">Not run"));
}
