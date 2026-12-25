# Allocate case IDs

Use a fresh [lab checkout](../setup.md) per check. `fix` writes working files and uses the clone's Git common directory to store the allocation high-water mark. See the [allocation contract](../../docs/cli.md#id-allocation).

## Assign and repeat

- [ ] Allocate both kinds of missing ID and leave a second run of fix idle. <!-- test id=48 -->
  - [ ] Prepare the uncommitted draft fixture with assigned ID 1, an implicit blank in `a.md` and a placeholder in `notes/b café.md`. Run `q fix --format json`. Expect mode offline, two changed files, two assignments and range 2–3 in file/case order.
  - [ ] Inspect each file for the new comment on its case opening line. Verify the existing ID and steps. Run `q validate --mode publish`.
  - [ ] Save both hashes. Run fix again and expect `assigned: 0`, no changed files or allocation, and the same hashes.

- [ ] Honor the legacy online setting until offline is explicitly selected. <!-- test id=49 -->
  - [ ] In the initialized draft fixture add `allocation_mode = "online"` at the root of `qar.toml`. `q fix` exits 2 and suggests `--offline` without changing source. `q fix --offline` assigns the two missing IDs.

- [ ] Refuse duplicate IDs before editing or consuming numbers. <!-- test id=50 -->
  - [ ] Make both assigned cases in `a.md` use ID 1 and leave case 3 unassigned. Run `q fix`. Expect exit 2 with source locations and identical file hashes.
  - [ ] Remove the duplicate row and retry. The new ID is 2. Compare [malformed metadata rejection](../parser/editing.md#reject-invalid-input).

## High-water marks and recovery

- [ ] Continue above a pending legacy seed and previously allocated IDs. <!-- test id=51 -->
  - [ ] In a fresh initialized checkout commit a single assigned ID 90 and note the full commit hash. In its Git common directory only, save `qar-local.json` containing `{"version":1,"branch":"main","commit_id":"FULL_HASH"}` with that hash.
  - [ ] Replace the working case with an unassigned row and run `q fix --format json`. Expect ID 91. Delete that row, add an unassigned row and repeat. Expect ID 92.
  - [ ] Add an assigned working ID 100 alongside a new unassigned row. Expect the next allocation to start at 101.

- [ ] Preserve successful changes and consumed IDs after a partial file failure. <!-- test id=52 -->
  - [ ] In a fresh checkout with no cases or counter, create one unassigned case each in `a.md` and `b.md`. Mark `b.md` read-only (Windows `attrib +R cases\b.md`, Linux `chmod a-w cases/b.md`).
  - [ ] Run `q fix`. Expect exit 2 identifying `b.md`, ID 1 saved in `a.md` and the original bytes of `b.md`. The error indicates the allocated range remains consumed.
  - [ ] Restore write permission and rerun. `b.md` gets ID 3, and `a.md` keeps ID 1. Restore permissions before lab cleanup.

- [ ] Allocate distinct IDs across two linked worktrees of one clone. <!-- test id=53 -->
  - [ ] Commit one unassigned case in a fresh checkout. Run `git worktree add -b allocation-other "$lab/other"`.
  - [ ] Run `q fix --repo-root "$repo" --format json` and then `q fix --repo-root "$lab/other" --format json`. Expect ID 1 in the first worktree and ID 2 in the second.
