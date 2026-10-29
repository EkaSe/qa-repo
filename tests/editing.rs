use qarepo::{AssignId, EditError, assign_ids, parse_document};
use std::{fs, path::Path};

#[test]
fn editing_fixtures() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/editing");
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
        let map = fs::read_to_string(path.with_extension("ids")).unwrap();
        let assignments: Vec<_> = map
            .lines()
            .map(|line| {
                let (index, id) = line.split_once(' ').unwrap();
                AssignId {
                    case_index: index.parse().unwrap(),
                    id,
                }
            })
            .collect();
        assert_eq!(
            assign_ids(&source, &assignments).unwrap(),
            expected,
            "{}",
            path.display()
        );
        assert_eq!(
            assign_ids(&source.replace('\n', "\r\n"), &assignments).unwrap(),
            expected.replace('\n', "\r\n"),
            "CRLF {}",
            path.display()
        );
    }
}

#[test]
fn preserves_trailing_whitespace_hard_breaks_and_missing_final_newline() {
    for (source, expected) in [
        (
            "- [ ] Case  \n  continuation",
            "- [ ] Case <!-- test id=1 -->  \n  continuation",
        ),
        ("- [ ] Case\t \r\n", "- [ ] Case <!-- test id=1 -->\t \r\n"),
        (
            "- [ ] Case\\\n  continuation",
            "- [ ] Case <!-- test id=1 -->\\\n  continuation",
        ),
        ("- [ ] Case", "- [ ] Case <!-- test id=1 -->"),
        (
            "- [ ] Café <!--\ttest\t-->  ",
            "- [ ] Café <!--\ttest id=1\t-->  ",
        ),
    ] {
        assert_eq!(
            assign_ids(
                source,
                &[AssignId {
                    case_index: 0,
                    id: "1"
                }]
            )
            .unwrap(),
            expected
        );
    }
}

#[test]
fn rejects_invalid_requests_without_changing_source() {
    let source = String::from("- [ ] New\n- [ ] Existing <!-- test id=2 -->\n");
    let original = source.clone();
    for (assignments, expected) in [
        (
            vec![AssignId {
                case_index: 2,
                id: "1",
            }],
            EditError::UnknownCase(2),
        ),
        (
            vec![AssignId {
                case_index: 1,
                id: "2",
            }],
            EditError::AlreadyAssigned(1),
        ),
        (
            vec![AssignId {
                case_index: 0,
                id: "01",
            }],
            EditError::InvalidId("01".into()),
        ),
        (
            vec![
                AssignId {
                    case_index: 0,
                    id: "1",
                },
                AssignId {
                    case_index: 0,
                    id: "3",
                },
            ],
            EditError::RepeatedTarget(0),
        ),
    ] {
        assert_eq!(assign_ids(&source, &assignments), Err(expected));
        assert_eq!(source, original);
    }
    assert!(matches!(
        assign_ids(
            &source,
            &[AssignId {
                case_index: 0,
                id: "2"
            }]
        ),
        Err(EditError::ResultDiagnostics(_))
    ));
    assert_eq!(assign_ids(&source, &[]).unwrap(), source);
}

#[test]
fn rejects_existing_diagnostics_and_new_duplicate_ids() {
    let assignments = [AssignId {
        case_index: 0,
        id: "1",
    }];
    for source in [
        "- [ ] Broken <!-- test id= -->",
        "<!-- test -->\n\n- [ ] Case",
    ] {
        assert!(matches!(
            assign_ids(source, &assignments),
            Err(EditError::SourceDiagnostics(_))
        ));
    }
    assert!(matches!(
        assign_ids(
            "- [ ] First\n- [ ] Second",
            &[
                AssignId {
                    case_index: 0,
                    id: "1"
                },
                AssignId {
                    case_index: 1,
                    id: "1"
                },
            ]
        ),
        Err(EditError::ResultDiagnostics(_))
    ));
}

#[test]
fn refuses_insertion_hidden_by_an_unclosed_ordinary_comment() {
    let source = "- [ ] Case <!-- note without ending";
    assert!(parse_document(source).diagnostics.is_empty());
    assert!(matches!(
        assign_ids(
            source,
            &[AssignId {
                case_index: 0,
                id: "1"
            }]
        ),
        Err(EditError::StructureChanged)
    ));
}
