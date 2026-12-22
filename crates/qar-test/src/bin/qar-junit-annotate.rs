use roxmltree::{Document, Node, ParsingOptions};
use std::{
    collections::BTreeSet,
    env,
    fs::File,
    io::{Read, Write},
    ops::Range,
    path::Path,
    process::ExitCode,
};

const ID_PROPERTY: &str = "qar.case_id";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn tag(node: Node<'_, '_>, name: &str) -> bool {
    node.has_tag_name(name) && node.tag_name().namespace().is_none()
}

fn add_child(xml: &str, parent: Node<'_, '_>, child: &str) -> (Range<usize>, String) {
    let span = parent.range();
    let source = &xml[span.clone()];
    if source.ends_with("/>") {
        return (
            span.end - 2..span.end,
            format!(">{child}</{}>", parent.tag_name().name()),
        );
    }
    let position = parent.first_child().map_or_else(
        || span.start + source.rfind("</").unwrap(),
        |node| node.range().start,
    );
    (position..position, child.to_owned())
}

fn annotate(xml: &str) -> Outcome<(String, usize)> {
    let document = Document::parse_with_options(
        xml,
        ParsingOptions {
            nodes_limit: 1_000_000,
            ..ParsingOptions::default()
        },
    )?;
    let root = document.root_element();
    if !tag(root, "testsuites") && !tag(root, "testsuite") {
        return Err("Expected a JUnit testsuites or testsuite root".into());
    }
    let mut suites = vec![root];
    let mut edits = Vec::new();
    let mut ids = BTreeSet::new();
    while let Some(suite) = suites.pop() {
        for node in suite.children().filter(Node::is_element) {
            if tag(node, "testsuite") {
                suites.push(node);
                continue;
            }
            if !tag(suite, "testsuite") || !tag(node, "testcase") {
                continue;
            }
            let Some(name) = node.attribute("name") else {
                continue;
            };
            let leaf = name.rsplit("::").next().unwrap();
            let Some(link) = leaf.strip_prefix("qar_case_") else {
                continue;
            };
            let (id, suffix) = link.split_once('_').ok_or("Malformed QAR test name")?;
            if id.is_empty()
                || id.starts_with('0')
                || !id.bytes().all(|digit| digit.is_ascii_digit())
                || suffix.is_empty()
            {
                return Err(format!("Malformed QAR test name {name}").into());
            }
            if !ids.insert(id) {
                return Err(format!("Case {id} has multiple test results in this report").into());
            }

            let mut containers = node.children().filter(|child| tag(*child, "properties"));
            let properties = containers.next();
            if containers.next().is_some() {
                return Err(format!("Case {id} has multiple properties elements").into());
            }
            let property = format!(r#"<property name="{ID_PROPERTY}" value="{id}"/>"#);
            if let Some(properties) = properties {
                let mut existing = properties.children().filter(|child| {
                    tag(*child, "property") && child.attribute("name") == Some(ID_PROPERTY)
                });
                if let Some(first) = existing.next() {
                    if first.attribute("value") != Some(id) || existing.next().is_some() {
                        return Err(
                            format!("Case {id} has a conflicting {ID_PROPERTY} property").into(),
                        );
                    }
                    continue;
                }
                edits.push(add_child(xml, properties, &property));
            } else {
                edits.push(add_child(
                    xml,
                    node,
                    &format!("<properties>{property}</properties>"),
                ));
            }
        }
    }
    edits.sort_unstable_by_key(|(span, _)| span.start);
    let mut output = String::with_capacity(xml.len());
    let mut cursor = 0;
    for (span, value) in edits {
        output.push_str(&xml[cursor..span.start]);
        output.push_str(&value);
        cursor = span.end;
    }
    output.push_str(&xml[cursor..]);
    Ok((output, ids.len()))
}

fn run() -> Outcome<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output] = args.as_slice() else {
        return Err("Usage: qar-junit-annotate INPUT.xml OUTPUT.xml".into());
    };
    let mut bytes = Vec::new();
    File::open(input)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("JUnit report exceeds 32 MiB".into());
    }
    let (xml, count) = annotate(std::str::from_utf8(&bytes)?)?;
    let output = Path::new(output);
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(xml.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(output)?;
    println!("Wrote {count} linked test cases to {}", output.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_results_and_unmapped_rows_when_adding_properties() {
        let xml = r#"<testsuites><testsuite><testcase name="tests::qar_case_97_archive"><failure>lost &amp; found</failure></testcase><testcase name="qar_case_5_catalog"><properties/></testcase><testcase name="qar_case_47_git"/><testcase name="unmapped"><skipped/></testcase></testsuite></testsuites>"#;
        let (output, count) = annotate(xml).unwrap();
        assert_eq!(count, 3);
        assert!(output.contains(r#"<properties><property name="qar.case_id" value="97"/></properties><failure>lost &amp; found</failure>"#));
        assert!(output.contains(r#"name="qar_case_5_catalog"><properties><property name="qar.case_id" value="5"/></properties>"#));
        assert!(output.contains(r#"name="qar_case_47_git"><properties><property name="qar.case_id" value="47"/></properties></testcase>"#));
        assert!(output.contains(r#"<testcase name="unmapped"><skipped/></testcase>"#));
        assert_eq!(annotate(&output).unwrap(), (output, 3));
    }

    #[test]
    fn rejects_conflicting_or_duplicate_ids() {
        for xml in [
            r#"<testsuite><testcase name="qar_case_97_archive"><properties><property name="qar.case_id" value="5"/></properties></testcase></testsuite>"#,
            r#"<testsuite><testcase name="qar_case_97_archive"/><testcase name="qar_case_97_retry"/></testsuite>"#,
        ] {
            assert!(annotate(xml).is_err());
        }
    }
}
