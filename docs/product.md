# Product and workflows

qar is a lightweight execution layer for Git-based test documentation. Teams keep ordinary Markdown and their existing Git workflow; qar adds local runs with combined results from humans, automation, and AI agents. The initial audience is a technically proficient QA engineer or SDET in a small or medium team; this is a product hypothesis, not validated demand.

These rules are agreed direction. See the [roadmap](roadmap.md) for implementation status and priorities.

## Repository and cases

Git holds the Markdown catalog. qar validates the configured managed directory and preserves source bytes. Initialize a checkout with `qar init`, draft freely, and explicitly assign missing IDs with `qar fix`. Review and commit changes using your normal Git workflow. The checkout's `[local].default_branch` selects the default run source. Explicit local branch or revision overrides apply to one creation.

## Local run workflow

- Start always creates a new run, optionally named; the UUID remains its identity and names need not be unique. Select a local branch/revision using the precedence above, without network access, then completely validate the pinned commit. No accepted-commit confirmation or implicit current-branch selection is required. A moving branch does not replace the exact commit already observed for this request.
- Keep default runs in Git-ignored local storage, with an explicit directory override. List local runs with name, creation date, progress, and open/closed state; no global registry is needed initially. Open offers Resume or New; an explicit run directory works without its original repository.
- Start/open launch the browser and manage a temporary helper. Stopping it preserves saved results; retain unsaved-draft warnings. Resume preserves source and results. Branch switches, file watchers, and repository edits never silently replace a run's content.
- Browser closure/export controls remain deferred; existing CLI closure/export work without automatic Git commits. Run-document editing and explicit upstream integration require separate bounded increments.
- VS Code offers New local run, Resume run, and Open run directory against the same storage and rules, with no manually started service. Bundled helper integration remains a technical proposal.

## Runs and results

Run creation includes all cases. Run selection is the lowest priority. Reopening uses the saved source and results independently of the checkout.

- Retain full source snapshots, paths, surrounding instructions, and case/step ranges. Edits/moves/deletions must not destroy historical readability.
- Each run retains its starting catalog and owns its working Markdown and annotations independently.
- Each case has at most one current annotation: passed, failed, skipped, blocked, or not run. Untouched cases have no record; resetting to not run retains a record and its revision.
- Optional details are arbitrary JSON and do not determine status. Explicit overwrite replaces status and all details; omitted details clear old details.
- First write creates revision 1. Overwrite requires the current per-result revision and increments it on success. Conflicts leave state unchanged. Keep only the latest result/number; attempts, history, and audit logs are deferred.
- Runs start open and can close with unexecuted cases. Closed snapshots/results are immutable. Resetting to not run is allowed only while open; reopening remains deferred.

The CLI records results by case ID only. Every result reports its execution version as unknown: storing the run's commit does not prove which wording was tested. Callers cannot supply a tested-version claim in this increment. Explicit manual tested-version references and freshness calculations follow with editing. Closing an already closed run is rejected without changing its original closure time.

### Local attribution

- Keep the current annotation's last writer and write timestamp, including comment edits and resets. Attribution distinguishes humans, automation, and agents. Author history is deferred.
- Standalone outcomes also record how the check was executed. CLI outcome writes require an explicit manual, agent, or automation source. The standalone viewer records manual on a new or changed outcome, preserves the source on comment edits, and clears it on reset.
- Configure local qar identity once; new result writes require it and attach it automatically, without a per-run executor selector. Reads/exports remain available without identity. Setup may offer to copy Git name/email; preserve explicit qar settings. Personal settings and credentials stay outside repository configuration.
- Snapshot identity at write time; later configuration changes must not rename existing annotations. Local attribution is self-declared. Git name/email are hints, never proof of identity, permission, or grounds to merge actors automatically.
- The browser uses the qar process identity. A future VS Code extension would manage its own helper process.
- Archive export preserves original attribution. Legacy results retain unknown authorship.

