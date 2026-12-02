# ID allocation

Use a temporary initialized Git checkout with its own `cases/` directory. Keep sample invalid Markdown out of this managed catalog. `qar fix` changes working files only; review the diff before committing. The [CLI reference](../../docs/cli.md#id-allocation) owns option and response details.

## Standalone checks

- [ ] Assign IDs to missing comments and `<!-- test -->` placeholders with `qar fix --offline`.
  - [ ] Keep existing IDs, nested steps, unrelated prose, UTF-8, and line endings unchanged.
  - [ ] Run fix again and confirm there are no further edits or allocated numbers.
- [ ] Set `allocation_mode = "offline"` in root configuration and run fix without a mode flag.
  - [ ] Override with `--online` and confirm it requires an explicit service project for new IDs.
- [ ] Reject duplicate IDs or malformed metadata before consuming numbers or editing sources.
- [ ] Seed above working IDs, any unreconciled legacy seed, and previously allocated numbers.
  - [ ] Remove a previously assigned case and confirm the next allocation does not recycle its number.
- [ ] Preserve a concurrent source edit detected after allocation and leave the consumed numbers as gaps.
- [ ] Share the allocation lock and offline counter across linked worktrees of one clone.

## Local service checks

Start the localhost PostgreSQL service and register the temporary repository. Do not use an unrelated project's UUID.

- [ ] Allocate online using the registered project and assign missing IDs to the working catalog.
  - [ ] Confirm source Git refs and run/catalog snapshots remain unchanged.
- [ ] Serialize concurrent allocation requests into disjoint ranges for the same project.
- [ ] Reject allocation against a project belonging to a different local Git repository.
- [ ] Keep service failure explicit without silently falling back to offline numbering.
