# Review recent local case history

Use one [disposable checkout](../setup.md#open-the-lab-in-vs-code). Compare the editor's history with `q run list --state closed --format json` and `q run cases RUN --id 1 --format json`.

- [ ] Show the final result from each matching recent closed run. <!-- test id=121 -->
  - [ ] Create and name a run. Record Passed for case 1, overwrite it with Failed and a comment, then close it. Move case 1 to the second checklist and create another named run. Close it with case 1 untouched.
  - [ ] Create a third run and leave it open. Put the cursor on case 1 and choose **Recent case history → Load recent history**. Expect the two closed runs newest first, with their closure dates. The first run's expanded entry shows only the final Failed result and comment. The other shows Not Run. Hover the entries to compare their original paths.
  - [ ] Select one of the closed runs and load history again. Its own entry is excluded. Move the cursor to case 2 and verify case 1's history does not appear there.
