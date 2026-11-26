# Markdown format direction

Status: checklist extraction, document-level identity diagnostics, and minimal ID source edits implemented; publication remains pending.

## ID source editing

`assign_ids(source, &[AssignId { case_index, id }])` returns `Result<String, EditError>`. Indexes refer to `parse_document(source).cases`, not the checkbox item vector. Caller-supplied IDs may target a subset of unassigned cases in any order. The function reparses the supplied source internally rather than accepting stale externally computed ranges.

Missing comments are inserted at the end of the opening line before trailing spaces/tabs, preserving hard-break whitespace. Terminal unescaped backslash hard breaks are also preserved. Placeholders receive an ` id=N` insertion immediately after `test`, retaining all original comment whitespace. Only insertion bytes change; no full-document rendering is used.

Source diagnostics, nonexistent targets, repeated targets, invalid IDs, and attempts to change existing IDs are rejected. Edits run from highest to lowest offset and are returned only after reparsing without diagnostics and verifying case/step structure, checkbox states, and requested identities. New duplicates are rejected. Unusual Markdown that hides the inserted comment is rejected rather than returned as success.

This is an in-memory operation, not an ID allocator or publisher. The caller must base indexes on the exact supplied source and coordinate repository versions, project-wide reservations, and eventual file writes. The function cannot detect a stale caller intent if the caller substitutes a different source version.

## Selected Markdown library

Use [pulldown-cmark](https://docs.rs/pulldown-cmark/) for the first, checklist-only parser. Explicit long-case blocks are deferred.

The library handles Markdown structure and exposes events with source ranges. qar tracks open list items to interpret cases and steps, recognizes identity metadata, and reports domain diagnostics. Keep original Markdown for minimal source edits rather than regenerating the document from parsing events.

The selection favors source ranges and a small dependency footprint over a complete navigable tree. The tradeoff is explicit nesting bookkeeping in qar. The library uses pulldown-cmark 0.13.5 with default Cargo features disabled and only the task-list parsing option enabled. Cargo.lock records resolved dependencies.

## Implemented extraction API

`parse_checklist(&str)` returns a vector of checkbox items in document order. Each item contains a complete Markdown list-item byte range, a checkbox-marker byte range, and an optional parent index pointing to its nearest checkbox ancestor. No parent means a case; a parent means a step. Ordinary list wrappers do not themselves become cases. Deeper checkbox relationships are preserved without defining execution semantics.

Ranges belong to the exact input version, include Markdown children for complete items, and may overlap through nesting. The caller keeps the source. This extraction function does not normalize titles, interpret IDs, diagnose metadata, or calculate insertion points; use `parse_document` and `assign_ids` for those later stages. Code examples follow the Markdown parser's structural interpretation.

This API is extraction only: it does not check malformed identity comments, and its output must never be treated as publication approval.

## Agreed behavior

Inside the managed directory, outermost Markdown checkboxes automatically become cases. Nested checkboxes become steps. Both checked and unchecked boxes identify cases; execution results remain server-managed.

Identity metadata uses case-sensitive HTML comments on the case's opening line, after its checkbox. `<!-- test id=104 -->` assigns identity, while `<!-- test -->` or no comment means unassigned. IDs are positive ASCII decimal strings without leading zeros; no TC prefix or `new` value is accepted. Explicit `qar fix` implements allocation/minimal filesystem write-back; see the [CLI contract](cli.md#id-allocation).

## Identity API and grammar

`parse_document(&str)` returns checkbox items, case candidates, and blocking diagnostics. Each candidate points to its checkbox item and records Assigned, Unassigned, or Invalid identity, associated comment ranges, and a numeric value range when available. Ranges are UTF-8 byte offsets into the exact original source. Duplicate IDs invalidate all affected candidates and are diagnosed on subsequent occurrences.

Optional spaces/tabs are permitted inside comment delimiters and between `test` and `id=`. Spaces around `=` and extra fields are not accepted. Comments must fit on one physical line. Multiple test comments are errors even if identical. Misplaced metadata on steps or continuation lines invalidates the owning case; metadata outside cases produces a diagnostic.

The scanner recognizes lowercase `test` followed by whitespace, a closing-comment hyphen, `=`, or end of input. Other comment names are unrelated documentation. Inline/fenced/indented code, escaped comment openings, and contents of ordinary comments are excluded. Recognition is intentionally bounded: arbitrary typos in the keyword are not guessed to be metadata.

Metadata-looking text inside HTML tag attributes is excluded using Markdown HTML regions and quote-aware tag boundaries, including multiline attributes and CRLF event gaps. Actual comments between tags remain eligible for metadata diagnostics. Attribute text cannot supply a case ID or satisfy publish completeness. This boundary scanner does not render HTML or provide HTML sanitization.

Unclosed test comments are diagnosed through the current line, then scanning continues. Checkbox extraction still follows pulldown-cmark: malformed HTML that hides subsequent Markdown may prevent some candidates from being discovered. Errors block complete-catalog eligibility for creation/incoming Git snapshots; recovery does not invent hidden cases. Document diagnostics alone do not establish cross-file validity: the catalog validator checks global uniqueness. Historical identity-policy enforcement remains future work.

Preserve original source and unrelated Markdown. Parsing continues through recoverable errors, returning recognizable cases and location-based diagnostics rather than failing the entire extraction. Recovery must not silently invent identities or boundaries. Exact recovery rules for ambiguous regions remain unresolved.

Malformed test metadata and invalid/duplicate IDs block complete-catalog publish validation. Draft validation permits missing IDs/placeholders; creation and incoming Git snapshots require assigned unique IDs. An invalid selected snapshot stops creation, without falling back to an older valid catalog. Existing runs retain their saved source/annotations. Unrelated prose/comments are preserved. Future interactive editing must retain drafts and diagnostics without discarding or guessing existing annotations; its exact draft/save/execution boundary remains undecided, rather than automatically applying strict creation rules to every keystroke. See [editing behavior](product.md#source-editing-from-runs--future).

## Illustrative syntax

Approved checklist identity examples:

```markdown
# Authentication

- [ ] Login works <!-- test id=104 -->
  - [ ] Open the login page
  - [ ] Enter valid credentials
- [ ] Incorrect password shows an error <!-- test -->
- [ ] Logout works
```

The last two cases require permanent IDs on publication. Placeholders are not stable identities for results or historical records.

Examples of errors that must be reported and block publication:

- Empty identity value, such as `<!-- test id= -->`.
- An unclosed test comment.
- Two conflicting IDs attached to one case.
- An invalid permanent ID or duplicate permanent ID. A duplicate is a validation error, not a syntax error.
- An unclosed long-case block, if that proposed form is adopted.

## Remaining proposals and questions

- Explicit opening and closing HTML comments for longer cases; checkboxes inside would belong to that case.
- Folders, documents, and headings providing navigation groups independently of stable case identity.
- Richer content semantics, required content, and future extensions to marker recognition/recovery.
- Coordinating ID allocation and minimal source edits with validation of the exact published Git state.

Extraction, identity diagnostics, minimal source editing, catalog validation, and the read-only CLI are implemented. Source and parsed state are separate, using UTF-8 byte ranges. CommonMark with task lists is the selected dialect; longer cases and richer content semantics remain deferred. See [status and open decisions](roadmap.md).
