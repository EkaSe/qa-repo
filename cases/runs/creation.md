# Create a working-tree run

Use the [sample fixture](../setup.md#prepare-the-shared-fixture) and inspect candidates with `q run cases RUN --format json`.

- [ ] Create from saved uncommitted changes. <!-- test id=66 -->
  - [ ] Edit the label of case 1 in the working file and save it without committing.
  - [ ] Create a run with `q run create`. Expect its case 1 label to use the saved change. Check that the Git index and commit are unchanged.

- [ ] Reject invalid catalog content while preserving existing runs. <!-- test id=69 -->
  - [ ] Create a valid run. Duplicate an assigned ID in a different file and retry creation with `--format json`.
  - [ ] Expect exit 1 and a duplicate ID diagnostic. Confirm the prior run is still in the listing with its original three members.
