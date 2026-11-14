# Engineering instructions

## Language and collaboration

- Communicate exclusively in English, including discussions, questions, reviews, and summaries. Do not switch to Russian based on conversation history.
- Use English for documentation, code, identifiers, comments, commit messages, test descriptions, and error messages.
- Be concise and technically direct. The developer is experienced with Java, Kotlin, Go, and TypeScript, is learning Rust, and has approximately 2–3 hours per week.
- Explain meaningful tradeoffs and relevant Rust ownership, borrowing, error modeling, and concurrency decisions.
- Ask one important architectural question at a time. Do not silently settle unresolved product or architecture decisions.

## Before changing files

- Inspect the repository and current Git status. Read README.md and the relevant documents under docs/.
- Read docs/product.md for agreed behavior, docs/architecture.md for technical choices, and docs/roadmap.md for approval status and open decisions. Do not label proposals as agreements.
- Preserve existing user work. Do not overwrite unrelated changes.
- Documentation, Git bootstrap, checklist extraction, numeric identity parsing, minimal ID source editing, catalog validation, Windows/Linux CI, and a read-only human/JSON validation CLI are authorized. ID allocation/reservation, file-write concurrency, server, schema, and UI require their remaining decisions and scope approval before implementation.
- Direct user instructions and explicit subsequent approvals take precedence over this bootstrap status. Update the documentation when decisions change.
- Selected-file validation and draft/publish modes are implemented. Server-backed identity policies remain separate.
- Local immutable Git CLI reads and `validate --revision` are approved. Git writes and automatic synchronization remain outside the local pilot; explicit acceptance storage is approved below. See docs/architecture.md.
- The in-memory run/result model is approved: accepted snapshots, four statuses, optional JSON details, explicit per-result revision checks with only the latest value retained, and closure. Server/persistence and acceptance-bootstrap choices remain separate.
- PostgreSQL, Axum, Tokio, SQLx, and Serde are selected; initially use parameterized runtime-checked SQL. REST-style HTTP/JSON with OpenAPI is agreed, WebSocket notifications follow, and Utoipa can be added when endpoints stabilize. Schema, API contracts, and bounded implementation scope still require discussion. Future remote Git access must use bare partial clones without silently falling back to full clones; the current local reader rejects partial clones by design.
- Agreed onboarding: offline `qar init` writes versioned root `qar.toml` with managed path, while repeatable `qar connect` discovers service-owned projects through the chosen Git remote or explicit project URL. No mandatory tracked UUID, credentials, or service address; defaults/associations are local. Matching/uniqueness and implementation scope remain to be agreed. See docs/product.md.
- Offline init/config-aware validation is approved and implemented: create missing directories/config without overwriting existing files, preserve checklists, and run draft checks. Explicit managed options override valid config then defaults; committed checks use committed config. Service connection remains planned; case-file writes/allocation are separate.
- The localhost PostgreSQL service foundation is approved: env-based configuration, pool, embedded migration baseline, health endpoints, graceful shutdown, and isolated opt-in database tests. No project/run schema, connect, remote Git, allocation, or write API is included.
- The local pilot is approved: one-time initial catalog IDs, explicit local Git registration, accepted published-branch validation, and persistent run creation/read through HTTP/CLI. Its six-table schema uses shared immutable catalogs, byte-preserving whole-document deduplication, and lazy materialization on the first run; no automatic GC/deletion. See architecture.md for invariants. Viewer, result writes/closure, remote onboarding, and general allocation are separate. A future standalone local-only mode without a shared service is desired, not yet designed.

## Implementation discipline

- Work in small, independently verifiable milestones. State the intended change, implement the smallest coherent change, run relevant checks, and report limitations. Stop before expanding scope.
- Use a Rust modular monolith with simple explicit types and data flow. Conceptual boundaries do not require separate crates, traits, or layers.
- Explain dependencies before adding them. Do not select a framework, persistence library, parser design, or full schema without discussion and approval.
- Prefer tests of domain invariants and failure cases. Identify which invariants a change protects.
- Preserve Markdown source text and unrelated content. Never normalize whole documents merely to edit one case.
- Validate only the configured managed directory. Do not assume qar owns an entire connected repository.
- Keep discovery separate from parsing/global checks. Partial validation needs unchanged identity context before claiming catalog-wide validity. See docs/architecture.md.
- Read docs/product.md and docs/roadmap.md when planning later increments. Preserve formatter-first Git integration, online/default and explicit offline allocation, configurable ID reuse (allowed by default), WebSocket shared runs, automatic accepted edits in originating open runs, and visible deleted rows. These decisions do not authorize distant milestones.
- Prioritize the execution-layer outcome: a thin shared-run UI/CLI/API loop with live combined results. Formatter-like publication is the selected integration style, not a reason to build allocation/provider automation before useful runs. Preserve later source-editing requirements without prematurely implementing them.
- Never automatically force-push or rewrite Git history.
- Do not claim result-version consistency that the MVP import format cannot establish.

## Environment

- Support native Windows and PowerShell without WSL or a Docker requirement.
- Check tool availability before relying on it. Avoid heavyweight infrastructure and unnecessary background processes.
- The original parser milestone required no database. PostgreSQL is now selected for persistence; retain native setup without mandatory Docker. Web frontend, Git-hosting integration, authentication, and distributed infrastructure require their own scope decisions.
- The initial trust model is localhost development. Never expose an unauthenticated write API publicly.

## Documentation

- This repository's intended qar-managed directory is `cases/`. Read `cases/README.md` before editing the catalog. Keep checklists limited to implemented behavior, mix relevant execution instructions with cases, and leave new identities unassigned until publication support exists. Automated parser fixtures remain under `tests/fixtures/checklists/`, outside the intended managed directory.

- Keep product behavior and invariants in docs/product.md and docs/architecture.md.
- Keep approval/implementation status and unresolved choices in docs/roadmap.md; development instructions in docs/development.md.
- Record meaningful technical decisions and their rationale in docs/architecture.md. Avoid duplicating rules/status across files; historical discussions are retained by Git. A separate decision register, milestones file, workflow file, or ADR directory is unnecessary now.
