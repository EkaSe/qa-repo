# List and resume local runs

Use the [disposable lab](../setup.md).

- [ ] Start independent named runs in default storage. <!-- test id=71 -->
  - [ ] Create two runs with the same name via `q run create --name Smoke`. Confirm their UUIDs differ and both are listed, newest first.
  - [ ] Record one result in the newer run. Compare progress for the two runs and confirm only the newer run changed.

- [ ] Resume a listed run by UUID. <!-- test id=72 -->
  - [ ] Close the shell and reopen it in the checkout. Run `q run list --state open`, then use the intended UUID with `q run cases RUN`.
  - [ ] Confirm the run retains the recorded revision, label and original path.
