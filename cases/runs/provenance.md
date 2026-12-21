# Verify writer attribution and execution source

Use a fresh [shared fixture run](../setup.md#start-each-run-from-a-known-state). Run the browser helper under Release Tester (human). In another candidate terminal with a different `QAR_CONFIG_FILE`, run `q config identity --name "Test Agent" --email "agent@example.invalid" --kind agent`. Create an automation profile in a third terminal when testing its writer kind. Use `local run show --format json` to inspect each saved record.

## Writer and method matrix

- [ ] Store the submitting writer and method independently. <!-- test id=85 -->
  - [ ] Run these writes on a fresh fixture. Compare `attribution.writer.kind` and `execution_source` in the saved results. Check that the tooltip reports the same writer and source. Each result starts at revision 1, has a UTC `attribution.updated_at`, `attribution.source: "self_declared"` and `execution_version: "unknown"`.

    - Case 1 · Choose Pass in the browser. Expect writer human and source manual.
    - Case 2 · From the agent profile, record Passed with `--execution-source automation`. Expect writer agent and source automation.
    - Case 3 · From the agent profile, record Blocked with `--execution-source agent`. Expect writer agent and source agent.

  - [ ] Change the agent profile name. Reread the run. The two saved writer snapshots retain Test Agent. For a separate trial, submit from a profile configured with `--kind automation` and verify the writer kind survives an export.

- [ ] Preserve an outcome's execution source during a browser comment edit. <!-- test id=86 -->
  - [ ] From the agent terminal, record case 1 Passed with source automation and a details file containing `{"comment":"from check","evidence":["log.txt"]}`.
  - [ ] Under the human viewer, edit the comment and move focus. Expect revision 2, the new human attribution and write timestamp, the original Passed status and automation source, and the unchanged evidence array.
  - [ ] Change the outcome to Failed in the browser. Expect revision 3 with manual source. Reset with Not run. Expect revision 4 with no source, the human writer and the retained details. Execution version stays unknown throughout.

- [ ] Require a valid execution source on CLI outcome replacement. <!-- test id=87 -->
  - [ ] Record case 1 Passed with `--execution-source manual`. Try overwriting revision 1 with the same status, first without the source flag and then with `--execution-source unknown`. Try resetting it with `--status not_run --execution-source manual`.
  - [ ] Each fails with exit 2 and leaves the complete revision 1 record unchanged.
  - [ ] Repeat Passed at expected revision 1 using `--execution-source agent`. Expect revision 2 and source agent despite the same status. Overwrite revision 2 with `--status not_run` and omit the source. Expect revision 3 and no source. Pass a details file on a CLI reset if the replacement should include details.
