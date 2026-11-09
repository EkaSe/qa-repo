# Product and scope

## Purpose

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown, free-form explanations, code snippets, and their existing Git workflow; qar adds shared execution, real-time collaboration, and combined results from humans, automation, and AI agents. Git is the source of truth for published cases; runs and results are centrally managed by the server. Parsing, validation, and source editing support that execution workflow rather than making repository administration the main product.

Implementation now prioritizes a thin shared-run workflow before online allocation and publication automation. Those capabilities remain planned; this change does not remove source validation, stable IDs, snapshots, or accepted-catalog guarantees. See the [roadmap](roadmap.md) for the proposed sequence and unresolved pilot setup decisions.

The initial target is a technically proficient QA engineer or SDET in a small or medium engineering team using both manual and automated testing. This target and its value proposition are hypotheses, not validated market claims.

## Primary workflow

1. Maintain Markdown test cases in a repository.
2. Publish valid changes through a controlled Git workflow.
3. Create a run containing all cases from the latest accepted catalog.
4. Execute cases manually and import results from CI, automation, or AI agents.
5. Inspect combined results and explicitly adopt newer case versions when necessary.
6. Close the run and preserve its historical state.

## Repository ownership

A connected QA repository may contain cases/, agents/, scripts/, test-data/, documentation, and arbitrary other content. The managed directory is configurable; cases/ is only an example. qar-specific semantic validation applies inside that directory, not to unrelated repository files. Git permissions and repository-wide checks may still apply everywhere. Validation scope and Git publication scope are distinct: one merge may change both managed and unrelated files.

## Case representation

- Every case has a stable project-unique ID that survives moves and renames.
- Invalid and duplicate current IDs prohibit publication. Draft cases may lack metadata or use a placeholder; the future formatter-like fix workflow fills IDs before publish checks.
- Retired-ID reuse/reappearance is configurable and allowed by default, without explicit restoration. Historical snapshots remain intact; ID-only automation links follow a reused ID.
- Markdown may contain ordinary documentation alongside case blocks.
- Preserve original source and unrecognized content; editing one case must not rewrite unrelated text.
- Outermost checkboxes automatically become cases; nested checkboxes become steps. Checked and unchecked states do not represent execution results.
- Identity metadata belongs on the case opening line: `<!-- test id=104 -->` assigns a positive decimal identity without leading zeros; `<!-- test -->` or absent metadata means unassigned. Prefixes and the former `id=new` proposal are not used. Explicit blocks for longer cases remain deferred.

Parsing preserves unrelated content and continues with recognizable cases where recovery is possible. Malformed test metadata produces location-based diagnostics and prohibits publication, preventing silent case disappearance or identity replacement in an accepted catalog. See [Markdown format direction](markdown-format.md) for examples and open decisions.

## Runs and results

- A new run contains all cases from one consistent latest accepted catalog and stores full content snapshots.
- Multiple open runs are allowed. Custom selections and separately versioned suites are deferred.
- A case has at most one current result in a run. No result means no record, not a fifth status.
- Statuses are passed, failed, skipped, and blocked.
- Optional details may contain arbitrary data and do not determine status independently.
- Writing over an existing result requires an explicit overwrite operation. Replacement includes all details; omitted details do not preserve old values.
- Concurrent writes must be atomic. Exact revision mechanics are unresolved.
- Other open runs do not automatically adopt published changes. An accepted edit initiated from a run automatically updates that originating open run's row; other adoptions require explicit action and relevant differences.
- Switching preserves an existing result but marks it stale. Freshness is metadata separate from status. Rechecking and updating the result makes it current; switching without a result does not create one.
- Closed runs and their snapshots/results are immutable. Exact lifecycle transitions remain unresolved.
- First-class attempts, result history, and audit logs are deferred.

## Imports

An import with runId targets an existing run. Without runId, it creates a run from the latest accepted catalog and imports into it. Imports must be atomic under their selected conflict policy. Unknown IDs, IDs absent from the run, and exact conflict-policy behavior remain unresolved.

The MVP does not require an execution commit or case version in imported results. Consequently, it cannot prove that the executed case version matches the run snapshot. This limitation is accepted.

## Editing and interfaces

The intended web flow supports case browsing, source and diffs, unpublished edits, explicit publication, run management, manual results, and imports. Drafts do not affect the published catalog or runs. Persistent drafts and previews remain scope questions.

A common REST API with OpenAPI documentation should support the web UI, a thin CLI, and eventually a VS Code extension. Local validation may read files directly; the CLI must not write directly to the server database. Do not design the entire API before domain behavior exists.

The intended run view is a shared checklist with fast pass marking, other statuses, optional details, and collapsible directory/file groups. Live updates use WebSockets. Source edit/add/delete actions submit to the repository's existing Git workflow. Deleted originals remain visible in runs with a deleted indicator, preserving snapshots/results. Drafts do not replace accepted run content. Exact race, membership, and deletion-freshness rules remain open.

The formatter-like workflow is selected first. Online allocation is the default with explicit offline backup. No intake branch is required. See [product workflows](product-workflows.md) for lifecycle details and [roadmap](roadmap.md) for dependencies.
