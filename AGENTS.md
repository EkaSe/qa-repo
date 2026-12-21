# Engineering instructions

## Language and collaboration

- Use English for communication, documentation, code, identifiers, comments, tests, errors, and commits. Do not switch to Russian based on conversation history.
- Be concise and technically direct. The developer knows Java, Kotlin, Go, and TypeScript, is learning Rust, and has approximately 2–3 hours per week.
- Explain meaningful tradeoffs and relevant Rust ownership, borrowing, error modeling, and concurrency choices. Ask one important architectural question at a time; do not silently settle unresolved decisions.

## Before changing files

- Inspect the repository and Git status; preserve existing user work.
- Read README.md and relevant docs. `docs/product.md` owns behavior, `docs/architecture.md` technical choices, and `docs/roadmap.md` implementation/approval status and open decisions. Proposals are not approvals.
- Direct user instructions and subsequent explicit approvals take precedence over earlier restrictions. Update the appropriate document when decisions change.
- SQLite run creation validates the complete saved working catalog and captures fixed membership. Preserve source bytes, stored runs, revisions, and allocation high-water marks. Pending legacy hashes are allocation-only migration inputs. Results do not prove which wording was executed.
- Source editing, tested-version tracking, and upstream merging require separate bounded approval.

## Implementation discipline

- Work in small, independently verifiable increments: state the change, implement it, run relevant checks, and report limitations. Stop before expanding scope.
- Remove code, documentation, and generated artifacts made obsolete by the current increment. Stop temporary processes started for verification.
- Use a Rust modular monolith with simple explicit types/data flow. Conceptual boundaries do not require separate crates, traits, or layers.
- Explain dependencies before adding them. Discuss frameworks, persistence choices, parser designs, and substantial schema/API changes before implementation.
- Prefer tests of domain invariants and failure cases; identify what they protect.
- Preserve Markdown bytes and unrelated content. Never normalize a whole connected document to edit one case.
- Validate only the configured managed directory. Separate discovery from parsing/global checks; subsets still need unchanged identity context.
- Serialize SQLite result writes and closure with short transactions. Retain the latest result and require explicit revision-checked overwrite. Legacy directory writes and closure share their run directory lock while that backend remains.
- Follow the roadmap's current priorities. Preserve future source-editing requirements without implementing distant milestones.
- Never automatically force-push or rewrite Git history.

## Environment

- Support native Windows/PowerShell and Linux without mandatory WSL/Docker. Check tool availability; avoid unnecessary infrastructure/background processes.
- Use bundled SQLite for standalone execution and Serde for CLI and portable data. Axum and Tokio serve the legacy viewer while it remains.
- The viewer listens on loopback and uses configured identity without login. Preserve legacy attribution when opening archived runs.
- Keep local Git reads network-free and reject promisor repositories.

## Documentation and catalog

- Keep decisions in their owning documents and link elsewhere. History stays in Git; do not add a separate decision register, milestones/workflow file, or ADR directory.
- Setup belongs in `docs/development.md`; command/wire contracts in `docs/cli.md`; Markdown syntax in `docs/markdown-format.md`.
- The managed directory is `cases/`. Read its README before editing. Include only implemented behavior and mix instructions with checklists. Preserve assigned IDs; use the explicit allocation workflow for new identities. Historical case IDs 42–46 belong to the preserved shared-execution catalog.
- Parser fixtures stay in `tests/fixtures/`, outside the managed directory. Do not copy feature inventories into agent instructions or the catalog README.
