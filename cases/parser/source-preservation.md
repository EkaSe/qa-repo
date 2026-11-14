# Source ranges and preservation

## Scope and preparation

The parser returns UTF-8 byte ranges into the exact input document. It neither edits files nor interprets identity comments. Retain the original string when checking slices; do not reuse offsets against a changed string. See the [catalog instructions](../README.md) for execution guidance.

## Full item contents

Input:

```markdown
Introduction 🦀

- [ ] Login <!-- test -->

  Keep **this** paragraph.

  - [x] Enter café
- [ ] Logout
```

The comment above is the approved unassigned placeholder. These checks call `parse_checklist`, which preserves it without interpreting identity; `parse_document` adds identity interpretation.

- [ ] Include continuation content and nested steps in a case source range <!-- test id=34 -->
  - [ ] Parse the Login input above.
  - [ ] Verify three items are returned with parents `None`, `Some(0)`, and `None`.
  - [ ] Slice the original source using the first item's `source_range`.
  - [ ] Verify the slice begins at the Login list marker and ends immediately before the Logout list marker.
  - [ ] Verify the slice retains the HTML comment, blank lines, emphasized paragraph, and nested step exactly.

  Expected: the case range includes the whole Markdown item. The child step's range is contained within it; the introduction is outside it.

- [ ] Locate checkbox markers independently of complete item ranges <!-- test id=35 -->
  - [ ] Slice each item's `marker_range` from the same input.
  - [ ] Verify the slices are `[ ]`, `[x]`, and `[ ]` respectively.
  - [ ] Verify each marker range lies inside its complete item range.

  Expected: marker ranges refer to checkboxes, not list bullets, titles, or identity comments.

## Unicode and line endings

Input:

```markdown
# Café 🦀

* [ ] Open café
  * [ ] Choose 日本語
    * [ ] Confirm ✅
+ [ ] Close café
```

- [ ] Return valid UTF-8 byte ranges around multibyte text <!-- test id=36 -->
  - [ ] Parse the Café input above.
  - [ ] Verify four items with parents `None`, `Some(0)`, `Some(1)`, and `None`.
  - [ ] Slice every marker and complete item from the original string.
  - [ ] Verify slicing succeeds and preserves accented characters, Japanese text, and emoji.

  Expected: offsets are byte positions, not character counts. Changing bullet styles does not change checkbox discovery.

- [ ] Preserve structure and original CRLF bytes <!-- test id=37 -->
  - [ ] Parse separate LF and CRLF versions of the Login input.
  - [ ] Verify identical item counts and parent relationships.
  - [ ] Check each version's ranges against its own source string.
  - [ ] Verify the complete first-item slice retains that input's original line endings.

  Expected: structure is equivalent, while byte offsets may differ. Parsing does not normalize either string.

## Read-only extraction

- [ ] Preserve source across repeated extraction <!-- test id=38 -->
  - [ ] Keep an original copy of the Login input and parse it twice.
  - [ ] Verify the source still matches the original copy byte for byte.
  - [ ] Verify both calls return equal items and ranges.

  Expected: extraction is deterministic and does not insert IDs, rewrite Markdown, or mutate caller-owned source.

Identity diagnostics and source editing have [separate identity cases](identity.md) and [editing cases](editing.md). Successful extraction alone must not be treated as publication approval.
