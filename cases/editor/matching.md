# Match a run against changing Markdown

Use the [VS Code lab](../setup.md#open-the-lab-in-vs-code) with a fresh run for each case. Keep Auto Save off. Check saved member labels, paths, and result revisions with `q run cases "$run" --format json`.

- [ ] Follow the same ID across saved moves and wording edits. <!-- test id=107 -->
  - [ ] Record Passed for case 1. Move its row and nested steps to `notes/b café.md`, edit the opening wording, and save both files with one occurrence of ID 1.
  - [ ] The Passed gutter moves to the new row. In **Testing**, case 1 moves to the new file group and opens its current checkbox. The CLI still shows the original label, `a.md`, and the same result revision.

- [ ] Exclude a new ID from an existing run. <!-- test id=108 -->
  - [ ] Add and save a new row with unique ID 4. Expect **Outside run** in the row's hover. A result command on that row cannot write. Progress stays at the original denominator of three.
  - [ ] Start a new run and check that case 4 is included there.

- [ ] Keep a removed member available as an orphan. <!-- test id=109 -->
  - [ ] Record Failed for case 1. Remove its row and nested steps from the editor and save. Under **Orphaned**, expect its saved label, ID, Failed status and original path. It still counts as executed.
  - [ ] Restore the saved row with the original ID. The orphan entry disappears, and the same Failed result returns to the restored checkbox. The CLI revision stays the same.

- [ ] Show draft positions and detect a cross-file duplicate before saving. <!-- test id=110 -->
  - [ ] Insert a heading above case 1 in an existing managed file without saving. Its annotation follows the new line. Check that the tab stays dirty and the saved file hash is unchanged.
  - [ ] In that same unsaved buffer, change case 2's ID to 3 while leaving `notes/b café.md` unopened. Problems reports the duplicate, and qar refuses a result action on the ambiguous row. The CLI still reads the original saved catalog and run.
  - [ ] Undo the duplicate. Confirm the diagnostic clears and the original matching resumes at the draft positions.

- [ ] Require a moved ID to exist at the same path on disk and in the editor. <!-- test id=111 -->
  - [ ] Move untouched case 1 from `a.md` into the already saved `notes/b café.md` file using two unsaved buffers. The editor matches the new row by ID.
  - [ ] Attempt **qar: Quick Pass** on the moved row. Expect an instruction to save the case with a unique ID and resolve saved catalog errors. Inspect the run and confirm case 1 is untouched.
  - [ ] Save both files and retry. Expect Passed at revision `"1"` and the original path `a.md` in the run.

- [ ] Keep missing members unresolved while metadata can hide IDs. <!-- test id=112 -->
  - [ ] Corrupt case 1's identity comment to `<!-- test id= -->` and save. Problems reports malformed metadata. Case 1 appears under **Unresolved**, and a write on otherwise valid case 2 is refused while the error can hide identities.
  - [ ] Restore the comment and confirm both cases are operable again, with their original results intact.

- [ ] Validate without a run and allocate IDs only on explicit confirmation. <!-- test id=113 -->
  - [ ] With no active run, add an unassigned case to an existing managed file and save. Run **qar: Validate Catalog**. Problems identifies the missing ID, the source stays unchanged, and the run list is unchanged.
  - [ ] Make an unsaved edit and attempt **qar: Assign Missing IDs...**. It asks you to save first. Save, invoke again, and cancel confirmation. The ID is still missing.
  - [ ] Confirm assignment. Expect a single added ID above the fixture IDs, unchanged existing IDs, and the missing-ID diagnostic to clear. A repeated assignment reports zero changes.
