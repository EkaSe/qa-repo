# Standalone test plan

The release target is the executable produced by `cargo build-local`. Validate it on Windows and Linux from a clean user profile with Git and a browser. Use a disposable repository and run directories. The local browser helper uses loopback. Git-backed creation uses committed files, and saved runs can be reopened after the source checkout is removed.

## Coverage and cadence

| Layer | Technique and main checks | When |
| --- | --- | --- |
| Parser and file edits | Extend existing Markdown fixtures with LF/CRLF, Unicode, code fences, nested lists, duplicate IDs and malformed comments. Specify expected diagnostics, source ranges and exact output bytes before running qar. Compare edited documents byte for byte outside the intended insertions. | Per parser or allocation change |
| Run rules and storage | Exercise real directories with the Rust suites for revision conflicts, distinct results, closure, lock contention, snapshot isolation and portable formats. Add crash/restart cases around manifest replacement and tests for corrupt or missing blobs and rejected replacement. Assert both the error and the saved state. | Per storage change |
| CLI and packaging | Run the feature-disabled suite on both OSes. Smoke the unpacked release from a fresh working directory with service environment absent. Cover init, identity, default offline allocation, publish validation, pinned Git source, headless create/open, record and overwrite, close, export and reopen. Check JSON schemas and exit status as well as visible text. | Per PR and release candidate |
| Local HTTP and WebSocket | Exercise document and update endpoints with a real directory, including delayed saves, CLI updates, reconnects and closing while a viewer is open. Verify selected files receive their own results and the progress bar sees overall counts. Use existing authorization and loopback tests as regression checks. | Per viewer or transport change |
| Browser logic and rendering | Run the three Node control tests and the Rust render tests. They cover scripted behavior and generated HTML. Add a real browser flow using the same released executable and disposable run, starting with one browser per OS. | Control tests per PR, browser per release candidate |
| Manual and exploratory | Complete the walkthrough below in a real browser using mouse and keyboard. Record platform, executable build, browser, fixture and observed behavior. Keep failures reproducible. | Per release candidate |
| Performance and soak | Measure the release executable on fixed synthetic catalogs. Check resource use during file selection, writes, idle sync and reconnects. Compare with a baseline from the same machine. | Baseline before release, repeat after hot-path changes |

The existing automated baseline is `cargo test --locked --no-default-features`, followed by `node tests/viewer_ui.cjs`, `node tests/viewer_live_ui.cjs` and `node tests/viewer_live_shell.cjs`. Build the release executable separately. See [development](development.md#standalone-artifact) for packaging and [CLI contracts](cli.md#standalone-runs-and-export) for test oracles. Proposed browser automation, crash testing and performance baselines are release work items.

## Manual release walkthrough

1. Start from an unpacked executable in a path containing spaces and Unicode. Initialize a disposable repository with at least two Markdown files, allocate IDs, commit the catalog and start a run. Edit one source file after commit and confirm the run uses the committed wording.
2. Open two browser windows. Switch documents, resize columns, reveal IDs, navigate by keyboard, and check a narrow viewport and zoomed text. Record pass, fail, skipped, blocked and not run. Save a comment, reset a result and verify the comment is retained.
3. Hold a draft in one window and write an update with the CLI or second window. Confirm the conflict preserves the draft and Review shows current data. Close the run from the CLI and check that existing annotations remain visible and later writes fail.
4. Stop the helper, move the run outside the checkout and reopen it by path. Export a portable directory and a separate HTML snapshot. Open the HTML with the helper stopped. Check UTF-8/line endings, closed state and annotation metadata in the portable copy.
5. Check the recovery path for missing identity, a missing branch, a corrupt archive, an occupied output path and a lost viewer connection. Verify the error identifies the action the tester can take and preserves other files.

Record honest gaps. This release gate requires passing automated checks, a successful unpacked-artifact smoke, a manual walkthrough on each supported OS and an initial recorded baseline. Log platform gaps explicitly before calling a release candidate ready.

## AI-assisted testing

Use [qar-local-qa](../skills/qar-local-qa/SKILL.md) to select coverage and collect evidence. Ask an agent to turn a product rule into a matrix of positive, negative, boundary and transition cases. Give it the rule, a small synthetic fixture and a budget. Review expected status, revision and byte-level outcomes against the specification before exercising them against the executable. Use the existing fixture format for confirmed parser regressions.

For exploratory UI testing, let an agent operate the real browser in a disposable run. Ask it to retain the URL path, actions, observed output and a minimal reproducible fixture. Cross-check browser findings with the portable bundle or CLI when they concern persistence. Treat screenshots as UI evidence and saved manifests as persistence evidence. A person reviews workflow usability, keyboard access and ambiguous results. Record the generated fixture and seed for any generative checks.

## Performance baseline

Use deterministic catalog shapes such as 100 cases in 10 files, 5,000 in 100, and 25,000 in 500, with one large-file variant at the middle size. Include predictable prose and nested steps. Use the same committed fixtures, toolchain, hardware, archive state and power settings for comparisons. Record OS, CPU, filesystem, build commit, total bytes and cases. Keep results out of the managed directory.

- Measure cold CLI validation, allocation on a fresh copy, run creation, list/open, result writes and export. Use a warm-up plus at least 20 measurements for representative operations. Report median and p95 elapsed time, sample count, peak process memory and artifact/archive size. Keep cold and warm runs separate. PowerShell `Measure-Command` or Linux `time` can start the baseline.
- Measure first usable browser view and file switching using browser timing and the network panel. Capture selected-document and update-response bytes. Repeat next with a second browser and periodic CLI writes. Measure time from saved result to visible update.
- Soak two open viewers with a repeatable schedule of writes, idle periods and reconnects. Record memory over time, error counts, and stale or missing updates. Inspect process exit after helper shutdown.
- Keep the first baseline observational. Review regressions against repeated measurements of the same workload before adopting numerical limits. Structural expectations are observable immediately: opening a document transfers its own body, overall updates carry counts rather than all document bodies, and stale writes preserve state.
