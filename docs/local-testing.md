# Standalone test plan

Verify the executable from `cargo build-local` on native Windows and Linux. Follow the [disposable release lab](../cases/setup.md) with a synthetic Git checkout, a separate user configuration via `QAR_CONFIG_FILE`, and an unpacked binary outside the source checkout. Record the build or commit, OS, and executable digest in release evidence.

## Automated checks

| Area | Coverage |
| --- | --- |
| Markdown and Git | Rust fixtures and CLI tests cover Unicode, CRLF, exact source ranges, byte-preserving ID insertion, working-file and committed validation, and identity conflicts across files. |
| Allocation | Rust integration tests cover linked worktrees, shared locking, pending legacy seed and counter reconciliation, corrupt counters, selected copied-ID replacement, and partially failed edits. |
| Execution and archives | Separate CLI processes test saved working-file creation, explicit inclusion/exclusion, result preservation until closure, schema migration, result writes without source, revision conflicts, bounded contention, closure ordering, provenance, closed-only export, deterministic JSON and competing exports. |

Run `cargo test --locked` and repeat the [release smoke](../cases/README.md#release-smoke) on the final packaged binary. For a recovery trial, terminate only a disposable writer, reopen the database, and confirm the last acknowledged state is intact. Review both stdout and stderr. Keep inputs and command output for failures, then clean up temporary files and processes.

## Manual and agent-assisted checks

Use the [managed cases](../cases/README.md) to work through release scenarios. Use separate human and agent profiles for a mixed execution trial. Have each writer handle a different case, then deliberately race for the same case in a disposable run. Review the saved revisions and attribution, then export the closed run and inspect the JSON outside the checkout. See the [execution skill](../skills/qar-execute/SKILL.md) and [release verification skill](../skills/qar-local-qa/SKILL.md).

### End-to-end test candidates

- **Packaged CLI.** The current Rust subprocess tests cover CLI behavior. A small Python release harness would be useful for driving an unpacked binary on Windows and Linux if we need release fixtures that run without Cargo. The first scenario would cover run creation, JUnit import, concurrent or repeated writes, closure, and export.
- **VS Code desktop.** The [Playwright regression](development.md#vs-code-preview) opens an isolated Development Host and checks live JUnit results, membership, selected/copied ID actions, filtering, annotation stability, advisory commit binding and closed-run export/cancellation. Keep a focused manual smoke check for gutter clicks and keyboard behavior.
- **Browser workflows.** [pytest with Playwright](https://playwright.dev/python/docs/intro) fits browser applications being tested through qar and a future HTML archive report. Attach explicit case IDs to the JUnit results when the browser scenario covers a managed checklist case.

## Performance checks

Generate reproducible synthetic catalogs at 100, 1,000 and 10,000 cases. Record machine, OS, build, catalog size, number of runs, and elapsed time. Measure cold CLI startup, creation, focused case and progress reads, result writes and closed export. Repeat with a polling reader and simultaneous writers, recording median, p95, busy responses and failed writes. Run the same workload on both platforms before choosing WAL or setting thresholds.

### VS Code benchmark

Build a release CLI with `cargo build-local`. Pass the desktop Code executable and the qar binary to the benchmark from the repository root.

```text
node scripts/benchmark-vscode.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR [SAMPLES_PER_SIZE]
```

On Windows, pass `Code.exe` instead of `code.cmd`. On Linux, run in a graphical session with the desktop Code executable. The default is five fresh Development Hosts per size. Each sample has an isolated profile, identity and Git checkout, one open run, 100 cases per file and four seeded outcomes. The first checklist is visible. The benchmark changes its first case from Passed to Failed in a separate CLI process.

| Metric | Measurement |
| --- | --- |
| Activation | Extension activation call to its completion, with no active run. Desktop launch is outside this interval. |
| First status | Run selection to QAR publishing the seeded pass to VS Code Testing for the expected case, file and line. |
| Refresh after a CLI write | CLI success response to QAR publishing the matching failure. The harness also records CLI time and elapsed time from write start to publication. |

Status timings end when the extension host completes its native TestRun publication. Renderer paint requires a separate measurement. The refresh includes whichever arrives first, a file notification or the regular poll. Fresh profiles share the machine's OS file cache. Use the same binaries and workload when comparing runs. The benchmark writes raw samples and machine metadata under `target/vscode-benchmark/` and reports medians without CI thresholds.

On 2026-12-22, five samples per size on Windows x64, VS Code 1.140.0, an Intel Core i5-8250U and 8 GB RAM produced these medians in seconds. The parentheses show the first-status range.

| Cases | Activation | First status | CLI success to updated status | CLI start to updated status |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 0.36 | 1.37 (1.08–1.63) | 0.77 | 1.67 |
| 1,000 | 0.42 | 1.83 (1.58–2.70) | 0.88 | 1.54 |
| 10,000 | 0.31 | 6.41 (6.21–8.16) | 1.39 | 1.79 |
