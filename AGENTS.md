# Engineering instructions

## Language and collaboration

- Communicate exclusively in English, including discussions, questions, reviews, and summaries. Do not switch to Russian based on conversation history.
- Use English for documentation, code, identifiers, comments, commit messages, test descriptions, and error messages.
- Be concise and technically direct. The developer is experienced with Java, Kotlin, Go, and TypeScript, is learning Rust, and has approximately 2–3 hours per week.
- Explain meaningful tradeoffs and relevant Rust ownership, borrowing, error modeling, and concurrency decisions.
- Ask one important architectural question at a time. Do not silently settle unresolved product or architecture decisions.

## Before changing files

- Inspect the repository and current Git status. Read README.md and the relevant documents under docs/.
- Distinguish confirmed decisions, accepted limitations, and proposals using docs/decisions.md.
- Preserve existing user work. Do not overwrite unrelated changes.
- Documentation, Git bootstrap, checklist extraction, numeric identity parsing, minimal ID source editing, catalog validation, Windows/Linux CI, and a read-only human/JSON validation CLI are authorized. ID allocation/reservation, file-write concurrency, server, schema, and UI require their remaining decisions and scope approval before implementation.
- Direct user instructions and explicit subsequent approvals take precedence over this bootstrap status. Update the documentation when decisions change.
- Selected-file validation and draft/publish validation modes (roadmap steps 1 and 2) are approved. Keep server-backed policies and immutable Git publication outside this increment.
- Local immutable catalog reads via installed Git CLI and `validate --revision` are approved. Git writes, remote synchronization, and server acceptance remain outside this increment. See docs/git-reading.md.

## Implementation discipline

- Work in small, independently verifiable milestones. State the intended change, implement the smallest coherent change, run relevant checks, and report limitations. Stop before expanding scope.
- Use a Rust modular monolith with simple explicit types and data flow. Conceptual boundaries do not require separate crates, traits, or layers.
- Explain dependencies before adding them. Do not select a framework, persistence library, parser design, or full schema without discussion and approval.
- Prefer tests of domain invariants and failure cases. Identify which invariants a change protects.
- Preserve Markdown source text and unrelated content. Never normalize whole documents merely to edit one case.
- Validate only the configured managed directory. Do not assume qar owns an entire connected repository.
- Preserve the future selected-file validation requirement: keep discovery separate from parsing and global checks. Partial validation needs unchanged-file identity context before it can claim catalog-wide validity. See docs/catalog-validation.md.
- Read docs/product-workflows.md and docs/roadmap.md when planning later increments. Preserve formatter-first Git integration, online/default and explicit offline allocation, configurable ID reuse (allowed by default), WebSocket shared runs, automatic accepted edits in originating open runs, and visible deleted rows. These design decisions do not authorize implementing distant milestones.
- Prioritize the execution-layer outcome: a thin shared-run UI/CLI/API loop with live combined results. Formatter-like publication is the selected integration style, not a reason to build allocation/provider automation before useful runs. Preserve later source-editing requirements without prematurely implementing them.
- Never automatically force-push or rewrite Git history.
- Do not claim result-version consistency that the MVP import format cannot establish.

## Environment

- Support native Windows and PowerShell without WSL or a Docker requirement.
- Check tool availability before relying on it. Avoid heavyweight infrastructure and unnecessary background processes.
- No PostgreSQL, web frontend, Git-hosting integration, authentication system, or distributed infrastructure in the proposed first milestone.
- The initial trust model is localhost development. Never expose an unauthenticated write API publicly.

## Documentation

- This repository's intended qar-managed directory is `cases/`. Read `cases/README.md` before editing the catalog. Keep checklists limited to implemented behavior, mix relevant execution instructions with cases, and leave new identities unassigned until publication support exists. Automated parser fixtures remain under `tests/fixtures/checklists/`, outside the intended managed directory.

- Keep product behavior and invariants in docs/product.md and docs/architecture.md.
- Keep decision status and unresolved questions in docs/decisions.md; do not label suggestions as agreed decisions.
- Keep milestone approval status in docs/milestones.md and development instructions in docs/development.md.
- Record future substantial decisions with their context, alternatives, consequences, and explicit approval. A separate ADR directory is unnecessary until such a decision needs one.
