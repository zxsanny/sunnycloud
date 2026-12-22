# Loop 20 — Cut test/build wall time

Owner request (2026-12-22): "We have to cut the tests time significantly. Now tests
took enormously long time!" When asked, the owner first chose **"trim redundant tests,
keep the 12-CPU cap"**, then **"speed the build (lld linker)"**; and separately told
the main session to **leave the 20 slowest tests as is** (do not shorten/weaken them).

## Root cause (the honest headline)

**The suite feels enormously longer today because the dev CPU cap was set to 12 today,
on a 24-core host.** `src/.cargo/config.toml` `build.jobs = 12` and
`src/.config/nextest.toml` `test-threads = 12` halve both compilation and
test-execution parallelism versus an unbound run on this box. Noticed-today slowness +
cap-set-today are the same event. No linker change or test trim recovers lost cores —
only raising the cap (or freeing the machine) does.

Secondary, structural: compilation dominates build time. The `sunnycloud-quota`
**library alone** compiles in **~23 s** from clean (sqlx/proc-macro heavy); the final
link of a test binary is a small fraction of that. So a link-only speedup is capped low.

## What was investigated and ruled out

- **Trim redundant tests — dead end.** The Dec cleanup (AZ-4466, AZ-4457) already
  removed the infra/Docker e2e tests and the safe duplicates (4,578 → 3,743). The four
  analysis subagents flagged ~100 "mergeable" tests, but validating the three biggest
  candidates against source showed they are **not** safe to merge: distinct acceptance
  criteria deliberately kept apart, or tests each mutating account-wide DB state (merging
  would couple cases and share mutable state, against the repo's independent-tests rule)
  for only seconds of savings. Not worth the coverage/clarity risk.

- **lld linker — applied, verified, modest.** `-C link-arg=-fuse-ld=lld` wired for the
  host target only (`src/.cargo/config.toml`); release images neutralize it
  (`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=""` in the three deploy Dockerfiles,
  whose builders lack lld). Verified: workspace builds, test binaries carry
  `Linker: LLD 22.1.6`, and `sc_error` tests run 17/17 green when lld-linked. A clean
  lld-vs-bfd A/B was not obtained — the linker flag is in cargo's dep fingerprint (so an
  honest swap recompiles all deps) and rustc deletes its link temps (so the command
  can't be replayed standalone). Given compilation dwarfs linking here, lld is a **safe,
  free, modest** win (mostly on incremental relinks); kept because it is free and the
  owner chose it, **not** because it is the big lever.

## The real levers (owner decision)

1. **Raise the 12-CPU cap** — undoes the main cause. The cap exists to be a good
   neighbour on the shared box; a middle value (e.g. 16–18) keeps headroom while
   restoring most parallelism. Owner's call — they set 12 deliberately today.
2. **`sccache`** (shared compilation cache) — the real build-time lever, since
   compilation dominates. Needs installing (heavy-dep gate → owner decides).
3. **Accept current times** at the chosen cap.

## Shipped this loop

- `src/.cargo/config.toml` — host-target lld.
- `deploy/docker/{api,worker,decoder}.Dockerfile` — neutralize lld in release builders.
- No test files changed. No coverage change. Full-suite + image builds verified on the
  main session's merge.

## Coordination

- Worktree session; branch `loop/20-trim-redundant-tests` off `origin/dev`.
- Pushed this branch only (never `dev`); sent `DONE` for the main session to merge.
