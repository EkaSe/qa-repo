# Record and review results in VS Code

Use the [VS Code lab](../setup.md#open-the-lab-in-vs-code). Activate a fresh run and keep its UUID as `$run`. Read a result with `q run cases "$run" --id ID --format json`. Run mixed-writer steps from the separate CLI profile.

## Record and edit

- [ ] Record a first outcome from the intended checkbox row. <!-- test id=114 -->
  - [ ] Click **✓ Pass** above case 1. Expect Passed, revision `"1"`, the human writer, and source `manual`. The native gutter and progress update.
  - [ ] With the cursor on case 1, click **✗ Fail** above case 2. Check that case 2 receives its own Failed result and retains its checked Markdown marker. Both CodeLens actions disappear on executed rows.
  - [ ] Attempt another first write on case 2 and a first write on a nested step. Expect both to be rejected, with the original records and saved Markdown unchanged.

- [ ] Edit and clear a comment while preserving outcome evidence. <!-- test id=115 -->
  - [ ] As the CLI writer, record case 1 Failed with source `automation` and details `{"comment":"From CLI","evidence":["check.log"]}`. Wait until its outcome appears in VS Code.
  - [ ] Place the cursor on case 1 and use **Edit Comment…** in **Testing → qar Run**. Replace the saved text and press Enter. The sidebar and identity-comment hover show the updated comment and human writer. The CLI shows revision `"2"`, Failed, the original source, and the same evidence array.
  - [ ] Reopen the comment, empty the input and press Enter. Expect revision `"3"`, the comment field removed, and the remaining details and source intact.

- [ ] Change or reset an outcome while keeping its details. <!-- test id=116 -->
  - [ ] As the CLI writer, record case 1 Failed using source `automation` and details `{"comment":"Previous attempt","evidence":["check.log"]}`.
  - [ ] In VS Code, choose Passed using **qar: Change Outcome...**. Expect revision `"2"`, human attribution, and source `manual`, with identical details.
  - [ ] Choose **Reset to Not Run**. Confirm revision `"3"`, source null and identical details. Progress returns to 0/3. **qar: Quick Pass** refuses a first write on that reset record.

## CLI collaboration

- [ ] Refresh the active editor after CLI outcomes and closure. <!-- test id=117 -->
  - [ ] Keep `a.md` visible. Run `q result record "$run" 3 --status passed --execution-source automation`. The sidebar count and case 3's native Testing status change without invoking **qar: Refresh Run**. Open case 3 from its file group in Testing.
  - [ ] From the CLI, overwrite case 3 as Failed using its observed revision. Check the native status and gutter, identity-comment hover, and current-case sidebar update without changing editor text.
  - [ ] Close the run from the CLI. The sidebar shows Closed and the saved outcome remains visible. Confirm no further result edit is available.

- [ ] Keep a stale editor comment draft for explicit review. <!-- test id=118 -->
  - [ ] Seed case 1 with a revision `"1"` result and comment. Open **qar: Edit Comment...** and type a different comment without submitting.
  - [ ] In the second terminal, run `q result comment "$run" 1 --expected-revision 1 --comment "Updated by CLI"`. Submit the editor draft. Check that the conflict leaves revision `"2"` with the CLI comment.
  - [ ] Verify the sidebar shows the saved CLI comment. Reopen the editor command. The prompt shows the new revision and restores the draft in the input. Submit it deliberately. Expect revision `"3"` with the draft text and the same outcome and execution source.

- [ ] Preserve the closed state when closure wins during an edit. <!-- test id=119 -->
  - [ ] Open a comment editor on an executed case and type a new comment. In the CLI, close the same run before submitting the editor edit.
  - [ ] Submit the edit. The original record and closure timestamp stay intact, and the editor reports that the comment was not saved. Choose **Copy Draft** and check the text in a disposable scratch buffer.
