# Catalog loading and validation

Use `qar::read_catalog` with a temporary repository root and a relative managed-directory path. Tests must never modify the live catalog to create failures. See the [catalog instructions](../README.md) and [implementation limits](../../docs/architecture.md#catalog-loading-and-validation).

## Directory scope

- [ ] Load nested Markdown files while ignoring outside content <!-- test id=4 -->
  - [ ] Create lowercase `.md` files in a managed directory and its subdirectories, plus malformed Markdown outside it.
  - [ ] Load the catalog and verify only managed files are parsed in sorted relative-path order.
  - [ ] Verify original source bytes and files are unchanged.

  Expected: hidden Markdown files are included; regular non-Markdown files are ignored. `.MD` is not selected by the current exact-extension rule.

## Identity context

- [ ] Report duplicates across files with both source locations <!-- test id=5 -->
  - [ ] Put the same numeric identity in two separate managed Markdown files.
  - [ ] Verify a catalog duplicate diagnostic references the later occurrence and the earlier path/range.
  - [ ] Add malformed metadata in another file and verify document diagnostics are also returned.

  Expected: candidates remain available for inspection, but diagnostics block run creation.

## Read failures and links

- [ ] Refuse incomplete loads <!-- test id=6 -->
  - [ ] Include a `.md` file containing invalid UTF-8 and verify the load returns an error naming that file.
  - [ ] Request a missing managed directory and verify a filesystem error is returned rather than an empty catalog.

- [ ] Reject links and Windows junctions <!-- test id=7 -->
  - [ ] Run platform-specific tests with `cargo test --locked --test catalog -- --nocapture`.
  - [ ] Verify Unix symlinks or Windows junctions inside the managed path are rejected without traversing their targets.
  - [ ] Check the output for explicitly skipped permission-sensitive symlink assertions.

  Expected: Windows junction checks do not require symlink privileges. This is not proof against concurrent filesystem replacement or hard-link aliases.

## Selected-file checks

- [ ] Detect selected-file conflicts against unchanged files in either path order <!-- test id=8 -->
  - [ ] Create two temporary files sharing an ID; select the first file, then the second, in separate checks.
  - [ ] Verify both selections report a duplicate anchored to the selected occurrence and reference the other file.

- [ ] Refuse to ignore incomplete identity context <!-- test id=9 -->
  - [ ] Select a valid file while another managed file contains malformed test metadata.
  - [ ] Verify validation reports a blocking context error rather than claiming uniqueness.
  - [ ] Verify an unreadable or invalid-UTF-8 context document fails the load.

The initial implementation scans the full current catalog. A cached baseline is future work. Missing/deleted selected paths are errors, not historical deletion operations. Do not claim a successful partial check establishes complete catalog validity.
