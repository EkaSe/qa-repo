# Live run updates

Use an open run containing at least two Markdown files and a configured executor identity. Open the same run URL in two browser windows. Repeat with a standalone directory and with the localhost PostgreSQL service. The [CLI reference](../../docs/cli.md#interactive-viewer) owns the transport contract; use browser network tools when checking payload scope.

## Concurrent execution

- [ ] Record a result through the CLI and observe it in both viewers without pressing Refresh.
  - [ ] Confirm the current-file annotation and overall progress bar update.
  - [ ] For a standalone run, allow about one second for manifest change detection.
- [ ] Update a case in another file and confirm the bar updates without fetching that file's results or Markdown.
  - [ ] Confirm live refresh requests contain only current-file results and aggregate counts.
- [ ] Keep a comment draft focused while an agent updates that same case through the CLI.
  - [ ] Confirm the draft remains unchanged and Review is required before replacement.
  - [ ] Update a different case and confirm clean rows can still refresh.
- [ ] Disconnect and reconnect the viewer, then confirm it reads current state for only the active file.
  - [ ] Confirm result writes are not replayed and Markdown is not reloaded.
- [ ] Close the run through the CLI and confirm both viewers disable writes while retaining any draft text.
- [ ] Stop the helper/service with viewers connected and confirm shutdown completes.

Direct archive editing and replacing a local directory during execution are outside the supported writer contract. After restarting the helper/service, reload its workspace to receive the new request token. Offline HTML exports remain static snapshots.
