use qar::{CatalogDiagnosticKind, CatalogReadErrorKind, read_catalog};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::{TempDir, tempdir};

fn repository() -> TempDir {
    let directory = tempdir().unwrap();
    fs::create_dir(directory.path().join("cases")).unwrap();
    directory
}

fn write(root: &Path, path: &str, content: &[u8]) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, content).unwrap();
}

#[test]
fn reads_only_managed_markdown_in_sorted_order_without_mutation() {
    let repo = repository();
    write(
        repo.path(),
        "cases/z.md",
        b"- [ ] Last <!-- test id=3 -->\r\n",
    );
    write(
        repo.path(),
        "cases/nested/a.md",
        "# Café\n- [ ] First <!-- test id=1 -->\n".as_bytes(),
    );
    write(
        repo.path(),
        "cases/.hidden.md",
        b"- [ ] Hidden <!-- test -->\n",
    );
    write(repo.path(), "cases/data.bin", &[0xff]);
    write(
        repo.path(),
        "cases/ignored.MD",
        b"- [ ] Ignored <!-- test id= -->",
    );
    write(
        repo.path(),
        "outside.md",
        b"- [ ] Outside <!-- test id=3 -->\n<!-- test id= -->",
    );
    let before = fs::read(repo.path().join("cases/z.md")).unwrap();
    let catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert!(catalog.diagnostics.is_empty());
    let paths: Vec<_> = catalog
        .documents
        .iter()
        .map(|document| document.path.clone())
        .collect();
    assert_eq!(
        paths,
        vec![
            PathBuf::from(".hidden.md"),
            PathBuf::from("nested/a.md"),
            PathBuf::from("z.md")
        ]
    );
    assert_eq!(catalog.documents[2].source.as_bytes(), before);
    assert_eq!(fs::read(repo.path().join("cases/z.md")).unwrap(), before);
    let repeated = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert_eq!(
        catalog
            .documents
            .iter()
            .map(|document| &document.path)
            .collect::<Vec<_>>(),
        repeated
            .documents
            .iter()
            .map(|document| &document.path)
            .collect::<Vec<_>>()
    );
}

#[qar_test::qar_test(5)]
fn reports_cross_file_duplicates_and_document_errors_with_locations() {
    let repo = repository();
    write(
        repo.path(),
        "cases/a.md",
        b"- [ ] First <!-- test id=104 -->\n",
    );
    write(
        repo.path(),
        "cases/b.md",
        b"- [ ] Second <!-- test id=104 -->\n- [ ] Broken <!-- test id= -->\n",
    );
    let catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert_eq!(catalog.documents.len(), 2);
    assert_eq!(catalog.diagnostics.len(), 2);
    let duplicate = &catalog.diagnostics[0];
    assert_eq!(duplicate.path, Path::new("b.md"));
    assert_eq!(
        &catalog.documents[1].source[duplicate.source_range.clone()],
        "104"
    );
    match &duplicate.kind {
        CatalogDiagnosticKind::DuplicateId {
            id,
            first_path,
            first_range,
        } => {
            assert_eq!(id, "104");
            assert_eq!(first_path, Path::new("a.md"));
            assert_eq!(&catalog.documents[0].source[first_range.clone()], "104");
        }
        _ => panic!("Expected a cross-file duplicate diagnostic"),
    }
    assert!(matches!(
        catalog.diagnostics[1].kind,
        CatalogDiagnosticKind::Document(_)
    ));
}

#[test]
fn local_duplicates_do_not_hide_cross_file_conflicts() {
    let repo = repository();
    write(
        repo.path(),
        "cases/a.md",
        b"- [ ] A <!-- test id=1 -->\n- [ ] B <!-- test id=1 -->",
    );
    write(repo.path(), "cases/b.md", b"- [ ] C <!-- test id=1 -->");
    let catalog = read_catalog(repo.path(), Path::new("cases")).unwrap();
    assert_eq!(catalog.diagnostics.len(), 2);
    assert!(matches!(
        catalog.diagnostics[1].kind,
        CatalogDiagnosticKind::DuplicateId { .. }
    ));
}

