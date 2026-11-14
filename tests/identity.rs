use qar::{DiagnosticKind, Identity, parse_document};
use std::{fs, path::Path};

#[test]
fn identity_fixtures() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/identity");
    let mut paths: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    for path in paths {
        let source = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let expected = fs::read_to_string(path.with_extension("expected"))
            .unwrap()
            .replace("\r\n", "\n");
        for input in [source.clone(), source.replace('\n', "\r\n")] {
            assert_eq!(describe(&input), expected, "{}", path.display());
        }
    }
}

fn describe(source: &str) -> String {
    let parsed = parse_document(source);
    let mut output = String::new();
    for case in &parsed.cases {
        let identity = match &case.identity {
            Identity::Assigned(id) => {
                assert_eq!(&source[case.id_range.clone().unwrap()], id);
                id.as_str()
            }
            Identity::Unassigned => "unassigned",
            Identity::Invalid => "invalid",
        };
        for range in &case.comment_ranges {
            assert!(source[range.clone()].starts_with("<!--"));
        }
        output.push_str(&format!("case({}): {identity}\n", case.item_index));
    }
    for diagnostic in &parsed.diagnostics {
        assert!(!source[diagnostic.source_range.clone()].is_empty());
        assert!(!diagnostic.kind.message().is_empty());
        let line = source[..diagnostic.source_range.start]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        output.push_str(&format!("{:?}: line {line}\n", diagnostic.kind));
    }
    output
}

#[test]
fn rejects_noncanonical_ids_without_reidentifying_cases() {
    for id in [
        "", "0", "-1", "01", "+1", "TC-104", "new", "１", "1.0", "1 id=2",
    ] {
        let source = format!("- [ ] Case <!-- test id={id} -->\n- [ ] Next <!-- test id=2 -->\n");
        let parsed = parse_document(&source);
        assert_eq!(parsed.cases[0].identity, Identity::Invalid, "{id}");
        assert_eq!(
            parsed.cases[1].identity,
            Identity::Assigned("2".into()),
            "{id}"
        );
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == DiagnosticKind::MalformedMetadata)
        );
    }
}

#[test]
fn does_not_impose_machine_integer_limit_on_identifiers() {
    let id = "99999999999999999999999999999999999999999";
    let source = format!("- [ ] Case <!-- test id={id} -->");
    let parsed = parse_document(&source);
    assert_eq!(parsed.cases[0].identity, Identity::Assigned(id.into()));
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn preserves_unicode_source_and_exact_comment_ranges() {
    let source = "# Café 🦀\r\n- [ ] 日本語 <!-- test id=104 -->\r\n";
    let parsed = parse_document(source);
    let case = &parsed.cases[0];
    assert_eq!(
        &source[case.comment_ranges[0].clone()],
        "<!-- test id=104 -->"
    );
    assert_eq!(&source[case.id_range.clone().unwrap()], "104");
    assert_eq!(parse_document(source), parsed);
}

#[test]
fn multiline_metadata_is_not_a_valid_opening_line_identity() {
    let parsed = parse_document("- [ ] Case <!-- test\n  id=104 -->\n- [ ] Next\n");
    assert_eq!(parsed.cases[0].identity, Identity::Invalid);
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::MalformedMetadata)
    );
}

#[test]
fn html_attribute_exclusion_does_not_hide_actual_comments_in_html_blocks() {
    let source = "<div title=\"<!-- test id=104 -->\">\n<!-- test id=105 -->\n</div>\n\n- [ ] Case <!-- test id=106 -->\n";
    let parsed = parse_document(source);
    assert_eq!(parsed.diagnostics.len(), 1);
    assert_eq!(
        parsed.diagnostics[0].kind,
        DiagnosticKind::MisplacedMetadata
    );
    assert_eq!(
        &source[parsed.diagnostics[0].source_range.clone()],
        "<!-- test id=105 -->"
    );
    assert_eq!(parsed.cases[0].identity, Identity::Assigned("106".into()));
}

#[test]
fn self_catalog_examples_do_not_become_live_identity_metadata() {
    for (name, source, expected_ids) in [
        ("README", include_str!("../cases/README.md"), 0..0),
        (
            "discovery",
            include_str!("../cases/parser/discovery.md"),
            19..24,
        ),
        (
            "source preservation",
            include_str!("../cases/parser/source-preservation.md"),
            34..39,
        ),
        (
            "identity",
            include_str!("../cases/parser/identity.md"),
            29..34,
        ),
        (
            "editing",
            include_str!("../cases/parser/editing.md"),
            24..29,
        ),
    ] {
        let parsed = parse_document(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{name}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(
            parsed
                .cases
                .into_iter()
                .map(|case| case.identity)
                .collect::<Vec<_>>(),
            expected_ids
                .map(|id| Identity::Assigned(id.to_string()))
                .collect::<Vec<_>>(),
            "{name}"
        );
    }
}
