# Manage runs in VS Code

Open the [shared lab fixture in VS Code](../setup.md#open-the-lab-in-vs-code). Use **Testing → qar Run** and compare the selected run with `q run list --format json`. Begin each case with a fresh fixture or independent run.

## Start and select

- [ ] Start and activate a run from saved managed files. <!-- test id=102 -->
  - [ ] With Auto Save off, change case 1's wording in `a.md` and leave it unsaved. Run **qar: Start Run...**. Expect an instruction to save managed files and `qar.toml`. The run list stays unchanged.
  - [ ] Save the edit, run the command again, and enter a name. The new run is active with 0/3 executed. Check that the CLI reports the new label and that Git shows the edit is uncommitted.

- [ ] Select and deactivate runs without disrupting the editor. <!-- test id=103 -->
  - [ ] Create two runs with the same name but different saved results. Put the cursor in `a.md` and note the selection and open tabs. Use **qar: Select Run** to distinguish the runs by UUID and progress and switch between them.
  - [ ] Verify the gutter and sidebar reflect the selected run. Use **qar: Deactivate Run**. Run annotations disappear, while the tabs and cursor remain in place. Select the earlier run and verify its saved results remain intact.

- [ ] Keep active runs independent across workspace folders. <!-- test id=104 -->
  - [ ] Add a second disposable Git checkout with the same fixture IDs to the lab workspace. Start a differently named run in each folder, with distinct results on case 1. Save the multi-root workspace outside both catalogs.
  - [ ] Switch focus between the folders' Markdown tabs. The sidebar follows the focused folder and each gutter shows that folder's result. Deactivate the run in one folder and confirm the other remains active.
  - [ ] Reactivate the first run and reload the saved workspace. Expect the prior selection for both folders and unchanged CLI results.

## Navigate and close

- [ ] Navigate to located outstanding cases across files. <!-- test id=105 -->
  - [ ] Record case 1 and leave cases 2 and 3 untouched. In **Testing**, open case 2 from the `a.md` file group and check the cursor lands on its checkbox.
  - [ ] Use **qar: Next Outstanding Case** and **qar: Previous Outstanding Case** to move between cases 2 and 3. Continue past the last outstanding case and check navigation wraps without visiting case 1.

- [ ] Close a run only after editor confirmation. <!-- test id=106 -->
  - [ ] On an open run with cases still outstanding, invoke **qar: Close Run...** and cancel. Check the CLI still lists it as open.
  - [ ] Confirm closure on the next attempt. The sidebar shows Closed with the same counts and result annotations. Result actions are unavailable. Select the closed run again and verify the CLI shows the same closure timestamp.
