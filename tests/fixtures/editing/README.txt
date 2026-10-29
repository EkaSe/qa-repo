Each UTF-8 .md input has a matching .expected output and .ids assignment file.
An .ids line is: case-index numeric-id
Case indexes refer to parse_document(source).cases, not checkbox items.
Assignments may be partial and in any order. Every fixture runs with LF and CRLF.
Outputs are compared byte for byte; examples, steps, and existing IDs stay intact.
