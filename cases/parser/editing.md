# ID source editing

Call `qar::assign_ids` with the exact source string and `AssignId` requests. Case indexes refer to `parse_document(source).cases`; steps are excluded from these indexes. This API returns a new string and never writes files. See the [catalog instructions](../README.md).

## Missing metadata and placeholders

```markdown
# Notes

- [ ] Login <!-- test -->
  - [ ] Enter credentials
- [x] Logout
- [ ] Existing <!-- test id=9 -->
```

- [ ] Insert supplied IDs without changing unrelated Markdown <!-- test id=24 -->
  - [ ] Assign ID `105` to case index 1 and ID `104` to case index 0, in that order.
  - [ ] Verify Login has an assigned comment with ID `104` and Logout has an appended comment with ID `105`.
  - [ ] Verify the heading, blank lines, step, checked state, and existing ID `9` are unchanged byte for byte.

## Whitespace and line endings

- [ ] Preserve Markdown hard breaks and placeholder formatting <!-- test id=25 -->
  - [ ] Assign an ID to a case opening line ending in two spaces; verify the spaces stay at the end after the inserted comment.
  - [ ] Repeat using a terminal backslash hard break.
  - [ ] Assign an ID to a placeholder containing tabs; verify existing whitespace remains intact.

- [ ] Preserve Unicode, CRLF, and absent final newline <!-- test id=26 -->
  - [ ] Assign IDs in inputs containing accented text, Japanese text, and emoji.
  - [ ] Verify original CRLF bytes remain CRLF and an absent final newline is not added.

## Rejection behavior

- [ ] Reject conflicting requests without changing the input <!-- test id=27 -->
  - [ ] Attempt to overwrite an existing ID or target one case twice.
  - [ ] Attempt an invalid ID, a nonexistent case index, or an ID already used by another case.
  - [ ] Verify an error is returned and the original source is unchanged.

- [ ] Refuse editing when source diagnostics exist <!-- test id=28 -->
  - [ ] Supply source with malformed or misplaced metadata and request an ID assignment.
  - [ ] Verify the error includes source diagnostics rather than returning edited Markdown.

The caller remains responsible for project-wide ID reservation and checking repository versions before file writes. These checks do not claim concurrency or publication guarantees.