Future scope includes a case's history across recent runs, without requiring general cross-run reporting. This uses each run's retained current result and snapshot, not a history of overwritten results within a run. ID-reuse and case-version context must remain visible rather than implying semantic continuity.

The annotated checklist displays each Markdown file in source order, including prose and nested steps. A gutter beside each identified case row shows its status and editable comment. Passing takes one click. An unexecuted row displays “Not run”. UI and CLI writes update the same run, with live updates over WebSockets.

The viewer is a workspace with a file chooser and one active document. Markdown remains continuous, with case ID/status on the left and one-line comments on the right. Document bodies load on selection; a compact result bar provides the overview. Column borders resize, IDs default to hidden, and metadata hover/focus highlights matching cells without altering Markdown. Offline exports remain read-only snapshots. The localhost UI records results/comments in the run directory, with live updates and manual refresh as a fallback; source editing remains future scope.

Agents use CLI result commands, not direct archive edits. Browser refreshes fetch only the active document's results and aggregate run-wide status counts; they never fetch other documents' result details. Result changes do not reload Markdown. Reconnect recovery follows the same scope. Clean rows update automatically. A changed row with an unsaved draft keeps its original baseline and requires Review before replacement. Closure disables writes without discarding drafts. Reconnects resynchronize current state rather than replaying an event history. Replacing a local run directory during execution remains unsupported; reload the workspace after deliberate artifact replacement.

Unexecuted rows show pass/fail shortcuts and an icon-only dropdown for skipped and blocked. Selecting an executed status replaces those controls with a colored status label and dropdown containing all statuses, including Not run. Resetting restores the shortcuts, keeps the comment/details, and increments the revision. Status changes save immediately. Comments save on losing focus, using the selected status; a comment without a status remains a draft. Status changes and comment saves replace existing results using their observed revision. A small ✕ discards the unsaved draft. Conflicts or uncertain delivery preserve drafts and require reviewing the latest result before another replacement. Unsaved drafts block file switching/refresh until saved or discarded. Comment edits preserve other object fields; opaque non-string/non-object details remain unchanged and cannot be edited through the comment input. Closed runs are read-only. These submissions still report execution version unknown.

## Source editing from runs — future

Executors edit the Markdown directly in the annotated checklist. Each run retains its immutable starting snapshot and owns its working documents. Saved run edits are immediately visible and executable in that open run. Validation shows problems inline and preserves drafts. Incoming Git snapshots require complete catalog validation. Missing/duplicate IDs never discard existing annotations or cause qar to guess attachment by position or wording; whether invalid text can be saved, which parts remain executable, and how unresolved annotations are displayed require explicit draft/save design. Git publication controls default source selection for future runs, not the contents of an existing run.

Status and comment remain tied to the case ID across edits and moves. Once manual tested-version tracking exists, compare instruction text on the identified opening checkbox row with the version tested: wording changes preserve the result but flag it for recheck; moving the row or changing surrounding prose/nested steps preserves freshness. Until that increment, execution version stays unknown; commit IDs, publication, or a result's presence must not be presented as freshness proof.

Deleting a case leaves its last text and annotations visible under Deleted cases. Closing freezes the working documents and annotations together.

Show pending/unpublished run changes relative to the current patch base and provide Review changes / Download patch. Initially that base is the immutable starting commit; patches contain only managed Markdown changes, including prose. Users apply and publish through their normal Git workflow. Closing freezes working documents and annotations together; review and patch download remain available afterward. Publishing outside qar does not automatically advance a run's base or clear its pending diff.

Later, an explicit Bring in repository changes action resolves and completely validates another Git snapshot. Three-way merge the current patch base, working documents, and incoming snapshot. Conflicts require explicit resolution. Application must recheck the expected working state and openness under coordinated locking, preserving concurrent annotations. Advance the patch base only after successful integration; retain the original starting commit. Subsequent patches compare the new base with working documents, so identical changes already published disappear from the pending diff after integration. Publication alone does not make results stale when instruction wording is unchanged. Source editing, tested-version tracking, and upstream merging each require bounded approval before implementation.
