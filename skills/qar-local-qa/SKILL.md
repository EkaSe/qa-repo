---
name: qar-local-qa
description: Verify qar standalone changes or release candidates through the native CLI, SQLite execution, and closed JSON archives.
---

Read the [release test plan](../../docs/local-testing.md) and the [CLI contract](../../docs/cli.md) for the behavior under review.

- Use a disposable Git checkout and a separate absolute `QAR_CONFIG_FILE`. Keep synthetic test and output files outside the maintained catalog. Use saved uncommitted files for creation checks and a committed fixture when testing explicit revision validation.
- Run the smallest relevant Rust suite first. Repeat the CLI journey with the packaged binary, including list, cases, attribution, contention, closure and export as applicable.
- For archive checks, move only the JSON file outside the test checkout and inspect membership, final annotations and revisions. Use separate destinations to check deterministic output.
- For performance, report machine, build, operation, catalog and run counts, latency and busy responses. Include a reproducible fixture for confirmed failures and identify verification still pending.
- Reap processes started in the lab. Keep needed synthetic evidence, then clean up only the test directories you created.
