# Exercise a large catalog

Use the workload sizes and metrics from the [release test plan](../../docs/local-testing.md#performance-checks).

- [ ] Keep case queries scoped and result edits usable with a large catalog. <!-- test id=93 -->
  - [ ] Create a run from a large catalog. Query one file with `q run cases RUN --file PATH --format json`. Verify only matched results appear, with progress for the entire run.
  - [ ] Record one outcome concurrently with a case read. Measure both operations, and confirm the next read shows the committed result.
  - [ ] For an editor performance pass, use the [VS Code benchmark](../../docs/local-testing.md#vs-code-benchmark) with the same desktop and qar binaries across samples. Check that the seeded status and the CLI change publish for the expected case, file, and line. Compare activation, first publication, and CLI-to-publication timings against a matched workload.
