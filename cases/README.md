# qar release catalog

Use the [dogfooding setup](setup.md) to record results with a trusted qar and exercise a separate candidate in disposable directories. Run the smoke path on native Windows and Linux with the packaged executable. Follow the [release test plan](../docs/local-testing.md) for broader verification and performance measurements.

## Release smoke

Start with a fresh lab. The setup page supplies the commands and the three-case sample catalog. Use fresh candidate runs where the linked cases call for an untouched result.

1. [Initialize from a nested directory](cli/initialization.md) and [copy synthetic Git identity](cli/identity.md) into an isolated user file.
2. [Distinguish draft from publish](cli/validation.md#selection-and-completeness) and [allocate missing IDs](cli/allocation.md#assign-and-repeat). Commit the resulting sample fixture.
3. [Run the unpacked executable](cli/installation.md) with its embedded viewer assets.
4. [Create from the configured branch](runs/creation.md#default-and-overrides) while working files are dirty. [Save an outcome and comment](runs/browser-results.md#save-and-resume) and reopen after helper restart.
5. In a fresh run, [observe a CLI result in both viewers](runs/live-updates.md#concurrent-execution), then [close while both are open](runs/live-updates.md#reconnect-and-close).
6. [Open a portable copy and static HTML snapshot](runs/portability.md#transfer-and-offline-inspection) after stopping the helper and making the repository unavailable.

## Regression areas

- **Setup and authoring** · [Installation](cli/installation.md), [initialization](cli/initialization.md), [identity](cli/identity.md), [validation](cli/validation.md), [allocation](cli/allocation.md)
- **Markdown and catalog** · [Discovery](parser/discovery.md), [metadata](parser/identity.md), [ranges](parser/source-preservation.md), [byte-preserving edits](parser/editing.md), [managed scope](catalog/loading.md), [Git reads](catalog/git-reading.md)
- **Run workflow** · [Source selection](runs/creation.md), [listing and opening](runs/lifecycle.md), [result revisions and closure](runs/model.md)
- **Browser and collaboration** · [Navigation and layout](runs/viewer.md), [result editing](runs/browser-results.md), [live updates](runs/live-updates.md), [competing writes](runs/contention.md), [provenance](runs/provenance.md)
- **Transfer and recovery** · [Portable and HTML exports](runs/portability.md), [recovery and compatibility](runs/recovery.md), [large catalogs](runs/scale.md)

Outermost checkboxes are independently recorded cases. Nested checkboxes are execution steps. Read the nearby setup and examples before running a case. Use a fresh fixture whenever prior results or mutations affect the starting state.

Preserve assigned IDs. Historical IDs 42–46 belong to the shared-execution catalog. Add new cases as unassigned drafts and use the explicit [ID allocation workflow](../docs/development.md#assigning-case-ids) before committing. Keep invalid samples fenced and generated inputs outside this catalog. Validate the entire directory with `qar validate --mode publish` and the committed snapshot with `qar validate --mode publish --revision HEAD`.
