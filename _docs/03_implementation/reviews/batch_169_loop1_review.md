# Review, batch 169, loop 1: AZ-4516 data server routes

**Verdict**: PASS (one gap closed by the parent; one point moved to the wiring task)

| finding | severity | outcome |
|---------|----------|---------|
| The web OpenAPI snapshot and the generated client were not regenerated, and CI fails the web job when they drift from 11's document | important (Spec gap) | fixed: `openapi/openapi.json` is now the output of `openapi_diff print` (the drift script says it equals the server document) and `schema.d.ts` is regenerated; `svelte-check` 0 errors. The change is additive: against the previous snapshot no path, method or schema changed or went (13 operations and 13 schemas added, one security scheme `bearerDataServer` added). The 12 BREAKING lines the worker saw against the release fixture are therefore not from this batch |
| An enrolled data server can stage up to the length it claims for an eligible file in the main server's repair staging root before 04 checks the candidate | nit (Security, bounded by the claim and by enrolment) | moved: spec note in AZ-4521 (owner-only staging root with a size limit, a sweep of stale `.part` files) |

Checked and found sound:

- The data server class authenticates in a route layer before any handler or body read; every refusal, including "no
  data server wired", is the same 403; the data server id comes from the token only; no other credential matches the
  class and the class matches no other route (registry test).
- A rotated token goes out in the `Sunnycloud-Rotated-Token` response header marked sensitive, on the answer to the
  request that minted it; it appears in no log (test); a value that is not a valid header leaves the token pending, to
  be minted again at the next contact.
- Stored bytes by one closed range (206) or whole (200); open-ended, suffix and multiple ranges are 416 before the
  port is called.
- Repair offers in pieces: typed ids build the staging path, a body longer than the stated length drops the staged
  bytes, a cut piece keeps what arrived and the sender resumes from the answered offset, a second piece of the same
  offer is answered with the staged length, and receiving a piece holds no lock that holds back other data servers.
- The join route has a route cap of 4096 bytes and a counted refusal; a larger body is refused by the class limit
  before the route reads it.
- Admin routes are admin class only; the list carries `needs_new_enrolment`; the join code appears only in the answer
  to the add.
- Route/OpenAPI parity and the IDOR, CSRF and origin matrices cover every new operation; the IT-11-10 line of
  `it_cases.txt` names the new cases.
- The status report route is not here: its business port comes with AZ-4520, which waits for AZ-4518 (N8).

Public repository: added lines scanned for addresses and secrets before the commit.