#[test]
fn rejects_invalid_managed_paths_and_missing_or_file_roots() {
    let repo = repository();
    for path in ["", ".", "..", "cases/../cases"] {
        assert!(matches!(
            read_catalog(repo.path(), Path::new(path)).unwrap_err().kind,
            CatalogReadErrorKind::InvalidManagedDirectory
        ));
    }
    assert!(matches!(
        read_catalog(repo.path(), repo.path()).unwrap_err().kind,
        CatalogReadErrorKind::InvalidManagedDirectory
    ));
    assert!(matches!(
        read_catalog(repo.path(), Path::new("missing"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::Io(_)
    ));
    write(repo.path(), "file.md", b"text");
    assert!(matches!(
        read_catalog(repo.path(), Path::new("file.md"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::NotDirectory
    ));
}

#[test]
fn empty_directory_succeeds_but_invalid_utf8_fails_the_load() {
    let repo = repository();
    assert!(
        read_catalog(repo.path(), Path::new("cases"))
            .unwrap()
            .documents
            .is_empty()
    );
    write(repo.path(), "cases/a.md", b"- [ ] Valid");
    write(repo.path(), "cases/b.md", &[0xff]);
    let error = read_catalog(repo.path(), Path::new("cases")).unwrap_err();
    assert_eq!(error.path, repo.path().join("cases/b.md"));
    assert!(matches!(error.kind, CatalogReadErrorKind::Io(_)));
}

#[test]
fn loads_the_repositories_actual_catalog() {
    let catalog = read_catalog(Path::new(env!("CARGO_MANIFEST_DIR")), Path::new("cases")).unwrap();
    assert!(catalog.diagnostics.is_empty(), "{:?}", catalog.diagnostics);
    assert!(
        catalog
            .documents
            .iter()
            .any(|document| !document.parsed.cases.is_empty())
    );
}

#[cfg(unix)]
#[test]
fn rejects_unix_file_directory_dangling_and_root_symlinks() {
    use std::os::unix::fs::symlink;
    for target in ["outside.md", "outside", "missing"] {
        let repo = repository();
        write(repo.path(), "outside.md", b"- [ ] Outside");
        fs::create_dir(repo.path().join("outside")).unwrap();
        symlink(repo.path().join(target), repo.path().join("cases/link")).unwrap();
        assert!(matches!(
            read_catalog(repo.path(), Path::new("cases"))
                .unwrap_err()
                .kind,
            CatalogReadErrorKind::LinkOrReparsePoint
        ));
    }
    let repo = repository();
    symlink(repo.path().join("cases"), repo.path().join("alias")).unwrap();
    assert!(matches!(
        read_catalog(repo.path(), Path::new("alias"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
    assert!(matches!(
        read_catalog(repo.path(), Path::new("alias/nested"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
}

#[cfg(unix)]
#[test]
fn rejects_special_unix_files_without_opening_them() {
    let repo = repository();
    let _socket =
        std::os::unix::net::UnixListener::bind(repo.path().join("cases/socket.md")).unwrap();
    assert!(matches!(
        read_catalog(repo.path(), Path::new("cases"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::UnsupportedFileType
    ));
}

#[cfg(unix)]
#[test]
fn reports_unreadable_markdown_when_permissions_are_enforced() {
    use std::os::unix::fs::PermissionsExt;
    let repo = repository();
    let file = repo.path().join("cases/private.md");
    fs::write(&file, "- [ ] Private").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // Root can bypass mode bits; do not claim a permission-denial check in that case.
    if fs::read_to_string(&file).is_ok() {
        eprintln!("Permission-denial assertion skipped: process can read mode-000 files");
    } else {
        assert!(matches!(
            read_catalog(repo.path(), Path::new("cases"))
                .unwrap_err()
                .kind,
            CatalogReadErrorKind::Io(_)
        ));
    }
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(windows)]
#[test]
fn rejects_windows_junctions_including_managed_path_ancestors() {
    let repo = repository();
    let target = repo.path().join("outside");
    fs::create_dir(&target).unwrap();
    let link = repo.path().join("cases/junction");
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:QAR_TEST_LINK -Target $env:QAR_TEST_TARGET | Out-Null"])
        .env("QAR_TEST_LINK", &link)
        .env("QAR_TEST_TARGET", &target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = read_catalog(repo.path(), Path::new("cases"));
    let root_result = read_catalog(repo.path(), Path::new("cases/junction/nested"));
    // Remove only the junction, never recurse into its target.
    fs::remove_dir(&link).unwrap();
    assert!(target.is_dir());
    assert!(matches!(
        result.unwrap_err().kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
    assert!(matches!(
        root_result.unwrap_err().kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
}

#[cfg(windows)]
#[test]
fn rejects_windows_symlinks_when_creation_is_permitted() {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let repo = repository();
    let target = repo.path().join("outside.md");
    fs::write(&target, "- [ ] Outside").unwrap();
    let link = repo.path().join("cases/link.md");
    if let Err(error) = symlink_file(&target, &link) {
        if error.raw_os_error() == Some(1314) {
            eprintln!(
                "Symlink assertions skipped: enable Windows Developer Mode or symlink privileges"
            );
            return;
        }
        panic!("Cannot create test symlink: {error}");
    }
    assert!(matches!(
        read_catalog(repo.path(), Path::new("cases"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
    fs::remove_file(&link).unwrap();
    symlink_file(repo.path().join("missing"), &link).unwrap();
    assert!(matches!(
        read_catalog(repo.path(), Path::new("cases"))
            .unwrap_err()
            .kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
    fs::remove_file(&link).unwrap();
    symlink_dir(repo.path().join("cases"), repo.path().join("alias")).unwrap();
    let result = read_catalog(repo.path(), Path::new("alias"));
    fs::remove_dir(repo.path().join("alias")).unwrap();
    assert!(matches!(
        result.unwrap_err().kind,
        CatalogReadErrorKind::LinkOrReparsePoint
    ));
}
