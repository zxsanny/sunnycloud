# Loop 4 smoke — writes under way per person (AZ-4704)

LOCAL_URL: http://localhost:18800 (isolated acceptance stack, `_docs/04_deploy/acceptance.md`; sign in with the mock IdP)
Branch: loop/4-waiting-requests-per-person

API-only loop: the checks are one script against a fresh acceptance stack
(`scripts/dev/acceptance-down.sh && scripts/dev/acceptance-up.sh` first: the setup token works once per database).
The stack runs the default cap of 16.

## Checks

- [x] 1. Alice (admin, setup token) and Bob (invite) sign in through the mock IdP (regression)
- [x] 2. One ordinary write: Alice creates a folder, 201 (regression)
- [x] 3. Alice sends 60 folder creates at once: each answer is 201, or 503 `overloaded` with `Retry-After: 1`; at least
      one is refused; nothing else (no 500, no pool timeout) (AC-1)
- [x] 4. During Alice's burst Bob's write is 201 and Alice's reads are 200 (AC-2, AC-4)
- [x] 5. Each refused create, repeated after a second, is 201 (AC-3)
- [x] 6. Alice's root lists every burst folder exactly once: none lost, none twice (AC-1: a refusal changes nothing)

```bash
bash <<'SMOKE'
set -uo pipefail
ROOT=/develop/zxsanny/sunnycloud-loop-4-waiting-requests-per-person
. "$ROOT/scripts/dev/acceptance-lib.sh"
set +e
CLI="$ROOT/scripts/dev/acceptance-cli.sh"
WORK="$(mktemp -d)"; trap 'rm -rf -- "$WORK"' EXIT
N=6; passed=0; t0=$(date +%s)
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
token_of() { timeout 60 "$CLI" --json "$@" </dev/null | jq -r .data.token; }
create() { # JAR NAME -> "NAME STATUS RETRY-AFTER CODE"
  local out="$WORK/body.$RANDOM$RANDOM" line
  line="$(c -o "$out" -w '%{http_code} %header{retry-after}' -b "$1" -H "Origin: $ACC_ORIGIN" \
    -H 'content-type: application/json' -d "$(jq -nc --arg p "$PARENT" --arg n "$2" '{parent_id:$p,name:$n}')" \
    "$ACC_ORIGIN/api/v1/nodes")"
  printf '%s %s %s\n' "$2" "${line% *}" "$(printf '%s' "${line#* }" | tr -d '\r') $(jq -r '.code // "-"' "$out" 2>/dev/null || echo -)"
}
export -f create c; export WORK ACC_ORIGIN

step 1 "Alice and Bob sign in"
A="$WORK/alice"; B="$WORK/bob"
s1="$(sign_in "$A" "$(jq -nc --arg t "$(token_of admin setup-token)" '{provider:"oidc",return_to:"/",client_kind:"web",setup_token:$t}')")"
alice="$(c -b "$A" "$ACC_ORIGIN/api/v1/accounts/me")"
c -X POST -d '{"user":"bob"}' "$ACC_ISSUER/__control/user" >/dev/null
s2="$(sign_in "$B" "$(jq -nc --arg t "$(token_of admin invite --admin "$(jq -r .id <<<"$alice")" create)" '{provider:"oidc",return_to:"/",client_kind:"web",invite_token:$t}')")"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
bob="$(c -b "$B" "$ACC_ORIGIN/api/v1/accounts/me")"
if [ "$s1 $s2" = "302 302" ] && [ "$(jq -r .role <<<"$alice")" = admin ] && [ "$(jq -r .role <<<"$bob")" = user ]; then ok "alice admin, bob user"; else bad "callbacks $s1 $s2; alice $(jq -r .role <<<"$alice"); bob $(jq -r .role <<<"$bob")"; fi
export PARENT="$(jq -r .root_node_id <<<"$alice")"; BOB_ROOT="$(jq -r .root_node_id <<<"$bob")"

step 2 "one ordinary write"
r="$(create "$A" smoke-one)"; [ "$(cut -d' ' -f2 <<<"$r")" = 201 ] && ok "$r" || bad "$r"

step 3 "60 creates at once by Alice"
: > "$WORK/burst"; : > "$WORK/side"
for round in 1 2 3; do
  seq 1 60 | sed "s/^/burst-$round-/" > "$WORK/names.$round"
  ( xargs -P 60 -I{} bash -c 'create "$0" "$1"' "$A" {} < "$WORK/names.$round" >> "$WORK/burst" ) &
  burst=$!
  sleep 0.05
  PARENT="$BOB_ROOT" create "$B" "bob-during-$round" >> "$WORK/side"
  for i in 1 2 3; do printf 'read %s\n' "$(c -o /dev/null -w '%{http_code}' -b "$A" "$ACC_ORIGIN/api/v1/accounts/me")" >> "$WORK/side"; done
  wait "$burst"
  grep -q ' 503 ' "$WORK/burst" && break
done
total=$(wc -l < "$WORK/burst"); created=$(grep -c ' 201 ' "$WORK/burst"); refused=$(grep -c ' 503 1 overloaded$' "$WORK/burst")
other=$(grep -v -E ' 201 | 503 1 overloaded$' "$WORK/burst" | head -3)
if [ -z "$other" ] && [ "$refused" -gt 0 ] && [ $((created + refused)) -eq "$total" ]; then ok "$total answers: $created created, $refused refused 503 overloaded Retry-After 1"; else bad "$total answers, $created created, $refused refused; other: $other"; fi

step 4 "Bob's write and Alice's reads during the burst"
side_bad=$(grep -v -E '^bob-during-[0-9] 201 |^read 200$' "$WORK/side" | head -3)
[ -z "$side_bad" ] && ok "$(grep -c '^bob' "$WORK/side") bob writes 201, $(grep -c '^read' "$WORK/side") reads 200" || bad "$side_bad"

step 5 "refused creates repeated after a second"
sleep 1; : > "$WORK/retry"
for name in $(grep ' 503 ' "$WORK/burst" | cut -d' ' -f1); do create "$A" "$name" >> "$WORK/retry"; done
retry_bad=$(grep -v ' 201 ' "$WORK/retry" | head -3)
[ -z "$retry_bad" ] && ok "$(wc -l < "$WORK/retry") repeated, all 201" || bad "$retry_bad"

step 6 "Alice's root lists every burst folder once"
c -b "$A" "$ACC_ORIGIN/api/v1/nodes/$PARENT/children?limit=500" | jq -r '.items[].name' | grep '^burst-' | sort > "$WORK/listed"
cut -d' ' -f1 "$WORK/burst" | sort > "$WORK/sent"
if cmp -s "$WORK/listed" "$WORK/sent"; then ok "$(wc -l < "$WORK/listed") listed, same names as sent"; else bad "listed $(wc -l < "$WORK/listed"), sent $(wc -l < "$WORK/sent"); diff: $(diff "$WORK/listed" "$WORK/sent" | head -4 | tr '\n' ' ')"; fi

echo "$passed/$N steps passed"
SMOKE
```

## Agent walk

The script above, run by the agent with `curl` against the acceptance stack built from `4d2a165b` (the batch commit;
the close commit adds only `_docs/` and the dev script `scripts/dev/acceptance-lib.sh`), 2026-12-18, cap 16 (default).

| Check | Result | Observed |
|---|---|---|
| 1 | PASS | alice admin, bob user |
| 2 | PASS | `smoke-one` 201 |
| 3 | PASS | first burst: 60 answers, 53 created, 7 refused 503 `overloaded` with `Retry-After: 1`, nothing else |
| 4 | PASS | Bob's write during the burst 201; Alice's 3 reads 200 |
| 5 | PASS | the 7 refused creates repeated after a second: all 201 |
| 6 | PASS | Alice's root lists 60 burst folders, the same names as sent |

6/6 steps passed.

## For the operator

none
