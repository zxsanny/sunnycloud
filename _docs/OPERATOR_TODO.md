# Operator to-do

What waits for the operator. The agent writes the rows, re-checks the needs itself and closes them. No secret values in this file.

## Needs

| id | need | why / blocks | how to provide | verify (the agent runs it) | since | status |
|----|------|--------------|----------------|----------------------------|-------|--------|
| N1 | Two hosts on one 1 GbE link (REF-SRV and REF-LOAD, or any two machines on one switch for an informational run) that this agent can reach over ssh, with `tc netem` allowed on one of them to set 20 ms RTT | AZ-3799, gate S1 (risk R04: does a single transfer reach 112 MB/s through Caddy?). Its spec stops without such a link: loopback numbers are never the gate | Name the two ssh aliases and which one may run `sudo tc` in `_docs/02_document/tests/environment.md` (Where each tier runs), or say which machines to use | `ssh -o BatchMode=yes <alias> true` on both, then `iperf3` between them shows about 940 Mbit/s | 2026-11-27 | open |

## Decisions

| id | question | options | default | blocks | since | status |
|----|----------|---------|---------|--------|-------|--------|
| D3 | The API's janitor scheduler holds up to 8 database connections at once at production intervals; AZ-3815 AC-4 allows 2 (idle). How should it meet the bound? | A: spread janitor start times on a fixed schedule; count connections in use / B: a 2-slot limit around janitor cycles / C: change the limit in AC-4 | A: meets the limit as written without making janitors wait for each other (B can delay account deletion past AC-27). Needs attention: card `_docs/02_task_plans/az-3815-cli-perf/decisions.md` D3; the second opinion chose A, the first draft B | AZ-3815 AC-4 (`src/server/tests/scheduler_overhead.rs`) | 2026-11-27 | decided 2026-11-28: A (operator, "Spread start times") |
| D1 | How does the worker suite kill the supervisor in the middle of an input download and in the middle of an output upload? | A: one-shot hold on the API test image's `:9091` test listener / B: fault proxy service between worker and API in the test stack / C: hold inside the supervisor's test build | A, because it lands both kills by construction and leaves the release images and the supervisor unchanged. Needs attention: card `_docs/02_task_plans/az-3878-worker-suite/decisions.md` D1; the second opinion differs (it proposed A; the session had leaned to B) | AZ-3878 AC-6 (IT-09-14 kill at fetch and post), AZ-3661's two NOT-RUN legs | 2026-11-26 | decided 2026-11-26: A (operator, "Hold in API test image") |
| D2 | IT-09-7 (c), "a body that grows past its Content-Length": the real API can never send it (the contract fixes an exact `Content-Length`, and hyper trims a longer body), so the stack cannot run that leg as written. Waive it on the stack, or build a test-only API hook? | A: waive the stack leg; the case is NOT-RUN with a pointer to the worker's own test of the abort (`src/worker/tests/api_input.rs:175`), and 09 tests.md (c) is reworded to "a body with no declared length that grows past the input limit (client side)" / B: add a test-image API hook that streams the input without a declared length | A, because it adds no test-only behaviour to the API image and the client's abort is already tested. Needs attention (it changes the coverage of an acceptance check): card `_docs/02_task_plans/az-4385-worker-faults/decisions.md` D2b; the second opinion agrees | AZ-4387 AC-1 leg (c) only | 2026-11-26 | decided 2026-11-26: A (operator, "Waive the stack leg") |

## Closed
