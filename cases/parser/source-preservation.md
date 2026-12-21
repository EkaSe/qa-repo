# Inspect saved source and diagnostic ranges

Use the [lab checkout](../setup.md). Diagnostic ranges are byte offsets in the exact input file. Decode each range as UTF-8, excluding the end offset.

```markdown
Introduction 🦀

- [ ] Login <!-- test id=1 -->

  Keep **this** paragraph.

  - [x] Enter café
- [ ] Logout <!-- test id=2 -->
```

- [ ] Include continuation content and nested steps in a case source range <!-- test id=34 -->
  - [ ] Run `cargo test --locked --test checklist complete_item_ranges_preserve_comments_continuations_and_nested_steps`. Inspect the fixture to confirm the range contains the opening marker, identity comment, continuation paragraph and nested step.

- [ ] Point missing-ID diagnostics at the relevant checkbox or placeholder <!-- test id=35 -->
  - [ ] In an uncommitted copy of the sample, delete Login's comment and replace Logout's with `<!-- test -->`. Run `q validate --mode publish --format json`. Slice each `location.byte_range` from the exact input.
  - [ ] Expect `[ ]` for Login and the placeholder comment for Logout. No missing-ID diagnostic belongs to the nested step.

- [ ] Return valid UTF-8 byte ranges around multibyte text <!-- test id=36 -->
  - [ ] Commit a variant using `* [ ] Open café` and `+ [ ] Close 日本語 ✅` with the corresponding assigned comments. Preserve the Unicode introduction and remove both IDs. Run `q validate --mode publish --format json`.
  - [ ] Decode both diagnostic ranges against the original UTF-8 file. Both slices equal the checkbox marker, and their starting byte offsets include the multibyte text ahead of them.

- [ ] Preserve the structure and exact committed CRLF bytes <!-- test id=37 -->
  - [ ] Remove Login's ID, then commit the sample as LF and again as CRLF. Disable Git EOL conversion, for example with `cases/a.md -text` in the disposable root `.gitattributes`. Use `q validate --revision REV --mode publish --format json` on each revision.
  - [ ] Expect the same diagnostic line and column and different byte offsets. Compare the raw blobs with the fixture bytes using Git and confirm the ranges from the reports still point to the same marker.

- [ ] Preserve source and locations across repeated validation <!-- test id=38 -->
  - [ ] Use the unassigned variant from the diagnostic-range check. Run `q validate --mode publish --format json` twice. Verify the parsed reports are equal and that the file hash is unchanged.
