# Read-only validation

Use the [committed sample fixture](../setup.md#prepare-the-shared-fixture) and the candidate executable. Use a fresh lab copy for each negative example. See the [validation contract](../../docs/cli.md#exit-codes-and-streams) for report fields.

- [ ] Validate an assigned catalog in human-readable form <!-- test id=13 -->
  - [ ] Run `q validate --mode publish`. Expect exit 0 and a summary of two files, three cases, zero unassigned and zero errors.
  - [ ] Compare the fixture against its committed bytes and confirm no files changed.

- [ ] Validate the same catalog with machine-readable output <!-- test id=14 -->
  - [ ] Run `q validate --mode publish --format json`. Stdout parses as one JSON object with `schema_version: 2`, `status: "valid"`, `scope: "managed_directory"` and `validation_context.source: "working_tree"`.
  - [ ] Expect the same summary as the human output and empty `diagnostics` and `errors` arrays.

- [ ] Return usable source locations for semantic errors in both formats <!-- test id=15 -->
  - [ ] Use ID 1 on the first case in each document. Add `- [ ] Broken <!-- test id= -->` to `a.md`.
  - [ ] Run `q validate` and `q validate --format json`. Both exit 1. Find the malformed metadata and cross-file duplicate using managed-relative paths and one-based lines/columns. The duplicate identifies both occurrences.

- [ ] Distinguish usage and load errors from invalid content <!-- test id=16 -->
  - [ ] Run `q validate --managed-dir missing --format json`. Expect exit 2, `status: "error"`, a null summary and `io_error`.
  - [ ] Run `q validate --unknown --format json`. Expect exit 2 and one JSON report on stdout with `usage_error`. Repeat without JSON and check that the usage error appears on stderr.

## Selection and completeness

- [ ] Report selected-file scope and counts <!-- test id=17 -->
  - [ ] Remove ID 3 from the shared fixture. Run `q validate --file a.md --mode publish --format json`. Expect exit 0, `scope: "selected_files"`, one selected file, two cases and one context file.
  - [ ] Repeat without `--file` and expect `missing_id` for ID 3's case. Selecting `cases/a.md`, `missing.md`, or `a.md` twice returns exit 2 and `invalid_selection`.

- [ ] Distinguish draft content from locally publish-ready content <!-- test id=18 -->
  - [ ] Use the shared draft variant with an implicit missing ID, a placeholder, and nested steps. Run `q validate --mode draft --format json`. Expect exit 0, three cases and two unassigned.
  - [ ] Run `q validate --mode publish --format json`. Expect exit 1 and two `missing_id` diagnostics, pointing at the implicit checkbox and explicit placeholder. Compare source bytes across both calls.
