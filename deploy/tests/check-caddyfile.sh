#!/usr/bin/env bash
# AZ-4021: the release Caddyfile (deploy/compose/Caddyfile) is valid in the pinned Caddy image and its adapted JSON has
# the documented edge properties (containerization.md, "Caddyfile (structure)"), with the web app's CSP equal to the
# string of deploy/compose/csp.txt (16_web_app/description.md section 5) and compression on the web app route only
# (AZ-4420). The CSP copies in Caddyfile.mvp and the edge suite (edgekit.py) are checked equal to csp.txt too.
# Needs: docker, python3. No network: the containers run with none.
set -euo pipefail
# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# The caddy image as the test stack pins it (tests/compose.test.yml; the release compose file does not exist yet).
CADDY_IMAGE="$(awk '$1 == "image:" && $2 ~ /^caddy:/ {print $2; exit}' "$REPO_ROOT/tests/compose.test.yml")"
if [[ "$CADDY_IMAGE" != caddy:*@sha256:* ]]; then
  printf 'FAIL no caddy image pinned by digest in tests/compose.test.yml (found %s)\n' "${CADDY_IMAGE:-nothing}" >&2
  exit 1
fi
# CADDYFILE overrides the file (a seeded copy proves the checks can fail).
CADDYFILE="${CADDYFILE:-$REPO_ROOT/deploy/compose/Caddyfile}"
# The web app's policy has one source, deploy/compose/csp.txt (16_web_app/description.md section 5). The release
# Caddyfile is compared as adapted JSON below; the other copies are compared as text (check_csp_copy).
CSP_FILE="$REPO_ROOT/deploy/compose/csp.txt"
CSP="$(<"$CSP_FILE")"
HOST="sunnycloud.test"

caddy() { # caddy <env args...> -- <caddy args...>
  local env=()
  while [[ "$1" != -- ]]; do env+=(-e "$1"); shift; done
  shift
  timeout 120 docker run --rm --network none "${env[@]}" -v "$CADDYFILE:/etc/caddy/Caddyfile:ro" "$CADDY_IMAGE" \
    caddy "$@" --config /etc/caddy/Caddyfile --adapter caddyfile </dev/null
}

