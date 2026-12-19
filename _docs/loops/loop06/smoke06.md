# Loop 6 smoke — desktop sync waits for the server's Retry-After on 503 overloaded (AZ-4716)

LOCAL_URL: http://localhost:18800 (acceptance stack, `scripts/dev/acceptance-up.sh`, fresh database)
Branch: loop/6-desktop-overloaded-retry-after

No UI: the change is in the sync client library (sync-core), which the desktop and phone apps share. The script
checks both halves: the server's real answer to a person over the cap on writes under way (the input the client
now reads), and the client's handling of exactly that answer (sync-core's own tests: the core logic under change;
owner 2026-12-02: no new integration-layer harness).

```bash
bash <<'SMOKE'
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
. "$ROOT/scripts/dev/acceptance-lib.sh"
set +e
CLI="$ROOT/scripts/dev/acceptance-cli.sh"
WORK="$(mktemp -d)"; trap 'rm -rf -- "$WORK"' EXIT
N=5; passed=0; t0=$(date +%s)
step() { printf '[%s/%s] %s\n' "$1" "$N" "$2"; }
ok() { passed=$((passed + 1)); printf 'PASS (%ss) %s\n' "$(( $(date +%s) - t0 ))" "$*"; }
bad() { printf 'FAIL %s\n' "$*"; }
c() { curl -sS --max-time 30 "$@" </dev/null; }
sign_in() { # JAR BODY: leaves the session cookie in JAR; prints the callback status
  local jar="$1" body="$2" auth cb
  auth="$(c -c "$jar" -b "$jar" -H "Origin: $ACC_ORIGIN" -H 'content-type: application/json' -d "$body" \
    "$ACC_ORIGIN/api/v1/auth/login-attempts" | jq -r .authorization_url)"
  cb="$(c -o /dev/null -w '%{redirect_url}' -c "$jar" -b "$jar" "$auth")"
  c -o /dev/null -w '%{http_code}' -c "$jar" -b "$jar" "$cb"
}
create() { # JAR NAME -> "NAME STATUS RETRY-AFTER CODE"
  local out="$WORK/body.$RANDOM$RANDOM" line
  line="$(c -o "$out" -w '%{http_code} %header{retry-after}' -b "$1" -H "Origin: $ACC_ORIGIN" \
    -H 'content-type: application/json' -d "$(jq -nc --arg p "$PARENT" --arg n "$2" '{parent_id:$p,name:$n}')" \
    "$ACC_ORIGIN/api/v1/nodes")"
  printf '%s %s %s\n' "$2" "${line% *}" "$(printf '%s' "${line#* }" | tr -d '\r') $(jq -r '.code // "-"' "$out" 2>/dev/null || echo -)"
}
export -f create c; export WORK ACC_ORIGIN

step 1 "sync-core reads 503 overloaded as a wait and retries a write after Retry-After, without a warning"
out="$(cd "$ROOT/src" && timeout 900 cargo test -p sync-core --test request_retry --test wire_table overloaded </dev/null 2>&1)"
res="$(grep -E '^test result' <<<"$out" | tr '\n' ' ')"
[ "$(grep -c 'test result: ok' <<<"$out")" = 2 ] && ! grep -q FAILED <<<"$out" && ok "$res" || bad "$(tail -5 <<<"$out")"

step 2 "Alice signs in"
A="$WORK/alice"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
tok="$(timeout 60 "$CLI" --json admin setup-token </dev/null | jq -r .data.token)"
s="$(sign_in "$A" "$(jq -nc --arg t "$tok" '{provider:"oidc",return_to:"/",client_kind:"web",setup_token:$t}')")"
me="$(c -b "$A" "$ACC_ORIGIN/api/v1/accounts/me")"
export PARENT="$(jq -r .root_node_id <<<"$me")"
[ "$s" = 302 ] && [ -n "$PARENT" ] && [ "$PARENT" != null ] && ok "callback $s, root $PARENT" || bad "callback $s; $me"

step 3 "60 folder creates at once: the server answers some with 503 overloaded and Retry-After 1"
: > "$WORK/burst"
for round in 1 2 3; do
  seq 1 60 | sed "s/^/burst-$round-/" | xargs -P 60 -I{} bash -c 'create "$0" "$1"' "$A" {} >> "$WORK/burst"
  grep -q ' 503 ' "$WORK/burst" && break
done
total=$(wc -l < "$WORK/burst"); created=$(grep -c ' 201 ' "$WORK/burst"); refused=$(grep -c ' 503 1 overloaded$' "$WORK/burst")
other=$(grep -v -E ' 201 | 503 1 overloaded$' "$WORK/burst" | head -3)
if [ -z "$other" ] && [ "$refused" -gt 0 ]; then ok "$total answers: $created created, $refused refused 503 overloaded Retry-After 1"; else bad "$total answers, $created created, $refused refused; other: $other"; fi

step 4 "what the client now does: the refused creates sent again after the second asked for"
sleep 1; : > "$WORK/retry"
for name in $(grep ' 503 ' "$WORK/burst" | cut -d' ' -f1); do create "$A" "$name" >> "$WORK/retry"; done
retry_bad=$(grep -v ' 201 ' "$WORK/retry" | head -3)
[ -s "$WORK/retry" ] && [ -z "$retry_bad" ] && ok "$(wc -l < "$WORK/retry") sent again, all 201" || bad "${retry_bad:-nothing to send again}"

step 5 "Alice's root lists every burst folder once"
names="$(c -b "$A" "$ACC_ORIGIN/api/v1/nodes/$PARENT/children?limit=500" | jq -r '.items[].name' | grep '^burst-' | sort)"
want="$(cut -d' ' -f1 "$WORK/burst" | sort -u)"
[ "$names" = "$want" ] && ok "$(wc -l <<<"$names") folders, no duplicate" || bad "listed $(wc -l <<<"$names"), sent $(wc -l <<<"$want")"

printf '%s/%s steps passed\n' "$passed" "$N"
SMOKE
```

## Agent walk

Step 1 (sync-core tests for `overloaded`): PASS, in the CI-parity runs of the final commit (`request_retry`, `wire_table`).
Steps 2-5 (acceptance stack): NOT RUN. The operator asked to commit, merge and push before the stack run
(2026-12-19, chat: "commit and merge and push").

## For the operator

Steps 2-5 of the script above, when wanted: `scripts/dev/acceptance-up.sh` in the main checkout, then paste the
script. Why the agent did not: stopped by the operator's merge request, not by a missing tool.
