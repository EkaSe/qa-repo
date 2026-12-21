# Diagnose and recover disposable archives

Create a fresh [shared fixture run](../setup.md#start-each-run-from-a-known-state), save one result and stop the helper. Export a separate copy for each fault. Take a pristine export before modifying copies. Inspect errors and saved state using the candidate CLI.

- [ ] Refuse a missing or unparseable manifest. <!-- test id=88 -->
  - [ ] On separate copies, rename `run.json` to a file outside the run, or replace its contents with `{broken`. `q local run show COPY` and `q local open COPY --no-browser` must reject the unreadable archive. Check the original run is unchanged and no replacement manifest appears.

- [ ] Diagnose a missing or modified blob. <!-- test id=89 -->
  - [ ] Use a document hash from `run.json` to locate its `documents/HASH.md` file. On separate copies, remove the blob or append a byte. `local run show` fails with a missing-file or integrity error. Attempt export to a new path and confirm it fails without publishing a usable destination.
  - [ ] Restore the exact original bytes from the pristine export and verify the restored archive's UUID, sources and entire result record.

- [ ] Recover the last published state with leftover staging files present. <!-- test id=90 -->
  - [ ] In a disposable open copy, save `.qar-probe.tmp` beside `run.json` with incomplete JSON and `documents/.qar-probe.tmp` with partial text. Leave the published manifest and blobs intact.
  - [ ] `local run show` still returns the prior state. Record a result on an untouched case and reread. The prior result remains at its original revision and the new case has one complete revision 1 result. Check that the directory is usable after closing and reopening. The files simulate pre-publication leftovers.

- [ ] Preserve an acknowledged save after abrupt helper termination. <!-- test id=91 -->
  - [ ] Start a candidate helper for an open copy and record its process ID. Pass one untouched case and wait until `local run show` confirms the save. Force-stop only that candidate helper. Reopen using a new helper and verify the full saved record. Write another untouched case and verify the directory lock is available.

- [ ] Open a compatible legacy manifest without inventing provenance. <!-- test id=92 -->
  - [ ] Save the full hash from `git rev-parse HEAD` as `$base`. Create a run with `--revision "$base"` and record one outcome. Export a disposable copy. Check that the copy has no `name` or `source_branch`. In its `run.json`, set `format_version` to 1 and remove the result's `attribution` and `execution_source` fields.
  - [ ] Show and open this legacy-shaped archive. The status, comment and revision remain, with unknown writer and no claimed source. Export it and check those fields are still absent.
  - [ ] Overwrite that result at its current revision using a configured writer and `--execution-source manual`. Verify v6, the incremented revision and newly recorded provenance.
