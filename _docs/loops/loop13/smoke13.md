# Loop 13 smoke — one shared pool of space (AZ-4733)

LOCAL_URL: http://localhost:18900 (a second acceptance stack beside the old one: `ACC_NAME`, `ACC_DATA`, `ACC_TARGET`,
`ACC_PORT_BASE=18900`, `ACC_DEFAULT_QUOTA=` empty = shared pool; fresh database)
Branch: dev

Filling the disk to the floor is not done here: the host is shared with other work. That part is `03_transfer/tests/volume_floor`.

```bash
bash <<'SMOKE'
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
. "$ROOT/scripts/dev/acceptance-lib.sh"
set +e
CLI="$ROOT/scripts/dev/acceptance-cli.sh"
WORK="$(mktemp -d)"; trap 'rm -rf -- "$WORK"' EXIT
SHOTS="${SHOTS:-$WORK}"
N=7; passed=0; t0=$(date +%s); GB=1000000000
step() { printf '[%s/%s] %s\n' "$1" "$N" "$2"; }
ok() { passed=$((passed + 1)); printf 'PASS (%ss) %s\n' "$(( $(date +%s) - t0 ))" "$*"; }
bad() { printf 'FAIL %s\n' "$*"; }
c() { curl -sS --max-time 60 "$@" </dev/null; }
sign_in() { # JAR BODY: leaves the session cookie in JAR; prints the callback status
  local jar="$1" body="$2" auth cb
  auth="$(c -c "$jar" -b "$jar" -H "Origin: $ACC_ORIGIN" -H 'content-type: application/json' -d "$body" \
    "$ACC_ORIGIN/api/v1/auth/login-attempts" | jq -r .authorization_url)"
  cb="$(c -o /dev/null -w '%{redirect_url}' -c "$jar" -b "$jar" "$auth")"
  c -o /dev/null -w '%{http_code}' -c "$jar" -b "$jar" "$cb"
}
call() { # METHOD PATH [BODY]: status in $S, body in $B
  S="$(c -o "$WORK/body" -w '%{http_code}' -b "$A" -H "Origin: $ACC_ORIGIN" -H 'content-type: application/json' \
    -X "$1" ${3:+-d "$3"} "$ACC_ORIGIN$2")"; B="$(cat "$WORK/body")"
}
quota() { call GET /api/v1/accounts/me/quota; }
q() { jq -r ".$1" <<<"$B"; }
near() { local d=$(( $1 - $2 )); [ "${d#-}" -le $(( $3 * GB )) ]; } # A B TOLERANCE_GB
start() { jq -nc --arg p "$ROOT_ID" --arg k "smoke-$RANDOM" --argjson s "$1" '{parent_id:$p,name:$k,declared_size:$s,client_key:$k}'; }

step 1 "Alice signs in"
A="$WORK/alice"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
tok="$(timeout 60 "$CLI" --json admin setup-token </dev/null | jq -r .data.token)"
s="$(sign_in "$A" "$(jq -nc --arg t "$tok" '{provider:"oidc",return_to:"/",client_kind:"web",setup_token:$t}')")"
call GET /api/v1/accounts/me; ROOT_ID="$(q root_node_id)"; ID="$(q id)"
[ "$s" = 302 ] && [ "$S" = 200 ] && ok "callback $s, account $ID" || bad "callback $s; $S $B"

step 2 "AC-1: her free space is the disk's free space less the 1 GiB floor, not a typed limit"
quota; free="$(q shared_free)"; disk="$(df --output=avail -B1 "$MVP_DATA/blobs" | tail -n 1)"
near "$free" $((disk - 1073741824)) 5 && [ "$(q limit_bytes)" = null ] \
  && [ "$(q effective_limit)" = $(( $(q used) + $(q reserved) + free )) ] \
  && ok "free $((free / GB)) GB, disk $((disk / GB)) GB" || bad "$B; disk $disk"

step 3 "AC-2: a 40 GB upload (over the old 10 GiB limit) starts, holds its space, and gives it back when cancelled"
call POST /api/v1/uploads "$(start $((40 * GB)))"; s="$S"; up="$(jq -r '.upload_id // .id // empty' <<<"$B")"; first="$B"
quota; held="$(q shared_free)"; res="$(q reserved)"
call DELETE "/api/v1/uploads/$up"; d="$S"; sleep 3; quota
[ "$s" = 200 ] && [ "$res" = $((40 * GB)) ] && near "$held" $((free - 40 * GB)) 5 && [ "$(q reserved)" = 0 ] \
  && ok "start $s, free $((free / GB)) -> $((held / GB)) GB, cancel $d, reserved 0" || bad "start $s ${first:0:200}; held $held res $res; cancel $d; $B"

step 4 "AC-3: with an own limit of 1 GB she sees no shared space and 2 GB is refused"
call PUT "/api/v1/admin/users/$ID/quota" "{\"limit\":$GB}"; s="$S"; quota; own="$(q effective_limit) $(q shared_free)"
call POST /api/v1/uploads "$(start $((2 * GB)))"
[ "$s" = 204 ] && [ "$own" = "$GB null" ] && [ "$S $(q code)" = "507 quota_exceeded" ] && ok "limit+free: $own; start $S $(q code)" || bad "$s; $own; $S $B"

step 5 "Without the own limit the shared space is back; the admin list has no default and names the free space"
call PUT "/api/v1/admin/users/$ID/quota" '{"limit":null}'; s="$S"; quota; back="$(q shared_free)"
call GET /api/v1/admin/users
[ "$s" = 204 ] && near "$back" "$free" 5 && [ "$(q default_quota_bytes)" = null ] && near "$(q shared_free_bytes)" "$free" 5 \
  && ok "free $((back / GB)) GB, list $(( $(q shared_free_bytes) / GB )) GB" || bad "$s; $back; $B"

step 6 "AC-5: the sidebar, the account page and the Quotas tab say what is free for everyone"
node - "$A" "$ACC_ORIGIN" "$SHOTS" > "$WORK/page" 2>&1 <<'JS'
const { chromium } = require(process.env.PW_PATH);
const fs = require('fs');
const [jar, origin, shots] = process.argv.slice(2);
const cookies = fs.readFileSync(jar, 'utf8').split('\n')
  .map((l) => l.replace(/^#HttpOnly_/, '')).filter((l) => l && !l.startsWith('#'))
  .map((l) => l.split('\t')).filter((f) => f.length === 7)
  .map(([domain, , path, secure, , name, value]) => ({ name, value, domain, path, secure: secure === 'TRUE' }));
(async () => {
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  await context.addCookies(cookies);
  const page = await context.newPage();
  await page.goto(`${origin}/account`);
  const free = page.getByText(/^\d[\d.]* [GT]B free for everyone$/);
  await free.first().waitFor({ timeout: 20000 });
  await page.getByText('Free for everyone on this server').waitFor({ timeout: 20000 });
  await page.screenshot({ path: `${shots}/account.png` });
  const meter = await free.first().innerText();
  await page.goto(`${origin}/admin?tab=quotas`);
  await page.getByTestId('shared-free').waitFor({ timeout: 20000 });
  await page.screenshot({ path: `${shots}/quotas.png` });
  console.log(`sidebar "${meter}", quotas "${(await page.getByTestId('shared-free').innerText()).trim()}"`);
  await browser.close();
})().catch((e) => { console.log('error:', e.message); process.exit(1); });
JS
rc=$?
[ $rc = 0 ] && ok "$(cat "$WORK/page")" || bad "$(tail -3 "$WORK/page")"

step 7 "Files next to it still work: a folder is created and listed"
call POST /api/v1/nodes "$(jq -nc --arg p "$ROOT_ID" '{parent_id:$p,name:"smoke-13"}')"; s="$S"
call GET "/api/v1/nodes/$ROOT_ID/children?limit=50"
[ "$s" = 201 ] && jq -r '.items[].name' <<<"$B" | grep -qx smoke-13 && ok "create $s; listed" || bad "create $s; $B"

printf '%s/%s steps passed\n' "$passed" "$N"
SMOKE
```

