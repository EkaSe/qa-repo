Add a UTF-8 .md file and a matching .expected file to extend the fixture set.
The test runner discovers all .md fixtures automatically, in filename order.
Each fixture runs with both its original line endings and CRLF.

Expected output has one line per checkbox in document order:
  case: opening-line text after the checkbox
  step(N): opening-line text after the checkbox
N is the zero-based index of the nearest enclosing checkbox in that output.
HTML comments remain in the displayed text: this suite tests parse_checklist only.
Document-level identity parsing has a separate fixture suite under ../identity/.
Use an empty .expected file when the document contains no checkboxes.

The runner also verifies UTF-8 slicing and parent/child source-range containment.
Expected text is not the public parser API; it is a compact test representation.
