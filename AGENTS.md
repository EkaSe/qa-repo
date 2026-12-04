# Engineering instructions

## Language and collaboration

- Use English for communication, documentation, code, identifiers, comments, tests, errors, and commits. Do not switch to Russian based on conversation history.
- Be concise and technically direct. The developer knows Java, Kotlin, Go, and TypeScript, is learning Rust, and has approximately 2–3 hours per week.
- Explain meaningful tradeoffs and relevant Rust ownership, borrowing, error modeling, and concurrency choices. Ask one important architectural question at a time; do not silently settle unresolved decisions.

## Before changing files

- Inspect the repository and Git status; preserve existing user work.
- Read README.md and relevant docs. `docs/product.md` owns behavior, `docs/architecture.md` technical choices, and `docs/roadmap.md` implementation/approval status and open decisions. Proposals are not approvals.
- Direct user instructions and subsequent explicit approvals take precedence over earlier restrictions. Update the appropriate document when decisions change.
- Creation selects/resolves/validates source per request: service defaults live in project settings, standalone defaults in checkout qar.toml. Remote creation fetches; local creation stays network-free. Acceptance commands/fallbacks are removed. Preserve bytes, project isolation, stored runs, revisions, locking and allocation high-water marks; pending legacy hashes are allocation-only migration inputs. Results do not prove which wording was executed.
- Standalone execution/export and create-only database uploads are approved. Uploads must exactly match any valid commit readable in the target project's Git repository; each gets a fresh database run UUID and never merges into/replaces an existing run. Offline snapshots and interactive localhost result/comment UI share rendering and run rules across PostgreSQL and local directories. Source editing, tested-version tracking, explicit upstream merging, and automatic remote onboarding require separate bounded approval. Exact URL registration/explicit legacy association are approved; remote-configured projects support creation, with imports and online allocation implemented. Follow the roadmap for creation migration, allocation, and live-delivery boundaries.

## Implementation discipline

- Work in small, independently verifiable increments: state the change, implement it, run relevant checks, and report limitations. Stop before expanding scope.
- Breaking API changes are allowed for the creation migration; preserving stored runs and allocation high-water marks remains required.
- Use a Rust modular monolith with simple explicit types/data flow. Conceptual boundaries do not require separate crates, traits, or layers.
- Explain dependencies before adding them. Discuss frameworks, persistence choices, parser designs, and substantial schema/API changes before implementation.
- Prefer tests of domain invariants and failure cases; identify what they protect.
- Preserve Markdown bytes and unrelated content. Never normalize a whole connected document to edit one case.
- Validate only the configured managed directory. Separate discovery from parsing/global checks; subsets still need unchanged identity context.
- Preserve starting catalogs. Use the same run-row lock for result writes and closure; retain the latest result and require explicit revision-checked overwrite.
- Follow the roadmap's current priorities. Preserve future source-editing requirements without implementing distant milestones.
- Never automatically force-push or rewrite Git history.

## Environment

- Support native Windows/PowerShell and Linux without mandatory WSL/Docker. Check tool availability; avoid unnecessary infrastructure/background processes.
- PostgreSQL, Axum, Tokio, SQLx, and Serde are selected. Use parameterized runtime-checked SQL; builds/default tests need no live DB. DB tests explicitly opt in and use an isolated test schema.
- The trust model remains localhost. Local mode uses configured identity without login; explicit token mode protects CLI API reads/writes with project-scoped credentials and omits the browser router until sign-in is designed. Neither mode authorizes public deployment. Preserve attribution claims separately from authenticated writers/uploaders.
- Ordinary local Git reads remain network-free and reject promisor repositories. The separate remote acquisition proof uses bare partial caches and existing Git credentials; the localhost pilot accepts its current timeouts/processing limits and monitored cache growth for trusted configured repositories, with strict quotas deferred. Shared remote creation, uploads and exact checkout URL matching for allocation are implemented. Reject unsupported filtering without an unfiltered fallback.

## Documentation and catalog

- Keep decisions in their owning documents and link elsewhere. History stays in Git; do not add a separate decision register, milestones/workflow file, or ADR directory.
- Setup belongs in `docs/development.md`; command/wire contracts in `docs/cli.md`; Markdown syntax in `docs/markdown-format.md`.
- The managed directory is `cases/`. Read its README before editing. Include only implemented behavior and mix instructions with checklists. Preserve assigned IDs; use the explicit allocation workflow for new identities. Initial IDs 1–46 were an approved one-time bootstrap.
- Parser fixtures stay in `tests/fixtures/`, outside the managed directory. Do not copy feature inventories into agent instructions or the catalog README.