# The other copies of the policy: the live MVP Caddyfile and the edge suite's expectation (its container has no deploy/
# folder, so it cannot read csp.txt). Each sets exactly one policy, and it is the source's.
check_csp_copy() { # check_csp_copy <file under the repo> <regex of the line that sets the policy>
  local file="$1" lines
  mapfile -t lines < <(grep -E "$2" "$REPO_ROOT/$file" || true) # no match is the failure reported below
  if [[ ${#lines[@]} -eq 1 && "${lines[0]}" == *"\"$CSP\""* ]]; then pass "$file carries the policy of csp.txt"
  else fail "$file: ${#lines[@]} policy line(s), or not equal to deploy/compose/csp.txt"; fi
}
if [[ -n "$CSP" ]]; then pass "csp.txt holds the policy"; else fail "deploy/compose/csp.txt is empty"; fi
check_csp_copy deploy/compose/Caddyfile.mvp '^[[:space:]]*header[[:space:]]+>?Content-Security-Policy[[:space:]]'
check_csp_copy tests/consumer/suites/edge/edgekit.py '^SPA_CSP[[:space:]]*='

check_adapted() { # check_adapted <expected issuer module> <adapted json>
  python3 -I -c '
import json, re, sys

issuer, csp, host = sys.argv[1], sys.argv[2], sys.argv[3]
cfg = json.loads(sys.stdin.read())
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        bad.append(what)

def walk(node):
    if isinstance(node, dict):
        yield node
        for value in node.values():
            yield from walk(value)
    elif isinstance(node, list):
        for value in node:
            yield from walk(value)

check(cfg.get("admin", {}).get("disabled") is True, "admin API off")
servers = cfg["apps"]["http"]["servers"]
check(len(servers) == 1, "one HTTPS server (the HTTP redirect server is automatic)")
server = next(iter(servers.values()))
check(server.get("listen") == [":443"], "listens on :443 only")
check(server.get("protocols") == ["h1", "h2"], "client protocols h1 and h2, no h3")
policies = [p for p in server.get("tls_connection_policies", []) if p.get("match", {}).get("sni") == [host]]
check(len(policies) == 1 and policies[0].get("protocol_min") == "tls1.3"
      and policies[0].get("protocol_max", "tls1.3") == "tls1.3", "TLS 1.3 only for " + host)
check(server.get("automatic_https", {}).get("disable_redirects") is not True, "port 80 redirects to HTTPS")

site = server["routes"]
check(len(site) == 1 and site[0]["match"] == [{"host": [host]}], "one site, for PUBLIC_HOST")
routes = site[0]["handle"][0]["routes"]
body = [h for r in routes for h in r.get("handle", []) if h.get("handler") == "request_body"]
check(len(body) == 1 and body[0].get("max_size", 0) >= 64 * 2**30, "request body limit at least 64 GiB")

handles = [r for r in routes if r.get("group")]
matchers = [r.get("match") for r in handles]
names = [m[0].get("expression", {}).get("name") if m else None for m in matchers]
check(names == ["realtime", "api", None], "routes in order: realtime, /api, everything else")
check(all(not m or list(m[0]) == ["expression"] for m in matchers), "the /api routes match by expression only (no path matcher)")
patterns = []
for m in matchers[:2]:
    found = re.fullmatch(r"\{http\.request\.uri\}\.matches\(\"(.*)\"\)", m[0]["expression"]["expr"]) if m else None
    patterns.append(re.compile(found.group(1)) if found else None)
check(all(patterns), "each /api matcher is a regular expression on the raw request URI")

# The API decides on the raw path, case-sensitively (11_http_api registry/mount.rs public_fallback: /api or a path
# under /api/; the realtime route is the exact path /api/v1/realtime). Caddy must route every URI the same way, or
# a web app answer would miss the policy.
def api_route(uri):
    path = uri.split("?", 1)[0]
    if path == "/api/v1/realtime":
        return "realtime"
    return "api" if path == "/api" or path.startswith("/api/") else "web app"

def caddy_route(uri):
    for name, pattern in zip(("realtime", "api"), patterns):
        if pattern and pattern.search(uri):
            return name
    return "web app"

SAMPLES = ["/", "/files/x", "/s/token", "/api", "/api/", "/api?x=1", "/api/v1/x", "/api/v1/x?y=/api", "/API/v1/x", "/Api",
           "/%61pi/v1/x", "//api/v1/x", "/api%2fv1", "/apix", "/api.json", "/files/api/x", "/api/v1/realtime",
           "/api/v1/realtime?x=1", "/api/v1/realtime/", "/api/v1/realtimex", "/API/v1/realtime", "/api/v1/realtim%65"]
differ = {uri: (caddy_route(uri), api_route(uri)) for uri in SAMPLES if caddy_route(uri) != api_route(uri)}
check(not differ, "every sample URI takes the route the API gives it: " + (json.dumps(differ) if differ else "all agree"))
proxies = [[h for h in walk(r) if h.get("handler") == "reverse_proxy"] for r in handles]
check(all(len(p) == 1 for p in proxies), "each route has one reverse_proxy")
for name, (proxy,), h2c in zip(("realtime", "api", "web app"), proxies, (False, True, True)) if all(len(p) == 1 for p in proxies) else ():
    check([u["dial"] for u in proxy["upstreams"]] == ["api:8080"], name + ": upstream is the public listener api:8080")
    check(proxy.get("flush_interval") == -1, name + ": no response buffering")
    headers = proxy.get("headers", {}).get("request", {})
    check(headers.get("set", {}).get("X-Forwarded-For") == ["{http.request.remote.host}"]
          and "X-Forwarded-For" not in headers.get("add", {}), name + ": X-Forwarded-For replaced by the peer address")
    transport = proxy.get("transport", {})
    check(transport.get("response_header_timeout") == 60 * 10**9, name + ": response header timeout 60 s")
    if h2c:
        check(transport.get("versions") == ["h2c"], name + ": h2c to the API")
    else:
        check("h2c" not in transport.get("versions", []), name + ": HTTP/1.1 to the API (an Upgrade cannot cross h2c)")

header_handlers = [h for h in walk(cfg) if h.get("handler") == "headers"]
csp_sets = [h for h in header_handlers if "Content-Security-Policy" in h.get("response", {}).get("set", {})]
check(len(csp_sets) == 1 and csp_sets[0]["response"]["set"]["Content-Security-Policy"] == [csp],
      "one CSP, equal to 16 section 5")
check(len(csp_sets) == 1 and csp_sets[0]["response"].get("deferred") is True,
      "the CSP replaces an upstream value (deferred set)")
check(any(h is csp_sets[0] for h in walk(handles[2])) if csp_sets else False, "the CSP is on the web app route only")
# AZ-4420: the web app answers are compressed; /api answers and the WebSocket never are.
encodes = [h for h in walk(cfg) if h.get("handler") == "encode"]
check(len(encodes) == 1 and set(encodes[0].get("encodings", {})) == {"zstd", "gzip"}, "one encode handler, zstd and gzip")
check(len(encodes) == 1 and any(h is encodes[0] for h in walk(handles[2])), "the encode handler is on the web app route")
check(not [h for r in handles[:2] for h in walk(r) if h.get("handler") == "encode"], "no encode on the realtime or /api routes")
# One route chain: the answer reaches the client through both the encoder and the deferred CSP set, so a compressed
# answer keeps the policy; the API headers (HSTS, nosniff, Referrer-Policy) pass through the encoder untouched.
chain = [h["handler"] for h in walk(handles[2]) if h.get("handler") in ("encode", "headers", "reverse_proxy")]
check(chain == ["encode", "headers", "reverse_proxy"] or chain == ["headers", "encode", "reverse_proxy"],
      "web app route: encoder and CSP both sit in front of the proxied answer (" + ", ".join(chain) + ")")
fixed = ("Strict-Transport-Security", "X-Content-Type-Options", "Referrer-Policy", "Alt-Svc")
check(not [h for h in header_handlers for f in fixed if f in json.dumps(h)], "HSTS, nosniff, Referrer-Policy stay the API\x27s; no Alt-Svc")
dials = [u["dial"] for h in walk(cfg) if h.get("handler") == "reverse_proxy" for u in h["upstreams"]]
check(not [d for d in dials if not d.endswith(":8080")], "no route to :8081, :9090 or :9091")

issuers = [i["module"] for p in cfg["apps"]["tls"]["automation"]["policies"] for i in p.get("issuers", [])]
check(issuers == [issuer], "certificate issuer " + issuer)
sys.exit(1 if bad else 0)
' "$1" "$CSP" "$HOST" <<<"$2"
}

for issuer in acme internal; do
  env=("PUBLIC_HOST=$HOST")
  if [[ "$issuer" == internal ]]; then env+=("TLS_ISSUER=internal"); fi
  if out="$(caddy "${env[@]}" -- validate 2>&1)"; then pass "caddy validate (issuer $issuer)"; else fail "caddy validate (issuer $issuer): $out"; fi
  if adapted="$(caddy "${env[@]}" -- adapt)"; then
    if check_adapted "$issuer" "$adapted"; then pass "adapted config (issuer $issuer)"; else fail "adapted config (issuer $issuer)"; fi
  else
    fail "caddy adapt (issuer $issuer)"
  fi
done

# Without PUBLIC_HOST the file must not load (no catch-all site).
if out="$(caddy -- adapt 2>&1)"; then fail "the file loads without PUBLIC_HOST"; else pass "refused without PUBLIC_HOST: ${out##*\"msg\":}"; fi
finish
