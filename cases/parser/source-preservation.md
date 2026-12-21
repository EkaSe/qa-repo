# Inspect saved source and diagnostic ranges

Use the [lab checkout](../setup.md). For a range check, commit the sample, create a candidate run and inspect `manifest.cases` and `manifest.documents` with `q local run show "$run" --format json`. A saved case range is `[source_start, source_end)` in the raw `documents/HASH.md` file. Use a hex editor or read that byte span and decode as UTF-8. PowerShell supports `[Text.Encoding]::UTF8.GetString($bytes, $start, ($end - $start))`. On Linux use `dd if="$blob" bs=1 skip="$start" count="$((end-start))" status=none`.

```markdown
Introduction 🦀

- [ ] Login <!-- test id=1 -->

  Keep **this** paragraph.

  - [x] Enter café
- [ ] Logout <!-- test id=2 -->
```

- [ ] Include continuation content and nested steps in a case source range <!-- test id=34 -->
  - [ ] Inspect the byte slice for Login. It begins at its list marker and ends immediately before Logout. It contains the identity comment, blank lines, continuation paragraph and nested step. The introduction remains in the full blob.

- [ ] Point missing-ID diagnostics at the relevant checkbox or placeholder <!-- test id=35 -->
  - [ ] In an uncommitted copy of the sample, delete Login's comment and replace Logout's with `<!-- test -->`. Run `q validate --mode publish --format json`. Slice each `location.byte_range` from the exact input.
  - [ ] Expect `[ ]` for Login and the placeholder comment for Logout. No missing-ID diagnostic belongs to the nested step.

- [ ] Return valid UTF-8 byte ranges around multibyte text <!-- test id=36 -->
  - [ ] Commit a variant using `* [ ] Open café` and `+ [ ] Close 日本語 ✅` with the corresponding assigned comments. Preserve the Unicode introduction and child step indentation.
  - [ ] Confirm both saved case ranges decode and reproduce their opening rows and IDs exactly. In the first range, the byte offset accounts for the multibyte emoji preceding it.

- [ ] Preserve the structure and exact committed CRLF bytes <!-- test id=37 -->
  - [ ] Commit the sample as LF, then CRLF (disable Git EOL conversion, for example with `cases/a.md -text` in the disposable root `.gitattributes`). Create runs for both revisions.
  - [ ] Expect the same IDs and case membership. Read each saved range against its own blob. Compare each blob with its corresponding fixture bytes and confirm the nested step stays inside Login.

- [ ] Preserve source and locations across repeated validation <!-- test id=38 -->
  - [ ] Use the unassigned variant from the diagnostic-range check. Run `q validate --mode publish --format json` twice. Verify the parsed reports are equal and that the file hash is unchanged.
