# qar release catalog

Use the [disposable lab](setup.md) to record results with a trusted qar and exercise a separate candidate. Run the smoke path on native Windows and Linux with the packaged executable. See the [release test plan](../docs/local-testing.md) for broader coverage.

## Release smoke

1. [Initialize](cli/initialization.md) and [configure an isolated identity](cli/identity.md).
2. [Validate the fixture](cli/validation.md#selection-and-completeness) and [allocate missing IDs](cli/allocation.md#assign-and-repeat).
3. [Run the unpacked executable](cli/installation.md) and [create from saved working files](runs/creation.md).
4. [Install the candidate VSIX](editor/installation.md), [start a run in VS Code](editor/lifecycle.md#start-and-select), and [record from a case row](editor/results.md#record-and-edit) or [the native Testing view](editor/testing.md). Use a CLI writer to [check live refresh](editor/results.md#cli-collaboration). For CLI-only testing, use the [result revision checks](runs/model.md).
5. [Close and export the run](runs/portability.md). Inspect the JSON outside the checkout.

Use fresh candidates whenever earlier steps would change the starting state. Outermost checkboxes are cases. Nested checkboxes are steps. Preserve assigned IDs and allocate new ones with [qar fix](../docs/development.md#assigning-case-ids).
