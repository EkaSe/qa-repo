# Snapshot and result invariants

Use the [committed fixture](../setup.md#prepare-the-shared-fixture). Create fresh runs for each case. Use `q local run show "$run" --format json` to compare manifests, result records and source hashes. See the [standalone contract](../../docs/cli.md#standalone-runs-and-export).

- [ ] Keep source, membership and results independent across runs <!-- test id=39 -->
  - [ ] Create two runs from the same commit at different paths. Record Passed for case 1 in the first. Delete the candidate source files or switch its branch.
  - [ ] Inspect both runs and compare their commit, paths, sources and case ranges. Opening either still shows the original instructions and nested steps. The first run alone has the saved result.

- [ ] Require a matching revision for explicit result replacement <!-- test id=40 -->
  - [ ] Save `{"comment":"first check","evidence":["first.txt"]}` in a lab file `$lab/details.json`.
  - [ ] Run `q local result record "$run" 1 --status passed --execution-source manual --details-file "$lab/details.json" --format json`. Expect revision 1. Repeat the command. Expect exit 2 and the same stored record.
  - [ ] Run `q local result overwrite "$run" 1 --expected-revision 1 --status failed --execution-source automation --format json`. Expect revision 2, no prior details and one current result. Repeat with expected revision 1 and verify rejection preserves the whole revision 2 result.

- [ ] Keep closed runs immutable with cases still unexecuted <!-- test id=41 -->
  - [ ] Save a passed result on case 1 and run `q local run close "$run"`. Save the closed manifest for comparison. Case 2 has no result.
  - [ ] Attempt a first write on case 2, a reset or overwrite on case 1 with the correct revision, and a second close. All exit 2. Compare closure timestamp, full records and source hashes.
  - [ ] Open the closed run by path and verify it is readable, with its saved annotations and no editable outcomes.

- [ ] Reject an unknown case or malformed details without saving a result. <!-- test id=80 -->
  - [ ] Try `q local result record "$run" 999 --status passed --execution-source manual`. Repeat with case 1 and `--details-file` pointing to a lab file containing `{bad JSON`.
  - [ ] Both calls exit 2 and identify the problem. Read the run and confirm it is still open with an empty result list.
