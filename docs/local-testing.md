# Standalone test plan

Verify the executable from `cargo build-local` on native Windows and Linux. Follow the [disposable release lab](../cases/setup.md) with a synthetic Git checkout, a separate user configuration via `QAR_CONFIG_FILE`, and an unpacked binary outside the source checkout. Record the build or commit, OS, and executable digest in release evidence.

## Automated checks

| Area | Coverage |
| --- | --- |
| Markdown and Git | Rust fixtures and CLI tests cover Unicode, CRLF, exact source ranges, byte-preserving ID insertion, working-file and committed validation, and identity conflicts across files. |
| Allocation | Rust integration tests cover linked worktrees, shared locking, pending legacy seed and counter reconciliation, corrupt counters, and partially failed edits. |
| Execution and archives | Separate CLI processes test saved working-file creation, fixed membership, result writes without source, revision conflicts, bounded contention, closure ordering, provenance, closed-only export, deterministic JSON and competing exports. |

Run `cargo test --locked` and repeat the [release smoke](../cases/README.md#release-smoke) on the final packaged binary. For a recovery trial, terminate only a disposable writer, reopen the database, and confirm the last acknowledged state is intact. Review both stdout and stderr. Keep inputs and command output for failures, then clean up temporary files and processes.

## Manual and agent-assisted checks

Use the [managed cases](../cases/README.md) to work through release scenarios. Use separate human and agent profiles for a mixed execution trial. Have each writer handle a different case, then deliberately race for the same case in a disposable run. Review the saved revisions and attribution, then export the closed run and inspect the JSON outside the checkout. See the [execution skill](../skills/qar-execute/SKILL.md) and [release verification skill](../skills/qar-local-qa/SKILL.md).

## Performance checks

Generate reproducible synthetic catalogs at 100, 1,000 and 10,000 cases. Record machine, OS, build, catalog size, number of runs, and elapsed time. Measure cold CLI startup, creation, focused case and progress reads, result writes and closed export. Repeat with a polling reader and simultaneous writers, recording median, p95, busy responses and failed writes. Run the same workload on both platforms before choosing WAL or setting thresholds. Add VS Code interaction and performance checks when the extension exists.