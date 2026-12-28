# Loop 48 smoke: the Rust tests

SMOKE: PASS (agent-verified)

No page and no server setting changes, so the check is one script on the test database of rig.

```bash
bash <<'SMOKE'
export DATABASE_URL=postgres://postgres:dev@127.0.0.1:57432/postgres
cd "$(git rev-parse --show-toplevel)/src" || exit 1
log=$(mktemp); n=0; ok=0
step() { # title, nextest filter
  n=$((n+1)); local from=$SECONDS
  if timeout 900 ../scripts/dev/rig-run.sh cargo nextest run --locked --workspace -E "$2" </dev/null >"$log" 2>&1; then
    ok=$((ok+1)); echo "[$n/4] $1: PASS ($((SECONDS-from)) s) $(grep Summary "$log")"
  else echo "[$n/4] $1: FAIL"; tail -20 "$log"; fi
}
step "database tests start and log in" 'binary_id(sunnycloud-tree::all) & test(keys::)'
step "the block store finds damaged files" 'binary_id(sunnycloud-blobstore::all) & test(scrub::termination)'
step "hashing resumes" 'binary_id(sync-core::all) & test(hash_)'
step "tests that measure time run alone" 'test(refused_costs_take_no_memory) | test(ac4_alive_every_interval)'
echo "$ok/$n steps passed"
SMOKE
```

## Agent walk

At commit `4dfd3fa0`, 2026-12-28: 4/4 steps passed (tests: 2 in 0.2 s, 1 in 8.7 s, 22 in 3.6 s, 2 in 5.1 s). Before the commit, on the same
files: the full run under coverage, 5,004 passed and both coverage limits met; the server's tests with `vault` (301 passed) and with
`test-clock` (310 passed); lint.

## For the operator

Nothing here. D89 (the short versions of the long tests) waits in `_docs/OPERATOR_TODO.md`; nothing depends on it.
