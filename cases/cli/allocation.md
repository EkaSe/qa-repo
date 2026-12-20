# ID allocation

Use a temporary initialized Git checkout with its own `cases/` directory. Keep sample invalid Markdown out of this managed catalog. `qar fix` changes working files only; review the diff before committing. The [CLI reference](../../docs/cli.md#id-allocation) owns option and response details.

## Standalone checks

- [ ] Assign IDs to missing comments and `<!-- test -->` placeholders with `qar fix --offline`.
  - [ ] Keep existing IDs, nested steps, unrelated prose, UTF-8, and line endings unchanged.
  - [ ] Run fix again and confirm there are no further edits or allocated numbers.
- [ ] Run fix without a mode flag.
  - [ ] Confirm that a legacy online setting requires an explicit `--offline` override.
- [ ] Reject duplicate IDs or malformed metadata before consuming numbers or editing sources.
- [ ] Seed above working IDs, any unreconciled legacy seed, and previously allocated numbers.
  - [ ] Remove a previously assigned case and confirm the next allocation does not recycle its number.
- [ ] Preserve a concurrent source edit detected after allocation and leave the consumed numbers as gaps.
- [ ] Share the allocation lock and offline counter across linked worktrees of one clone.
