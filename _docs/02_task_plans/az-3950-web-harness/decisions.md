# AZ-3950 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D18 | The web harness injects faults with Playwright route interception on one API path of the page (`src/web/tests/e2e/harness/faults.ts`): `answer` (status, `Retry-After`, `X-Request-Id`, problem body; the request never reaches the server) and `dropAfterSend` (`route.fetch` sends the request to the server from Playwright's Node client, records the server's status, then aborts the page's connection), instead of a fault-proxy container; and the harness adds the `browsers` service and the `web` profile itself (the spec's "E-31/c05" never became a task) | no fault-proxy service exists and none of AZ-3950's ACs needs one below HTTP (AC-2 is proved against the server's own listing, `harness.spec.ts:91`); faults below HTTP stay with the WAN shaper; reversible: a proxy can replace the helper behind the same rule API; standard: Playwright's documented interception; the deviation is that the dropped request comes from Playwright's client, not the browser's own connection | swap `faults.ts` for a proxy-backed implementation | 2026-11-29 |
