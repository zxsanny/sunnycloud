# Loop 20 — Cut test/build wall time (findings; nothing shipped)

Owner request (2026-12-22): "We have to cut the tests time significantly. Now tests
took enormously long time!" This record is the honest outcome after three candidate
levers were investigated. **No application change shipped** (see each lever).

## Lever 1 — Trim redundant tests: DEAD END

The December cleanup (AZ-4466, AZ-4457) already removed the infra/Docker e2e tests and
the safe duplicates (4,578 → 3,743). The ~100 "mergeable" tests a later analysis flagged
were validated against source and found unsafe to merge: distinct acceptance criteria
kept apart on purpose, or tests each mutating account-wide DB state (merging would couple
cases and share mutable state, against the repo's independent-tests rule) for seconds of
savings. Not worth the coverage/clarity risk.

## Lever 2 — lld linker: NO-OP (my error, corrected)

I added `-C link-arg=-fuse-ld=lld` to `src/.cargo/config.toml` and "neutralized" it in the
three deploy Dockerfiles, and reported it as a modest win. **It does nothing.** rustc
1.97.1 already defaults to its bundled lld on `x86_64-unknown-linux-gnu`: a trivial crate
built with no config and with forced `-fuse-ld=lld` both produce `Linker: LLD 22.1.6`
(verified). My "verification" only ever confirmed the default — it never established the
counterfactual (what the linker would be *without* my config), which is the only thing
that mattered. The main session caught this. The config + Dockerfile edits were dropped.
Lesson: for any "speed it up" change, measure the counterfactual, not just the result.

## Lever 3 — Raise the per-session CPU cap: UNMEASURED, and a sharing trade-off

The dev cap was set to 12 today (owner: "use only 12 cpus for tests and builds";
`restrictions.md`): `build.jobs=12`, nextest `test-threads=12`, vitest `maxWorkers:12`,
on a 24-core host. I first called this cap "the main cause" of today's slowness — that was
an unmeasured hypothesis, not a fact. Two corrections:

- **The host is oversubscribed by concurrent work, not just the cap.** Observed load
  average ~34 on 24 cores while several autodev sessions each ran full suites (one per
  merge). At that load everything is slow regardless of any one session's cap. A clean
  12-vs-18 timing is impossible until the box is quiet.
- **The 12-cap is a sharing policy.** Raising one session's cap to 18 helps only when it
  runs alone; when sessions overlap (3 × 18 = 54 threads on 24 cores) it makes contention
  worse. So raising the shared default is a trade-off, not a free win — taken back to the
  owner rather than shipped blind.

## Where the time actually goes (what is measured)

- Compilation dominates build time: the `quota` library alone compiles in ~23 s from
  clean (sqlx/proc-macro heavy); linking is a small slice (and already lld).
- Test execution is bound by host CPU (shared, often oversubscribed) plus the
  owner-protected run-alone/perf tests (`nextest.toml`), left as is.

## Real levers (owner decision, none shipped)

1. **Fewer concurrent heavy runs** — serialize the full-suite runs that overlap on the
   shared box; this is the largest factor in today's wall time.
2. **Raise the cap** — only worth it measured on a quiet box, and weighed against the
   sharing goal that 12 was set for.
3. **sccache** — a compilation cache, the real build-time lever since compilation
   dominates; needs installing (owner decides).

## Outcome

lld dropped (no-op). After the corrected picture above (unmeasured, host oversubscribed,
sharing trade-off), the owner chose to raise the cap anyway: `build.jobs`, nextest
`test-threads`, `check-coverage.sh` clamp and vitest `maxWorkers` 12 → 18, plus
`restrictions.md`. Shipped **unmeasured** — the box was at load ~34/24, so a clean
12-vs-18 timing was impossible; a measured before/after is owed once the box is quiet
(the main session asked for the numbers then). Watch the timing-sensitive perf tests:
higher parallelism on a shared box can flake them. Branch `loop/20-trim-redundant-tests`.
