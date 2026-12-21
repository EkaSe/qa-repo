# Discover and validate managed files

Use the [release lab](../setup.md). Run each check with separate fixtures under `$repo`. Use `q validate --format json` unless a different command is specified.

## Directory scope

- [ ] Load nested Markdown files while ignoring outside content <!-- test id=4 -->
  - [ ] Put one unique assigned case each in `cases/a.md`, `cases/sub/b.md` and `cases/.hidden.md`. Add malformed Markdown to `outside.md`, `cases/ignored.MD` and `cases/example.txt`.
  - [ ] Expect exit 0, three files and three cases. Compare input hashes before and after. On Windows, use distinct base names for upper- and lowercase extensions.

## Identity context

- [ ] Report duplicates across files with both source locations <!-- test id=5 -->
  - [ ] Use ID 8 in `cases/a.md` and `cases/sub/b.md`. Expect `duplicate_id` on `sub/b.md` with a related location in `a.md`.
  - [ ] Add malformed metadata in a third file. Expect both the duplicate and malformed diagnostic in the report.

## Read failures and links

- [ ] Refuse incomplete loads <!-- test id=6 -->
  - [ ] Add `cases/bad.md` containing the single byte `FF`. In PowerShell use `[IO.File]::WriteAllBytes("$repo/cases/bad.md", [byte[]]@(255))`. In Linux use `printf '\377' > "$repo/cases/bad.md"`.
  - [ ] Expect exit 2, null summary and an error naming the file. Repeat using `--managed-dir missing` and expect a load error with null summary.

- [ ] Reject links and Windows junctions <!-- test id=7 -->
  - [ ] Add a valid file in the catalog and an outside directory at `$lab/outside`. Inside `cases` create `linked` targeting the outside directory. Use a junction in PowerShell (`New-Item -ItemType Junction -Path "$repo/cases/linked" -Target "$lab/outside"`) or `ln -s "$lab/outside" "$repo/cases/linked"` on Linux.
  - [ ] Expect exit 2, `link_or_reparse_point` and a null summary. Remove the link entry before disposing of the lab.

## Selected-file checks

- [ ] Detect selected-file conflicts against unchanged files in either path order <!-- test id=8 -->
  - [ ] With ID 8 in `a.md` and `b.md`, run `q validate --file a.md --format json`, then select `b.md`. Each returns a duplicate anchored to the selected occurrence with the other file as a related location.
  - [ ] Select a third valid file with ID 9 and expect success. Full validation still reports the unrelated duplicate.

- [ ] Refuse to ignore incomplete identity context <!-- test id=9 -->
  - [ ] Select a valid file while another managed file contains malformed metadata. Expect exit 1 and a blocking diagnostic with `context: true`.
  - [ ] Replace the context document with invalid UTF-8. Expect exit 2 and no summary.
