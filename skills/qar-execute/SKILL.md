---
name: qar-execute
description: Execute assigned checklist cases in an existing standalone qar run through the CLI, record evidence, and hand off cases that require a human decision.
---

Use the user's approved application, environment, accounts, and tools. Read the application-specific setup, staging URLs, roles, allowed state changes, and acceptance criteria from the current checklist and app documentation.

1. Discover existing runs with `qar run list --repo-root PATH --state open --format json`. For “latest open,” select the first listed run in the intended checkout. Ask if the target is ambiguous. Pin the checkout and run UUID for the session.
2. Use `qar run cases RUN --status not_run --format json` to find outstanding members. A null result is untouched. An existing `not_run` result is a reset to leave for separate review. Use IDs to find the current saved Markdown, including surrounding instructions and nested steps. The saved path is a starting point because cases can move. Leave absent or ambiguous cases outstanding and report them.
3. For writes, use an approved separate agent profile via an absolute, process-scoped `QAR_CONFIG_FILE`. Verify it with `qar config identity --format json`. An agent running a deterministic test is still the writer, while the execution source is `automation`.
4. Before executing a case, query `qar run cases RUN --id ID --format json` again to confirm the run is open and the result is still absent. Coordinate ownership with other testers if actions could interfere. A fresh query does not reserve the case.
5. Record a confirmed pass or failure. Use `blocked` for an unavailable prerequisite and `skipped` for a deliberate omission when the user requests that disposition. Leave inconclusive checks and human judgments outstanding. Report missing prerequisites and distinguish tool or environment failures from application failures.
6. Write a UTF-8 JSON object with relevant expected and actual behavior, reproduction steps and evidence references. Submit with `qar result record RUN ID --status STATUS --execution-source SOURCE --details-file FILE --format json`. Use `agent` for checks you interpret and perform, `automation` for deterministic tests, and `manual` for human execution. Keep sensitive data out of notes and use approved locations for evidence.
7. On a conflict or uncertain delivery, reread the saved result and report the observed state. Preserve another writer's result. Stop writing if the run closes. Use explicit revision-checked overwrite only for an authorized replacement after reviewing the current result.
8. Summarize cases recorded by disposition, previously recorded cases, and remaining work. Include case IDs, useful evidence references and requests for human action. Suggest wording corrections separately.

See the [standalone CLI contract](../../docs/cli.md#standalone-execution).
