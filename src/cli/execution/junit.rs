use qar::{Error, ResultStatus};
use roxmltree::{Document, Node, ParsingOptions};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const CASE_ID_PROPERTY: &str = "qar.case_id";

fn invalid(message: impl Into<String>) -> Error {
    Error {
        code: "invalid_junit_report",
        message: message.into(),
    }
}

fn tag(node: Node<'_, '_>, name: &str) -> bool {
    node.has_tag_name(name) && node.tag_name().namespace().is_none()
}

pub(super) fn read(path: &Path) -> Result<(BTreeMap<String, ResultStatus>, usize), Error> {
    let mut xml = String::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut xml))
        .map_err(|cause| {
            invalid(format!(
                "Cannot read UTF-8 JUnit report {}: {cause}",
                path.display()
            ))
        })?;
    if xml.len() as u64 > MAX_BYTES {
        return Err(invalid("JUnit report exceeds 32 MiB"));
    }
    let document = Document::parse_with_options(
        &xml,
        ParsingOptions {
            nodes_limit: 1_000_000,
            ..ParsingOptions::default()
        },
    )
    .map_err(|cause| invalid(format!("Invalid JUnit XML: {cause}")))?;
    let root = document.root_element();
    if !tag(root, "testsuites") && !tag(root, "testsuite") {
        return Err(invalid("Expected a JUnit testsuites or testsuite root"));
    }
    let mut pending = vec![root];
    let mut outcomes = BTreeMap::new();
    let mut ignored = 0;
    while let Some(suite) = pending.pop() {
        for node in suite.children().filter(Node::is_element) {
            if tag(node, "testsuite") {
                pending.push(node);
            } else if tag(suite, "testsuite") && tag(node, "testcase") {
                if let Some((id, status)) = mapped_result(node)? {
                    if outcomes.insert(id.to_owned(), status).is_some() {
                        return Err(invalid(format!(
                            "Case {id} appears more than once in the report"
                        )));
                    }
                } else {
                    ignored += 1;
                }
            }
        }
    }
    Ok((outcomes, ignored))
}

fn mapped_result<'a>(testcase: Node<'a, '_>) -> Result<Option<(&'a str, ResultStatus)>, Error> {
    let mut properties = testcase
        .children()
        .filter(|node| tag(*node, "properties"))
        .flat_map(|node| node.children())
        .filter(|node| tag(*node, "property") && node.attribute("name") == Some(CASE_ID_PROPERTY));
    let Some(property) = properties.next() else {
        return Ok(None);
    };
    if properties.next().is_some() {
        return Err(invalid("A testcase has more than one qar.case_id property"));
    }
    let id = property
        .attribute("value")
        .and_then(|value| super::case_id(value).ok())
        .ok_or_else(|| {
            invalid("qar.case_id must have a positive decimal value without leading zeros")
        })?;
    for node in testcase.children().filter(Node::is_element) {
        if matches!(node.tag_name().name(), "failure" | "error" | "skipped")
            && node.tag_name().namespace().is_some()
        {
            return Err(invalid(format!(
                "Case {id} has an unsupported namespace on its {} outcome",
                node.tag_name().name()
            )));
        }
    }
    let failed = testcase
        .children()
        .any(|node| tag(node, "failure") || tag(node, "error"));
    let skipped = testcase.children().any(|node| tag(node, "skipped"));
    let status = match (failed, skipped) {
        (true, true) => {
            return Err(invalid(format!(
                "Case {id} has both failed and skipped results"
            )));
        }
        (true, false) => ResultStatus::Failed,
        (false, true) => ResultStatus::Skipped,
        (false, false) => ResultStatus::Passed,
    };
    Ok(Some((id, status)))
}
