# Inspect the editor's CLI reads

Use the [shared lab fixture](../setup.md#prepare-the-shared-fixture). These checks exercise the contracts used by VS Code from an ordinary shell.

- [ ] Return compact run rows with details only for requested IDs. <!-- test id=98 -->
  - [ ] Create a run. Record cases 1 and 2 with different outcomes and comments. Reset case 2 at its observed revision and leave case 3 untouched.
  - [ ] Run `'["1"]' | & $bin run view "$run" --format json` in PowerShell, or `printf '%s\n' '["1"]' | q run view "$run" --format json` on Linux. Invoke the executable directly for piped input in PowerShell.
  - [ ] Expect all three members and one completed case in the summary. Case 1 includes details and attribution. Case 2 has `status: "not_run"`, `revision: "2"` and `execution_source: null`, with no details or attribution in its compact result. Case 3 has a null result.
  - [ ] Repeat with `[]`. Both saved records now have compact results. Member order and counts stay the same as the first read.

- [ ] Parse unsaved text against the rest of the catalog without writing it. <!-- test id=99 -->
  - [ ] Run `q catalog index` and copy `result.repository_root` and `result.managed_directory` into a lab JSON file. Add a `files` object with one key `a.md` and value `"# Draft\n\n- [ ] Unsaved row <!-- test id=3 -->\n"`. Copy the index paths exactly, including any Windows path prefix.
  - [ ] On PowerShell 7, run `Get-Content -Raw -LiteralPath "$lab/overlay.json" | & $bin catalog index --overlays`. On Linux, run `q catalog index --overlays < "$lab/overlay.json"`.
  - [ ] Expect the row in `a.md` at zero-based line 2, column 2, with duplicate identity in both documents because the saved file under `notes/` also uses ID 3. Run the normal index again and compare it with the original. The saved files and their fingerprints are unchanged.
  - [ ] Substitute a nonexistent path key and expect exit 2 with no partial index. Restore the key, change the payload's managed directory, and expect `catalog_moved`.
