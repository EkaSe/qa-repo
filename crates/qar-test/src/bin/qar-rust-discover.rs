use serde::Serialize;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Component, Path},
    process::{Command, ExitCode, Output},
};
use syn::{ItemFn, LitInt, PathArguments, visit::Visit};

#[derive(Debug, PartialEq, Serialize)]
struct Target<'a> {
    path: &'a str,
    label: String,
    line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    case_id: Option<String>,
}

fn git(root: &Path, args: &[&str]) -> std::io::Result<Output> {
    let mut command = Command::new("git");
    // Keep discovery anchored to the repository selected by the qar view.
    for (name, _) in env::vars_os() {
        if name
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            command.env_remove(name);
        }
    }
    command
        .current_dir(root)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()
}

fn search_paths(root: &Path) -> Result<BTreeSet<String>, String> {
    let config = git(
        root,
        &[
            "config",
            "--local",
            "--get-regexp",
            r"^(extensions\.partialclone|remote\..*\.promisor)$",
        ],
    )
    .map_err(|error| error.to_string())?;
    if config.status.success() {
        return Err("qar rust discovery requires a complete Git checkout".into());
    }
    if config.status.code() != Some(1) {
        return Err(String::from_utf8_lossy(&config.stderr).trim().to_owned());
    }
    let output = git(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "*.rs",
        ],
    )
    .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|path| std::str::from_utf8(path).ok())
        .filter(|path| path.ends_with(".rs"))
        .map(str::to_owned)
        .collect())
}

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn saved_source(root: &Path, file: &str) -> Option<String> {
    let mut absolute = root.to_path_buf();
    let mut components = Path::new(file).components().peekable();
    while let Some(Component::Normal(component)) = components.next() {
        absolute.push(component);
        let metadata = fs::symlink_metadata(&absolute).ok()?;
        if linked(&metadata) {
            return None;
        }
        if components.peek().is_none() {
            return metadata
                .is_file()
                .then(|| fs::read_to_string(&absolute).ok())
                .flatten();
        }
        if !metadata.is_dir() || fs::symlink_metadata(absolute.join(".git")).is_ok() {
            return None;
        }
    }
    None
}

struct Finder<'a> {
    path: &'a str,
    id: Option<&'a str>,
    targets: Vec<Target<'a>>,
}

fn valid_case_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('0') && id.bytes().all(|byte| byte.is_ascii_digit())
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        let ids = item
            .attrs
            .iter()
            .filter_map(|attr| {
                let segments = &attr.path().segments;
                if segments.len() != 2
                    || !segments.iter().all(|segment| {
                        segment.ident == "qar_test"
                            && matches!(segment.arguments, PathArguments::None)
                    })
                {
                    return None;
                }
                let id = attr.parse_args::<LitInt>().ok()?.to_string();
                (valid_case_id(&id) && self.id.is_none_or(|selected| selected == id)).then_some(id)
            })
            .collect::<BTreeSet<_>>();
        for id in ids {
            self.targets.push(Target {
                path: self.path,
                label: item.sig.ident.to_string(),
                line: item.sig.ident.span().start().line.saturating_sub(1),
                case_id: self.id.is_none().then_some(id),
            });
        }
        syn::visit::visit_item_fn(self, item);
    }
}

fn discover<'a>(path: &'a str, id: Option<&'a str>, source: &str) -> Vec<Target<'a>> {
    let mut finder = Finder {
        path,
        id,
        targets: Vec::new(),
    };
    if source.contains("qar_test")
        && let Ok(file) = syn::parse_file(source)
    {
        finder.visit_file(&file);
    }
    finder.targets
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [root, id] = args.as_slice() else {
        return Err("Usage: qar-rust-discover REPOSITORY_ROOT CASE_ID|--all".into());
    };
    let root = Path::new(root);
    let id = match id.to_str() {
        Some("--all") => None,
        Some(id) if valid_case_id(id) => Some(id),
        _ => return Err("Expected a positive decimal qar case ID or --all".into()),
    };
    let paths = search_paths(root)?;
    let targets: Vec<_> = paths
        .iter()
        .flat_map(|path| {
            saved_source(root, path).map_or_else(Vec::new, |source| discover(path, id, &source))
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string(&targets).map_err(|error| error.to_string())?
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_only_exact_qualified_annotations_on_functions() {
        let source = r##"// #[qar_test::qar_test(97)] fn comment() {}
const EXAMPLE: &str = r#"#[qar_test::qar_test(97)] fn literal() {}"#;
#[qar_test::qar_test(970)] fn wrong_id() {}
#[other::qar_test(97)] fn wrong_attribute() {}
#[qar_test::qar_test(97_u32)] fn invalid_literal() {}
#[qar_test::qar_test(97)] fn first() {}
mod nested {
    #[qar_test::qar_test(
        97
    )]
    fn second() {}
}
"##;
        assert_eq!(
            discover("tests/sample.rs", Some("97"), source),
            [
                Target {
                    path: "tests/sample.rs",
                    label: "first".into(),
                    line: 5,
                    case_id: None,
                },
                Target {
                    path: "tests/sample.rs",
                    label: "second".into(),
                    line: 10,
                    case_id: None,
                },
            ]
        );
        assert!(discover("tests/sample.rs", Some("1"), source).is_empty());
        let indexed = discover("tests/sample.rs", None, source);
        assert_eq!(
            indexed
                .iter()
                .map(|target| target.case_id.as_deref())
                .collect::<Vec<_>>(),
            [Some("970"), Some("97"), Some("97")]
        );
    }
}
