# AZ-4023 decisions

## D19: the route and form of the 3 MiB proxy probe

**Question** (spec flagged concern 1, Risk 1): which route does the probe use, and how does the check tell the
proxy's 413 from the API's own body limit, without side effects?

**Evidence**: auth runs before the body-limit layer (`src/components/11_http_api/src/limits/mod.rs:4-5`); the
Commit/Batch body class allows 4 MiB (`registry/classes.rs:244`); Caddy's `request_body max_size` and nginx's
`client_max_body_size` both refuse on the declared `Content-Length` before forwarding; the release Caddyfile allows
64 GiB (`deploy/compose/Caddyfile:46-47`).

**Options**: A: an unauthenticated request with `Content-Length: 3 MiB` to a route of the Commit/Batch class: the API
answers 401 before any body limit, so a 413 can only be the proxy's (a 413 without the API's problem+json
`size_too_large` confirms it); nothing is created. B: a new probe route that accepts and discards a large body (a new
public route, kept forever).

**Applied**: A, 2026-11-30, by the parent, as safe to accept unread: reversible (one doctor check), nothing lost if
wrong (a doctor message), standard (refusal on the declared length), no new route. Undo: change the probe target in
the check. Proposed by the AZ-4023 worker; no second opinion needed for a `safe to accept unread` decision.
