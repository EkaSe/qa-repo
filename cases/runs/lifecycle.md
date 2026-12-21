# Start, list and open local runs

Use the [committed lab fixture](../setup.md#prepare-the-shared-fixture) with configured identity. Use terminal A for the foreground helper and terminal B for list or result commands.

- [ ] Start independent named runs in default storage. <!-- test id=71 -->
  - [ ] Add a recognizable comment to the fixture root `.gitignore`. Run `q local start --name "Release café" --format json`. Expect one startup record with an open run, UUID, path, source commit, name and loopback URL. The system browser should open that run. If it does not, note any launch message and try the printed URL.
  - [ ] Stop the helper. Start again with the same name and `--no-browser`. Confirm a different UUID and path. Both paths are ignored by Git. Existing ignore bytes are retained and `/.qar/runs/` appears once.
  - [ ] Record one result in one run. `q local list --format json` lists both names with distinct IDs, newest first, UTC creation times and completed counts of 1 and 0. An explicit custom output under the lab does not add a default-store entry.

- [ ] Resume a listed run or start a new one from the terminal chooser. <!-- test id=72 -->
  - [ ] With at least one default-store run, stop its helper and run `q local open --no-browser` from a terminal. Select the numbered existing run. Expect the selected UUID, source, and saved results.
  - [ ] Stop again and choose 0 for New run. Expect a new UUID from the current configured source and no results.

- [ ] List usable runs even when another manifest is damaged. <!-- test id=73 -->
  - [ ] Create two default-store runs. Stop their helpers and corrupt `run.json` in one disposable run. `q local list --format json` contains the intact run plus one warning identifying the damaged path.
  - [ ] Open the intact run by path and verify it remains usable.
