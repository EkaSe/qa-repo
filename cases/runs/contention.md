# Competing CLI writes and closure

Use the [shared fixture](../setup.md#prepare-the-shared-fixture) and two candidate terminals with the same `$run`, different configured writers where practical, and a fresh run per attempt. Start the paired commands together. Save outputs and exit codes. Repeat with new runs for several attempts, since timing may serialize both commands. Check final state with `q local run show "$run" --format json` after both processes exit.

- [ ] Keep one first-write winner for a case. <!-- test id=62 -->
  - [ ] Submit `q local result record "$run" 1 --status passed --execution-source manual` from A and the same command with `failed` from B.
  - [ ] Exactly one succeeds. The other reports an existing result or busy lock. One revision 1 record remains with the successful status and writer.

- [ ] Preserve independent writes and recover explicitly from a busy lock. <!-- test id=63 -->
  - [ ] Record case 1 in A and case 3 in B. For each success verify its own record. If one reports a busy lock, reread the saved run and retry that first write only if its case is still untouched.
  - [ ] Both results end at revision 1. Neither write removes the other or creates a result for case 2.

- [ ] Accept only one competing replacement of the same revision. <!-- test id=64 -->
  - [ ] Start with a revision 1 Passed result on case 1. Submit two overwrites of case 1 with `--expected-revision 1` and opposite statuses, each using an execution source.
  - [ ] Exactly one succeeds. The other reports a conflict or busy lock. The only record is revision 2 with the winning status and writer.

- [ ] Serialize result writing and closure. <!-- test id=65 -->
  - [ ] Pair `q local run close "$run"` with `q local result record "$run" 1 --status passed --execution-source manual`.
  - [ ] If close succeeds, any successful write must already be in the closed manifest. If the write loses, expect closed or busy and no result for case 1. If close loses with busy, reread and close explicitly. After closure, retry the write and verify the whole closed manifest is unchanged.
