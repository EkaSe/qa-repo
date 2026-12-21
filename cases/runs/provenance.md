# Verify writer attribution and execution source

Use separate identities as described in the [disposable lab](../setup.md).

- [ ] Store the submitting writer and method independently. <!-- test id=85 -->
  - [ ] Using the agent profile, record an outcome for a deterministic check with `--execution-source automation`. Expect the writer kind to be agent and the execution source to be automation.

- [ ] Preserve an outcome's execution source during a comment edit. <!-- test id=86 -->
  - [ ] With the human profile, use `q result comment RUN 1 --expected-revision REV --comment Reviewed` on an agent's result. Check that the writer and revision change, while the result status, execution source and other detail fields are preserved.

- [ ] Require a valid execution source on CLI outcome replacement. <!-- test id=87 -->
  - [ ] Omit the source on an overwrite, then supply an invalid source. Confirm both fail without mutating the result. Repeat with a valid source and the observed revision.
