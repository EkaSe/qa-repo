# Catalog loading and validation

Use `qarepo::read_catalog` with a temporary repository root and a relative managed-directory path. Tests must never modify the live catalog to create failures. See the [catalog instructions](../README.md) and [implementation limits](../../docs/catalog-validation.md).

## Directory scope

- [ ] Load nested Markdown files while ignoring outside content
  - [ ] Create lowercase `.md` files in a managed directory and its subdirectories, plus malformed Markdown outside it.
  - [ ] Load the catalog and verify only managed files are parsed in sorted relative-path order.
  - [ ] Verify original source bytes and files are unchanged.

  Expected: hidden Markdown files are included; regular non-Markdown files are ignored. `.MD` is not selected by the current exact-extension rule.

## Identity context

- [ ] Report duplicates across files with both source locations
  - [ ] Put the same numeric identity in two separate managed Markdown files.
  - [ ] Verify a catalog duplicate diagnostic references the later occurrence and the earlier path/range.
  - [ ] Add malformed metadata in another file and verify document diagnostics are also returned.

  Expected: candidates remain available for inspection, but diagnostics block acceptance.

## Read failures and links

- [ ] Refuse incomplete loads
  - [ ] Include a `.md` file containing invalid UTF-8 and verify the load returns an error naming that file.
  - [ ] Request a missing managed directory and verify a filesystem error is returned rather than an empty catalog.

- [ ] Reject links and Windows junctions
  - [ ] Run platform-specific tests with `cargo test --locked --test catalog -- --nocapture`.
  - [ ] Verify Unix symlinks or Windows junctions inside the managed path are rejected without traversing their targets.
  - [ ] Check the output for explicitly skipped permission-sensitive symlink assertions.

  Expected: Windows junction checks do not require symlink privileges. This is not proof against concurrent filesystem replacement or hard-link aliases.

## Future subset checks

Selected-file validation is planned, not implemented. A selected file may conflict with an unchanged file, so global validation will need consistent baseline identity context. Do not claim a subset-only syntax check establishes complete catalog validity.
