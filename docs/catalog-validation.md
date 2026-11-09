# Managed-directory loading and validation

## Current API

The filesystem adapter lives in `src/filesystem.rs`: it handles paths, discovery, link checks, UTF-8 reads, and load errors. `src/catalog.rs` handles catalog construction, identity checks, scope, and mode policy without accessing the filesystem. The internal `SourceDocument` input carries owned text and a unique managed-relative path; `parse_catalog` sorts inputs, parses them, and applies catalog checks. The [Git reader](git-reading.md) supplies the same input from committed blobs without a checkout. No generic provider trait is needed; existing filesystem loading APIs remain unchanged.

```rust
use std::path::Path;
use qar::read_catalog;

let catalog = read_catalog(Path::new("."), Path::new("cases"))
    .expect("The complete catalog must be readable");
// Report catalog.diagnostics before using the catalog as valid input.
```

The repository root is a caller-selected trusted anchor. The managed directory must be a nonempty relative path with normal components, without absolute prefixes or parent traversal. Each managed-path component is checked for links before traversal. The [validation CLI](cli.md) exposes this API; no configuration-file format has been introduced.

Discovery recursively inspects the managed directory, including hidden entries. Only regular files with the exact lowercase `.md` extension are parsed. Other regular files are ignored. Symlinks, Windows reparse points (including junctions), and special files are rejected, even when their names do not end in `.md`. Windows reparse-point rejection is deliberately broader than symlink rejection and can reject cloud-placeholder directories.

Files are sorted by relative native `PathBuf` order. This is deterministic for a fixed path set on a platform; identical Unicode ordering across operating systems is not promised. Construct paths using `Path::join`, not hard-coded separators. Paths in catalog documents and diagnostics are relative to the managed directory. Filesystem load errors retain the attempted filesystem path.

Each document retains original UTF-8 source and its parsed representation. Invalid UTF-8 or filesystem errors fail the whole load without returning a partial catalog. Semantic errors return a catalog with blocking diagnostics, including document errors and cross-file duplicate IDs. Cross-file duplicates identify the earlier path and ID range as well as the later occurrence. Per-document identities remain document-local; inspect catalog diagnostics rather than interpreting an Assigned value as globally unique.

An empty catalog is allowed at this level. No files are modified. An empty diagnostics list is not publication approval: project history, reserved IDs, and server acceptance remain outside this implementation. The filesystem loader does not provide an immutable snapshot; use the Git reader for exact committed input.

Loads default to `ValidationMode::Draft`. Call `catalog.validate(ValidationMode::Publish)` to require assigned IDs within the existing scope. Missing-ID diagnostics are policy-level catalog errors, separate from source parsing. Applying a mode repeatedly does not accumulate errors; switching back to draft removes completeness errors without hiding syntax/duplicate diagnostics. Per-document candidates remain unchanged. These are local rules, not historical policy or accepted-commit validation.

## Selected-file validation

Requirement: callers must eventually be able to validate a selected set of files without parsing the whole managed directory on every operation.

`read_selected_catalog(root, managed_directory, files)` loads the full current catalog as context and reports selected-file conflicts and errors. Unselected malformed metadata blocks the check; unrelated duplicate conflicts are suppressed. The returned Catalog retains all source documents for diagnostic locations and explicitly identifies its selected scope. Selection paths must match existing discovered lowercase `.md` files exactly, with no parent traversal, duplicates, or absolute paths. The CLI exposes repeatable `--file` options. This first implementation is a usability feature, not a performance optimization.

Discovery, document parsing, and catalog validation remain separate internally. A revision-bound baseline/index is still a future step; deleted paths cannot yet be supplied as change operations.

Local syntax checks can run on selected documents alone. Global uniqueness cannot: selected files may conflict with unchanged files. A future incremental operation must combine selected replacements and deletions with unchanged identity context from one consistent baseline, plus allocation/history state required by configured policies. Retired-ID reuse is allowed by default; a permanent non-reuse ledger is not mandated. Renames and deleted files must update that context. Report the scope of validation explicitly; checking a subset alone must never imply full-catalog validity. Exact baseline storage, revision tracking, and invalidation remain design decisions.

## Known limits and later risks

- Metadata checks followed by reads are subject to filesystem races. A changed working tree can yield mixed revisions or swap a directory for a link. This is trusted local validation, not a hostile-filesystem security boundary. Publication must validate immutable Git content or use a suitably consistent snapshot.
- Rejecting links does not detect hard links or ordinary mounted directories. The selected repository-root anchor may itself be reached through links. Do not advertise stronger containment than is implemented.
- Case sensitivity, reserved Windows filenames, Unicode normalization, and non-UTF-8 Unix filenames can make repositories nonportable. Path display may be lossy for diagnostics; source content must be valid UTF-8. Filename portability rules are not enforced yet.
- All Markdown files are read into memory. Very large catalogs/documents need measured limits and possibly incremental indexing; no size/depth limits are imposed yet.
- A full load aborts on the first deterministic discovery/read error; it does not aggregate every I/O error. Semantic diagnostics are collected across readable documents.
- Permanent deleted-ID reservations, ID allocation, accepted-revision caching, and project-wide concurrent editing are not solved by cross-file duplicate detection.

## Tests and CI

`tests/catalog.rs` creates isolated trees using the test-only `tempfile` dependency. Shared tests cover sorting, recursive scope, outside-directory isolation, original bytes, cross-file and local duplicates, invalid paths, missing directories, empty directories, and invalid UTF-8. It also loads this repository's live test catalog.

Unix-only tests cover symlinks, dangling links, managed-path links, special files, and permission errors. The permission assertion explicitly skips when the process can bypass mode bits. Windows tests cover junctions and conditional symlink checks. Symlink assertions explicitly skip if the account lacks creation privileges; junction checks remain required and use built-in Windows PowerShell for setup.

`.github/workflows/ci.yml` runs tests on native Windows and Linux runners and runs formatting/Clippy on Linux. No WSL or Docker is required locally. The initial [hosted workflow](https://github.com/EkaSe/qa-repo/actions/runs/40922647460) succeeded for commit 426133b. Subsequent changes need their own CI verification. Private repositories may have runner-minute limits.
