# Decisions, loop 1 (text editor)

All applied without asking: reversible (web code only), nothing is lost or exposed if wrong, existing mechanisms.

| Id | Decided | Evidence | Undo |
|----|---------|----------|------|
| D1 | A file is text by its name extension; the server gives text files no media type | `src/components/03_transfer/src/sniff.rs:1` | Change the list in `lib/files/textFile.ts` |
| D2 | Save = small-file upload with `base_revision`; a stale base keeps the other content as a conflict copy | `_docs/02_document/contracts/03_transfer/commit_service.md:36` | Web code only |
| D3 | The editor takes files up to 2 MiB, the size one staged upload carries | `src/components/11_http_api/tests/it/version/server_info.rs:66` | One constant |
| D4 | Content that is not UTF-8, or holds a NUL byte, is not opened, so a save never damages it | `_docs/00_problem/acceptance_criteria.md` AC-83 | Web code only |
| D5 | `.html`, `.svg`, `.xml` and `.js` stay download-only, although they are text: the existing security checks expect a download and no dialog | `src/web/tests/e2e/render-hostile.spec.ts:203`, `_docs/00_problem/acceptance_criteria.md` AC-47 | Add the extensions in `lib/files/textFile.ts` and change that check; owner's call |
| D6 | A session that ends while there is unsaved text does not redirect; the user signs in in another tab and saves | `src/web/src/app/handleApiError.ts`, AC-83 | Web code only |
