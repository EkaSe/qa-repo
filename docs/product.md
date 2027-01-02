# Product and workflows

qar lets people, automated tests, and AI agents record outcomes against the same local checklist. Authors maintain ordinary Markdown in Git. A run captures **which cases belong to the session** and keeps their results as the checklist evolves.

This document describes the standalone workflow. Working-tree creation, SQLite execution and closed-run JSON export are available through the [CLI](cli.md#standalone-execution). The [roadmap](roadmap.md) tracks the editor, static report and history work.

## Repository and cases

Use `qar init` to configure the managed directory. Write checklists in your editor, validate drafts, and use `qar fix` explicitly to assign missing IDs. Review and commit changes through the usual Git workflow. See the [Markdown format](markdown-format.md) for case and step syntax.

## Local run workflow

1. **Start** a named or unnamed run from the current working tree, including saved uncommitted changes. Validate the entire managed catalog. Every case needs a unique assigned ID. Show actionable errors before creating a run. Creation and closure require no commit, branch selection, or network access.
2. **Capture initial membership.** Include every case with its ID, one-line label from the opening checkbox line, and original managed-relative path. Exclude checkbox syntax and identity metadata from the label. The run has a UUID and creation time. Names may repeat. Membership changes require explicit inclusion or exclusion while the run is open.
3. **Execute** against the current files. Record results through VS Code or the CLI. Agents read current instructions from the workspace and submit results through qar. The saved label helps identify a case when its instructions are unavailable.
4. **Resume** by choosing a run from a list showing name, creation date, progress, and open or closed state. Resuming preserves membership and results across repository changes.
5. **Close** even with unexecuted or orphaned cases and uncommitted edits. Permanently remove excluded cases and their results from this run, then freeze included membership, labels, paths, results, and closure time. A second close fails and preserves the original timestamp.

Each run has one optional Git commit reference, initialized from the observed HEAD when available. Explicitly binding or updating to a clean current HEAD replaces this reference. Older runs can have no commit. The reference is advisory and does not establish which instructions were executed. QAR creates no Git commits and never changes membership or results when binding.

## VS Code execution

VS Code is the primary interactive interface. Activate one run per workspace folder. Switching or deactivating a run changes the annotations while preserving editor tabs and cursor positions. Edit and save the original Markdown as usual. Git handles review and publication.

In a local desktop workspace, use **qar: Start Run**, **qar: Select Run**, and **qar: Close Run** for each checkout folder. The **qar** view below Test Explorer follows the focused folder. It starts collapsed in a new workspace, and VS Code remembers the chosen view state. Browse cases by file in Test Explorer, or use **qar: Next Outstanding Case** and **qar: Previous Outstanding Case**. The gutter and sidebar refresh as CLI writers record results or close a run. [Editor setup](development.md#install-the-vs-code-extension)

If you clear VS Code’s Test Results, use **qar: Refresh Run** to restore the saved gutter statuses for the selected run.

With the cursor on a case row, **qar: Quick Pass** records Passed and **qar: Record Result...** offers all four outcomes. Both require an untouched case and an open run, and record the execution source as manual. An explicit reset counts as an existing result. A conflicting write or run closure refreshes the editor and preserves the saved state. Recording leaves the Markdown checkbox as written.

Use **qar: Edit Comment...** to edit or clear a saved single-line comment. Use **qar: Change Outcome...** to replace an outcome or reset to Not Run. An outcome change records a manual execution and keeps the saved details. A reset keeps the details and clears the execution source. Hover on the highlighted test identity comment for the result, execution source, last writer and **Case actions…** menu. On a conflict, the saved result stays intact and the draft remains available for review during the editor session.

Unsaved edits in existing managed files participate in gutter matching and Problems diagnostics. A write requires the same unique ID in the saved file and the current editor index. Save newly assigned or moved IDs before recording against them. **qar: Assign Missing IDs** runs the existing allocator explicitly after you save the managed files. Use **qar: Validate Catalog** to check the catalog without activating a run.

Use **Include in Run** from the identity comment's suggested actions or the qar view. A new member needs a unique saved ID; unrelated missing IDs or duplicates do not block inclusion. Unreadable files and malformed metadata that could hide the target ID still block it. **Exclude from Run** removes the selected case from progress and disables result writes. Its result and comment remain available for re-inclusion while the run is open. The sidebar lists excluded cases for restoration, including those absent from the workspace. Closing permanently discards these excluded records from the run, its history and export. Source files are unaffected. **Assign ID to this case** allocates only the selected case after saving managed files. A copied case with a duplicate ID offers **Assign a new ID to this copy**, replacing only its ID and leaving the original and its result intact. The explicit bulk allocation command remains available.

**Close Run** and **Close and Export** warn about a missing commit binding, changed HEAD, uncommitted files and unsaved editor buffers. Users can bind/update to a clean current commit, cancel to resolve changes in Git, or explicitly close anyway. The confirmation shows the local database location and warns about excluded cases only when any exist. These warnings do not prevent closure.

The qar view's filter lists all cases, automated results, manual results, agent results, or cases outside the run. Execution filters use the latest outcome's execution source. They describe recorded executions. Not Included covers both excluded members and saved cases added since creation. Filtering changes the displayed list and leaves run membership intact.

| Workspace observation | Active run behavior |
| --- | --- |
| Unique member ID, including after a move or wording edit | Show the saved result beside its current row. Keep the original label and path. |
| Unique ID outside the run | Mark **Outside run** and exclude it from execution and progress. |
| Missing or duplicate ID | Show a diagnostic and disable ambiguous actions. Preserve saved annotations. |
| Member absent after a complete workspace scan | List under **Orphaned** with its saved label, original path, and result. Keep it in the progress denominator. |

An orphan is relative to the workspace being viewed. A branch switch can make it visible again. Matching uses the ID alone. qar does not compare text, infer freshness, or establish which wording was executed. Manual label editing is deferred.

### Case details in VS Code

The **qar case** view follows the case under the editor cursor when its ID is unique. It shows recent history, execution attributes, and any linked automated tests. With a selected run, it also shows the current result and available run actions. Both views start in Testing. To put **qar case** beside the editor, use VS Code's **View: Move View** command and choose **New Secondary Side Bar Entry**.

### Catalog browsing without an active run

The qar view lists the focused workspace folder's catalog cases by file. Select a case to open its Markdown row. Cases with missing or duplicate IDs remain navigable by location. With no focused folder in a multi-folder workspace, the view groups available catalogs by workspace folder.

Use **Filter Cases…** to hide any combination of automated, agent-executed, and manual cases in the collapsible **All cases** list. The list shows which types are hidden. A case belongs to each enabled execution attribute, and cases with neither attribute count as manual. Drafts with unresolved IDs stay visible. The filter applies to the case list and is remembered separately for each workspace folder during the session.

The no-run catalog has no result-recording CodeLens actions or case-row run actions. Browsing requires no run.

QAR highlights the identity comment or checkbox of each case in managed Markdown. **Assign ID to this case** and **Assign a new ID to this copy** are available on the affected cases and use the same save and validation rules as during a run. Resolve duplicate IDs before assigning missing IDs.

For a case with a unique assigned ID, use **Load recent history** to see final outcomes and comments from recent closed runs. QAR includes both local runs and [shared archives](#shared-run-history) when configured. QAR shows an empty state when those runs have no matching case.

## Runs and results

- Keep one current annotation per member. Outcomes are passed, failed, skipped, or blocked. Untouched cases have no record. Resetting to “Not run” retains a revisioned record.
- First write requires absence and creates revision 1. Replacement requires the observed revision and increments it. Explicit replacement replaces all details, including clearing omitted details. Editor comment changes preserve unrelated JSON fields.
- Refresh saved outcomes and progress when another client writes. Preserve drafts on conflicts or uncertain delivery and require review before replacement. If a changed case, run or catalog cancels submission, explicitly report that the result was not saved. Closure disables writes. Recording a result never changes the Markdown checkbox.

### Local attribution

Configure identity once outside the repository. Writes snapshot the latest writer and timestamp, including comment edits and resets. Local attribution is self-declared. Git name and email can seed settings. Reads and exports work without identity.

Execution source records how the current outcome was obtained. An agent performing an interactive check records `agent`. An agent running a deterministic test records `automation`. A human recording a manual outcome uses `manual`. Editing a comment updates the writer while preserving the execution source. Reset clears the source.

To record a completed automated suite, import its [JUnit XML report](cli.md#junit-xml-results) into the open local run. Each imported test carries its QAR case ID as a property. Tests without an ID are ignored. Existing results are preserved, and a conflict stops the import before any changes are saved.

### Case attributes

The case list marks **Automated** and **Agent-executed** cases with icons and labels. Expand **Execution attributes** for the selected case to see or change those attributes, including when no run is active. The first successfully saved outcome of each source sets its corresponding attribute. A case can have both. The attributes are local to the checkout and persist across runs, later manual outcomes, and result resets. Select an attribute to toggle it. A manual change takes precedence over subsequent reports until the user changes it again. Case attributes leave saved results and per-run execution source filters intact.

### Navigation to automated tests

An arrow beside the case ID in Markdown marks a linked automated test. Use **Go to Definition** on the ID to open the test or browse multiple matches with VS Code’s definition navigation. The **qar case** view also offers **Open Automated Test**, with a picker for multiple matches. Both work within the same repository without an active run. Links come from source discovery and are independent of execution attributes and history.

Install discovery providers for the frameworks used in the checkout. The optional **qar rust** VS Code extension finds test functions by their existing [`#[qar_test::qar_test(ID)]` annotations](../crates/qar-test/README.md). Navigation reads saved Rust source and works before the test has run.

## Archives and history

Export a closed run to one versioned JSON file. Users may commit it outside the managed catalog. The archive contains the full execution record, including orphaned members, and can be read without Git history or the original workspace. It preserves labels, not complete instructions. A future static HTML report can display the archived state.

In the qar view, select a closed run and choose **Export JSON…**, or use **Close and Export…** on an open run. The Save dialog suggests a filename based on the run title and falls back to the run UUID when the title has no usable filename text. Choose the destination in the dialog. Closure always saves to `.qar/runs.db`; it does not automatically create an archive or Git commit. Cancelling or failing export leaves the closed run available to export later. Closed runs remain selectable through **Select Run**.

The VS Code **qar** view shows the current case’s status and comment and can load its final results from recent closed runs in the local database. Each history entry includes the run label, original case path, date and outcome to help identify possible ID reuse. The case ID links the entries.

### Shared run history

- Set `archive_directory = "history"` in the root `qar.toml` and create the directory. Use a repository-relative path separate from the managed checklist directory. Commit the setting so the team uses the same location.
- After testing a release, close the run and explicitly export its JSON archive to the configured directory. When configured, the VS Code export dialog suggests that directory and still lets the user choose a different destination. Review the export before committing it because it can contain writer emails and result notes. Share it through the team's normal Git workflow.
- After a Git update, use **Load recent history** or **Refresh history** to see the shared results alongside local runs, even with no active run. Archive history is read-only and available without the author's `.qar/runs.db`.
- Identical copies of a run appear once. QAR reports conflicting UUIDs and omits those runs until the conflict is resolved. Unreadable or unsupported archives produce a warning while other history remains available.
