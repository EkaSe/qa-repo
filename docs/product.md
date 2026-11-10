# Product and workflows

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown and their existing Git workflow; qar adds shared runs with combined results from humans, automation, and AI agents. The initial audience is a technically proficient QA engineer or SDET in a small or medium team; this is a product hypothesis, not validated demand.

These rules are agreed direction. See the [roadmap](roadmap.md) for implementation status. Prioritize useful shared runs before allocation and Git-provider automation.

## Repository and cases

Git is authoritative for published cases; the future server owns runs/results. Only the configured managed directory is case-validated. A connected repository can also contain scripts, data, documentation, and unrelated application code. `cases/` is this project's catalog, not a hard-coded product requirement.

Outermost checkboxes become cases, nested checkboxes become steps, and checkbox state does not represent a result. Opening-line numeric IDs survive moves and renames. Drafts may omit IDs/use placeholders; published catalogs require assigned, unique IDs. See the [Markdown reference](markdown-format.md) for grammar and recovery. Preserve source and unrelated content when interpreting or editing documents.

Retired-ID reuse is configurable and allowed by default, without restoration workflows or semantic inference. Historical snapshots survive deletion/reuse. Links keyed only by an ID may follow an unrelated reused case; qar cannot distinguish that from restoration.

## Publication workflow

The selected integration style fits existing commits, reviews, and protected branches:

1. Edit checklists, preserving existing IDs and allowing placeholders for new cases.
2. A future explicit formatter-like `fix` assigns missing IDs with minimal source edits.
3. Commit/push normally. Required read-only publish checks validate the exact proposed state, complete IDs, uniqueness, and configured identity policy.
4. Existing repository controls govern merge to the configured published branch (`main`/`master`, for example). No intake branch or extra manual publication ceremony is required.
5. qar validates that published commit and advances accepted catalog/hash together. Invalid content retains the previous accepted catalog and exposes the discrepancy.

An existing ID on an edited case is expected, not a duplicate against its own predecessor. Current-catalog duplicates are always invalid. Numeric allocation is online by default, with explicit offline backup and no silent fallback. Offline allocation cannot guarantee conflict avoidance across branches. Allocation/reservations, safe file writes, historical/reuse checks, and publication automation are not implemented.

Keep metadata small: settings, branch naming, accepted commit, published IDs, and reserved/retired records only as required. Housekeeping can follow later. Dedicated-QA-repository automation may simplify formatting/merge further; it is not the first workflow.

## Runs and results

A new run uses the stored accepted commit of the configured published branch, never an arbitrary revision or working files. If branch HEAD differs, use accepted state without waiting and show the discrepancy. No accepted catalog means no eligible source. Initially include all cases; later support selection by managed-relative files, directories, and/or test IDs.

- Retain full source snapshots, paths, surrounding instructions, and case/step ranges. Edits/moves/deletions must not destroy historical readability.
- Multiple open runs have independent results, each pinned to one accepted catalog.
- Each case has at most one current result: passed, failed, skipped, or blocked. No result means no record, not a fifth status.
- Optional details are arbitrary JSON and do not determine status. Explicit overwrite replaces status and all details; omitted details clear old details.
- First write creates revision 1. Overwrite requires the current per-result revision and increments it on success. Conflicts leave state unchanged. Keep only the latest result/number; attempts, history, and audit logs are deferred.
- Runs start open and can close with unexecuted cases. Closed snapshots/results are immutable. Reopening/clearing results are outside the current increment.

The intended UI shows all run rows together, grouped/collapsible by files/folders. Passing should be as easy as checking a box; other statuses and details/defect links may take extra clicks. UI, CLI, automation, and agents use a common API. WebSockets are required for live shared updates; they do not themselves prevent conflicting writes. A future VS Code tree/webview can use the same API/protocol. Results never change source checkboxes.

## Imports

An import targets an existing run when `runId` is provided, otherwise creates a run from accepted state. Imports must be atomic under their eventual conflict policy. Unknown/out-of-run IDs and retries remain undecided.

Accepted limitation: MVP imports need not identify the executed commit/case version, so qar cannot prove execution matched the run snapshot.

## Source editing from runs — future

Users should be able to edit/add/delete original cases through the repository's Git workflow. Drafts/pending changes do not replace accepted content. Remember the editing base and require explicit resolution of conflicts instead of overwriting newer source. Automatic merging is unnecessary for the MVP.

After an originating edit is published and accepted, automatically update its row in the originating open run. Preserve any result but mark it stale; absent results stay absent. Other runs retain pinned snapshots and offer explicit adoption with differences. Freshness is separate from status; rechecking/updating a result makes it current.

Deleted originals leave visible rows with a deleted indicator, saved snapshots, and results. Closed runs never change, including when a pending edit publishes after closure. Deleting source and removing a run row are distinct operations.

Auto-add membership, deletion freshness, ID-reuse behavior, draft persistence, and race handling remain unresolved. See [architecture](architecture.md) for technical proposals and [roadmap](roadmap.md) for open decisions.
