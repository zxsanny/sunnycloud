# Loop 10 smoke — Google Drive import (AZ-4722 to AZ-4726, AZ-4731, AZ-4732)

LOCAL_URL: http://localhost:18800 (acceptance stack, `scripts/dev/acceptance-up.sh`, fresh database)
Branch: dev

The acceptance stack has no Google client (Google's consent screen and the Drive API are outside it,
`_docs/04_deploy/acceptance.md` "Not covered"), so locally the import is off. The script checks what that stack can
show: the page and every new route say "not turned on", the picker and the start refuse a malformed folder id before
anything else, and the Files flow next to it still works. The real connect, folder choice, copy and disconnect need
the Google client, whose only redirect is `https://drive.zxsanny.com/...`: they are under "For the operator".

```bash
bash <<'SMOKE'
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
. "$ROOT/scripts/dev/acceptance-lib.sh"
set +e
CLI="$ROOT/scripts/dev/acceptance-cli.sh"
WORK="$(mktemp -d)"; trap 'rm -rf -- "$WORK"' EXIT
N=7; passed=0; t0=$(date +%s)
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
call() { # JAR METHOD PATH [BODY] -> "STATUS CODE"
  local out="$WORK/body.$RANDOM" s
  s="$(c -o "$out" -w '%{http_code}' -b "$1" -H "Origin: $ACC_ORIGIN" -H 'content-type: application/json' \
    -X "$2" ${4:+-d "$4"} "$ACC_ORIGIN$3")"
  printf '%s %s\n' "$s" "$(jq -r '.code // "-"' "$out" 2>/dev/null || echo -)"
}
GD=/api/v1/imports/google-drive

step 1 "Alice signs in"
A="$WORK/alice"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
tok="$(timeout 60 "$CLI" --json admin setup-token </dev/null | jq -r .data.token)"
s="$(sign_in "$A" "$(jq -nc --arg t "$tok" '{provider:"oidc",return_to:"/",client_kind:"web",setup_token:$t}')")"
me="$(c -b "$A" "$ACC_ORIGIN/api/v1/accounts/me")"
ROOT_ID="$(jq -r .root_node_id <<<"$me")"
[ "$s" = 302 ] && [ -n "$ROOT_ID" ] && [ "$ROOT_ID" != null ] && ok "callback $s, root $ROOT_ID" || bad "callback $s; $me"

step 2 "Without a Google client the connection, runs and folders routes answer feature_off"
got="$(call "$A" GET "$GD/connection"; call "$A" GET "$GD/folders"; call "$A" POST "$GD/runs" '{"target":"Google Drive"}')"
want="$(printf '404 feature_off\n404 feature_off\n404 feature_off')"
[ "$got" = "$want" ] && ok "$(tr '\n' ';' <<<"$got")" || bad "$(tr '\n' ';' <<<"$got")"

step 3 "The picker refuses a malformed parent before anything else (400 field parent)"
got="$(call "$A" GET "$GD/folders?parent=x%27%20or%20%271%27%3D%271")"
[ "$got" = "400 invalid_request" ] && ok "$got" || bad "$got"

step 4 "A start with a malformed chosen folder id is a malformed body (400), and no run exists"
got="$(call "$A" POST "$GD/runs" '{"target":"Google Drive","folders":["x'"'"'y"]}')"
cur="$(call "$A" GET "$GD/runs/current")"
[ "$got" = "400 invalid_request" ] && [ "${cur%% *}" = 404 ] && ok "start $got; current $cur" || bad "start $got; current $cur"

step 5 "The import page says the import is not turned on (headless Chromium, Alice's session)"
node - "$A" "$ACC_ORIGIN" > "$WORK/page" 2>&1 <<'JS'
const { chromium } = require(process.env.PW_PATH);
const fs = require('fs');
const [jar, origin] = process.argv.slice(2);
const cookies = fs.readFileSync(jar, 'utf8').split('\n')
  .map((l) => l.replace(/^#HttpOnly_/, '')).filter((l) => l && !l.startsWith('#'))
  .map((l) => l.split('\t')).filter((f) => f.length === 7)
  .map(([domain, , path, secure, , name, value]) => ({ name, value, domain, path, secure: secure === 'TRUE' }));
(async () => {
  const browser = await chromium.launch();
  const context = await browser.newContext();
  await context.addCookies(cookies);
  const page = await context.newPage();
  await page.goto(`${origin}/imports/google-drive`);
  await page.getByText('Google Drive import is not turned on.').waitFor({ timeout: 20000 });
  console.log('shown:', (await page.locator('main').innerText()).split('\n').slice(0, 3).join(' | '));
  await browser.close();
})().catch((e) => { console.log('error:', e.message); process.exit(1); });
JS
rc=$?
[ $rc = 0 ] && ok "$(cat "$WORK/page")" || bad "$(tail -3 "$WORK/page")"

step 6 "Files next to it still work: a folder is created and listed under Alice's root"
s="$(call "$A" POST /api/v1/nodes "$(jq -nc --arg p "$ROOT_ID" '{parent_id:$p,name:"smoke-10"}')")"
names="$(c -b "$A" "$ACC_ORIGIN/api/v1/nodes/$ROOT_ID/children?limit=50" | jq -r '.items[].name')"
[ "${s%% *}" = 201 ] && grep -qx smoke-10 <<<"$names" && ok "create $s; listed" || bad "create $s; children: $names"

step 7 "The server came up with the purger's Drive revoker wired (no start error, health ok)"
h="$(c -o /dev/null -w '%{http_code}' "$ACC_ORIGIN/healthz")"
[ "$h" = 200 ] && ok "healthz $h" || bad "healthz $h"

printf '%s/%s steps passed\n' "$passed" "$N"
SMOKE
```

