# Competing CLI writes and closure

Use the [disposable lab](../setup.md). Open two terminals in the same checkout and pin the same run UUID.

- [ ] Keep one first-write winner for a case. <!-- test id=62 -->
  - [ ] Record different outcomes on case 1 simultaneously. Expect one success, one `result_exists`, and the saved outcome at revision 1.

- [ ] Preserve independent writes and recover explicitly from a busy lock. <!-- test id=63 -->
  - [ ] Write to two different cases concurrently and confirm both results. To reproduce contention deterministically, run `cargo test --locked --test execution separate_processes_cannot_both_record_or_write_after_closure`. It holds a write transaction and expects `storage_busy` after the timeout.

- [ ] Accept only one competing replacement of the same revision. <!-- test id=64 -->
  - [ ] Overwrite case 1 from both terminals using the same observed revision. Confirm only one succeeds and the other reports `revision_conflict`.

- [ ] Serialize result writing and closure. <!-- test id=65 -->
  - [ ] Record an outcome as the other terminal closes the run. The closed run either includes the successful write or retains the earlier state and reports `run_closed` to the writer.
