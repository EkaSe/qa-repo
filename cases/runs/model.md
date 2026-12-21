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
