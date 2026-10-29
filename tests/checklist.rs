use std::{fs, path::Path};

use qarepo::parse_checklist;

/// Every .md fixture is automatically paired with an .expected file.
#[test]
fn checklist_fixtures() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/checklists");
    let mut paths: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "No Markdown fixtures found");

    for path in paths {
        let source = fs::read_to_string(&path).unwrap();
        let expected = fs::read_to_string(path.with_extension("expected")).unwrap();
        assert_eq!(
            describe(&source),
            expected.replace("\r\n", "\n"),
            "{}",
            path.display()
        );
        // Exercise the same fixtures with native Windows line endings.
        let crlf = source.replace("\r\n", "\n").replace('\n', "\r\n");
        assert_eq!(
            describe(&crlf),
            expected.replace("\r\n", "\n"),
            "CRLF: {}",
            path.display()
        );
    }
}

fn describe(source: &str) -> String {
    let items = parse_checklist(source);
    let mut result = String::new();
    for (index, item) in items.iter().enumerate() {
        let full = &source[item.source_range.clone()];
        let marker = &source[item.marker_range.clone()];
        assert!(matches!(marker, "[ ]" | "[x]" | "[X]"));
        assert!(item.source_range.start <= item.marker_range.start);
        assert!(item.marker_range.end <= item.source_range.end);
        assert!(!full.is_empty());
        let role = match item.parent {
            None => "case".to_owned(),
            Some(parent) => {
                assert!(parent < index);
                assert!(items[parent].source_range.start <= item.source_range.start);
                assert!(item.source_range.end <= items[parent].source_range.end);
                format!("step({parent})")
            }
        };
        let opening = source[item.marker_range.end..]
            .split(['\r', '\n'])
            .next()
            .unwrap()
            .trim();
        result.push_str(&format!("{role}: {opening}\n"));
    }
    result
}

#[test]
fn complete_item_ranges_preserve_comments_continuations_and_nested_steps() {
    let source = "Introduction 🦀\r\n\r\n- [ ] Login <!-- test id=new -->\r\n\r\n  Keep **this** paragraph.\r\n\r\n  - [x] Enter café\r\n- [ ] Logout\r\n";
    let items = parse_checklist(source);
    assert_eq!(items.len(), 3);
    let start = source.find("- [ ] Login").unwrap();
    let end = source.find("- [ ] Logout").unwrap();
    assert_eq!(items[0].source_range, start..end);
    assert_eq!(&source[items[0].source_range.clone()], &source[start..end]);
    assert_eq!(items[1].parent, Some(0));
    assert_eq!(items[2].parent, None);
}

#[test]
fn empty_document_has_no_cases() {
    assert!(parse_checklist("").is_empty());
}
