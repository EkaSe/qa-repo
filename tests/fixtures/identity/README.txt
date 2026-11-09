Add UTF-8 .md files with matching .expected files. Every fixture is discovered
automatically and tested using both LF and CRLF line endings.

Expected output lists cases followed by diagnostics:
  case(N): numeric-id | unassigned | invalid
  DiagnosticKind: line N
Case indexes reference the complete checkbox item vector (including steps).
Diagnostic line numbers are one-based. Byte ranges are also checked for valid
UTF-8 slicing, and valid assigned IDs must match their source slices.

html-attributes covers ignored HTML attribute text and genuine identity comments.
Its final multiline-inline example deliberately interrupts a Markdown paragraph
with a block comment: pulldown-cmark does not recognize it as a single HTML tag,
so that comment must still produce a misplaced-metadata diagnostic.
