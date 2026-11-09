# Publication, shared runs, and editing

Status: agreed product direction and proposed technical design. These features are not implemented unless the roadmap explicitly says otherwise. Direct decisions recorded here supersede earlier permanent-ID-reuse prohibitions and polling-only UI proposals.

## Formatter-like Git workflow — selected first

This is the selected publication-integration style, not the next implementation priority. The execution-first roadmap brings shared runs and results forward; allocation, fix automation, and source submission follow later. For the first slice, initial accepted catalog setup and supplying pilot IDs still need a bounded decision. Local draft and publish content modes are already implemented.

qar must fit a repository's existing branches, reviews, and protected published branch. The published branch is configurable; main and master are examples.

1. Authors edit checklists, retaining existing IDs and allowing new cases without metadata or with `<!-- test -->`.
2. A future fix command assigns missing IDs and produces minimal Markdown changes for review. Online allocation is the default; offline allocation is an explicit backup mode, never a silent fallback.
3. Authors commit and push using their repository's normal Git workflow.
4. A read-only required publish check enforces syntax, complete IDs, uniqueness, and configured identity policies against the exact proposed Git state.
5. The repository's existing controls govern merge/publication. qar does not require an intake branch or an additional manual publication ceremony.
6. qar detects changes to the published branch, validates an exact commit, and updates the accepted catalog and metadata. Invalid content leaves the previous accepted catalog active.

Draft validation allows unassigned cases. Publish validation requires assigned IDs. Both reject current-catalog duplicate IDs; an existing ID appearing in an edited published case is expected, not itself a conflict with the baseline. Both local modes are implemented; historical/server-backed publication checks remain future work.

A later dedicated-QA-repository workflow may automate formatting and merge further. Shared intake-branch synchronization is not part of the selected first workflow. Optional editor tasks or bots may invoke fix without changing its explicit write semantics. Formatter integration must not rewrite unrelated repository content.

## IDs and minimal metadata

Agreed:

- Numeric ID allocation is online by default, with an explicit offline backup option.
- Reappearance/reuse of retired IDs is allowed by default and configurable. No explicit restoration operation or semantic inference of logical identity is required.
- Current-catalog duplicates are always errors regardless of reuse policy.
- Historical run snapshots survive source deletion or reuse. Links keyed solely by an ID may follow a reused ID; do not claim the system can distinguish unrelated reuse from restoration.
- Keep repository/catalog metadata small: settings, configured branch naming, accepted published commit, published IDs, and reservation/retirement records only as needed by the selected policy. Do not build a rich restoration model.
- Administrative housekeeping for retired/reserved IDs may be added later; cleanup semantics are undecided.

Proposed, not yet selected:

- Online allocation uses atomic project-scoped reservations so parallel branches cannot independently receive the same newly allocated number.
- Retries reuse a stored operation/idempotency key with a matching request payload and source revision. Reusing a key with different parameters is a conflict. Changed source revisions require a deliberate mapping or new operation, not positional guesses.
- Unused reservations may remain as gaps; expiry, recycling, request identity, retention, and cleanup safety need agreement. Published-ID reuse policy must not silently imply allocator recycling.

Offline allocation cannot promise collision avoidance across branches. Later publish checks must catch conflicts. The offline numbering strategy and how reservations interact with manually supplied IDs are open decisions.

## Git-to-database synchronization

Proposed initial mechanism: periodic fetch/polling of the configured published branch. Later, a provider webhook can trigger the same synchronization operation and polling can reconcile missed events. Polling is for Git changes; WebSockets below serve live run clients.

For either trigger: observe the current branch tip, read that immutable commit, validate its complete managed catalog, and atomically update the accepted-commit reference, published-ID state, and derived index. A failed validation must not partially advance state. Duplicate or delayed triggers must be harmless; per-project coordination must prevent an older synchronization from overwriting newer accepted state.

A merge and a database transaction are not one atomic operation. Expose observed branch HEAD versus accepted commit and any lag/errors. ID allocation must not rely only on asynchronously updated published IDs. Initial invalid repositories, branch rewrites, restart recovery, and baseline initialization still need rules. No broker is required for the single-process design.

## Shared run UI — agreed direction

- Present a checklist-style screen with all run cases available together, grouped/collapsible by directory and file. This does not yet decide custom run selection; initial runs still contain the complete accepted catalog.
- Each row shows a quick result control next to case text, optional details such as comments or defect links, and source-edit actions.
- Recording passed should be as easy as checking a box. Failed/skipped/blocked may use a dropdown or a few extra clicks. No result remains absence of a result record, not another execution status. Clearing-result semantics are still undecided.
- Multiple people, CLI clients, and eventually editor clients can contribute to one shared run. WebSocket delivery of live updates is required; a polling-only shared-run UI is superseded.
- WebSockets deliver updates, not concurrency guarantees. The server must still prevent silent result overwrites and enforce closed-run immutability.

Proposed transport: REST commands and WebSocket notifications with run revisions. On reconnect or a revision gap, reload authoritative run state. Initial events may cause row reloads rather than carrying a complete mutation protocol. Exact event schema, revision model, durability, and reconnect behavior remain to be designed. No message broker is implied.

## Editing original content from a run

Agreed:

- Users can edit one original case, add a case, or delete an original case from a run view and submit the source change through the configured Git workflow.
- Draft or pending Git content does not silently become an accepted run snapshot.
- After an originating edit is published and accepted, automatically update that row in the originating open run. Preserve any result but mark it stale; absent results stay absent.
- Other open runs retain pinned snapshots and offer explicit adoption of newer published content.
- When an original is deleted through this flow, keep its run row visible with an original-deleted indicator. Retain its snapshot and results; do not erase the row or silently remove its result.
- Closed runs remain immutable even if a pending source edit finishes publishing after closure.

Proposed implementation:

1. Open the editor from a row using current accepted original content, with a comparison if the run snapshot is older.
2. Remember the source commit/base content and originating run/case. Keep run identity distinct from source path or an in-memory vector index.
3. Show a minimal diff, obtain an ID online for additions by default, and validate the edited catalog.
4. Fetch/check the editing base, create a branch and Git commit, push, and create/update a PR/MR through a provider adapter. Report target-case conflicts rather than overwriting newer content.
5. Track submitted/checking/awaiting-merge/published/failed states. Source publication and run adoption are separate coordinated operations, not one distributed transaction.
6. On accepted publication, apply the originating run update idempotently and broadcast it. Check the run is still open and the target row has not been independently switched. Keep pending/conflict state visible if automatic adoption cannot safely finish.

Automatic addition of a newly published case to the originating run is a proposal; its membership semantics require confirmation. Deleted-row result freshness and behavior if the same ID later reappears also remain undecided. Deleting a Git source case and removing a case from a run are distinct actions; general run-case removal is not designed.

## Detecting newer content

Proposed: index current cases by project/ID and compare a content fingerprint with the run snapshot. Keep source commit and file location separately so unrelated repository commits or renames need not trigger a case update. Exact-source hashing is a simple starting point but treats formatting-only changes as content changes; fingerprint scope remains undecided.

Offer only accepted versions, never invalid published-branch content. Missing IDs indicate original deletion, while snapshots remain readable. Detect a change through repository synchronization, then deliver relevant run/catalog notifications to clients.

## VS Code extension — later

A future extension may display the same shared run as a tree or webview, use the common API/WebSocket stream, and submit source edits through the same publication operations. Execution results must not be written into source checkboxes. This is a design direction, not a selected implementation or an early milestone.
