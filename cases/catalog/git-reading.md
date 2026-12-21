# Read a committed catalog

Use the [committed sample fixture](../setup.md#prepare-the-shared-fixture) and record its full commit hash as `$base`. Use a fresh checkout for each check.

- [ ] Read committed content while working files contain different text <!-- test id=1 -->
  - [ ] Introduce a missing ID in `cases/a.md` and stage it. Change it again to malformed metadata without staging.
  - [ ] Run `q validate --revision HEAD --mode publish --format json`. Expect the original hash in `validation_context.commit_id` and three assigned cases. Working-file validation reports malformed metadata.
  - [ ] Compare `git diff`, `git diff --cached` and `git rev-parse HEAD` before and after the committed validation. All three are unchanged.

- [ ] Read an older revision after a document is moved <!-- test id=2 -->
  - [ ] Run `git mv cases/a.md cases/moved.md` and commit. Create two candidate runs using `q local run create --repo-root "$repo" --out "$run" --revision "$base"` and a different output with `--revision HEAD`.
  - [ ] In each run's `local run show --format json`, check the selected commit and document path. IDs 1 and 2 have identical ranges and document bytes across the move. The older run still shows `a.md`.

- [ ] Reject unsupported managed entries without loading a partial catalog <!-- test id=3 -->
  - [ ] Commit a symlink entry at `cases/link` without needing OS symlink privileges. Store any fixture blob with `git hash-object -w -- cases/a.md` and substitute its hash for `BLOB` in `git update-index --add --cacheinfo "120000,BLOB,cases/link"`. Commit the staged entry.
  - [ ] Run `q validate --revision HEAD --format json`. Expect exit 2, `unsupported_git_entry` and a null summary.

- [ ] Refuse promisor repository reads without relying on a remote. <!-- test id=47 -->
  - [ ] On the disposable checkout, run `git config remote.fixture.promisor true`. Repeat committed validation. Expect exit 2 and `git_partial_clone_unsupported` even with all objects present. Working-file validation still succeeds. Remove the setting with `git config --unset remote.fixture.promisor`.
