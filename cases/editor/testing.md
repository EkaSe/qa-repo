# Record through native VS Code Testing

Use the [VS Code lab](../setup.md#open-the-lab-in-vs-code) with a fresh run per case. Open **Testing → qar Manual Runs**. Inspect the database-backed result with `q run cases "$run" --format json`. Use the QAR controller's Run action so the check stays scoped to the lab.

- [ ] Use the native gutter to submit and revise an outcome. <!-- test id=122 -->
  - [ ] Click case 1's native gutter icon with the lab Testing settings. Choose Skipped. Confirm the native test shows Skipped and qar saves revision `"1"` with source `manual`.
  - [ ] Click the same gutter icon again and choose Blocked. Verify the Run profile can edit the executed case and publishes an error with the message **Blocked in qar.** The CLI shows Blocked at revision `"2"`.
  - [ ] Invoke **Test: Run Test at Cursor** from inside the same checkbox. Select **Reset to Not Run**. The revision becomes `"3"`, and the native test no longer shows the prior blocked result.

- [ ] Choose one case from a file-scoped action and honour cancellation. <!-- test id=123 -->
  - [ ] Run the `a.md` file group containing cases 1 and 2. Expect a picker titled **Choose one qar case to record** listing those two cases. Dismiss it and confirm every QAR result is still null.
  - [ ] Repeat and select case 2. Dismiss the outcome prompt and reread the database. Repeat once more and submit Passed. Only case 2 has a recorded outcome.
  - [ ] Close the run through the CLI. After refresh, the tree retains its saved result and no QAR Run profile action can record for that closed run.

- [ ] Publish native status changes without republishing comment-only edits. <!-- test id=124 -->
  - [ ] Record Passed for case 1 via the CLI. Wait until Testing reflects Passed and note the new **qar status sync** entry in Test Results.
  - [ ] Add a CLI comment with the current revision. Wait until the sidebar shows the comment and verify Test Results gains no status-sync entry. Run **qar: Refresh Run** and check again.
  - [ ] Change the outcome to Failed. Expect a new native status-sync entry and a failure on the same case.
