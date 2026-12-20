---
name: qar-local-qa
description: Verify qar standalone changes or release candidates through native CLI, portable run storage, and the localhost viewer. Use when planning regression coverage, reproducing a local defect, or collecting release and performance evidence.
---

Use the standalone build from the repository root. Read the [test plan](../../docs/local-testing.md) and the CLI contract relevant to the change. Choose checks based on the behavior under review.

- Use a disposable Git repository and user identity file via `QAR_CONFIG_FILE`. Keep synthetic Markdown and generated runs outside the maintained case catalog. Commit a publish-valid fixture when testing creation. For portability checks, reopen a copied run outside its checkout.
- Locate the expected outcome in the product or CLI contract. Turn each suspected defect into a short sequence with inputs, expected state and the first diverging observation. Inspect the JSON bundle, revision, or file bytes when UI text alone cannot establish the result.
- Run the smallest relevant Rust or Node suite first. Use the release executable and a real browser for startup, file switching, keyboard access and live updates. Open two viewers to reproduce a stale draft, then inspect the saved result after Review.
- For performance, reuse deterministic workload sizes and report machine, build, operation, run count and observed latency. Separate cold creation from warmed viewer actions.
- Report exact commands and observed outcomes. Identify checks still pending, especially Linux, real-browser behavior and performance. Include a reproducible fixture for confirmed failures.