Run with the stack's `ACC_*` variables and `PW_PATH=$ROOT/src/web/node_modules/playwright` in the environment.

## Agent walk

2026-12-21, the stack above built from the code of batch 285, fresh database, curl and headless Chromium: **7/7 PASS**.

1. PASS: Alice signed in through the mock IdP (callback 302).
2. PASS: 354 GB free for her, the disk had 355 GB; no limit of her own.
3. PASS: a 40 GB upload started (200), free space went from 354 to 314 GB, cancel 204, nothing left reserved.
4. PASS: with a limit of 1 GB `shared_free` is null and a 2 GB upload is refused with 507 `quota_exceeded`.
5. PASS: without the limit the shared space is back; the admin list has no default and names 354 GB.
6. PASS: sidebar "354.3 GB free for everyone", account page "Free for everyone on this server", Quotas "354.3 GB free".
7. PASS: a folder created (201) and listed.

The first walk had two failures: this script expected 201 for an upload start (it is 200), and an empty
`SUNNYCLOUD_DEFAULT_QUOTA=` stopped the API with a configuration error (`acceptance-lib.sh` now leaves the key out). It
also showed the wrong sentence on the Quotas tab (review F1).

## For the operator

Nothing. The new model reaches https://drive.zxsanny.com only with the next deploy and without
`SUNNYCLOUD_DEFAULT_QUOTA` in rig's `shared/.env`.
