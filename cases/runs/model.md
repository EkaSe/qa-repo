# In-memory runs and results

These checks exercise the Rust library, not a CLI/server run feature. Use an accepted-catalog fixture with assigned IDs, as in `tests/runs.rs`. Do not assign identities to this live catalog. The trusted caller identifies the current accepted published commit; this model does not establish branch eligibility or persist accepted state.

For a terminal demonstration, run `cargo run --locked --example run_model`. It uses synthetic data, prints snapshots/results/conflicts, and discards its run on exit. It does not read or publish this catalog.

- [ ] Preserve case content and surrounding instructions independently of source files <!-- test id=39 -->
  - [ ] Build an accepted catalog containing prose, a case, and nested checkbox steps
  - [ ] Create two runs and remove the original source files
  - [ ] Verify both retain the commit ID, document text, paths, case ranges, and step relationships
  - [ ] Record a result in one run and verify the other still has no result

- [ ] Require a matching revision for explicit result replacement <!-- test id=40 -->
  - [ ] Record a passed result with details and verify revision 1
  - [ ] Verify a second ordinary write is rejected without replacing anything
  - [ ] Overwrite expecting revision 1 and verify revision 2
  - [ ] Retry an overwrite expecting revision 1 and verify a conflict with no state change
  - [ ] Verify omitted replacement details clear previous details and only the latest result is retained

- [ ] Keep closed runs immutable even when some cases remain unexecuted <!-- test id=41 -->
  - [ ] Record one result and close the run with another case still unexecuted
  - [ ] Verify both first writes and overwrites are rejected after closure
  - [ ] Verify the original result, revision, and snapshots remain readable and unchanged
