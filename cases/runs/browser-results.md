# Record browser outcomes and comments

Use a fresh [shared fixture run](../setup.md#start-each-run-from-a-known-state) for each case. Wait for save confirmation before reading state. Use `local run show --format json` to check actual revisions and comments.

## Save and resume

- [ ] Save a browser outcome and comment across helper restart. <!-- test id=58 -->
  - [ ] On `a.md` pass case 1. Confirm a saved record with revision 1 and `execution_source: "manual"`. Type a comment, then Tab out. Expect Saved and revision 2 with the new comment.
  - [ ] Stop the helper with Ctrl+C. Run `q local open "$run" --no-browser --format json` and navigate to its new URL. Confirm the same UUID, source, Passed status, comment and revision.

- [ ] Update every status and count reset as Not run. <!-- test id=59 -->
  - [ ] On case 1 choose Pass, then change it to Failed, Skipped and Blocked. After each save check the status, incremented revision and one matching outcome in the bar; the other two cases remain Not run.
  - [ ] Save a comment, then select Not run. Pass/fail shortcuts return, the bar reports three Not run, and the saved record has the comment, `status: "not_run"` and one further revision. Case 2 remains absent from results.

- [ ] Keep comment-only input on an untouched case as a draft. <!-- test id=60 -->
  - [ ] Type into case 1's comment without selecting a status. Tab out. Check that the input remains visible and the run has no result.
  - [ ] Try switching files and using Refresh. Both warn about the draft and preserve the document/input. Select the small discard button and verify the input clears and navigation works. Confirm the manifest still has no result.

- [ ] Keep unchanged and opaque details intact in the browser. <!-- test id=61 -->
  - [ ] Save `["probe",42]` as a details file. Record a Passed result with that file through the CLI. The viewer shows the opaque value with comment editing disabled. Change the status and verify the array survives. Focus and leave an unchanged editable comment on a different case with a saved status. Its revision does not increase.
