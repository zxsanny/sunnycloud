# Loop 5 smoke — open sign-up (AZ-4709)

LOCAL_URL: http://localhost:18800 (acceptance stack, `scripts/dev/acceptance-up.sh`, fresh database)
Branch: loop/5-open-sign-up

API-only change (the one UI change is the refusal text, covered by `loginError.test.ts`): the checks run as one
script against the acceptance stack, signing in through its mock IdP the way `acceptance-curl-check.sh` does.

```bash
bash <<'SMOKE'
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
. scripts/dev/acceptance-lib.sh
CLI=scripts/dev/acceptance-cli.sh; J="$(mktemp -d)"; trap 'rm -rf -- "$J"' EXIT
ok=0; N=5; t0=$SECONDS
step() { printf '[%s/%s] %s\n' "$1" "$N" "$2"; }
pass() { ok=$((ok+1)); printf 'PASS (%ss) %s\n' "$((SECONDS-t0))" "$*"; }
fail() { printf 'FAIL %s\n' "$*"; }
c() { curl -sS --max-time 20 "$@" </dev/null; }
sign_in() { # jar body -> "<status> <redirect>"
  local u cb
  u="$(c -c "$1" -b "$1" -H "Origin: $ACC_ORIGIN" -H 'content-type: application/json' -d "$2" \
       "$ACC_ORIGIN/api/v1/auth/login-attempts" | jq -r .authorization_url)"
  cb="$(c -o /dev/null -w '%{redirect_url}' -c "$1" -b "$1" "$u")"
  c -o /dev/null -w '%{http_code} %{redirect_url}' -c "$1" -b "$1" "$cb"
}
step 1 "On the empty database bob signs in without a token: no account"
c -X POST -d '{"user":"bob"}' "$ACC_ISSUER/__control/user" >/dev/null
r="$(sign_in "$J/b0" '{"provider":"oidc","return_to":"/","client_kind":"web"}')"
[[ "$r" == *"error=invitation_required"* ]] && pass "$r" || fail "$r"
step 2 "Alice makes the first admin with the setup token"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
tok="$("$CLI" --json admin setup-token </dev/null | jq -r .data.token)"
r="$(sign_in "$J/a" "$(jq -nc --arg t "$tok" '{provider:"oidc",return_to:"/",client_kind:"web",setup_token:$t}')")"
[ "$(c -b "$J/a" "$ACC_ORIGIN/api/v1/accounts/me" | jq -r .role)" = admin ] && pass "$r, role admin" || fail "$r"
step 3 "Bob signs in without a token: a user account"
c -X POST -d '{"user":"bob"}' "$ACC_ISSUER/__control/user" >/dev/null
r="$(sign_in "$J/b" '{"provider":"oidc","return_to":"/","client_kind":"web"}')"
me="$(c -b "$J/b" "$ACC_ORIGIN/api/v1/accounts/me")"
[ "$(jq -r .role <<<"$me")" = user ] && pass "$r, $(jq -c '{role,display_name}' <<<"$me")" || fail "$r $me"
step 4 "Bob's quota is the 5 GiB sign-up quota"
q="$(c -b "$J/b" "$ACC_ORIGIN/api/v1/accounts/me/quota")"
grep -q 5368709120 <<<"$q" && pass "$q" || fail "$q"
step 5 "Alice still has the default quota (10 GiB on this stack)"
q="$(c -b "$J/a" "$ACC_ORIGIN/api/v1/accounts/me/quota")"
grep -q 10737418240 <<<"$q" && pass "$q" || fail "$q"
c -X POST -d '{"user":"alice"}' "$ACC_ISSUER/__control/user" >/dev/null
echo "$ok/$N steps passed"
SMOKE
```

## Agent walk

2026-12-19 12:30 UTC, acceptance stack started from `loop/5-open-sign-up` at bfbaf6c1, fresh database:

- [x] 1 empty database, no token: PASS — `302 /login?error=invitation_required`, no account
- [x] 2 setup token: PASS — alice signed in, role `admin`
- [x] 3 no token, one account present: PASS — bob signed in, role `user`, display name from the id token
- [x] 4 sign-up quota: PASS — `limit_bytes` 5368709120 (5 GiB) stored on bob's account
- [x] 5 invited/setup account keeps the default: PASS — alice `limit_bytes` null, effective 10 GiB (the stack's default)

5/5 steps passed. The cap, limit 0 and the allowlist are covered by `src/components/01_identity/tests/sign_up.rs`
(5/5 pass); the refusal text by `src/web/src/lib/auth/loginError.test.ts`.

## For the operator

Nothing.
