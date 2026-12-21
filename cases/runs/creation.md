# Choose the source for a new run

Prepare the [committed sample fixture](../setup.md#prepare-the-shared-fixture) and save its full commit hash as `$base`. Use a new `$run` path under the lab for each create attempt. Inspect the returned or saved manifest with `--format json`.

## Default and overrides

- [ ] Create from the configured branch while current work is dirty. <!-- test id=66 -->
  - [ ] On `main` with the baseline committed, run `git switch -c draft-work`. Commit a distinct wording for case 1, then make an uncommitted edit to the same file.
  - [ ] Run `q local run create --repo-root "$repo" --out "$run" --format json`. Expect `commit_id` equal to the baseline on main, `source_branch: "main"` and the unchanged committed wording from main in the saved blob. Check stderr for the excluded source changes notice.

- [ ] Apply overrides to a single creation. <!-- test id=67 -->
  - [ ] From the baseline, create `feature/checklists` and commit a different heading or case wording. Create a run with `--branch feature/checklists` and check the new commit and branch name.
  - [ ] Create another with `--revision "$base"`. Expect the older commit. Create a third without either flag and confirm it still uses main.
  - [ ] Edit only the checkout's managed path to an empty `drafts` directory. Keep its default branch as main. Creation still reads the committed config and original two documents.

## Rejections

- [ ] Reject invalid source selectors and missing defaults. <!-- test id=68 -->
  - [ ] From a publish-valid main, run the create command above with each argument set below. Expect exit 2, a message identifying the reason and no run manifest.

    - `--branch absent` and `--revision missing-revision` each report an unresolved selector.
    - After `git tag release-fixture`, `--branch release-fixture` fails because it requires a local branch.
    - `--branch main --revision HEAD` reports conflicting selectors.
    - Remove the `[local]` section from working config and omit both flags. The error asks for a default branch or explicit selector.

  - [ ] Run with `--revision release-fixture` and a fresh path. Expect success at the tagged commit.

- [ ] Reject a newer invalid commit and retain the prior valid run. <!-- test id=69 -->
  - [ ] From main, create a baseline run, then commit a case with its ID removed. Create again from the default branch. Expect an invalid-catalog error and no run at the new path.
  - [ ] Open the baseline and check its saved wording and membership. Create explicitly from `--revision "$base"` and verify it succeeds.

- [ ] Refuse output inside the managed directory or at an existing run. <!-- test id=70 -->
  - [ ] Try `q local run create --repo-root "$repo" --out "$repo/cases/output"`. Expect rejection with no artifact in the catalog.
  - [ ] Create a fresh run outside the catalog and retry the same command against that run path. Expect rejection with the original manifest and source hashes unchanged.