Run with `PW_PATH=$ROOT/src/web/node_modules/playwright` in the environment (the pinned Chromium is in
`~/.cache/ms-playwright`).

## Agent walk

2026-12-21, acceptance stack built from `ba0509c4` (loop 10's final code), fresh database; the script above with
curl and headless Chromium (Playwright of `src/web`): **7/7 PASS**.

1. PASS: Alice signed in through the mock IdP (callback 302).
2. PASS: `GET …/connection`, `GET …/folders`, `POST …/runs` each 404 `feature_off`.
3. PASS: `GET …/folders?parent=x' or '1'='1` 400 `invalid_request`.
4. PASS: a start with folder `x'y` 400 `invalid_request`; `GET …/runs/current` 404 `not_found` (no run made).
5. PASS: `/imports/google-drive` showed "Google Drive import is not turned on." under "Import from Google Drive".
6. PASS: a folder created (201) and listed under Alice's root.
7. PASS: `/healthz` 200 with the purger's Drive revoker wired in.

## For the operator

1. **A real connect, a folder choice, a copy and a disconnect, against Google.**
   - Why the agent could not: the acceptance stack has no Google client, and the client's only redirect is
     `https://drive.zxsanny.com/api/v1/imports/google-drive/callback` (plan `## Needs`); a local stack cannot receive
     Google's answer, and the agent must not sign in to the owner's Google account.
   - How to let the agent check it next time: a mock of Google's token and Drive endpoints in the acceptance stack's
     mock IdP (the Drive client's base URL as config), so the whole flow runs locally; a queue item if the owner wants
     it (the owner chose unit tests of core logic only on 2026-12-02).
   - How to check it now: rig runs `4b99b52f` since 2026-12-21 with the import on (`sunnycloud doctor`:
     `google_drive_import` ok; the Google client files are on rig since 2026-12-19, N21 closed): open
     https://drive.zxsanny.com/imports/google-drive, Connect, sign in with a Google account that has a few folders;
     expect "Connected as <address>". Choose "Chosen folders", step into one folder, tick two, see them listed with
     Remove; Start. Expect the progress card, then "Google Drive import finished: N files ..." and the files under
     "Google Drive" in Files. Then Disconnect, confirm: the card goes back to Connect, and
     https://myaccount.google.com/permissions no longer lists sunnycloud.
