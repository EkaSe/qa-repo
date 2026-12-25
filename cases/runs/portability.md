# Export and inspect a closed run

Use the [disposable lab](../setup.md) and store exports under the lab directory. See the [archive wire contract](../../docs/cli.md#closed-run-json-export).

- [ ] Export a closed run and inspect the record without its original repository or identity. <!-- test id=81 -->
  - [ ] Save an attributed Passed result with a details file, close the candidate run, then use `q run export RUN --out "$lab/run café.json"`.
  - [ ] Copy only the JSON file elsewhere. Inspect the UUID, closed timestamp, status, comment, revision, writer and execution source in a JSON viewer or editor. No source tree or qar service is needed.

- [ ] Refuse an export destination that contains unrelated data. <!-- test id=84 -->
  - [ ] Create a file named `occupied.json` with recognizable text. Try to export the closed run there. Expect exit 2 with `destination_exists` and verify the original contents are intact.

- [ ] Export the same closed run twice and compare the JSON bytes. <!-- test id=97 -->
  - [ ] Record outcomes on cases 1 and 2. Reset case 2 with `q result reset "$run" 2 --expected-revision 1`. Leave case 3 untouched. Close the run and export it to two different JSON files.
  - [ ] Compare the files byte for byte. Verify that every case is present, including the reset result and the untouched case with a null result.
