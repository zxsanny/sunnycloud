# AZ-3935 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D16 | With the bundle served by the API, the public listener's SPA fallback answers the 404 problem (not the index) for GET/HEAD `/healthz`, `/readyz`, `/metrics` and paths under `/test/` and `/internal/`; every other non-`/api` path still gets the index. `api_v1_surface.md` (fallback row) names the exceptions | the two specs disagreed: the surface row says every non-`/api` GET gets the index (`contracts/11_http_api/api_v1_surface.md:217`), while IT-11-9 (`components/11_http_api/tests.md:99`) and FT-N-35 require those paths to be 404 on `:8080`; the specific listener checks win over the general row. Reversible: yes, one match arm in `registry/mount.rs`; if wrong: nothing, the SPA has no route on those paths and the ops data stays on `:9090` either way; standard: an explicit exclusion list in a catch-all; no critical resource. Options not taken: restate IT-11-9 and FT-N-35 to accept the index (public `/metrics` answering 200), or serve the SPA only for known routes (breaks the not-found page, AC-10) | remove the exclusion arm and its test; restore the surface row | 2026-11-29 |
