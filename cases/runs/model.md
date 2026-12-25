# Membership and result invariants

Use the [disposable lab](../setup.md) and a fresh run for each check.

- [ ] Keep membership and results independent across runs. <!-- test id=39 -->
  - [ ] Create a run, rename the source file and change a label, then create another run. Check each run's original path and label. Record a result in one and verify the other remains untouched.

- [ ] Require a matching revision for explicit result replacement. <!-- test id=40 -->
  - [ ] Record a result, overwrite with the observed revision and retry with that stale revision. Expect `revision_conflict` and the saved revision and details to remain intact.

- [ ] Keep closed runs immutable with cases still unexecuted. <!-- test id=41 -->
  - [ ] Close the run with at least one untouched case. Try to write on that case and close it again. Expect `run_closed` and an unchanged closure timestamp.

- [ ] Reject an unknown case or malformed details without saving a result. <!-- test id=80 -->
  - [ ] Record a result on an unknown ID, then try writing to an existing case with an invalid JSON file. Inspect the run and confirm no result was written.

- [ ] Change an outcome while preserving non-object details. <!-- test id=120 -->
  - [ ] Save `["trace.log",42]` as `$lab/details.json` and record case 1 Passed with that file. Try `q result comment "$run" 1 --expected-revision 1 --comment Reviewed --format json`. Expect `opaque_details` on stderr and the complete original record at revision `"1"`.
  - [ ] Run `q result set-status "$run" 1 --expected-revision 1 --status failed --execution-source manual --format json`. Expect Failed at revision `"2"`, with the same JSON array and the supplied execution source.
