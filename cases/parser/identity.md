# Identity comments and diagnostics

Use `qar::parse_document` for these checks; see the [catalog instructions](../README.md). Comments in fenced examples are input data, not identities for this catalog. All ranges refer to the exact input string. Diagnostics are blocking errors for future publication, but no publisher exists yet.

## Assigned and unassigned identity

```markdown
- [ ] Assigned <!-- test id=104 -->
- [ ] Explicit placeholder <!-- test -->
- [ ] Implicit placeholder
```

- [ ] Distinguish assigned identity from new cases <!-- test id=29 -->
  - [ ] Parse the example above.
  - [ ] Verify identities are Assigned("104"), Unassigned, and Unassigned.
  - [ ] Verify there are no diagnostics and the numeric source slice is exactly `104`.

  Expected: no IDs are allocated and no source is modified.

## Invalid identity and recovery

```markdown
- [ ] Broken <!-- test id= -->
- [ ] Correct <!-- test id=105 -->
```

- [ ] Retain valid candidates while reporting malformed metadata <!-- test id=30 -->
  - [ ] Parse the example above with LF, then with CRLF.
  - [ ] Verify the first identity is Invalid, the second is Assigned("105"), and MalformedMetadata points to the first comment.
  - [ ] Repeat using ID values `0`, `01`, `-1`, `TC-104`, and `new`; verify each is invalid.

  Expected: a typo cannot silently become an unassigned case.

## Ownership and uniqueness

- [ ] Reject misplaced identity comments <!-- test id=31 -->
  - [ ] Put a test comment on a continuation line or a nested step instead of the case opening line.
  - [ ] Verify MisplacedMetadata is returned and the owning case is Invalid.

- [ ] Reject duplicate IDs and repeated metadata <!-- test id=32 -->
  - [ ] Parse two cases using numeric ID `104`; verify both identities are Invalid and DuplicateId points to the later ID.
  - [ ] Parse one case with two identical test comments; verify Invalid identity and MultipleMetadata.

## Documentation and source preservation

- [ ] Ignore metadata examples in code <!-- test id=33 -->
  - [ ] Parse a case with an inline-code example of a test comment, plus a fenced code example containing malformed metadata.
  - [ ] Verify examples produce no identity assignment or diagnostics.
  - [ ] Verify the source remains unchanged.

Cross-file duplicates, permanent deleted-ID reservations, and ID assignment are outside this increment. Do not interpret an empty diagnostics list as full catalog acceptance.
